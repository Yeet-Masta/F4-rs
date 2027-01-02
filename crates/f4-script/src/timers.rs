//! What ends after a while: scripts that wait, and timers that tell a script when their time has come.
//!
//! Time is an argument. Whoever runs the frame knows it, and calls [`Timers::update`] before the machine's own update.

pub mod extra;
mod queue;

use self::queue::Queue;
use crate::{Request, StackId, Value, Waiting, registrations::Listener};

/// What time it is for scripts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moment {
    /// Milliseconds that were played, without those in menus that stop the game.
    pub played: u32,
    /// Milliseconds that were played, with those in menus.
    pub with_menus: u32,
    /// Days that have passed in the world.
    pub days: f32,
}

/// The parts of a day that times in the world are counted in: each is 86.4 seconds of the world.
const PARTS_OF_DAY: f32 = 1000.0;
const HOURS_TO_DAYS: f32 = 1.0 / 24.0;

impl Moment {
    /// The time in the world, in thousandths of a day.
    fn in_world(self) -> u32 {
        lowest_bytes(self.days * PARTS_OF_DAY)
    }
}

/// The lowest bytes of a whole number with 64 bits. Like in the original, they are 0 if the number does not fit.
fn lowest_bytes(number: f32) -> u32 {
    const LIMIT: f32 = (1_u64 << 63) as f32;
    if number.abs() < LIMIT { number as i64 as u32 } else { 0 }
}

/// Milliseconds of a time that a script gives in seconds. More than a day counts as a day.
fn milliseconds(seconds: f32) -> u32 {
    const LONGEST: u32 = 24 * 60 * 60 * 1000;
    lowest_bytes(seconds * 1000.0).min(LONGEST)
}

/// All scripts that wait for a time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Timers {
    /// Stacks that stand still, by the clock that they wait for.
    waits: Waits,
    /// By [`Moment::played`].
    timers: ScriptTimers,
    /// By the time in the world.
    world_timers: ScriptTimers,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Waits {
    played: Queue<StackId>,
    with_menus: Queue<StackId>,
    in_world: Queue<StackId>,
}

impl Timers {
    /// Lets a script stand still for some seconds, without those in menus. This is `Utility.Wait`.
    ///
    /// Without a time to wait, the script goes on at once.
    pub fn wait(&mut self, waiting: Waiting<()>, seconds: f32, now: Moment, requests: &mut Vec<Request>) {
        if seconds > 0.0 {
            self.waits.played.push(now.played.wrapping_add(milliseconds(seconds)), waiting.stack());
        } else {
            requests.push(waiting.done(()));
        }
    }

    /// As [`wait`](Self::wait), but time goes on in menus. This is `Utility.WaitMenuMode`.
    pub fn wait_with_menus(&mut self, waiting: Waiting<()>, seconds: f32, now: Moment, requests: &mut Vec<Request>) {
        if seconds > 0.0 {
            self.waits.with_menus.push(now.with_menus.wrapping_add(milliseconds(seconds)), waiting.stack());
        } else {
            requests.push(waiting.done(()));
        }
    }

    /// Lets a script stand still until some hours have passed in the world. This is `Utility.WaitGameTime`.
    pub fn wait_in_world(&mut self, waiting: Waiting<()>, hours: f32, now: Moment, requests: &mut Vec<Request>) {
        if hours > 0.0 {
            let end = Moment { days: now.days + hours * HOURS_TO_DAYS, ..now };
            self.waits.in_world.push(end.in_world(), waiting.stack());
        } else {
            requests.push(waiting.done(()));
        }
    }

    /// Tells a script after some seconds that were played, by `OnTimer`. A timer with the same number that still runs
    /// begins anew. This is `StartTimer`.
    pub fn start(&mut self, listener: Listener, number: u32, seconds: f32, now: Moment) {
        /// In milliseconds, about the length of a frame.
        const SHORTEST: u32 = 33;

        let length = if seconds > 0.0 { milliseconds(seconds).max(SHORTEST) } else { SHORTEST };
        self.timers.start(Timer { listener, number }, now.played.wrapping_add(length));
    }

    /// Tells a script after some hours in the world, by `OnTimerGameTime`. This is `StartTimerGameTime`.
    pub fn start_in_world(&mut self, listener: Listener, number: u32, hours: f32, now: Moment) {
        /// Two minutes.
        const SHORTEST: f32 = 1.0 / 30.0;

        // As in the original, what is no number counts as the shortest time.
        let length = lowest_bytes(hours.max(SHORTEST) * HOURS_TO_DAYS * PARTS_OF_DAY);
        self.world_timers.start(Timer { listener, number }, now.in_world().wrapping_add(length));
    }

    /// Ends a timer before its time. This is `CancelTimer`.
    pub fn cancel(&mut self, listener: Listener, number: u32) {
        self.timers.0.remove_first(|timer| *timer == Timer { listener, number });
    }

    /// Ends a timer of the world before its time. This is `CancelTimerGameTime`.
    pub fn cancel_in_world(&mut self, listener: Listener, number: u32) {
        self.world_timers.0.remove_first(|timer| *timer == Timer { listener, number });
    }

    /// Ends all timers of a script, or nearly all: nobody looks at the timer that takes the place of one that is ended,
    /// as in the original. So that one goes on, also if it is one of this script.
    pub fn cancel_all(&mut self, listener: Listener) {
        for timers in [&mut self.timers, &mut self.world_timers] {
            timers.0.remove_all(|timer| timer.listener == listener);
        }
    }

