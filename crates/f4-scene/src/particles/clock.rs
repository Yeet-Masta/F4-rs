//! When emitters make particles.

use std::ops::{Add, Mul, Sub};

use f4_formats::nif::animation::{Controller, Curve, Key, Keys};
use glam::Vec3;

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
            Cycle::Loop => {
                let time = start + (time - start) % duration;
                if time < start { time + duration } else { time }
            }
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

/// What can have values between two others.
pub trait Value: Copy + Default + Add<Output = Self> + Sub<Output = Self> + Mul<f32, Output = Self> {}

impl Value for f32 {}
impl Value for Vec3 {}

/// The value of keys at a time, or 0 if there are none.
pub fn value<T: Value>(keys: &Keys<T>, time: f32) -> T {
    let Some((before, after, part)) = around(&keys.keys, time) else { return T::default() };
    match keys.curve {
        Curve::Step if part < 1.0 => before.value,
        Curve::Step => after.value,
        Curve::Linear => before.value * (1.0 - part) + after.value * part,
        // Keys with tension have directions since `with_directions`.
        Curve::Bezier | Curve::Tcb => {
            let change = after.value - before.value;
            let (out, into) = (
                before.tangents.map_or_else(T::default, |[_, out]| out),
                after.tangents.map_or_else(T::default, |[into, _]| into),
            );
            let (squared, cubed) = (change * 3.0 - (out * 2.0 + into), out + into - change * 2.0);
            ((cubed * part + squared) * part + out) * part + before.value
        }
    }
}

/// Keys with the directions of the curve that follow from tension, continuity and bias. All others stay as they are.
pub fn with_directions<T: Value>(keys: &Keys<T>) -> Keys<T> {
    let all = &keys.keys;
    let mut result = keys.clone();
    for (index, key) in result.keys.iter_mut().enumerate() {
        let Some([tension, continuity, bias]) = key.tcb else { continue };
        let neighbor = |index: Option<usize>| index.and_then(|index| all.get(index));
        let (before, after) = (neighbor(index.checked_sub(1)), neighbor(index.checked_add(1)));
        let (from_before, to_after, times) = match (before, after) {
            (Some(before), Some(after)) => {
                (key.value - before.value, after.value - key.value, [key.time - before.time, after.time - key.time])
            }
            // At both ends, the curve goes on as far as it does on the other side.
            (Some(other), None) => (key.value - other.value, key.value - other.value, [1.0; 2]),
            (None, Some(other)) => (other.value - key.value, other.value - key.value, [1.0; 2]),
            (None, None) => continue,
        };
        let looseness = (1.0 - tension) * 0.5;
        let (more, less) = (looseness * (1.0 + continuity), looseness * (1.0 - continuity));
        let into = from_before * (less * (1.0 + bias)) + to_after * (more * (1.0 - bias));
        let out = from_before * (more * (1.0 + bias)) + to_after * (less * (1.0 - bias));
        let [time_before, time_after] = times.map(|time| time * (2.0 / (times[0] + times[1])));
        key.tangents = Some([into * time_before, out * time_after]);
    }
    result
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
    fn curves_go_through_their_keys() {
        let keys = |curve, tcb| {
            let key = |(time, value)| Key { time, value, tangents: None, tcb };
            with_directions(&Keys { curve, keys: [(0.0, 0.0), (1.0, 4.0), (3.0, 4.0)].map(key).to_vec() })
        };
        let at = |keys: &Keys<f32>, time| value(keys, time);
        let linear = keys(Curve::Linear, None);
        assert_eq!([0.25, 1.0, 2.0, 9.0].map(|time| at(&linear, time)), [1.0, 4.0, 4.0, 4.0]);
        // The middle key goes up by half of what there is between its neighbors, which are 1 and 2 seconds away. That
        // makes 2 * 2 / 3 before and 2 * 4 / 3 after it. Both ends go on as the line to the middle key.
        let round = keys(Curve::Tcb, Some([0.0; 3]));
        let expected = [[4.0, 4.0], [4.0 / 3.0, 8.0 / 3.0], [0.0, 0.0]];
        for (key, expected) in round.keys.iter().zip(expected) {
            let found = key.tangents.unwrap();
            assert!(found.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-6), "{found:?} and {expected:?}");
        }
        // Half of the way, and an eighth of how much steeper it starts than it ends.
        assert!((at(&round, 0.5) - (2.0 + (4.0 - 4.0 / 3.0) / 8.0)).abs() < 1e-6);
        // With full tension, it stops at each key.
        assert_eq!(keys(Curve::Tcb, Some([1.0, 0.0, 0.0])).keys[1].tangents, Some([0.0; 2]));
        // Without continuity it goes straight to the key and away from it, and with bias it goes on as before.
        let found =
            [[0.0, -1.0, 0.0], [0.0, 0.0, 1.0]].map(|tcb| keys(Curve::Tcb, Some(tcb)).keys[1].tangents.unwrap());
        let expected = [[8.0 / 3.0, 0.0], [8.0 / 3.0, 16.0 / 3.0]];
        for (found, expected) in found.iter().flatten().zip(expected.iter().flatten()) {
            assert!((found - expected).abs() < 1e-6, "{found} and {expected}");
        }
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
