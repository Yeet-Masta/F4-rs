//! One value from several sequences that say something about the same thing.

use glam::{Quat, Vec3};

use super::sources::{Pose, Source};

/// Mixes what sequences say about one thing. Each has a place in it while it runs.
#[derive(Clone, Debug)]
pub struct Mixer {
    /// Who has gone leaves a gap, which the next one takes.
    inputs: Vec<Option<Input>>,
    /// The time for the only input, as long as there is no other.
    time_alone: Option<f32>,
    /// Inputs with a smaller share than this are left out.
    threshold: f32,
    /// Whether only the one with the largest share counts.
    only_strongest: bool,
}

#[derive(Clone, Debug)]
struct Input {
    /// The number of a [`Source`].
    source: usize,
    weight: f32,
    /// How far it has come or gone, from 0 to 1.
    ease: f32,
    priority: i8,
    time: Option<f32>,
}

/// What can be mixed.
pub trait Mix: Copy {
    /// What a source gives at a time.
    fn read(source: &mut Source, time: Option<f32>) -> Option<Self>;

    /// What the only input gives.
    fn alone(self) -> Self {
        self
    }

    /// The sum of values, each with its share. `total` is how much of the shares have a value.
    fn mix(parts: &[(Self, f32)], total: f32) -> Option<Self>;
}

impl Mixer {
    /// A mixer without inputs.
    pub fn new(threshold: f32, only_strongest: bool) -> Self {
        Self { inputs: Vec::new(), time_alone: None, threshold, only_strongest }
    }

    /// Takes in another source, and gives the number of its place.
    pub fn add(&mut self, source: usize, weight: f32, priority: i8) -> usize {
        let input = Some(Input { source, weight, ease: 1.0, priority, time: None });
        let place = self.inputs.iter().position(Option::is_none).unwrap_or(self.inputs.len());
        match self.inputs.get_mut(place) {
            Some(gap) => *gap = input,
            None => self.inputs.push(input),
        }
        if self.inputs.iter().flatten().count() > 1 {
            self.time_alone = None;
        }
        place
    }

    /// Lets a source go.
    pub fn remove(&mut self, place: usize) {
        if let Some(input) = self.inputs.get_mut(place) {
            *input = None;
        }
        self.time_alone = self.only().and_then(|(_, input)| input.time);
    }

    /// Says what time it is for an input, and how much it counts.
    pub fn set(&mut self, place: usize, weight: f32, ease: f32, time: f32) {
        if self.only().is_some_and(|(only, _)| only == place) {
            self.time_alone = Some(time);
        } else if let Some(Some(input)) = self.inputs.get_mut(place) {
            (input.weight, input.ease, input.time) = (weight, ease, Some(time));
        }
    }

    /// The only input, if there is just one.
    fn only(&self) -> Option<(usize, &Input)> {
        let mut inputs = self.inputs.iter().enumerate().filter_map(|(place, input)| Some((place, input.as_ref()?)));
        inputs.next().filter(|_| inputs.next().is_none())
    }

    /// Whether any sequence says something.
    pub fn has_inputs(&self) -> bool {
        self.inputs.iter().any(Option::is_some)
    }

    /// The source of the only input, if there is just one.
    pub fn only_source(&self) -> Option<usize> {
        self.only().map(|(_, input)| input.source)
    }

    /// The value of all inputs together, or nothing if none has one.
    pub fn value<T: Mix>(&self, sources: &mut [Source]) -> Option<T> {
        if let Some((_, input)) = self.only() {
            return T::read(sources.get_mut(input.source)?, Some(self.time_alone?)).map(T::alone);
        }
        let (mut parts, mut total) = (Vec::new(), 1.0);
        for (input, share) in self.shares() {
            if share <= 0.0 {
                continue;
            }
            let source = sources.get_mut(input.source);
            match source.zip(input.time).and_then(|(source, time)| T::read(source, Some(time))) {
                Some(value) => parts.push((value, share)),
                None => total -= share,
            }
        }
        if parts.is_empty() { None } else { T::mix(&parts, total) }
    }

    /// The source with the largest share, and what time it is for it.
    pub fn strongest(&self) -> Option<(usize, Option<f32>)> {
        if let Some((_, input)) = self.only() {
            return Some((input.source, self.time_alone));
        }
        let mut strongest = None;
        let mut most = 0.0;
        for (input, share) in self.shares() {
            if share > most {
                (strongest, most) = (Some((input.source, input.time)), share);
            }
        }
        strongest
    }

