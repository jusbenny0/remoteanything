//! What waits for the input thread. It has a fixed ceiling, still accepts every
//! release, and lets releases overtake text that somebody else is typing.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use remoteanything_protocol::keys;
use remoteanything_protocol::message::{ErrorCode, Press};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use super::{Engine, Input, button_code};
use crate::error::Failure;

/// Everything that waits, from everybody, including places kept for releases.
pub const MAX_WAITING: usize = 1024;
/// Requests of others performed between two keys of a text.
const MAX_BETWEEN: usize = 64;

struct Job {
    owner: u64,
    input: Input,
    /// Key or button that this holds down or lets go.
    hold: Option<(u16, Press)>,
    gone: CancellationToken,
    done: oneshot::Sender<Result<(), Failure>>,
}

impl Job {
    fn is_release(&self) -> bool {
        matches!(self.hold, Some((_, Press::Up)))
    }

    /// Whether this may happen in the middle of a text of somebody else.
    fn is_harmless(&self) -> bool {
        self.is_release() || matches!(self.input, Input::Move { .. } | Input::Scroll { .. })
    }
}

#[derive(Default)]
struct State {
    waiting: VecDeque<Job>,
    /// A place for the release of everything that was pressed, by connection.
    kept: BTreeMap<u64, BTreeSet<u16>>,
    /// Connections that ended while they held something.
    leaving: BTreeSet<u64>,
    /// Requests being performed: a text, and one of somebody else in between.
    running: Vec<(u64, Option<(u16, Press)>)>,
    closed: bool,
}

impl State {
    /// Never above [`MAX_WAITING`].
    fn size(&self) -> usize {
        let kept: usize = self.kept.values().map(BTreeSet::len).sum();
        self.waiting.len() + kept + self.leaving.len() + self.running.len()
    }

    fn give_up_place(&mut self, owner: u64, code: u16) -> bool {
        let Some(codes) = self.kept.get_mut(&owner) else { return false };
        let found = codes.remove(&code);
        if codes.is_empty() {
            self.kept.remove(&owner);
        }
        found
    }

    /// Finds a place for a request. A press also needs one for its release.
    fn admit(&mut self, owner: u64, hold: Option<(u16, Press)>) -> bool {
        let free = MAX_WAITING.saturating_sub(self.size());
        match hold {
            Some((code, Press::Up)) => self.give_up_place(owner, code) || free >= 1,
            Some((code, Press::Down)) if !self.kept.get(&owner).is_some_and(|k| k.contains(&code)) => {
                let fits = free >= 2;
                if fits {
                    self.kept.entry(owner).or_default().insert(code);
                }
                fits
            }
            _ => free >= 1,
        }
    }

    fn start(&mut self, index: usize) -> Option<Job> {
        let job = self.waiting.remove(index)?;
        self.running.push((job.owner, job.hold));
        Some(job)
    }

    /// The first request that may interrupt a text of `typing`. It overtakes
    /// others, but never an earlier request of its own connection.
    fn start_between(&mut self, typing: u64) -> Option<Job> {
        let mut passed = BTreeSet::from([typing]);
        let index = self.waiting.iter().position(|job| {
            let next = !passed.contains(&job.owner) && job.is_harmless();
            if !next {
                passed.insert(job.owner);
            }
            next
        })?;
        self.start(index)
    }
}

#[derive(Default)]
struct Queue {
    state: Mutex<State>,
    changed: Condvar,
}

impl Queue {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Dropping the requests tells everybody who waits for them.
    fn close(&self) {
        let mut state = self.lock();
        state.closed = true;
        state.waiting.clear();
        drop(state);
        self.changed.notify_all();
    }
}

/// Closes the queue when the last handle or the thread is gone.
struct End(Arc<Queue>);

impl Drop for End {
    fn drop(&mut self) {
        self.0.close();
    }
}

type MakeEngine = Box<dyn FnMut() -> Result<Engine, String> + Send>;

/// Handle to the input thread.
#[derive(Clone)]
pub struct InputHandle {
    queue: Arc<End>,
}

impl InputHandle {
    /// Starts the thread. The engine is made at the first use and again after
    /// a failure, so granting the permission does not need a restart.
    pub fn start(make: MakeEngine) -> InputHandle {
        let queue = Arc::new(Queue::default());
        let worker = Worker { queue: queue.clone(), make, engine: None };
        std::thread::Builder::new()
            .name("input".into())
            .spawn(move || worker.work())
            .expect("the system can start a thread");
        InputHandle { queue: Arc::new(End(queue)) }
    }

    /// Queues input right away, in call order. The future reports the outcome.
    /// Cancelling `gone` voids everything that has not been performed yet.
    pub fn perform(
        &self,
        owner: u64,
        input: Input,
        gone: &CancellationToken,
    ) -> impl Future<Output = Result<(), Failure>> + Send + use<> {
        let queued = self.queue(owner, input, gone);
        async move {
            let stopped = |_| Err(Failure::new(ErrorCode::Failed, "input stopped"));
            queued?.await.unwrap_or_else(stopped)
        }
    }

