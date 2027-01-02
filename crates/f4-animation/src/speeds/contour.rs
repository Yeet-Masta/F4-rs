//! Which speeds the legs can go at, and what to tell the graph for one.

use f4_core::{maths::heading, name::Name};
use f4_formats::{Result, reader::Reader};
use glam::Vec3;

use super::{
    SpeedLimits,
    directions::{Entry, are_aligned, are_close, are_same, are_same_or_next, first_from, positive, signed, speed_for},
};
use crate::library::name;

/// What the walking of a state machine can do: for each speed and direction, what the graph has to be told.
#[derive(Clone, Debug, PartialEq)]
pub struct Contour {
    kind: Kind,
    /// The event that leads to the state with this.
    event: Option<Name>,
    /// The variable that chooses the state with this, and its number.
    state: Option<(Name, i32)>,
    /// How far somebody still goes who wants to stop, for each unit of their speed. They do not slow down on the way, as
    /// the animation decides how they move.
    pub stop_distance_factor: f32,
    /// The lowest speed for each direction.
    slowest: Vec<Entry>,
    /// The highest speed for each direction.
    fastest: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Clip(OneClip),
    Sampled(Sampled),
    Choice(Choice),
}

/// An animation that goes one way at one speed.
#[derive(Clone, Debug, PartialEq)]
struct OneClip {
    /// The direction, from 0 to a full turn. Nothing for one that stays where it is.
    direction: Option<f32>,
    /// The variable for how fast it plays. Without one, it goes only at its own speed.
    playback: Option<Name>,
    speed: f32,
}

/// What came of trying out numbers in the editor.
#[derive(Clone, Debug, PartialEq)]
struct Sampled {
    /// What was tried for each direction, in their order.
    directions: Vec<(f32, Vec<Sample>)>,
    /// Directions in which one animation alone goes, each with its speed.
    best: Vec<Entry>,
    /// Whether directions go from half a turn to the left to half a turn to the right, and not from 0 to a full turn.
    is_signed: bool,
}

/// What was told to the graph, and how fast the legs were.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Sample {
    input: f32,
    speed: f32,
}

/// Several states, of which one is chosen.
#[derive(Clone, Debug, PartialEq)]
struct Choice {
    parts: Vec<Contour>,
    /// Whether they differ in their directions, and not in their speeds.
    is_by_direction: bool,
}

/// What to do so that the legs go at a speed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    /// What to tell the graph as the speed. Nothing if there is no animation for this.
    pub speed: Option<Reached>,
    /// What else to do with the graph. Mostly it means nothing without a speed.
    pub changes: Vec<Change>,
}

/// A speed for the graph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reached {
    /// The legs then go at the speed that was asked for.
    Exactly(f32),
    /// This comes nearest.
    Nearly(f32),
}

impl Reached {
    /// The number for the graph.
    pub fn speed(self) -> f32 {
        match self {
            Self::Exactly(speed) | Self::Nearly(speed) => speed,
        }
    }
}

/// Something to do with a graph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// Send it an event.
    Event(Name),
    /// Set a variable for a state.
    State(Name, i32),
    /// Set a variable for how fast an animation plays.
    Playback(Name, f32),
}

impl Contour {
    /// Reads one that is `depth` contours deep in others.
    pub(super) fn read(reader: &mut Reader, version: u32, limits: &SpeedLimits, depth: u32) -> Result<Self> {
        /// The game's own have three in each other. A damaged file must not fill the stack.
        const DEEPEST: u32 = 32;
        /// The first version whose contours can be in a state of their own.
        const HAS_STATES: u32 = 4;
        const HAS_STOP_DISTANCE: u32 = 5;

        if depth > DEEPEST {
            return Err(reader.invalid("too many contours in each other"));
        }
        let kind = match &*name(reader)? {
            "IndividualClipAnimationSpeedContour" => Kind::Clip(OneClip::read(reader)?),
            "SpeedSampledAnimationSpeedContour" => Kind::Sampled(Sampled::read(reader, version)?),
            "CollectionAnimationSpeedContourName" => Kind::Choice(Choice::read(reader, version, limits, depth)?),
            other => return Err(reader.invalid(format!("unknown contour {other:?}"))),
        };
        let some = |name: Name| (!name.is_empty()).then_some(name);
        let (mut event, mut state) = (None, None);
        if version >= HAS_STATES {
            event = some(name(reader)?);
            let (variable, number) = (name(reader)?, reader.read::<i32>()?);
            state = some(variable).filter(|_| number >= 0).map(|variable| (variable, number));
        }
        let stop_distance_factor = if version >= HAS_STOP_DISTANCE { reader.read()? } else { 0.0 };
        let (slowest, fastest) = match &kind {
            Kind::Clip(clip) => clip.extremes(limits),
            Kind::Sampled(sampled) => sampled.extremes(),
            Kind::Choice(choice) => choice.extremes(),
        };
        Ok(Self { kind, event, state, stop_distance_factor, slowest, fastest })
    }

