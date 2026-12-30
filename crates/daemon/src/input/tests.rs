//! Everything here goes through [`InputHandle`], as the connections do.

use std::collections::BTreeSet;
use std::sync::{Arc, Barrier, Mutex};

use futures_util::FutureExt;

use tokio_util::sync::CancellationToken;

use super::layouts::Layouts;
use super::queue::{LIMITS, Limits};
use super::*;

/// What the devices were told, and what goes wrong with them.
#[derive(Default)]
struct Log {
    /// The only layout, instead of us and cz.
    only: Option<&'static str>,
    /// Events of each device. A new one starts with nothing pressed.
    devices: Vec<Vec<Event>>,
    /// Layout the desktop uses: 0 is `us`, 1 is `cz`.
    layout: usize,
    /// Layouts selected by the input thread.
    switches: Vec<usize>,
    no_device: bool,
    /// The device refuses this event once.
    refuse: Option<Event>,
    /// Caps Lock is on when a text starts.
    caps: bool,
    /// Stops the thread at this place, twice.
    pause: Option<(Place, Arc<Barrier>)>,
    /// Ends connections while the thread does something slow.
    cuts: Option<Cuts>,
    /// Stops the thread before the next release, twice.
    stop: Option<Arc<Barrier>>,
    /// Lets one in this many events fail.
    unreliable: Option<Random>,
}

/// Slow things that come before events.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Make,
    Read,
    Select,
}

/// Cancels connections on the input thread itself, so there is no doubt what
/// it did afterwards.
struct Cuts {
    random: Random,
    /// By slot.
    live: Vec<CancellationToken>,
    /// Slots that were cut, and how many events there had been.
    made: Vec<(usize, usize)>,
}

#[derive(Clone, Default)]
struct Desktop(Arc<Mutex<Log>>);

struct Device(Desktop);

/// The kernel releases the keys of a device that is closed.
impl Drop for Device {
    fn drop(&mut self) {
        self.0.set(|l| l.devices.push(Vec::new()));
    }
}

impl Sink for Device {
    fn emit(&mut self, frame: &[Event]) -> io::Result<()> {
        let up = matches!(frame, [Event::Key(_, false)]);
        let stop = if up { self.0.0.lock().unwrap().stop.take() } else { None };
        if let Some(barrier) = stop {
            barrier.wait();
            barrier.wait();
        }
        let mut log = self.0.0.lock().unwrap();
        let refused = log.refuse.take_if(|e| frame.contains(e)).is_some();
        if refused || log.unreliable.as_mut().is_some_and(|r| r.below(150) == 0) {
            return Err(io::Error::other("broken"));
        }
        log.devices.last_mut().unwrap().extend_from_slice(frame);
        Ok(())
    }
}

impl Layouts for Desktop {
    fn read(&mut self) -> Result<(Vec<LayoutName>, usize), String> {
        self.pass(Place::Read);
        let log = self.0.lock().unwrap();
        let names = log.only.map_or(vec!["us", "cz"], |name| vec![name]);
        Ok((names.into_iter().map(LayoutName::parse).collect(), log.layout))
    }
    fn select(&mut self, index: usize) -> Result<(), String> {
        self.set(|l| {
            l.layout = index;
            l.switches.push(index);
        });
        self.pass(Place::Select);
        Ok(())
    }
    fn caps_lock(&self) -> bool {
        self.0.lock().unwrap().caps
    }
}

impl Desktop {
    fn start(&self, key: Duration) -> InputHandle {
        self.start_with(key, LIMITS)
    }

    fn start_with(&self, key: Duration, limits: Limits) -> InputHandle {
        let desktop = self.clone();
        let make = Box::new(move || {
            desktop.pass(Place::Make);
            let mut log = desktop.0.lock().unwrap();
            let fails = log.no_device || log.unreliable.as_mut().is_some_and(|r| r.below(4) == 0);
            if fails {
                return Err("no device".into());
            }
            log.devices.push(Vec::new());
            let pace = Pace { key, layout: Duration::ZERO };
            Ok(Engine::new(Box::new(Device(desktop.clone())), Box::new(desktop.clone()), pace))
        });
        InputHandle::with_limits(make, limits)
    }