    fn queue(
        &self,
        owner: u64,
        input: Input,
        gone: &CancellationToken,
    ) -> Result<oneshot::Receiver<Result<(), Failure>>, Failure> {
        let (done, outcome) = oneshot::channel();
        let hold = match &input {
            Input::Button(button, press) => Some((button_code(*button), *press)),
            Input::Key(name, press) => keys::code(&name.to_lowercase()).map(|code| (code, *press)),
            _ => None,
        };
        let mut state = self.queue.0.lock();
        // Looked at under the lock: nothing may follow `release`.
        if gone.is_cancelled() {
            return Err(Failure::disconnected());
        }
        if !state.closed {
            if !state.admit(owner, hold) {
                return Err(Failure::new(ErrorCode::RateLimited, "too much input is waiting"));
            }
            state.waiting.push_back(Job { owner, input, hold, gone: gone.clone(), done });
        }
        drop(state);
        self.queue.0.changed.notify_all();
        Ok(outcome)
    }

    /// Lets go of everything the connection holds, as soon as the key in
    /// progress is finished. Cancel its input first, otherwise a later request
    /// could press something again.
    pub fn release(&self, owner: u64) {
        let mut state = self.queue.0.lock();
        let holds = state.may_hold(owner);
        state.kept.remove(&owner);
        // Dropped outside of the lock, because that wakes who waits for them.
        let (void, rest) = std::mem::take(&mut state.waiting).into_iter().partition(|j| j.owner == owner);
        state.waiting = rest;
        if holds {
            state.leaving.insert(owner);
        }
        drop(state);
        for job in Vec::from_iter::<VecDeque<Job>>(void) {
            let _ = job.done.send(Err(Failure::disconnected()));
        }
        self.queue.0.changed.notify_all();
    }

    /// Whether a key or button of the connection may still be down.
    pub fn may_hold(&self, owner: u64) -> bool {
        self.queue.0.lock().may_hold(owner)
    }
}

impl State {
    fn may_hold(&self, owner: u64) -> bool {
        let release = |hold: &Option<(u16, Press)>| matches!(hold, Some((_, Press::Up)));
        self.kept.contains_key(&owner)
            || self.leaving.contains(&owner)
            || self.waiting.iter().any(|j| j.owner == owner && release(&j.hold))
            || self.running.iter().any(|(o, hold)| *o == owner && release(hold))
    }
}

struct Worker {
    queue: Arc<Queue>,
    make: MakeEngine,
    engine: Option<Engine>,
}

impl Worker {
    fn work(mut self) {
        let _end = End(self.queue.clone());
        loop {
            let mut state = self.queue.lock();
            while state.waiting.is_empty() && state.leaving.is_empty() && !state.closed {
                state = self.queue.changed.wait(state).unwrap_or_else(|e| e.into_inner());
            }
            if let Some(owner) = state.leaving.pop_first() {
                drop(state);
                if let Some(e) = &mut self.engine {
                    e.release(owner);
                }
            } else if let Some(job) = state.start(0) {
                drop(state);
                self.perform(job);
            } else {
                return;
            }
            // A device that failed is removed, and the system lets go of
            // everything it held.
            self.engine.take_if(|e| e.is_broken());
        }
    }

    fn perform(&mut self, job: Job) {
        if self.engine.is_none() && !job.gone.is_cancelled() {
            match (self.make)() {
                Ok(e) => self.engine = Some(e),
                Err(e) => return finish(&self.queue, job, Err(Failure::new(ErrorCode::Unavailable, e))),
            }
        }
        let Some(engine) = &mut self.engine else {
            return finish(&self.queue, job, Err(Failure::disconnected()));
        };
        let result = engine.perform_with(job.owner, job.input.clone(), &job.gone, &mut |engine| {
            between(&self.queue, engine, job.owner);
        });
        finish(&self.queue, job, result);
    }
}

/// Called between two keys of a text.
fn between(queue: &Queue, engine: &mut Engine, typing: u64) {
    for _ in 0..MAX_BETWEEN {
        let mut state = queue.lock();
        if let Some(owner) = state.leaving.pop_first() {
            drop(state);
            engine.release(owner);
        } else if let Some(job) = state.start_between(typing) {
            drop(state);
            let result = engine.perform(job.owner, job.input.clone(), &job.gone);
            finish(queue, job, result);
        } else {
            return;
        }
    }
}

fn finish(queue: &Queue, job: Job, result: Result<(), Failure>) {
    let mut state = queue.lock();
    state.running.pop();
    if let Some((code, Press::Up)) = job.hold
        && result.is_err()
        && !state.leaving.contains(&job.owner)
    {
        // Still down, so the release that follows needs its place.
        state.kept.entry(job.owner).or_default().insert(code);
    }
    drop(state);
    let _ = job.done.send(result);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_needs_a_place_for_its_release() {
        let mut state = State::default();
        for code in 0..MAX_WAITING as u16 - 1 {
            state.kept.entry(1).or_default().insert(code);
        }
        assert!(!state.admit(2, Some((42, Press::Down))), "only one place is left");
        assert!(state.admit(1, Some((7, Press::Up))), "its place was kept");
        assert_eq!(state.size(), MAX_WAITING - 2);
        assert!(state.admit(2, Some((42, Press::Down))));
    }
}