    /// What to do so that the legs go at the speed `wanted` in a direction. `last` is what was done the last time.
    pub fn answer(&self, limits: &SpeedLimits, wanted: f32, direction: f32, last: &[Change]) -> Answer {
        let state = self.state.map(|(variable, number)| Change::State(variable, number));
        let mut changes: Vec<_> = state.into_iter().chain(self.event.map(Change::Event)).collect();
        let answer = match &self.kind {
            Kind::Clip(clip) => clip.answer(limits, wanted, direction),
            Kind::Sampled(sampled) => Answer { speed: sampled.answer(wanted, direction), changes: Vec::new() },
            Kind::Choice(choice) if choice.is_by_direction => choice.by_direction(limits, wanted, direction, last),
            Kind::Choice(choice) => choice.by_speed(limits, wanted, direction, last),
        };
        changes.extend(answer.changes);
        Answer { changes, ..answer }
    }

    /// The speeds at which animations go in a direction as they were made, or nearly so.
    pub fn best_speeds(&self, direction: f32) -> Vec<f32> {
        let mut speeds = Vec::new();
        self.add_best_speeds(direction, &mut speeds);
        speeds
    }

    /// Returns whether there is one for the direction, also if it was there already.
    fn add_best_speeds(&self, direction: f32, speeds: &mut Vec<f32>) -> bool {
        let found: Vec<f32> = match &self.kind {
            Kind::Clip(clip) => {
                let is_there = clip.direction.is_some_and(|there| are_aligned(direction, there));
                is_there.then_some(clip.speed).into_iter().collect()
            }
            Kind::Sampled(sampled) => {
                let best = sampled.best.iter().filter(|(there, _)| are_same(*there, direction));
                best.map(|&(_, speed)| speed).collect()
            }
            Kind::Choice(choice) => {
                let mut is_there = false;
                for part in &choice.parts {
                    is_there |= part.add_best_speeds(direction, speeds);
                    if is_there && choice.is_by_direction {
                        break;
                    }
                }
                return is_there;
            }
        };
        for &speed in &found {
            if !speeds.contains(&speed) {
                speeds.push(speed);
            }
        }
        !found.is_empty()
    }

    /// How a speed lies to those that are possible in a direction: from -1 for the lowest to 1 for the highest, and further
    /// out beyond them. Nothing if there are none.
    fn position_of(&self, limits: &SpeedLimits, wanted: f32, direction: f32, last: &[Change]) -> Option<f32> {
        let fastest = speed_for(&self.fastest, direction)?;
        if wanted > fastest {
            return Some((wanted - fastest) / fastest + 1.0);
        }
        let slowest = speed_for(&self.slowest, direction)?;
        if wanted < slowest {
            return Some((wanted - slowest) / slowest - 1.0);
        }
        let half = (fastest - slowest) * 0.5;
        let position = (wanted - (slowest + half)) / half;
        let is_there = self.state.is_some_and(|(variable, number)| last.contains(&Change::State(variable, number)));
        let nearer = match is_there {
            true if position >= 0.0 => (-position).max(-limits.same_state),
            true => (-position).min(limits.same_state),
            false => 0.0,
        };
        let position = position + nearer;
        // Both limits are the same if there is only one speed, and then this is no number.
        Some(if position > 1.0 {
            1.0
        } else if position >= -1.0 {
            position
        } else {
            -1.0
        })
    }
}

impl OneClip {
    fn read(reader: &mut Reader) -> Result<Self> {
        let movement = Vec3::from(reader.read::<[f32; 3]>()?);
        let playback = name(reader)?;
        let playback = (!playback.is_empty()).then_some(playback);
        Ok(Self { direction: heading(movement), playback, speed: reader.read()? })
    }

    fn extremes(&self, limits: &SpeedLimits) -> (Vec<Entry>, Vec<Entry>) {
        let Some(direction) = self.direction.map(signed) else { return Default::default() };
        let adjustment = if self.playback.is_some() { limits.adjustment } else { 0.0 };
        let speed = |factor: f32| vec![(direction, factor * self.speed)];
        (speed(1.0 - adjustment), speed(1.0 + adjustment))
    }

