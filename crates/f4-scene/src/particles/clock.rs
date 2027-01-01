//! When emitters make particles.

use f4_formats::nif::animation::{Controller, Curve, Key, Keys};

/// What happens to the time of a controller after its last key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cycle {
    /// It starts again.
    Loop,
    /// It goes back and forth.
    Reverse,
    /// It stays at the end.
    Stay,
}

/// The time of a controller, which can run faster, later and in circles.
#[derive(Clone, Debug)]
pub struct Clock {
    cycle: Cycle,
    backwards: bool,
    starts_at_zero: bool,
    frequency: f32,
    phase: f32,
    start: f32,
    end: f32,
    /// The time of the last look at it.
    last: Option<f32>,
    /// How much of its own time has passed.
    passed: f32,
}

impl Clock {
    /// The clock of a controller, or nothing if it does not run.
    pub fn new(controller: &Controller) -> Option<Self> {
        /// The first look counts as the start.
        const STARTS_AT_ZERO: u16 = 1;
        const CYCLE: u16 = 0b110;
        const ACTIVE: u16 = 1 << 3;
        const BACKWARDS: u16 = 1 << 4;
        /// A sequence says what time it is.
        const MANAGED: u16 = 1 << 5;
        let Controller { flags, frequency, phase, start, end, .. } = *controller;
        let cycle = match (flags & CYCLE) >> 1 {
            0 => Cycle::Loop,
            1 => Cycle::Reverse,
            _ => Cycle::Stay,
        };
        (flags & (ACTIVE | MANAGED) == ACTIVE).then_some(Self {
            cycle,
            backwards: flags & BACKWARDS != 0,
            starts_at_zero: flags & STARTS_AT_ZERO != 0,
            frequency,
            phase,
            start,
            end,
            last: None,
            passed: 0.0,
        })
    }

    /// Whether it starts again after its end.
    pub fn repeats(&self) -> bool {
        self.cycle == Cycle::Loop
    }

    /// Leaves out the time since the last look if that is longer than this.
    pub fn skip_gap(&mut self, now: f32, longest: Option<f32>) {
        if self.last.zip(longest).is_some_and(|(last, longest)| now - last > longest) {
            self.last = Some(now);
        }
    }

    /// Its time, between its start and its end.
    pub fn at(&mut self, now: f32) -> f32 {
        let time = self.without_end(now);
        let (start, duration) = (self.start, self.end - self.start);
        let time = match self.cycle {
            Cycle::Loop | Cycle::Reverse if duration == 0.0 => start,
            Cycle::Loop => start + (time - start).rem_euclid(duration),
            Cycle::Reverse => {
                let time = time.rem_euclid(2.0 * duration);
                start + if time > duration { 2.0 * duration - time } else { time }
            }
            Cycle::Stay => time,
        };
        let time = if time > self.end { self.end } else { time.max(start) };
        if self.backwards { self.end - (time - start) } else { time }
    }

    /// Its time if it had no start and no end.
    pub fn without_end(&mut self, now: f32) -> f32 {
        let step = match self.last.replace(now) {
            Some(last) => now - last,
            None if self.starts_at_zero => 0.0,
            None => now,
        };
        self.passed += step * self.frequency;
        self.passed + self.phase
    }

    /// How long it runs until it starts again.
    pub fn duration(&self) -> f32 {
        self.end - self.start
    }
}

/// The value of keys at a time, or 0 if there are none.
pub fn value(keys: &Keys<f32>, time: f32) -> f32 {
    let Some((before, after, part)) = around(&keys.keys, time) else { return 0.0 };
    match keys.curve {
        Curve::Step if part < 1.0 => before.value,
        Curve::Step => after.value,
        Curve::Bezier => {
            let change = after.value - before.value;
            let (out, into) =
                (before.tangents.map_or(0.0, |[_, out]| out), after.tangents.map_or(0.0, |[into, _]| into));
            let (squared, cubed) = (3.0 * change - (2.0 * out + into), out + into - 2.0 * change);
            ((cubed * part + squared) * part + out) * part + before.value
        }
        // No particle system has keys with tension and bias.
        Curve::Linear | Curve::Tcb => before.value + (after.value - before.value) * part,
    }
}

/// Whether something is on at a time. Without keys it is not.
pub fn is_on(keys: &[Key<u8>], time: f32) -> bool {
    around(keys, time)
        .is_some_and(|(before, after, part)| if part < 1.0 { before.value != 0 } else { after.value != 0 })
}

/// The keys before and after a time, and how far it is from the one to the other. The last key goes on forever.
fn around<T>(keys: &[Key<T>], time: f32) -> Option<(&Key<T>, &Key<T>, f32)> {
    let next = keys.iter().skip(1).position(|key| time <= key.time);
    let (before, after) = match next {
        Some(next) => (&keys[next], &keys[next + 1]),
        None => (keys.last()?, keys.last()?),
    };
    let duration = after.time - before.time;
    Some((before, after, if duration == 0.0 { 0.0 } else { (time - before.time) / duration }))
}