    /// Called by the input thread wherever a connection may end meanwhile.
    fn pass(&self, place: Place) {
        let pause = self.0.lock().unwrap().pause.take_if(|(at, _)| *at == place);
        if let Some((_, barrier)) = pause {
            barrier.wait();
            barrier.wait();
        }
        let mut log = self.0.lock().unwrap();
        let events = log.devices.iter().map(Vec::len).sum();
        let Some(cuts) = &mut log.cuts else { return };
        let slot = cuts.random.below(24) as usize;
        if let Some(gone) = cuts.live.get(slot).filter(|gone| !gone.is_cancelled()) {
            gone.cancel();
            cuts.made.push((slot, events));
        }
    }

    fn events(&self) -> Vec<Event> {
        self.0.lock().unwrap().devices.concat()
    }

    fn set(&self, change: impl FnOnce(&mut Log)) {
        change(&mut self.0.lock().unwrap());
    }

    /// Keys that are down on the device in use.
    fn down(&self) -> BTreeSet<u16> {
        let mut down = BTreeSet::new();
        for event in self.0.lock().unwrap().devices.last().into_iter().flatten() {
            match event {
                Event::Key(code, true) => assert!(down.insert(*code), "{code} pressed twice"),
                Event::Key(code, false) => assert!(down.remove(code), "{code} released twice"),
                Event::Rel(..) | Event::Abs(..) => {}
            }
        }
        down
    }
}

fn desk() -> (InputHandle, Desktop) {
    let desktop = Desktop::default();
    (desktop.start(Duration::ZERO), desktop)
}

/// With 1 ms per key event, so that a long text takes seconds.
fn slow_desk() -> (InputHandle, Desktop) {
    let desktop = Desktop::default();
    (desktop.start(Duration::from_millis(1)), desktop)
}

fn live() -> CancellationToken {
    CancellationToken::new()
}

fn key(name: &str, press: Press) -> Input {
    Input::Key(name.into(), press)
}

fn left(press: Press) -> Input {
    Input::Button(Button::Left, press)
}

fn text(text: impl Into<String>) -> Input {
    Input::Text(text.into())
}

fn wait<T>(what: impl Future<Output = T>) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
    runtime
        .block_on(async { tokio::time::timeout(Duration::from_millis(900), what).await })
        .expect("takes too long")
}

fn run(input: &InputHandle, owner: u64, what: Input) -> Result<(), Failure> {
    wait(input.perform(owner, what, &live()))
}

fn until(what: impl Fn() -> bool) {
    let start = std::time::Instant::now();
    while !what() {
        assert!(start.elapsed() < Duration::from_secs(5), "never happens");
        std::thread::sleep(Duration::from_millis(1));
    }
}

const DOWN: Press = Press::Down;
const UP: Press = Press::Up;

// What the fourth review found.

#[test]
fn a_key_pressed_again_in_another_layout_does_not_stay_down() {
    for leaves in [false, true] {
        let (input, desktop) = desk();
        run(&input, 1, key("z", DOWN)).unwrap();
        desktop.set(|l| l.layout = 1);
        run(&input, 1, key("z", DOWN)).unwrap();
        if !leaves {
            run(&input, 1, key("z", UP)).unwrap();
            assert!(desktop.down().is_empty(), "{:?}", desktop.down());
        }
        input.release(1);
        until(|| input.records() == 0);
        assert!(desktop.down().is_empty(), "{:?}", desktop.down());
    }
}

#[test]
fn a_release_behind_a_click_does_not_wait_for_the_text_of_others() {
    let (input, desktop) = slow_desk();
    run(&input, 1, key("f1", DOWN)).unwrap();
    let mut typing = Box::pin(input.perform(2, text("b".repeat(3000)), &live()));
    until(|| desktop.events().len() > 5);
    let gone = live();
    let before =
        [left(Press::Click), Input::Combo("shift+f2".into()), Input::Move { dx: 5.0, dy: 0.0 }, text("c")];
    let before: Vec<_> = before.into_iter().map(|i| input.perform(1, i, &gone)).collect();
    wait(input.perform(1, key("f1", UP), &gone)).unwrap();
    for b in before {
        wait(b).unwrap();
    }
    let own: Vec<Event> = desktop.events().into_iter().filter(|e| !matches!(e, Event::Key(48, _))).collect();
    let press = |code| [Event::Key(code, true), Event::Key(code, false)];
    let expected = [
        vec![Event::Key(59, true)],
        press(0x110).to_vec(),
        vec![Event::Key(42, true), Event::Key(60, true), Event::Key(60, false), Event::Key(42, false)],
        vec![Event::Rel(REL_X, 5)],
        press(46).to_vec(),
        vec![Event::Key(59, false)],
    ];
    assert_eq!(own, expected.concat(), "in its own order");
    assert!((&mut typing).now_or_never().is_none(), "the text goes on");
}

