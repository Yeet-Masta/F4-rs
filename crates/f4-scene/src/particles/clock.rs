//! When emitters make particles.

use f4_formats::nif::animation::{Key, Keys};

pub use crate::moving::{
    clock::Clock,
    keys::{is_on, value, with_directions},
};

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
    use f4_formats::nif::animation::Curve;

    use super::*;

    fn keys<T>(keys: impl IntoIterator<Item = (f32, T)>) -> Keys<T> {
        let key = |(time, value)| Key { time, value, tangents: None, tcb: None };
        Keys { curve: Curve::Step, keys: keys.into_iter().map(key).collect() }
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
