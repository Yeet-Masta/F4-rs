//! Values at points in time, and what is between them.

use std::{
    ops::{Add, Mul, Range, Sub},
    ptr,
};

use f4_core::maths::rotation::{blend, curve, handle, logarithm};
use f4_formats::nif::animation::{Curve, Key, Keys, RotationKeys};
use glam::{Quat, Vec3};

/// Keys, and how far one has come in them.
///
/// The time of a key belongs to the stretch before it and to the one after it, and the two curves can differ there in the
/// last digit. So, as in the original, the search goes on where it has ended the last time.
#[derive(Clone, Debug)]
pub struct Track<T> {
    keys: Keys<T>,
    cursor: usize,
}

impl<T: Value> Track<T> {
    /// The keys with what follows from their tension, or nothing if there are none.
    pub fn new(keys: &Keys<T>) -> Option<Self> {
        (!keys.keys.is_empty()).then(|| Self { keys: with_directions(keys), cursor: 0 })
    }

    /// The value at a time, or the first one if there is no time.
    pub fn at(&mut self, time: Option<f32>) -> T {
        match time {
            Some(time) => between(self.keys.curve, place(&self.keys.keys, time, &mut self.cursor)),
            None => self.keys.keys.first().map_or_else(T::default, |key| key.value),
        }
    }

    /// The keys.
    pub fn keys(&self) -> &Keys<T> {
        &self.keys
    }
}

/// When something is on and off, and how far one has come in it.
#[derive(Clone, Debug)]
pub struct Switches {
    keys: Vec<Key<u8>>,
    cursor: usize,
}

impl Switches {
    /// The keys, or nothing if there are none.
    pub fn new(keys: &Keys<u8>) -> Option<Self> {
        (!keys.keys.is_empty()).then(|| Self { keys: keys.keys.clone(), cursor: 0 })
    }

    /// Whether it is on at a time, or at the first key if there is no time.
    pub fn at(&mut self, time: Option<f32>) -> bool {
        match time {
            Some(time) => is_on_between(place(&self.keys, time, &mut self.cursor)),
            None => self.keys.first().is_some_and(|key| key.value != 0),
        }
    }
}

/// Like [`Switches`], but nothing in between is missed: if it was something else for a moment since the last look, then
/// it says that.
#[derive(Clone, Debug)]
pub struct Timeline {
    switches: Switches,
    /// What it really was at the last look.
    last: bool,
}

impl Timeline {
    /// The keys, or nothing if there are none.
    pub fn new(keys: &Keys<u8>) -> Option<Self> {
        Some(Self { switches: Switches::new(keys)?, last: false })
    }

    /// Whether it is on at a time, or whether it changed since the last look and back again.
    pub fn at(&mut self, time: Option<f32>) -> bool {
        let before = self.switches.cursor;
        let now = self.switches.at(time);
        let (keys, here) = (&self.switches.keys, self.switches.cursor);
        let differs =
            |range: Range<usize>| keys.get(range).is_some_and(|keys| keys.iter().any(|key| (key.value != 0) != now));
        let was_other = now == self.last
            && if here < before {
                // It has started again.
                differs(before + 1..keys.len()) || differs(0..here)
            } else {
                differs(before + 1..here)
            };
        self.last = now;
        now != was_other
    }
}

/// Rotations at points in time, and how far one has come in them.
#[derive(Clone, Debug)]
pub enum Turns {
    /// Whole rotations.
    Whole {
        /// How to get from one to the next.
        kind: Curve,
        /// The rotations.
        keys: Vec<Key<Turn>>,
        /// How far one has come.
        cursor: usize,
    },
    /// Angles about x, y and z, which turn one after the other.
    Angles([Option<Track<f32>>; 3]),
}

/// A rotation, with handles of the curves before and after it.
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    rotation: Quat,
    before: Quat,
    after: Quat,
}