#[test]
fn failures_give_all_places_back() {
    // There is no device at all.
    let (input, desktop) = desk();
    desktop.set(|l| l.no_device = true);
    for owner in 0..50 {
        assert_eq!(run(&input, owner, key("shift", DOWN)).unwrap_err().code, ErrorCode::Unavailable);
    }
    assert_eq!(input.size(), 0);

    // The device breaks while two releases of the same key wait.
    let (input, desktop) = desk();
    let (gone, stop) = (live(), Arc::new(Barrier::new(2)));
    run(&input, 1, key("shift", DOWN)).unwrap();
    run(&input, 2, key("ctrl", DOWN)).unwrap();
    desktop.set(|l| (l.stop, l.refuse) = (Some(stop.clone()), Some(Event::Key(42, false))));
    let first = input.perform(1, key("shift", UP), &gone);
    stop.wait();
    let second = input.perform(1, key("shift", UP), &gone);
    stop.wait();
    assert!(wait(first).is_err());
    wait(second).unwrap();
    // Closing the device released the key of the other connection too.
    until(|| input.size() == 0);
}

#[test]
fn leaving_never_exceeds_the_ceiling() {
    let (input, desktop) = desk();
    let (gone, stop) = (live(), Arc::new(Barrier::new(2)));
    run(&input, 1, key("shift", DOWN)).unwrap();
    desktop.set(|l| l.stop = Some(stop.clone()));
    let _up = input.perform(1, key("shift", UP), &gone);
    stop.wait();
    let mut waiting = Vec::new();
    for owner in 2..5000 {
        let mut answer = Box::pin(input.perform(owner, Input::Combo("a".into()), &gone));
        if (&mut answer).now_or_never().is_none() {
            waiting.push(answer);
        }
    }
    assert_eq!(input.size(), LIMITS.total);
    input.release(1);
    let size = input.size();
    stop.wait();
    assert!(size <= LIMITS.total, "{size}");
}

#[test]
fn a_character_that_cannot_be_typed_is_reported() {
    let (input, desktop) = desk();
    run(&input, 1, key("a", DOWN)).unwrap();
    let e = run(&input, 2, text("bab")).unwrap_err();
    assert!(e.message.contains("first 1 char"), "{e}");
    assert!(run(&input, 2, key("a", Press::Click)).is_err());
    assert!(run(&input, 2, Input::Combo("ctrl+a".into())).is_err());
    assert_eq!(desktop.down(), BTreeSet::from([30]), "still held");
    run(&input, 1, key("a", UP)).unwrap();
    run(&input, 2, text("bab")).unwrap();
}

#[test]
fn nothing_remembers_a_connection_that_left() {
    let (input, _) = desk();
    for owner in 0..20 {
        run(&input, owner, key("shift", DOWN)).unwrap();
        run(&input, owner, key("shift", UP)).unwrap();
        input.release(owner);
    }
    until(|| input.records() == 0);
}

// What the fifth review found.

#[test]
fn nothing_starts_after_the_connection_ended() {
    let click = || left(Press::Click);
    let combo = || Input::Combo("ctrl+z".into());
    let cases = [
        (Place::Make, click()),
        (Place::Make, combo()),
        (Place::Make, Input::Move { dx: 5.0, dy: 0.0 }),
        (Place::Make, Input::Scroll { dx: 0.0, dy: 1.0 }),
        (Place::Make, left(DOWN)),
        (Place::Make, text("b")),
        (Place::Read, combo()),
        (Place::Read, key("z", Press::Click)),
        (Place::Read, key("z", DOWN)),
        (Place::Read, text("b")),
        (Place::Select, text("ž")),
    ];
    let mut late = Vec::new();
    // The connection is cancelled first and released a moment later.
    let cases =
        cases.into_iter().flat_map(|(place, what)| [(place, what.clone(), false), (place, what, true)]);
    for (place, what, released) in cases {
        let (input, desktop) = desk();
        let (gone, stop) = (live(), Arc::new(Barrier::new(2)));
        desktop.set(|l| (l.pause, l.caps) = (Some((place, stop.clone())), place == Place::Read));
        let answer = input.perform(1, what.clone(), &gone);
        stop.wait();
        gone.cancel();
        if released {
            input.release(1);
        }
        stop.wait();
        assert!(wait(answer).is_err());
        // Performed after everything the connection might still cause.
        run(&input, 2, Input::Move { dx: 0.0, dy: 7.0 }).unwrap();
        if desktop.events() != [Event::Rel(REL_Y, 7)] {
            late.push((place, what, desktop.events()));
        }
        assert_eq!(desktop.0.lock().unwrap().layout, 0);
    }
    assert!(late.is_empty(), "{late:#?}");
}

