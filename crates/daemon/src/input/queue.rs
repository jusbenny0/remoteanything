//! What every connection waits for and holds down: the only place that knows.
//!
//! The rest is derived from it. A request that presses something needs a place
//! for its release too, so a release always fits, and nothing has to be given
//! back when a connection leaves or a device fails.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use remoteanything_protocol::message::{ErrorCode, Press};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use super::worker::{MakeEngine, Worker};
use super::{Input, merge};
use crate::error::Failure;

/// Places for requests and releases.
#[derive(Clone, Copy)]
pub struct Limits {
    /// Of everybody together.
    pub total: usize,
    pub connection: usize,
}

pub const LIMITS: Limits = Limits { total: 1024, connection: 256 };

type Outcome = Result<(), Failure>;

pub struct Job {
    pub input: Input,
    pub gone: CancellationToken,
    /// Nobody waits for its success, so movements may be added together.
    quiet: bool,
    done: oneshot::Sender<Outcome>,
}

#[derive(Default)]
pub struct Connection {
    /// In the order they came. The first one stays here while it is performed.
    pub jobs: VecDeque<Job>,
    /// What it holds: the key it asked for, and the physical key that was
    /// pressed for it, whatever the layout is by now.
    pub held: BTreeMap<u16, u16>,
    /// It is gone; what it holds has to go up.
    pub leaving: bool,
}

impl Connection {
    /// Its requests, and the releases that are still to come after them.
    fn size(&self) -> usize {
        let mut down: BTreeSet<u16> = self.held.keys().copied().collect();
        for job in &self.jobs {
            match job.input.hold() {
                Some((key, Press::Down)) => drop(down.insert(key)),
                Some((key, Press::Up)) => drop(down.remove(&key)),
                _ => {}
            }
        }
        self.jobs.len() + down.len()
    }

    fn is_idle(&self) -> bool {
        self.jobs.is_empty() && self.held.is_empty()
    }
}

#[derive(Default)]
pub struct State {
    /// Without idle ones.
    pub connections: BTreeMap<u64, Connection>,
    pub closed: bool,
}

impl State {
    fn size(&self) -> usize {
        self.connections.values().map(Connection::size).sum()
    }

    fn accept(&mut self, owner: u64, job: Job, limits: Limits) -> Outcome {
        let before = self.size();
        let connection = self.connections.entry(owner).or_default();
        // The first request may be in progress already.
        if connection.jobs.len() > 1
            && let Some(last) = connection.jobs.back_mut().filter(|last| last.quiet && job.quiet)
            && merge(&mut last.input, &job.input)
        {
            let _ = job.done.send(Ok(()));
            return Ok(());
        }
        let own = connection.size();
        connection.jobs.push_back(job);
        let new = connection.size();
        // Always fits for a release: it takes the place of what it lets go.
        if new > limits.connection || before - own + new > limits.total {
            connection.jobs.pop_back();
            self.forget_if_idle(owner);
            return Err(Failure::new(ErrorCode::RateLimited, "too much input is waiting"));
        }
        Ok(())
    }

    pub fn forget_if_idle(&mut self, owner: u64) {
        if self.connections.get(&owner).is_some_and(Connection::is_idle) {
            self.connections.remove(&owner);
        }
    }

    /// Whether anybody but this holder keeps a physical key down.
    pub fn is_shared(&self, owner: u64, key: u16, code: u16) -> bool {
        self.connections
            .iter()
            .any(|(o, c)| c.held.iter().any(|(k, held)| *held == code && (*o, *k) != (owner, key)))
    }

    /// Physical keys held by the connections that `whose` selects.
    pub fn codes(&self, whose: impl Fn(u64) -> bool) -> BTreeSet<u16> {
        let selected = self.connections.iter().filter(|(owner, _)| whose(**owner));
        selected.flat_map(|(_, c)| c.held.values().copied()).collect()
    }
}

#[derive(Default)]
pub struct Queue {
    state: Mutex<State>,
    changed: Condvar,
}

