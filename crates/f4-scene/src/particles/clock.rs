//! When emitters make particles.

use std::collections::HashMap;

use f4_formats::nif::animation::{Key, Keys};

use crate::moving::Births;
pub use crate::moving::{
    clock::Clock,
    keys::{Timeline, is_on, value, with_directions},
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

/// What turns an emitter on and off.
#[derive(Clone, Debug)]
pub enum Switch {
    /// It is always on, or always off.
    Fixed(bool),
    /// It goes by keys, of which there is at least one.
    Keys(Vec<Key<u8>>),
}

/// Whether something is on that goes by itself.
#[derive(Clone, Debug)]
pub enum OnOff {
    /// As the last key says.
    Switch(Switch),
    /// It also changes for a moment if a key was passed since the last look.
    Timeline(Timeline),
}

impl OnOff {
    /// Whether it is on at a time. Times should go on from call to call.
    pub fn at(&mut self, time: f32) -> bool {
        match self {
            Self::Switch(switch) => switch.at(time),
            Self::Timeline(timeline) => timeline.at(Some(time)),
        }
    }
}

impl Switch {
    fn at(&self, time: f32) -> bool {
        match self {
            Self::Fixed(is_on) => *is_on,
            Self::Keys(keys) => is_on(keys, time),
        }
    }
}

/// How many particles an emitter makes in a second.
#[derive(Clone, Debug)]
pub enum Rate {
    /// Always the same number.
    Fixed(f32),
    /// It goes by keys, of which there is at least one.
    Keys(Keys<f32>),
}

/// When an emitter works, and how hard.
///
/// Each sequence that lets it work has keys of its own, which go by the number of their block in the mesh.
#[derive(Clone, Debug, Default)]
pub struct Timetable {
    /// What turns it on and off.
    pub switches: HashMap<usize, Switch>,
    /// How many particles it makes.
    pub rates: HashMap<usize, Rate>,
    /// The time until it starts again.
    duration: f32,
    last: Option<Look>,
}

/// The last look at a timetable.
#[derive(Clone, Copy, Debug)]
struct Look {
    /// The block of the rate.
    rate: usize,
    time: f32,
    was_on: bool,
}

impl Rate {
    fn at(&self, time: f32) -> f32 {
        match self {
            Self::Fixed(rate) => *rate,
            Self::Keys(keys) => value(keys, time),
        }
    }
}

impl Timetable {
    /// One without any keys. `duration` is the time until it starts again.
    pub fn new(duration: f32) -> Self {
        Self { duration, ..Self::default() }
    }

    /// When the emitter worked since the last look. `system_time` is when the particles moved for the last time.
    ///
    /// Nothing comes of the first look, nor of the first one after another sequence has taken over.
    pub fn bursts(&mut self, births: Option<Births>, system_time: f32) -> Vec<Burst> {
        let Some(Births { shown, rate, time: Some(time) }) = births else {
            self.last = None;
            return Vec::new();
        };
        let (Some(switch), Some(rates)) = (self.switches.get(&shown), self.rates.get(&rate)) else {
            self.last = None;
            return Vec::new();
        };
        let was_on = switch.at(time);
        let last = self.last.replace(Look { rate, time, was_on }).filter(|last| last.rate == rate);
        let Some(last) = last else { return Vec::new() };
        match switch {
            Switch::Fixed(false) => Vec::new(),
            Switch::Fixed(true) => steady_bursts(rates, last.time, time, system_time),
            Switch::Keys(keys) => {
                let schedule = Schedule { shown: keys, rate: rates, duration: self.duration };
                schedule.bursts(last, time, system_time)
            }
        }
    }
}

/// When an emitter worked that is always on.
fn steady_bursts(rates: &Rate, from: f32, time: f32, system_time: f32) -> Vec<Burst> {
    let started_again = from > time;
    match rates {
        &Rate::Fixed(rate) => {
            let from = if started_again { 0.0 } else { from };
            vec![Burst { now: system_time + (time - from), from, to: time, start: 0.0, stop: time, rate }]
        }
        Rate::Keys(Keys { keys, .. }) => {
            let (begin, end) = (keys.first().map_or(0.0, |key| key.time), keys.last().map_or(0.0, |key| key.time));
            let middle = |from: f32, to: f32| rates.at(from + (to - from) * 0.5);
            let burst = |now, from, to| Burst { now, from, to, start: begin, stop: to, rate: middle(from, to) };
            if !started_again {
                return vec![burst(system_time + (time - from), from, time)];
            }
            let until_end = system_time + (end - from);
            vec![burst(until_end, from, end), burst(until_end + (time - begin), begin, time)]
        }
    }
}

/// The keys that an emitter goes by at the moment.
struct Schedule<'a> {
    shown: &'a [Key<u8>],
    rate: &'a Rate,
    duration: f32,
}