#[test]
fn a_movement_with_an_id_is_not_answered_before_it_is_performed() {
    let (input, desktop) = desk();
    let (gone, stop) = (live(), Arc::new(Barrier::new(2)));
    desktop.set(|l| l.stop = Some(stop.clone()));
    let _first = input.perform(1, Input::Combo("b".into()), &gone);
    stop.wait();
    let scroll = || Input::Scroll { dx: 0.0, dy: 1.0 };
    let mut answers = [(); 2].map(|()| Box::pin(input.perform(1, scroll(), &gone)));
    let early = answers.iter_mut().filter_map(|a| a.now_or_never()).count();
    // The first one breaks the device, and there is no other one.
    desktop.set(|l| (l.refuse, l.no_device) = (Some(Event::Rel(REL_WHEEL_HI_RES, -120)), true));
    stop.wait();
    assert_eq!(early, 0, "answered before it was performed");
    for answer in answers {
        assert!(wait(answer).is_err());
    }
}

#[test]
fn a_device_that_breaks_while_caps_lock_is_restored_is_closed() {
    let (input, desktop) = slow_desk();
    let (gone, stop) = (live(), Arc::new(Barrier::new(2)));
    desktop.set(|l| l.caps = true);
    let _typing = input.perform(1, text("b".repeat(3000)), &gone);
    until(|| desktop.events().len() > 5);
    desktop.set(|l| (l.stop, l.refuse) = (Some(stop.clone()), Some(Event::Key(58, false))));
    stop.wait();
    gone.cancel();
    input.release(1);
    stop.wait();
    until(|| desktop.0.lock().unwrap().refuse.is_none());
    until(|| desktop.down().is_empty());
}

// How it works otherwise.

fn press_release(code: u16) -> [Event; 2] {
    [Event::Key(code, true), Event::Key(code, false)]
}

#[test]
fn a_shared_key_goes_up_with_its_last_holder() {
    let (input, desktop) = desk();
    for owner in 1..=3 {
        run(&input, owner, key("shift", DOWN)).unwrap();
    }
    input.release(1);
    run(&input, 2, key("shift", UP)).unwrap();
    // Neither a stranger nor other ways to press the key change that.
    run(&input, 9, key("shift", UP)).unwrap();
    run(&input, 9, Input::Combo("shift+f1".into())).unwrap();
    run(&input, 9, text("A")).unwrap();
    assert_eq!(desktop.down(), BTreeSet::from([42]));
    run(&input, 3, key("shift", UP)).unwrap();
    assert!(desktop.down().is_empty());
}

#[test]
fn leaving_does_not_wait_for_the_text_of_others() {
    let (input, desktop) = slow_desk();
    run(&input, 1, left(DOWN)).unwrap();
    run(&input, 1, key("ctrl", DOWN)).unwrap();
    run(&input, 1, key("Control", UP)).unwrap();
    let _typing = input.perform(2, text("b".repeat(3000)), &live());
    let _waiting = input.perform(1, text("c".repeat(3000)), &live());
    until(|| desktop.events().len() > 20);
    assert!(input.holds(1) && !input.holds(2));
    let before = desktop.events().len();
    input.release(1);
    until(|| input.records() == 1);
    assert!(desktop.down().is_subset(&BTreeSet::from([48])));
    assert!(desktop.events().len() < before + 30);
}

#[test]
fn texts_are_not_mixed_up() {
    let (input, desktop) = desk();
    let answers = [(1, "bbbb"), (2, "cccc"), (1, "dddd")].map(|(o, t)| input.perform(o, text(t), &live()));
    for answer in answers {
        wait(answer).unwrap();
    }
    let codes: Vec<Event> = [48, 46, 32].iter().flat_map(|c| press_release(*c).repeat(4)).collect();
    assert_eq!(desktop.events(), codes);
}

#[test]
fn modifiers_of_others_stop_a_text() {
    let (input, desktop) = desk();
    run(&input, 1, key("ctrl", DOWN)).unwrap();
    assert!(run(&input, 2, text("w")).unwrap_err().message.contains("another device holds"));
    assert_eq!(desktop.events(), [Event::Key(29, true)]);
    // Its own modifier is its own business.
    run(&input, 1, text("w")).unwrap();
}