    /// How much each input counts. Together that is 1, or 0 if none counts at all.
    ///
    /// Those with the highest priority come first. Only as far as they are not there yet, those with the next one count.
    fn shares(&self) -> Vec<(&Input, f32)> {
        let inputs = || self.inputs.iter().flatten();
        let Some(high) = inputs().map(|input| input.priority).max() else { return Vec::new() };
        let next = inputs().map(|input| input.priority).filter(|&priority| priority < high).max();
        let sum = |priority| {
            inputs()
                .filter(|input| Some(input.priority) == priority)
                .map(|input| input.weight * input.ease)
                .sum::<f32>()
        };
        let ease = inputs().filter(|input| input.priority == high).map(|input| input.ease).fold(0.0, f32::max);
        let share = |input: &Input| {
            let of_all = match input.priority {
                priority if priority == high => ease,
                priority if Some(priority) == next => 1.0 - ease,
                _ => 0.0,
            };
            input.weight * input.ease * of_all
        };
        let scale = part_of(ease * sum(Some(high)) + (1.0 - ease) * sum(next));
        let mut shares: Vec<_> = inputs().map(|input| (input, share(input) * scale)).collect();
        if shares.len() == 2 {
            if sum(Some(high)) == 0.0 && sum(next) == 0.0 {
                return shares;
            }
            // Of two, the one with the higher priority counts alone once it is all there, even if it has no weight yet.
            if next.is_some() && ease == 1.0 {
                shares.iter_mut().for_each(|(input, share)| *share = f32::from(u8::from(input.priority == high)));
            }
        }
        if self.threshold > 0.0 {
            for (_, share) in &mut shares {
                *share = if *share < self.threshold { 0.0 } else { *share };
            }
            let scale = part_of(shares.iter().map(|(_, share)| share).sum());
            shares.iter_mut().for_each(|(_, share)| *share *= scale);
        }
        if self.only_strongest {
            let most = shares.iter().map(|&(_, share)| share).fold(f32::MIN, f32::max);
            let strongest = shares.iter().position(|&(_, share)| share == most);
            for (place, (_, share)) in shares.iter_mut().enumerate() {
                *share = f32::from(u8::from(Some(place) == strongest));
            }
        }
        shares
    }
}

/// What makes a sum 1, if there is anything in it.
fn part_of(sum: f32) -> f32 {
    if sum > 0.0 { 1.0 / sum } else { 0.0 }
}

impl Mix for f32 {
    fn read(source: &mut Source, time: Option<f32>) -> Option<Self> {
        source.number(time)
    }

    fn mix(parts: &[(Self, f32)], total: f32) -> Option<Self> {
        Some(parts.iter().map(|(value, share)| value * share).sum::<Self>() / total)
    }
}

impl Mix for Vec3 {
    fn read(source: &mut Source, time: Option<f32>) -> Option<Self> {
        source.color(time)
    }

    fn mix(parts: &[(Self, f32)], total: f32) -> Option<Self> {
        Some(parts.iter().map(|&(value, share)| value * share).sum::<Self>() * (1.0 / total))
    }
}

impl Mix for bool {
    fn read(source: &mut Source, time: Option<f32>) -> Option<Self> {
        source.switch(time)
    }

    /// It is on if at least half says so.
    fn mix(parts: &[(Self, f32)], total: f32) -> Option<Self> {
        let on: f32 = parts.iter().filter(|(is_on, _)| *is_on).map(|(_, share)| share).sum();
        Some(on / total >= 0.5)
    }
}

impl Mix for Pose {
    fn read(source: &mut Source, time: Option<f32>) -> Option<Self> {
        source.pose(time)
    }

    fn alone(self) -> Self {
        Self { rotation: self.rotation.map(Quat::normalize), ..self }
    }

    fn mix(parts: &[(Self, f32)], total: f32) -> Option<Self> {
        /// The least share that a size needs.
        const LEAST: f32 = 0.0001;
        // Not every part says something about everything.
        let without = |has: fn(&Self) -> bool| {
            parts.iter().filter(|(pose, _)| !has(pose)).fold(total, |left, (_, share)| left - share)
        };
        let for_translation = without(|pose| pose.translation.is_some());
        let for_scale = without(|pose| pose.scale.is_some());
        let translation: Option<Vec3> =
            parts.iter().filter_map(|(pose, share)| Some(pose.translation? * *share)).reduce(|a, b| a + b);
        let scale: Option<f32> =
            parts.iter().filter_map(|(pose, share)| Some(pose.scale? * share)).reduce(|a, b| a + b);
        let rotation = parts.iter().filter_map(|(pose, share)| Some((pose.rotation?, *share)));
        let rotation = rotation.fold(None, |sum: Option<Quat>, (rotation, share)| {
            let Some(sum) = sum else { return Some(rotation * share) };
            // The near way around.
            let near = if sum.dot(rotation) < 0.0 { -rotation } else { rotation };
            Some(sum + near * share)
        });
        Some(Self {
            translation: translation.filter(|_| for_translation != 0.0).map(|sum| sum * (1.0 / for_translation)),
            rotation: rotation.map(Quat::normalize),
            scale: scale.filter(|_| for_scale >= LEAST).map(|sum| sum / for_scale),
        })
    }
}