/// A stretch of time in which an emitter works. All but the first are times of its controller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burst {
    /// What time it is for the particles at the end.
    pub now: f32,
    /// What has been looked at before.
    pub from: f32,
    /// Up to where to look.
    pub to: f32,
    /// When the emitter starts.
    pub start: f32,
    /// When it stops.
    pub stop: f32,
    /// How many particles it makes in a second.
    pub rate: f32,
}

/// What turns an emitter on and off, and how many particles it makes.
#[derive(Clone, Debug)]
pub struct Schedule {
    /// When it is on.
    pub shown: Vec<Key<u8>>,
    /// How many particles it makes in a second. There is at least one key.
    pub rate: Keys<f32>,
    /// The time of the last look at it and whether it was on.
    pub last: Option<(f32, bool)>,
}

impl Schedule {
    /// When the emitter worked since the last look.
    ///
    /// `system_time` is when the particles moved for the last time, `duration` the time until the schedule starts
    /// again.
    pub fn bursts(&mut self, time: f32, system_time: f32, duration: f32) -> Vec<Burst> {
        let mut bursts = Vec::new();
        let Some((mut from, mut was_on)) = self.last.replace((time, is_on(&self.shown, time))) else { return bursts };
        // There is no end if all keys have the same time.
        const MOST: usize = 20;
        while bursts.len() < MOST {
            let started_again = from > time;
            let Some((start, stop)) = self.stretch(from, time, was_on) else { break };
            let middle = start + (stop - start) * 0.5;
            let (from_key, to, stop_at, rate_at) = match (started_again, stop < time) {
                (true, _) if stop > from => (from, self.last_key(), stop, middle),
                (true, _) => {
                    let stop = stop.min(time);
                    (self.shown[0].time, time, stop, start + (stop - start) * 0.5)
                }
                (false, true) => (from, stop, stop, middle),
                (false, false) => (from, time, stop, time),
            };
            let now = system_time + if started_again { duration } else { 0.0 } + time - from;
            let rate = value(&self.rate, rate_at);
            bursts.push(Burst { now, from: from_key, to, start, stop: stop_at, rate });
            if stop >= time {
                break;
            }
            from = to;
            was_on = is_on(&self.shown, from);
        }
        bursts
    }

    /// When it starts and stops, for the first stretch after a time.
    fn stretch(&self, from: f32, time: f32, was_on: bool) -> Option<(f32, f32)> {
        let (keys, started_again) = (&self.shown, from > time);
        let start = if was_on {
            keys.iter().rposition(|key| key.time <= from && key.value == 0).map_or(0, |off| off + 1)
        } else {
            let next = |key: &Key<u8>| key.value != 0 && key.time > from && (started_again || key.time <= time);
            let from_start = |key: &Key<u8>| key.value != 0 && key.time < time;
            let again = || if started_again { keys.iter().position(from_start) } else { None };
            keys.iter().position(next).or_else(again)?
        };
        let rest = keys.get(start..)?;
        let stop = rest.iter().find(|key| key.value == 0).or(rest.last())?;
        Some((rest.first()?.time, stop.time))
    }

    fn last_key(&self) -> f32 {
        self.shown.last().map_or(0.0, |key| key.time)
    }
}

#[cfg(test)]
mod tests {
    use f4_formats::nif::Link;

    use super::*;

    fn keys<T>(keys: impl IntoIterator<Item = (f32, T)>) -> Keys<T> {
        let key = |(time, value)| Key { time, value, tangents: None, tcb: None };
        Keys { curve: Curve::Step, keys: keys.into_iter().map(key).collect() }
    }

    #[test]
    fn time_starts_again_turns_or_stays() {
        let times = |cycle| {
            const ACTIVE: u16 = 8;
            let (flags, none) = (cycle | ACTIVE, Link(None));
            let controller =
                Controller { next: none, flags, frequency: 2.0, phase: 1.0, start: 0.0, end: 4.0, target: none };
            let mut clock = Clock::new(&controller).unwrap();
            [0.0, 1.0, 2.0, 3.0].map(|now| clock.at(now))
        };
        assert_eq!(times(0), [1.0, 3.0, 1.0, 3.0]);
        assert_eq!(times(2), [1.0, 3.0, 3.0, 1.0]);
        assert_eq!(times(4), [1.0, 3.0, 4.0, 4.0]);
    }

    #[test]
    fn an_emitter_works_while_it_is_on() {
        let mut schedule =
            Schedule { shown: keys([(0.0, 0), (1.0, 1), (2.0, 0)]).keys, rate: keys([(0.0, 50.0)]), last: None };
        assert_eq!(schedule.bursts(0.5, 0.5, 2.0), []);
        let found: Vec<_> = schedule.bursts(1.5, 0.5, 2.0).iter().map(|burst| (burst.start, burst.to)).collect();
        assert_eq!(found, [(1.0, 1.5)]);
        // It goes off, and the time starts again before it is on once more.
        let found: Vec<_> = schedule.bursts(0.25, 1.5, 2.0).iter().map(|burst| (burst.from, burst.stop)).collect();
        assert_eq!(found, [(1.5, 2.0)]);
    }
}