#[test]
fn a_cancelled_text_stops_and_restores_the_layout() {
    let (input, desktop) = slow_desk();
    let gone = live();
    let typing = input.perform(1, text("ž".repeat(3000)), &gone);
    until(|| desktop.events().len() > 5);
    gone.cancel();
    assert!(wait(typing).is_err());
    assert!(wait(input.perform(1, key("shift", DOWN), &gone)).is_err());
    assert!(desktop.down().is_empty() && input.records() == 0);
    assert_eq!(desktop.0.lock().unwrap().switches, [1, 0]);

    // The same when it is released in the middle.
    let _typing = input.perform(2, text("ž".repeat(3000)), &live());
    until(|| desktop.0.lock().unwrap().layout == 1);
    input.release(2);
    until(|| desktop.0.lock().unwrap().layout == 0);
}

#[test]
fn czech_text_borrows_the_czech_layout() {
    let (input, desktop) = desk();
    run(&input, 1, text("ž")).unwrap();
    assert_eq!(desktop.0.lock().unwrap().switches, [1, 0]);
    assert_eq!(desktop.events(), press_release(7));
    assert_eq!(run(&input, 1, text("ok 😀")).unwrap_err().code, ErrorCode::UnsupportedText);
    assert_eq!(desktop.events().len(), 2, "nothing is typed when something is missing");
}

#[test]
fn combos_follow_the_layout_in_use() {
    let (input, desktop) = desk();
    run(&input, 1, Input::Combo("ctrl+z".into())).unwrap();
    desktop.set(|l| l.layout = 1);
    run(&input, 1, Input::Combo("ctrl+z".into())).unwrap();
    let chord = |k| [Event::Key(29, true), Event::Key(k, true), Event::Key(k, false), Event::Key(29, false)];
    assert_eq!(desktop.events(), [chord(44), chord(21)].concat());
}

#[test]
fn digits_and_signs_in_combos_mean_what_they_type() {
    let (input, desktop) = desk();
    const SHIFT: u16 = 42;
    const CTRL: u16 = 29;
    // Combination, keys under us, keys under cz and whether us is borrowed there.
    let cases: [(&str, &[u16], &[u16], bool); 9] = [
        ("7", &[8], &[SHIFT, 8], false),
        ("shift+3", &[SHIFT, 4], &[100, 4], false),
        ("-", &[12], &[53], false),
        ("[", &[26], &[100, 26], false),
        ("ctrl+-", &[CTRL, 12], &[CTRL, 53], false),
        ("ctrl+shift+=", &[CTRL, SHIFT, 13], &[CTRL, 2], false),
        ("ctrl+plus", &[CTRL, SHIFT, 13], &[CTRL, 2], false),
        ("alt+shift+1", &[56, SHIFT, 2], &[56, SHIFT, 2], false),
        // With Shift, a browser would not take it.
        ("ctrl+1", &[CTRL, 2], &[CTRL, 2], true),
    ];
    for (combo, us, cz, borrowed) in cases {
        for (layout, codes) in [(0, us), (1, cz)] {
            let before = desktop.events().len();
            desktop.set(|l| {
                l.layout = layout;
                l.switches.clear();
            });
            run(&input, 1, Input::Combo(combo.into())).unwrap();
            let down = codes.iter().map(|k| Event::Key(*k, true));
            let up = codes.iter().rev().map(|k| Event::Key(*k, false));
            assert_eq!(desktop.events()[before..], down.chain(up).collect::<Vec<_>>(), "{combo} {layout}");
            let switches: &[usize] = if borrowed && layout == 1 { &[0, 1] } else { &[] };
            assert_eq!(desktop.0.lock().unwrap().switches, switches, "{combo} {layout}");
        }
    }
}