impl Schedule<'_> {
    fn bursts(&self, last: Look, time: f32, system_time: f32) -> Vec<Burst> {
        let mut bursts = Vec::new();
        let Look { time: mut from, mut was_on, .. } = last;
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
                    (self.first_key(), time, stop, start + (stop - start) * 0.5)
                }
                (false, true) => (from, stop, stop, middle),
                (false, false) => (from, time, stop, time),
            };
            let now = system_time + if started_again { self.duration } else { 0.0 } + time - from;
            bursts.push(Burst { now, from: from_key, to, start, stop: stop_at, rate: self.rate.at(rate_at) });
            if stop >= time {
                break;
            }
            from = to;
            was_on = is_on(self.shown, from);
        }
        bursts
    }

    /// When it starts and stops, for the first stretch after a time.
    fn stretch(&self, from: f32, time: f32, was_on: bool) -> Option<(f32, f32)> {
        let (keys, started_again) = (self.shown, from > time);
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

    fn first_key(&self) -> f32 {
        self.shown.first().map_or(0.0, |key| key.time)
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

    /// A timetable with one switch and one rate, and a look at it.
    fn timetable(switch: Switch, rate: Rate) -> impl FnMut(f32, f32) -> Vec<Burst> {
        let (switches, rates) = (HashMap::from([(1, switch)]), HashMap::from([(2, rate)]));
        let mut timetable = Timetable { switches, rates, duration: 2.0, last: None };
        move |time, system_time| timetable.bursts(Some(Births { shown: 1, rate: 2, time: Some(time) }), system_time)
    }

    #[test]
    fn an_emitter_works_while_it_is_on() {
        let switch = Switch::Keys(keys([(0.0, 0), (1.0, 1), (2.0, 0)]).keys);
        let mut look = timetable(switch, Rate::Keys(keys([(0.0, 50.0)])));
        assert_eq!(look(0.5, 0.5), []);
        let found: Vec<_> = look(1.5, 0.5).iter().map(|burst| (burst.start, burst.to)).collect();
        assert_eq!(found, [(1.0, 1.5)]);
        // It goes off, and the time starts again before it is on once more.
        let found: Vec<_> = look(0.25, 1.5).iter().map(|burst| (burst.from, burst.stop)).collect();
        assert_eq!(found, [(1.5, 2.0)]);
    }

    #[test]
    fn an_emitter_that_is_always_on_goes_by_its_rate() {
        let mut look = timetable(Switch::Fixed(true), Rate::Fixed(30.0));
        assert_eq!(look(0.5, 7.0), []);
        let burst = Burst { now: 7.25, from: 0.5, to: 0.75, start: 0.0, stop: 0.75, rate: 30.0 };
        assert_eq!(look(0.75, 7.0), [burst]);
        // The time has started again.
        assert_eq!(look(0.5, 7.0), [Burst { now: 7.5, from: 0.0, to: 0.5, stop: 0.5, ..burst }]);

        // With keys, it goes on until the last of them, and then from the first one.
        let mut look = timetable(Switch::Fixed(true), Rate::Keys(keys([(0.0, 10.0), (1.0, 20.0)])));
        look(0.5, 7.0);
        let found: Vec<_> = look(0.25, 7.0).iter().map(|burst| (burst.now, burst.from, burst.to)).collect();
        assert_eq!(found, [(7.5, 0.5, 1.0), (7.75, 0.0, 0.25)]);
        assert_eq!(timetable(Switch::Fixed(false), Rate::Fixed(30.0))(0.75, 7.0), []);
    }

    #[test]
    fn another_sequence_begins_anew() {
        let rates = HashMap::from([(2, Rate::Fixed(30.0)), (3, Rate::Fixed(60.0))]);
        let switches = HashMap::from([(1, Switch::Fixed(true))]);
        let mut timetable = Timetable { switches, rates, duration: 2.0, last: None };
        let mut look = |rate, time: Option<f32>| {
            let births = time.map(|time| Births { shown: 1, rate, time: Some(time) });
            timetable.bursts(births, 0.0).len()
        };
        assert_eq!([look(2, Some(1.0)), look(2, Some(1.5))], [0, 1]);
        assert_eq!([look(3, Some(1.75)), look(3, Some(2.0))], [0, 1]);
        // Nor does it make up for the time without any sequence.
        assert_eq!([look(3, None), look(3, Some(5.0)), look(3, Some(5.5))], [0, 0, 1]);
    }
}