impl Turns {
    /// The keys with what follows from them for curves, or nothing if there are none.
    pub fn new(keys: &RotationKeys) -> Option<Self> {
        match keys {
            RotationKeys::Whole(keys) if keys.keys.is_empty() => None,
            RotationKeys::Whole(keys) => Some(Self::Whole { kind: keys.curve, keys: with_handles(keys), cursor: 0 }),
            RotationKeys::Angles(angles) => Some(Self::Angles(angles.each_ref().map(Track::new))),
        }
    }

    /// The rotation at a time, or the first one if there is no time.
    pub fn at(&mut self, time: Option<f32>) -> Quat {
        match self {
            Self::Whole { kind, keys, cursor } => match time {
                Some(time) => turn_between(*kind, place(keys, time, cursor)),
                None => keys.first().map_or(Quat::IDENTITY, |key| key.value.rotation),
            },
            Self::Angles(angles) => {
                let [x, y, z] = angles.each_mut().map(|track| track.as_mut().map_or(0.0, |track| track.at(time)));
                Quat::from_rotation_z(z) * Quat::from_rotation_y(y) * Quat::from_rotation_x(x)
            }
        }
    }
}

fn turn_between(kind: Curve, place: Option<Place<Turn>>) -> Quat {
    let Some(Place { before, after, part }) = place else { return Quat::IDENTITY };
    let (start, end) = (before.value, after.value);
    match kind {
        Curve::Step if part < 1.0 => start.rotation,
        Curve::Step => end.rotation,
        Curve::Linear => blend(start.rotation, end.rotation, part),
        Curve::Bezier | Curve::Tcb => curve(start.rotation, start.after, end.before, end.rotation, part),
    }
}

/// Rotations so that each is on the near side of the one before it, with the handles of curves.
fn with_handles(keys: &Keys<Quat>) -> Vec<Key<Turn>> {
    let mut rotations: Vec<Quat> = Vec::with_capacity(keys.keys.len());
    for key in &keys.keys {
        let turns_far = rotations.last().is_some_and(|last| last.dot(key.value) < 0.0);
        rotations.push(if turns_far { -key.value } else { key.value });
    }
    let at = |index: usize| (rotations[index], keys.keys[index].time);
    let last = rotations.len().saturating_sub(1);
    let with_handles = |(index, key): (usize, &Key<Quat>)| {
        // At both ends, the key itself stands for the one that is missing.
        let (rotation, time) = at(index);
        let (previous, next) = (at(index.saturating_sub(1)), at((index + 1).min(last)));
        let [before, after] = match (keys.curve, key.tcb) {
            (Curve::Bezier, _) => [handle(previous.0, rotation, next.0); 2],
            (Curve::Tcb, Some(tcb)) if last > 0 => tense_handles(previous, (rotation, time), next, tcb),
            _ => [rotation; 2],
        };
        Key { time, value: Turn { rotation, before, after }, tangents: None, tcb: None }
    };
    keys.keys.iter().enumerate().map(with_handles).collect()
}

/// The handles before and after a rotation that follow from its tension, continuity and bias. Each rotation has its time.
fn tense_handles(
    (previous, previous_time): (Quat, f32),
    (here, time): (Quat, f32),
    (next, next_time): (Quat, f32),
    [tension, continuity, bias]: [f32; 3],
) -> [Quat; 2] {
    let from_previous = logarithm(previous.conjugate() * here);
    let to_next = logarithm(here.conjugate() * next);
    let looseness = 1.0 - tension;
    let (more, less) = (1.0 + continuity, 1.0 - continuity);
    let duration = next_time - previous_time;
    let (share_before, share_after) = ((time - previous_time) / duration, (next_time - time) / duration);
    let out = (to_next * (less * (1.0 - bias)) + from_previous * (more * (1.0 + bias))) * (looseness * share_before);
    let into = (to_next * (more * (1.0 - bias)) + from_previous * (less * (1.0 + bias))) * (looseness * share_after);
    // A rotation from an axis turns by its length, and a logarithm is half as long as that.
    [here * Quat::from_scaled_axis(from_previous - into), here * Quat::from_scaled_axis(out - to_next)]
}