/// Without another layout to borrow, the digit is typed as a person would. Plasma
/// and Qt take that for the shortcut without Shift. The bare key would be another
/// one: `meta+1` zooms in under cz, where that key is a plus.
#[test]
fn a_digit_of_the_only_layout_is_typed_with_shift() {
    const SHIFT: u16 = 42;
    for layout in ["cz", "fr"] {
        let (input, desktop) = desk();
        desktop.set(|l| l.only = Some(layout));
        for (name, held) in [("ctrl", 29), ("alt", 56), ("meta", 125)] {
            for (digit, key) in [("1", 2), ("2", 3), ("0", 11)] {
                let before = desktop.events().len();
                run(&input, 1, Input::Combo(format!("{name}+{digit}"))).unwrap();
                let codes = [held, SHIFT, key];
                let down = codes.iter().map(|k| Event::Key(*k, true));
                let up = codes.iter().rev().map(|k| Event::Key(*k, false));
                let wanted: Vec<_> = down.chain(up).collect();
                assert_eq!(desktop.events()[before..], wanted, "{name}+{digit} {layout}");
            }
        }
        assert!(desktop.0.lock().unwrap().switches.is_empty());
    }
    let (input, desktop) = desk();
    desktop.set(|l| l.only = Some("de"));
    run(&input, 1, Input::Combo("ctrl+[".into())).unwrap();
    let down = [29, 100, 9].map(|k| Event::Key(k, true));
    assert_eq!(desktop.events()[..3], down, "AltGr under de");
}

#[test]
fn small_movements_add_up() {
    let (input, desktop) = desk();
    for _ in 0..4 {
        run(&input, 1, Input::Move { dx: 0.5, dy: -0.25 }).unwrap();
    }
    assert_eq!(desktop.events(), [Event::Rel(REL_X, 1), Event::Rel(REL_X, 1), Event::Rel(REL_Y, -1)]);
}

#[test]
fn the_same_place_is_reached_again() {
    let (input, desktop) = desk();
    for _ in 0..2 {
        run(&input, 1, Input::Place { x: 1.0, y: 0.0 }).unwrap();
    }
    let once = [(ABS_X, FAR - 1), (ABS_Y, 1), (ABS_X, FAR), (ABS_Y, 0)].map(|(a, v)| Event::Abs(a, v));
    assert_eq!(desktop.events(), [once, once].concat());
    let mut last = Input::Place { x: 0.1, y: 0.1 };
    assert!(merge(&mut last, &Input::Place { x: 0.5, y: 0.2 }) && last == Input::Place { x: 0.5, y: 0.2 });
    assert!(!merge(&mut last, &Input::Move { dx: 1.0, dy: 0.0 }));
}

#[test]
fn scrolling_down_is_negative_and_reports_whole_notches() {
    let (input, desktop) = desk();
    run(&input, 1, Input::Scroll { dx: 0.0, dy: 0.5 }).unwrap();
    run(&input, 1, Input::Scroll { dx: 0.0, dy: 0.5 }).unwrap();
    let half = Event::Rel(REL_WHEEL_HI_RES, -60);
    assert_eq!(desktop.events(), [half, half, Event::Rel(REL_WHEEL, -1)]);
}

#[test]
fn nonsense_is_refused() {
    let (input, desktop) = desk();
    for what in [
        Input::Move { dx: f64::NAN, dy: 0.0 },
        Input::Scroll { dx: 1e9, dy: 0.0 },
        Input::Place { x: 1.1, y: 0.0 },
        Input::Place { x: 0.0, y: f64::NAN },
        key("nope", DOWN),
        Input::Combo("nope".into()),
    ] {
        assert_eq!(run(&input, 1, what).unwrap_err().code, ErrorCode::BadRequest);
    }
    assert!(desktop.events().is_empty() && input.records() == 0);
}

#[test]
fn movements_merge_within_their_limits() {
    let step = |dx, dy| Input::Move { dx, dy };
    let mut last = step(1.0, -2.0);
    assert!(merge(&mut last, &step(0.5, 1.0)) && last == step(1.5, -1.0));
    assert!(!merge(&mut last, &step(MAX_STEP, 0.0)) && !merge(&mut last, &step(f64::NAN, 0.0)));
    assert!(!merge(&mut last, &Input::Scroll { dx: 1.0, dy: 0.0 }) && last == step(1.5, -1.0));
    assert!(!merge(&mut text("a"), &text("b")));

    // Only if nobody waits for the answer of either.
    let (input, desktop) = desk();
    let stop = Arc::new(Barrier::new(2));
    desktop.set(|l| l.stop = Some(stop.clone()));
    let _first = input.perform(1, Input::Combo("b".into()), &live());
    stop.wait();
    let sizes = [true, true, true, false, true, true].map(|quiet| {
        drop(input.perform_as(1, step(1.0, 0.0), &live(), quiet));
        input.size()
    });
    stop.wait();
    assert_eq!(sizes, [2, 2, 2, 3, 4, 4]);
    until(|| input.records() == 0);
    assert_eq!(desktop.events()[2..], [3, 1, 2].map(|n| Event::Rel(REL_X, n)));
}