    fn answer(&self, limits: &SpeedLimits, wanted: f32, direction: f32) -> Answer {
        if !self.direction.is_some_and(|own| are_close(direction, signed(own))) {
            return Answer::default();
        }
        let Some(playback) = self.playback else {
            let is_own = (wanted - self.speed).abs() < f32::EPSILON;
            return Answer { speed: is_own.then_some(Reached::Exactly(self.speed)), changes: Vec::new() };
        };
        let change = (wanted - self.speed) / self.speed;
        let most = limits.adjustment;
        let (speed, rate) = if change.abs() >= most {
            let sign = if change > 0.0 { 1.0 } else { -1.0 };
            // The original looks here whether the speed more than doubles, and not whether it grows.
            let rate = if change >= 1.0 { most + 1.0 } else { 1.0 - most };
            (Reached::Nearly((sign * most + 1.0) * self.speed), rate)
        } else {
            (Reached::Exactly(wanted), change + 1.0)
        };
        Answer { speed: Some(speed), changes: vec![Change::Playback(playback, rate)] }
    }
}

impl Sampled {
    fn read(reader: &mut Reader, version: u32) -> Result<Self> {
        const HAS_BEST: u32 = 3;
        /// Older versions are always signed.
        const CAN_BE_TURNS: u32 = 6;

        // The state, and between which directions and speeds the editor tried. The original uses none of them.
        let (_state, _tried) = (reader.read::<i32>()?, reader.read::<[f32; 4]>()?);
        let mut directions = Vec::new();
        for _ in 0..reader.read::<u32>()? {
            let direction = reader.read()?;
            let count = reader.read::<u32>()? as usize;
            let samples = reader.list::<[f32; 2]>(count)?;
            directions.push((direction, samples.into_iter().map(|[input, speed]| Sample { input, speed }).collect()));
        }
        let mut best = Vec::new();
        if version >= HAS_BEST {
            let count = reader.read::<u32>()? as usize;
            best = reader.list::<[f32; 2]>(count)?.into_iter().map(Entry::from).collect();
        }
        let is_signed = version < CAN_BE_TURNS || reader.read::<u8>()? != 0;
        Ok(Self { directions, best, is_signed })
    }

    fn extremes(&self) -> (Vec<Entry>, Vec<Entry>) {
        let ends = self.directions.iter().filter_map(|(direction, samples)| {
            let direction = if self.is_signed { *direction } else { signed(*direction) };
            Some(((direction, samples.first()?.speed), (direction, samples.last()?.speed)))
        });
        ends.unzip()
    }

    /// Samples are for the next direction that was tried, without a look at the one before.
    fn answer(&self, wanted: f32, direction: f32) -> Option<Reached> {
        let direction = if self.is_signed { direction } else { positive(direction) };
        let index = first_from(&self.directions, direction, |tried| tried.0);
        let (_, samples) = self.directions.get(index).or(self.directions.first())?;
        let index = first_from(samples, wanted, |sample| sample.speed);
        let Some(next) = samples.get(index) else {
            return samples.last().map(|last| Reached::Nearly(last.input));
        };
        let before = index.checked_sub(1).map_or(Sample::default(), |before| samples[before]);
        let step = next.speed - before.speed;
        let part = if step.abs() > f32::EPSILON { (next.speed - wanted) / step } else { 1.0 };
        Some(Reached::Exactly((1.0 - part) * next.input + part * before.input))
    }
}

impl Choice {
    fn read(reader: &mut Reader, version: u32, limits: &SpeedLimits, depth: u32) -> Result<Self> {
        const CAN_BE_BY_DIRECTION: u32 = 2;

        let count = reader.read::<u32>()?;
        let parts = (0..count).map(|_| Contour::read(reader, version, limits, depth + 1)).collect::<Result<_>>()?;
        Ok(Self { parts, is_by_direction: version >= CAN_BE_BY_DIRECTION && reader.read::<u8>()? != 0 })
    }

    fn extremes(&self) -> (Vec<Entry>, Vec<Entry>) {
        let (Some(first), Some(last)) = (self.parts.first(), self.parts.last()) else { return Default::default() };
        if !self.is_by_direction {
            return (first.slowest.clone(), last.fastest.clone());
        }
        let (mut slowest, mut fastest) = (Vec::new(), Vec::new());
        for part in &self.parts {
            if slowest.is_empty() && fastest.is_empty() || part.slowest.len() == 1 && part.fastest.len() == 1 {
                slowest.extend_from_slice(&part.slowest);
                fastest.extend_from_slice(&part.fastest);
            } else {
                merge(&mut slowest, &part.slowest, |one, other| if one < other { one } else { other });
                merge(&mut fastest, &part.fastest, |one, other| if one > other { one } else { other });
            }
        }
        (slowest, fastest)
    }