/// Where a time is between two keys.
struct Place<'a, T> {
    before: &'a Key<T>,
    after: &'a Key<T>,
    /// How far it is from the one to the other, from 0 to 1.
    part: f32,
}

/// Where a time is among keys. Before the first key, the part is less than 0. After the last one it means nothing, but the
/// original goes on with it in some places.
///
/// The cursor says where to begin with the search, and then where the time is.
fn place<'a, T>(keys: &'a [Key<T>], time: f32, cursor: &mut usize) -> Option<Place<'a, T>> {
    if keys.get(*cursor).is_none_or(|key| time < key.time) {
        *cursor = 0;
    }
    let start = *cursor;
    while keys.get(*cursor + 1).is_some_and(|next| time > next.time) {
        *cursor += 1;
    }
    let before = keys.get(*cursor)?;
    let Some(after) = keys.get(*cursor + 1) else {
        let part = match keys {
            // It is always there.
            [_] => 0.0,
            _ if *cursor != start || before.time == 0.0 => 1.0,
            // There is no next time, and the original takes 0 for it if it was here the last time as well.
            _ => (time - before.time) / -before.time,
        };
        return Some(Place { before, after: before, part });
    };
    let duration = after.time - before.time;
    Some(Place { before, after, part: if duration == 0.0 { 1.0 } else { (time - before.time) / duration } })
}

/// What can have values between two others.
pub trait Value: Copy + Default + Add<Output = Self> + Sub<Output = Self> + Mul<f32, Output = Self> {
    /// The value after the last key. What `part` is there, [`place`] says.
    fn after(last: &Key<Self>, part: f32) -> Self;
}

impl Value for f32 {
    fn after(last: &Key<Self>, _: f32) -> Self {
        last.value
    }
}

impl Value for Vec3 {
    /// The original has a mistake here: on a curve, positions and colors go on in the direction of the last key. If a
    /// sequence is longer than its keys, they jump there, and then they move on slowly to the other side.
    fn after(last: &Key<Self>, part: f32) -> Self {
        last.tangents.map_or(last.value, |[_, out]| out * part + last.value)
    }
}

/// The value of keys at a time, or 0 if there are none.
pub fn value<T: Value>(keys: &Keys<T>, time: f32) -> T {
    match place(&keys.keys, time, &mut 0) {
        Some(place) if ptr::eq(place.before, place.after) => place.before.value,
        place => between(keys.curve, place),
    }
}