#[test]
fn one_connection_does_not_get_all_places() {
    let (input, desktop) = desk();
    let stop = Arc::new(Barrier::new(2));
    desktop.set(|l| l.stop = Some(stop.clone()));
    let _first = input.perform(1, Input::Combo("b".into()), &live());
    stop.wait();
    for _ in 0..1000 {
        drop(input.perform(1, Input::Combo("b".into()), &live()));
    }
    assert_eq!(input.size(), LIMITS.connection);
    stop.wait();
    until(|| input.records() == 0);
}

#[test]
fn a_full_queue_still_takes_every_release() {
    let (input, desktop) = desk();
    let (gone, stop) = (live(), Arc::new(Barrier::new(2)));
    run(&input, 1, left(DOWN)).unwrap();
    desktop.set(|l| l.stop = Some(stop.clone()));
    let _click = input.perform(0, left(UP), &gone);
    let _click = input.perform(0, Input::Combo("b".into()), &gone);
    stop.wait();
    let offer = |owner, what| {
        let mut answer = Box::pin(input.perform(owner, what, &gone));
        let waits = (&mut answer).now_or_never().is_none();
        std::mem::forget(answer);
        waits
    };
    let names = ["shift", "ctrl", "alt", "f1", "f2"];
    let mut pressed = Vec::new();
    for owner in 1..300 {
        for name in names {
            if offer(owner, key(name, DOWN)) {
                pressed.push((owner, name));
            }
        }
    }
    assert!(pressed.len() > 400, "{}", pressed.len());
    while offer(400, Input::Combo("c".into())) || offer(401, Input::Combo("c".into())) {}
    assert_eq!(input.size(), LIMITS.total);
    assert!(offer(1, left(UP)));
    for (owner, name) in pressed {
        assert!(offer(owner, key(name, UP)), "{owner} {name}");
        assert!(input.size() <= LIMITS.total);
    }
    // Nothing is down after these, so more of them are ordinary requests.
    assert!((0..3000).filter(|_| offer(1, left(UP))).count() < LIMITS.connection);
    stop.wait();
    until(|| input.records() == 0);
    assert!(desktop.down().is_empty());
}

/// Repeatable numbers, xorshift.
struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
    fn pick<T: Clone>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u64) as usize].clone()
    }
}

/// Whether `part` can be made from `whole` by leaving things out.
fn is_part(part: &[u16], whole: &[u16]) -> bool {
    let mut rest = whole.iter();
    part.iter().all(|p| rest.any(|w| w == p))
}

/// Letters of one connection, on the same keys in both layouts.
const OWN: [&str; 4] = ["bcdefg", "hijklm", "nopqrs", "tuvwx1"];

#[test]
fn whatever_happens_nothing_stays_down() {
    let seeds = std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
    let (mut succeeded, mut refused) = (0, 0);
    for seed in 1..=seeds {
        let (done, full) = chaos(seed);
        succeeded += done;
        refused += full;
    }
    assert!(succeeded > seeds * 60 && refused > seeds, "tests too little: {succeeded} {refused}");
}