    /// Chooses the part whose middle is nearest to the speed, but the first one that is nearly in its middle.
    fn by_speed(&self, limits: &SpeedLimits, wanted: f32, direction: f32, last: &[Change]) -> Answer {
        const MIDDLE: f32 = 0.05;
        /// Below the slowest of the first part by half of it or more, there is nothing.
        const TOO_SLOW: f32 = -1.5;

        let mut nearest = None;
        let mut distance = f32::MAX;
        for (index, part) in self.parts.iter().enumerate() {
            let position = part.position_of(limits, wanted, direction, last).unwrap_or(f32::MIN);
            if position.abs() <= MIDDLE {
                nearest = Some(part);
                break;
            }
            if index == 0 && position < 0.0 {
                nearest = (position >= TOO_SLOW).then_some(part);
                break;
            }
            if position.abs() < distance {
                distance = position.abs();
                nearest = Some(part);
            }
        }
        nearest.map_or_else(Answer::default, |part| part.answer(limits, wanted, direction, last))
    }

    /// Chooses the part for a direction, or mixes what those on both sides of it say.
    fn by_direction(&self, limits: &SpeedLimits, wanted: f32, direction: f32, last: &[Change]) -> Answer {
        let after = match self.part_for(direction) {
            Side::Within(part) => return part.answer(limits, wanted, direction, last),
            Side::Before(index) => index,
            Side::Nowhere => return Answer::default(),
        };
        let before = after.checked_sub(1).unwrap_or(self.parts.len() - 1);
        let (after_part, before_part) = (&self.parts[after], &self.parts[before]);
        let Some(&(after_direction, _)) = after_part.slowest.first() else { return Answer::default() };
        if before == after {
            return after_part.answer(limits, wanted, direction, last);
        }
        let Some(&(before_direction, _)) = before_part.fastest.last() else { return Answer::default() };
        if are_same_or_next(direction, before_direction) {
            return before_part.answer(limits, wanted, direction, last);
        }
        let ask = |index: usize, there| {
            let is_near = are_close(direction, there);
            if is_near { self.parts[index].answer(limits, wanted, there, last) } else { Answer::default() }
        };
        let (from, to) = (ask(before, before_direction), ask(after, after_direction));
        let speed = match (from.speed, to.speed) {
            (Some(from), Some(to)) => {
                let step = positive(after_direction - before_direction);
                let part = if step > f32::EPSILON { (direction - before_direction) / step } else { 0.0 };
                Some((1.0 - part) * from.speed() + to.speed() * part)
            }
            (one, other) => one.or(other).map(Reached::speed),
        };
        Answer { speed: speed.map(Reached::Nearly), changes: [from.changes, to.changes].concat() }
    }

    fn part_for(&self, direction: f32) -> Side<'_> {
        let mut within = None;
        let mut nearest = f32::MAX;
        let mut after = None;
        let mut offset_before = None;
        for (index, part) in self.parts.iter().enumerate() {
            let (Some(&(first, _)), Some(&(last, _))) = (part.slowest.first(), part.slowest.last()) else { continue };
            if part.fastest.is_empty() {
                continue;
            }
            let offset = direction - first;
            if part.slowest.len() == 1 && part.fastest.len() == 1 && are_same_or_next(direction, first) {
                return Side::Within(part);
            }
            let from_first = if first > 0.0 { positive(direction) } else { direction } - first;
            let width = positive(last - first);
            if from_first > 0.0 && from_first < width {
                let to_middle = signed(width * 0.5 + first - direction).abs();
                if to_middle < nearest {
                    nearest = to_middle;
                    within = Some(part);
                }
            }
            if within.is_none() && offset < 0.0 && offset_before.is_none_or(|before| before > 0.0) {
                after = Some(index);
            }
            offset_before = Some(offset);
        }
        match (within, after, offset_before) {
            (Some(part), ..) => Side::Within(part),
            (None, Some(index), _) => Side::Before(index),
            // After the last one comes the first again.
            (None, None, Some(offset)) if offset > 0.0 => Side::Before(0),
            _ => Side::Nowhere,
        }
    }
}

/// Where a direction is among the parts of a [`Choice`].
enum Side<'a> {
    /// In the middle of this part.
    Within(&'a Contour),
    /// Between the part with this number and the one before it.
    Before(usize),
    Nowhere,
}

/// Puts speeds for directions into a list of them. `better` chooses if there is one for the same direction.
fn merge(entries: &mut Vec<Entry>, others: &[Entry], better: impl Fn(f32, f32) -> f32) {
    for &(direction, speed) in others {
        if let Some((_, known)) = entries.iter_mut().find(|(there, _)| are_same(*there, direction)) {
            *known = better(*known, speed);
        } else {
            let place = first_from(entries, direction, |entry| entry.0);
            entries.insert(place, (direction, speed));
        }
    }
}