fn between<T: Value>(kind: Curve, place: Option<Place<T>>) -> T {
    let Some(Place { before, after, part }) = place else { return T::default() };
    match kind {
        _ if ptr::eq(before, after) => T::after(before, part),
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
    is_on_between(place(keys, time, &mut 0))
}

fn is_on_between(place: Option<Place<u8>>) -> bool {
    place.is_some_and(|Place { before, after, part }| if part < 1.0 { before.value != 0 } else { after.value != 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn places_go_on_after_the_end_of_a_curve() {
        // No direction at the start, and two to the right at the end.
        fn key<T: Value>(time: f32, value: T, out: T) -> Key<T> {
            Key { time, value, tangents: Some([T::default(), out]), tcb: None }
        }
        let places = &Keys {
            curve: Curve::Bezier,
            keys: vec![key(0.0, Vec3::ZERO, Vec3::ZERO), key(1.0, Vec3::Y, Vec3::X * 2.0)],
        };
        let mut track = Track::new(places).unwrap();
        let found = [1.0, 1.25, 1.25, 1.5, 1.0].map(|time| track.at(Some(time)));
        assert_eq!(found, [0.0, 2.0, -0.5, -1.0, 0.0].map(|x| Vec3::new(x, 1.0, 0.0)));
        let only = Keys { curve: Curve::Bezier, keys: places.keys[1..].to_vec() };
        let mut track = Track::new(&only).unwrap();
        assert_eq!([0.5, 1.0, 1.5].map(|time| track.at(Some(time))), [Vec3::Y; 3]);
        // Who only asks once does not get that.
        assert_eq!(value(places, 1.5), Vec3::Y);
        // Numbers do not.
        let numbers = &Keys { curve: Curve::Bezier, keys: vec![key(0.0, 0.0, 0.0), key(1.0, 1.0, 2.0)] };
        let mut track = Track::new(numbers).unwrap();
        assert_eq!([1.0, 1.25, 1.5].map(|time| track.at(Some(time))), [1.0; 3]);
    }

    #[test]
    fn nothing_that_was_on_for_a_moment_is_missed() {
        let key = |(time, value)| Key { time, value, tangents: None, tcb: None };
        let keys = Keys { curve: Curve::Step, keys: [(0.0, 0), (1.0, 1), (2.0, 0), (3.0, 0)].map(key).to_vec() };
        let times = [0.5, 2.5, 2.75, 0.25, 1.5, 0.5];
        let mut switches = Switches::new(&keys).unwrap();
        assert_eq!(times.map(|time| switches.at(Some(time))), [false, false, false, false, true, false]);
        // It was on between the first two looks.
        let mut timeline = Timeline::new(&keys).unwrap();
        assert_eq!(times.map(|time| timeline.at(Some(time))), [false, true, false, false, true, false]);
        // It starts again, and was off at the end and at the start.
        let keys = Keys { curve: Curve::Step, keys: [(0.0, 1), (1.0, 1), (2.0, 0), (3.0, 1)].map(key).to_vec() };
        let mut timeline = Timeline::new(&keys).unwrap();
        assert_eq!([1.5, 1.25].map(|time| timeline.at(Some(time))), [true, true]);
        assert_eq!([1.5, 0.5].map(|time| timeline.at(Some(time))), [true, false]);
    }

    #[test]
    fn rotations_go_the_near_way_through_their_keys() {
        let turn = |angle: f32| Quat::from_rotation_z(angle);
        // The second one is the same as its negative.
        let rotations = [(0.0, turn(0.0)), (1.0, -turn(1.0)), (3.0, turn(2.0))];
        for (curve, tcb) in [(Curve::Linear, None), (Curve::Bezier, None), (Curve::Tcb, Some([0.0; 3]))] {
            let key = |(time, value)| Key { time, value, tangents: None, tcb };
            let keys = RotationKeys::Whole(Keys { curve, keys: rotations.map(key).to_vec() });
            let mut turns = Turns::new(&keys).unwrap();
            for (time, angle) in [(0.0, 0.0), (1.0, 1.0), (3.0, 2.0), (4.0, 2.0)] {
                let found = turns.at(Some(time));
                assert!(found.dot(turn(angle)).abs() > 1.0 - 1e-6, "{curve:?} at {time}: {found}");
            }
            let middle = turns.at(Some(0.5)).to_axis_angle().1;
            assert!(0.3 < middle && middle < 0.7, "{curve:?}: {middle}");
            assert_eq!(turns.at(None), turn(0.0));
        }
    }

    #[test]
    fn angles_turn_about_x_first() {
        let angle =
            |value| Keys { curve: Curve::Linear, keys: vec![Key { time: 0.0, value, tangents: None, tcb: None }] };
        let quarter = std::f32::consts::FRAC_PI_2;
        let keys = RotationKeys::Angles(Box::new([angle(quarter), Keys::default(), angle(quarter)]));
        let turned = Turns::new(&keys).unwrap().at(Some(0.0)) * Vec3::Y;
        // To z about x, and z stays where it is.
        assert!(turned.abs_diff_eq(Vec3::Z, 1e-6), "{turned}");
    }
}