impl Queue {
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn wait<'a>(&self, state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        self.changed.wait(state).unwrap_or_else(|e| e.into_inner())
    }

    /// Removes the first request of a connection and answers it.
    pub fn finish(&self, owner: u64, outcome: Outcome) {
        let mut state = self.lock();
        let connection = state.connections.get_mut(&owner).filter(|c| !c.leaving);
        let job = connection.and_then(|c| c.jobs.pop_front());
        state.forget_if_idle(owner);
        drop(state);
        if let Some(job) = job {
            let _ = job.done.send(outcome);
        }
    }

    /// Dropping the requests tells everybody who waits for them.
    fn close(&self) {
        let mut state = self.lock();
        state.closed = true;
        let dropped = std::mem::take(&mut state.connections);
        drop(state);
        drop(dropped);
        self.changed.notify_all();
    }
}

/// Closes the queue when the last handle or the thread is gone.
pub struct End(pub Arc<Queue>);

impl Drop for End {
    fn drop(&mut self) {
        self.0.close();
    }
}

/// Handle to the input thread.
#[derive(Clone)]
pub struct InputHandle {
    queue: Arc<End>,
    limits: Limits,
}

impl InputHandle {
    /// Starts the thread. The engine is made at the first use and again after
    /// a failure, so granting the permission does not need a restart.
    pub fn start(make: MakeEngine) -> InputHandle {
        InputHandle::with_limits(make, LIMITS)
    }

    pub fn with_limits(make: MakeEngine, limits: Limits) -> InputHandle {
        let queue = Arc::new(Queue::default());
        let worker = Worker::new(queue.clone(), make);
        std::thread::Builder::new()
            .name("input".into())
            .spawn(move || worker.work())
            .expect("the system can start a thread");
        InputHandle { queue: Arc::new(End(queue)), limits }
    }

    /// Queues input right away, in call order. The future reports the outcome.
    /// Cancelling `gone` voids everything that has not been performed yet.
    pub fn perform(
        &self,
        owner: u64,
        input: Input,
        gone: &CancellationToken,
    ) -> impl Future<Output = Outcome> + Send + use<> {
        self.perform_as(owner, input, gone, false)
    }

    /// The same for a request whose success nobody asked for, if `quiet`. A
    /// movement may then be added to the one before, which reports for both.
    pub fn perform_as(
        &self,
        owner: u64,
        input: Input,
        gone: &CancellationToken,
        quiet: bool,
    ) -> impl Future<Output = Outcome> + Send + use<> {
        let queued = self.queue(owner, input, gone, quiet);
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
        quiet: bool,
    ) -> Result<oneshot::Receiver<Outcome>, Failure> {
        input.check()?;
        let (done, outcome) = oneshot::channel();
        let mut state = self.queue.0.lock();
        // Looked at under the lock: nothing may follow `release`.
        if gone.is_cancelled() {
            return Err(Failure::disconnected());
        }
        if !state.closed {
            state.accept(owner, Job { input, gone: gone.clone(), quiet, done }, self.limits)?;
        }
        drop(state);
        self.queue.0.changed.notify_all();
        Ok(outcome)
    }

    /// Voids what the connection waits for and lets go of everything it holds,
    /// as soon as the key in progress is finished. Cancel its input first.
    pub fn release(&self, owner: u64) {
        let mut state = self.queue.0.lock();
        let Some(connection) = state.connections.get_mut(&owner) else { return };
        let void = std::mem::take(&mut connection.jobs);
        connection.leaving = true;
        state.forget_if_idle(owner);
        drop(state);
        for job in void {
            let _ = job.done.send(Err(Failure::disconnected()));
        }
        self.queue.0.changed.notify_all();
    }

    /// Whether the connection holds something down or is about to.
    pub fn holds(&self, owner: u64) -> bool {
        let press = |job: &Job| matches!(job.input.hold(), Some((_, Press::Down)));
        let state = self.queue.0.lock();
        state.connections.get(&owner).is_some_and(|c| !c.held.is_empty() || c.jobs.iter().any(press))
    }

    #[cfg(test)]
    pub fn size(&self) -> usize {
        self.queue.0.lock().size()
    }

    #[cfg(test)]
    pub fn records(&self) -> usize {
        self.queue.0.lock().connections.len()
    }
}