/// Four connections do random things with keys of their own and shared ones,
/// while the layout changes and devices fail, and leave at random moments.
fn chaos(seed: u64) -> (u64, u64) {
    let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let desktop = Desktop::default();
    // Every third run is reliable, so that more gets done.
    if !seed.is_multiple_of(3) {
        desktop.set(|l| l.unreliable = Some(Random(seed + 77)));
    }
    // Slots cut by the input thread, and between which events nothing may come.
    let mut silent: Vec<(usize, std::ops::Range<usize>)> = Vec::new();
    let limits = Limits { total: 40, connection: 16 };
    let input = desktop.start_with(Duration::ZERO, limits);
    let mut owners: Vec<(u64, CancellationToken)> = (0..4).map(|i| (i, live())).collect();
    let cuts = Cuts {
        random: Random(seed + 99),
        live: owners.iter().map(|(_, gone)| gone.clone()).collect(),
        made: Vec::new(),
    };
    desktop.set(|l| l.cuts = Some(cuts));
    // Per connection: keys it asked for, in order, and what became of them.
    let mut asked: Vec<Vec<u16>> = vec![Vec::new(); 4];
    let mut answers = Vec::new();
    let mut next_owner = 4;
    for step in 0..400 {
        let slot = random.below(4) as usize;
        let cuts = std::mem::take(&mut desktop.0.lock().unwrap().cuts.as_mut().unwrap().made);
        for (slot, from) in cuts {
            input.release(owners[slot].0);
            owners[slot] = (next_owner, live());
            next_owner += 1;
            // Once this is answered, the turn of the cut connection is over.
            let _ = wait(input.perform(owners[slot].0, Input::Move { dx: 1.0, dy: 0.0 }, &owners[slot].1));
            silent.push((slot, from..desktop.events().len()));
            desktop.set(|l| l.cuts.as_mut().unwrap().live[slot] = owners[slot].1.clone());
        }
        let (owner, gone) = owners[slot].clone();
        let own = |random: &mut Random| random.pick(&OWN[slot][..5].chars().collect::<Vec<_>>());
        let what = match random.below(12) {
            0 => {
                gone.cancel();
                input.release(owner);
                owners[slot] = (next_owner, live());
                next_owner += 1;
                desktop.set(|l| l.cuts.as_mut().unwrap().live[slot] = owners[slot].1.clone());
                None
            }
            1 => {
                desktop.set(|l| l.layout = random.below(2) as usize);
                None
            }
            2 | 3 => Some(text((0..random.below(12)).map(|_| own(&mut random)).collect::<String>())),
            4 => Some(key(&own(&mut random).to_string(), Press::Click)),
            5 => Some(Input::Move { dx: 1.0, dy: 0.0 }),
            6 => Some(Input::Button(random.pick(&[Button::Left, Button::Right]), random.pick(&[DOWN, UP]))),
            7 => Some(text(random.pick(&["Žž", "zZ", "ř\nA"]))),
            8 => Some(Input::Combo(random.pick(&["ctrl+z", "shift+f1", "y"]).into())),
            _ => {
                Some(key(random.pick(&["z", "y", "shift", "ctrl", "Control", "a"]), random.pick(&[DOWN, UP])))
            }
        };
        if let Some(what) = what {
            let codes: Vec<u16> = match &what {
                Input::Text(t) if t.chars().all(|c| OWN[slot].contains(c)) => {
                    t.chars().map(|c| keys::code(&c.to_string()).unwrap()).collect()
                }
                Input::Key(name, Press::Click) => vec![keys::code(name).unwrap()],
                _ => Vec::new(),
            };
            asked[slot].extend(&codes);
            answers.push((slot, codes, what.clone(), Box::pin(input.perform(owner, what, &gone))));
        }
        assert!(input.size() <= limits.total, "seed {seed} step {step}: {}", input.size());
        if random.below(10) == 0 {
            std::thread::sleep(Duration::from_micros(500));
        }
    }
    for (owner, gone) in &owners {
        gone.cancel();
        input.release(*owner);
        assert!(input.size() <= limits.total);
    }
    let mut done: Vec<Vec<u16>> = vec![Vec::new(); 4];
    let (mut succeeded, mut refused) = (0, 0);
    for (slot, codes, what, answer) in answers {
        match wait(answer) {
            Ok(()) => {
                succeeded += 1;
                done[slot].extend(codes);
            }
            Err(e) => {
                assert_ne!(e.message, "input stopped", "{what:?}");
                refused += u64::from(e.code == ErrorCode::RateLimited);
            }
        }
    }
    until(|| input.records() == 0);
    assert_eq!(input.size(), 0);
    assert!(desktop.down().is_empty(), "seed {seed}: {:?}", desktop.down());
    for (slot, range) in silent {
        let own = OWN[slot].chars().map(|c| Event::Key(keys::code(&c.to_string()).unwrap(), true));
        let late: Vec<Event> = own.filter(|e| desktop.events()[range.clone()].contains(e)).collect();
        assert!(late.is_empty(), "seed {seed}: {late:?} after the connection ended");
    }
    for slot in 0..4 {
        let own: Vec<u16> = OWN[slot].chars().map(|c| keys::code(&c.to_string()).unwrap()).collect();
        let pressed: Vec<u16> = desktop
            .events()
            .into_iter()
            .filter_map(|e| if let Event::Key(code, true) = e { Some(code) } else { None })
            .filter(|code| own.contains(code))
            .collect();
        assert!(is_part(&pressed, &asked[slot]), "seed {seed}: pressed out of order");
        assert!(is_part(&done[slot], &pressed), "seed {seed}: reported, but not pressed in order");
    }
    (succeeded, refused)
}