    /// Ends all waits and timers whose time has come: first the waits, then the timers, each with the earliest first.
    ///
    /// Timers of the world stand still while the player sleeps or waits, and end after that.
    pub fn update(&mut self, now: Moment, is_player_resting: bool, requests: &mut Vec<Request>) {
        let Waits { played, with_menus, in_world } = &mut self.waits;
        for (queue, now) in [(played, now.played), (with_menus, now.with_menus), (in_world, now.in_world())] {
            while let Some(stack) = queue.pop(now) {
                requests.push(Waiting::new(stack).done(()));
            }
        }
        self.timers.tell("OnTimer", now.played, requests);
        if !is_player_resting {
            self.world_timers.tell("OnTimerGameTime", now.in_world(), requests);
        }
    }

    /// Everybody who has a timer.
    pub(crate) fn listeners_mut(&mut self) -> impl Iterator<Item = &mut Listener> {
        let timers = self.timers.0.items_mut().chain(self.world_timers.0.items_mut());
        timers.map(|timer| &mut timer.listener)
    }
}

/// A timer of a script, with the number that the script gave it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Timer {
    listener: Listener,
    number: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct ScriptTimers(Queue<Timer>);

impl ScriptTimers {
    fn start(&mut self, timer: Timer, end: u32) {
        if !self.0.put_off(end, |other| *other == timer) {
            self.0.push(end, timer);
        }
    }

    fn tell(&mut self, event: &str, now: u32, requests: &mut Vec<Request>) {
        while let Some(Timer { listener, number }) = self.0.pop(now) {
            requests.push(listener.tell(event, vec![Value::Integer(number.cast_signed())]));
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use f4_forms::FormId;

    use super::{Moment, Timers};
    use crate::{Event, Handle, Request, StackId, Value, Waiting, registrations::Listener};

    fn listener() -> Listener {
        Listener { handle: Handle::Form(FormId(0x800)), class: Name::new("Lamp") }
    }

    /// At this many seconds, of which none were spent in menus, and at this hour of the first day.
    fn at(seconds: f32, hour: f32) -> Moment {
        let played = (seconds * 1000.0) as u32;
        Moment { played, with_menus: played, days: hour / 24.0 }
    }

    /// The numbers of the timers that end, in order.
    fn ended(timers: &mut Timers, now: Moment, is_resting: bool) -> Vec<i32> {
        let mut requests = Vec::new();
        timers.update(now, is_resting, &mut requests);
        let number = |request| match request {
            Request::Event(Event { arguments, .. }) => match arguments[..] {
                [Value::Integer(number)] => number,
                _ => panic!("timers say their numbers"),
            },
            Request::Run(_) | Request::Return { .. } => panic!("nobody waits"),
        };
        requests.into_iter().map(number).collect()
    }

    #[test]
    fn timers_end_in_order() {
        let mut timers = Timers::default();
        for (number, seconds) in [(1, 3.0), (2, 1.0), (3, 2.0)] {
            timers.start(listener(), number, seconds, at(10.0, 0.0));
        }
        assert!(ended(&mut timers, at(10.9, 0.0), false).is_empty());
        assert_eq!(ended(&mut timers, at(12.0, 0.0), false), [2, 3]);
        // The same number begins anew.
        timers.start(listener(), 1, 5.0, at(12.0, 0.0));
        assert!(ended(&mut timers, at(16.9, 0.0), false).is_empty());
        timers.cancel(listener(), 1);
        assert!(ended(&mut timers, at(100.0, 0.0), false).is_empty());
    }

    #[test]
    fn timers_of_the_world_wait_for_the_player() {
        let mut timers = Timers::default();
        timers.start_in_world(listener(), 7, 1.0, at(0.0, 2.0));
        assert!(ended(&mut timers, at(0.0, 2.9), false).is_empty());
        assert!(ended(&mut timers, at(0.0, 9.0), true).is_empty());
        assert_eq!(ended(&mut timers, at(0.0, 9.0), false), [7]);
    }

    #[test]
    fn who_does_not_want_to_wait_goes_on() {
        let (mut timers, mut requests) = (Timers::default(), Vec::new());
        let waiting = |stack| Waiting::<()>::new(StackId(stack));
        timers.wait(waiting(1), 0.0, at(5.0, 0.0), &mut requests);
        timers.wait_with_menus(waiting(2), f32::NAN, at(5.0, 0.0), &mut requests);
        timers.wait_in_world(waiting(3), -1.0, at(5.0, 0.0), &mut requests);
        timers.wait(waiting(4), 2.0, at(5.0, 0.0), &mut requests);
        let stacks = |requests: &[Request]| -> Vec<u32> {
            let stack = |request: &Request| match request {
                Request::Return { stack, .. } => stack.0,
                Request::Event(_) | Request::Run(_) => panic!("there are no timers"),
            };
            requests.iter().map(stack).collect()
        };
        assert_eq!(stacks(&requests), [1, 2, 3]);
        requests.clear();
        timers.update(at(6.9, 0.0), false, &mut requests);
        assert!(requests.is_empty());
        timers.update(at(7.0, 0.0), false, &mut requests);
        assert_eq!(stacks(&requests), [4]);
    }
}
