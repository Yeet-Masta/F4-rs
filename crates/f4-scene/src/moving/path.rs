//! Ways through the world that something follows.

use std::{
    f32::consts::FRAC_2_PI,
    ops::{Add, Mul},
};

use f4_core::maths::direction;
use f4_formats::nif::animation::{Curve, Key, Keys, PathInterpolator};
use glam::{Mat3, Quat, Vec3};

use super::{
    keys::{Track, value, with_directions},
    sources::Pose,
};

/// The way goes on from its end to its start, if this is not set.
const IS_OPEN: u16 = 1 << 1;
/// Its upper side points to the inside of a curve.
const ALLOWS_FLIPS: u16 = 1 << 2;
/// It leans in curves.
const BANKS: u16 = 1 << 3;
/// It is equally fast everywhere, so progress is a part of the length.
const KEEPS_SPEED: u16 = 1 << 4;
/// It turns to where it goes.
const TURNS: u16 = 1 << 5;
/// It looks backwards.
const LOOKS_BACK: u16 = 1 << 6;

/// A way through the world, and how far something is on it at each time.
#[derive(Clone, Debug)]
pub struct Path {
    flags: u16,
    points: Keys<Vec3>,
    progress: Track<f32>,
    /// How far each point is from the start along the way.
    distances: Vec<f32>,
    /// Which axis points along the way.
    axis: u16,
    /// How far it leans at most, and to which side.
    bank: f32,
    /// The part of a stretch, at its start and its end, in which the upper side changes to that of the next one.
    smoothing: f32,
    /// How much the sharpest curve bends.
    sharpest: f32,
}

/// The direction of a way at a point, where its curve bends to, and how much.
struct Frame {
    forward: Vec3,
    inward: Vec3,
    curvature: f32,
}

impl Path {
    /// The way of an interpolator, or nothing if it has fewer than two points or no progress.
    pub fn new(path: &PathInterpolator, points: &Keys<Vec3>, progress: &Keys<f32>) -> Option<Self> {
        if points.keys.len() < 2 {
            return None;
        }
        let mut path = Self {
            flags: path.flags,
            points: with_directions(points),
            progress: Track::new(progress)?,
            distances: vec![0.0],
            axis: path.axis,
            bank: path.bank_direction as f32 * path.max_bank_angle,
            smoothing: path.smoothing,
            sharpest: 0.0,
        };
        let mut distance = 0.0;
        for stretch in 0..path.last() {
            distance += path.length(stretch, 1.0);
            path.distances.push(distance);
        }
        path.sharpest = path.sharpest_curve();
        Some(path)
    }

    /// Where something is at a time.
    pub fn at(&mut self, time: Option<f32>) -> Pose {
        let progress = self.progress.at(time);
        let (stretch, part) = if self.has(KEEPS_SPEED) { self.by_length(progress) } else { self.by_time(progress) };
        let rotation = self.has(TURNS).then(|| Quat::from_mat3(&self.rotation(stretch, part)));
        Pose { translation: Some(self.point(stretch, part)), rotation, scale: None }
    }

    fn has(&self, flag: u16) -> bool {
        self.flags & flag != 0
    }

    /// The number of the last point, and how many stretches there are between points.
    fn last(&self) -> usize {
        self.points.keys.len() - 1
    }

    /// The stretch and the part of it for a part of the whole length.
    fn by_length(&self, progress: f32) -> (usize, f32) {
        /// How near is near enough, and how often to try.
        const NEAR: f32 = 0.0001;
        const TRIES: usize = 32;
        let progress = match progress {
            p if p < 0.0 => p % 1.0 + 1.0,
            p if p > 1.0 => p % 1.0,
            p => p,
        };
        if progress == 1.0 {
            return (self.last() - 1, 1.0);
        }
        let distance = progress * self.distances[self.last()];
        let ends = self.distances.iter().skip(1);
        let stretch = ends.clone().position(|&end| distance <= end).unwrap_or(self.last() - 1);
        let (start, end) = (self.distances[stretch], self.distances[stretch + 1]);
        let wanted = distance - start;
        let mut part = if end > start { wanted / (end - start) } else { 0.0 };
        for _ in 0..TRIES {
            let error = self.length(stretch, part) - wanted;
            let speed = self.velocity(stretch, part).length();
            if error.abs() <= NEAR || speed == 0.0 {
                break;
            }
            part -= error / speed;
        }
        (stretch, part)
    }

    /// The stretch and the part of it for a time of its points.
    fn by_time(&self, time: f32) -> (usize, f32) {
        let keys = &self.points.keys;
        if time <= keys[0].time {
            return (0, 0.0);
        }
        let Some(next) = keys.iter().position(|key| time < key.time) else { return (self.last() - 1, 1.0) };
        let (before, after) = (keys[next - 1].time, keys[next].time);
        (next - 1, (time - before) / (after - before))
    }

    fn stretch(&self, stretch: usize) -> [&Key<Vec3>; 2] {
        [&self.points.keys[stretch], &self.points.keys[stretch + 1]]
    }

    fn point(&self, stretch: usize, part: f32) -> Vec3 {
        let [start, end] = self.stretch(stretch).map(|&key| key);
        // As a curve between two points that are a second apart.
        let keys = vec![Key { time: 0.0, ..start }, Key { time: 1.0, ..end }];
        value(&Keys { curve: self.points.curve, keys }, part)
    }

    /// The factors of the curve of a stretch: for the part that is over, for its square, and for its cube.
    fn factors(&self, stretch: usize) -> [Vec3; 3] {
        let [start, end] = self.stretch(stretch);
        let change = end.value - start.value;
        match self.points.curve {
            Curve::Linear | Curve::Step => [change, Vec3::ZERO, Vec3::ZERO],
            Curve::Bezier | Curve::Tcb => {
                let out = start.tangents.map_or(Vec3::ZERO, |[_, out]| out);
                let into = end.tangents.map_or(Vec3::ZERO, |[into, _]| into);
                [out, change * 3.0 - (out * 2.0 + into), out + into - change * 2.0]
            }
        }
    }

    /// How fast and in which direction it goes, for each part of a stretch.
    fn velocity(&self, stretch: usize, part: f32) -> Vec3 {
        let [once, squared, cubed] = self.factors(stretch);
        (squared * 2.0 + cubed * (3.0 * part)) * part + once
    }

    fn acceleration(&self, stretch: usize, part: f32) -> Vec3 {
        let [_, squared, cubed] = self.factors(stretch);
        squared * 2.0 + cubed * (6.0 * part)
    }

    /// How long a stretch is up to a part of it, by Gauss' rule with five places.
    fn length(&self, stretch: usize, part: f32) -> f32 {
        const PLACES: [(f32, f32); 5] = [
            (0.046_910_077, 0.118_463_44),
            (0.230_765_34, 0.239_314_33),
            (0.5, 0.284_444_45),
            (0.769_234_66, 0.239_314_33),
            (0.953_089_9, 0.118_463_44),
        ];
        let speed = |place: f32| self.velocity(stretch, part * place).length();
        PLACES.iter().fold(0.0, |sum, &(place, weight)| sum + weight * speed(place)) * part
    }

    fn frame(&self, stretch: usize, part: f32) -> Frame {
        /// Anything that is less than this is none.
        const LEAST: f32 = 1e-6;
        let (velocity, acceleration) = (self.velocity(stretch, part), self.acceleration(stretch, part));
        let speed = velocity.length();
        let forward = velocity / speed;
        let curvature = velocity.cross(acceleration).length() / (speed * speed);
        let (curvature, inward) = if curvature > LEAST {
            (curvature, acceleration * (speed * speed) - velocity * velocity.dot(acceleration))
        } else if forward.x.abs() > LEAST || forward.y.abs() > LEAST {
            (0.0, Vec3::new(forward.y, -forward.x, 0.0))
        } else {
            (0.0, Vec3::new(0.0, -forward.z, forward.y))
        };
        Frame { forward, inward: direction(inward), curvature }
    }

    /// The frame near an end of a stretch, where its upper side goes over into that of the next one.
    fn smooth_frame(&self, stretch: usize, part: f32) -> Frame {
        let smoothing = self.smoothing;
        let frame = self.frame(stretch, part);
        if smoothing == 0.0 {
            return frame;
        }
        let closed = !self.has(IS_OPEN);
        let (share, other) = if part >= 1.0 - smoothing {
            let next = if closed && stretch + 1 == self.last() { 0 } else { stretch + 1 };
            ((1.0 - part + smoothing) / (2.0 * smoothing), (next < self.last()).then_some((next, smoothing)))
        } else if part <= smoothing {
            let before = if closed && stretch == 0 { self.last() } else { stretch };
            let other = before.checked_sub(1).map(|before| (before, 1.0 - smoothing));
            (1.0 - (smoothing - part) / (2.0 * smoothing), other)
        } else {
            return frame;
        };
        let Some((other, place)) = other else { return frame };
        let here = self.frame(stretch, if part >= 1.0 - smoothing { 1.0 - smoothing } else { smoothing });
        let there = self.frame(other, place);
        Frame {
            inward: direction(mix(here.inward, there.inward, share)),
            curvature: mix(here.curvature, there.curvature, share),
            ..frame
        }
    }

    /// How something is turned that goes along the way.
    fn rotation(&self, stretch: usize, part: f32) -> Mat3 {
        let flips = self.has(ALLOWS_FLIPS);
        let frame = if flips { self.smooth_frame(stretch, part) } else { self.frame(stretch, part) };
        let Frame { forward, inward, curvature } = frame;
        // Its left side.
        let side = if flips { -inward } else { direction(Vec3::Z.cross(forward)) };
        let (mut x, mut y, mut z) = (forward, side, forward.cross(side));
        if self.has(LOOKS_BACK) {
            (x, y) = (-x, -y);
        }
        match self.axis {
            1 => (x, y) = (-y, x),
            2 => (x, z) = (-z, x),
            _ => {}
        }
        let rotation = Mat3::from_cols(x, y, z);
        if !self.has(BANKS) {
            return rotation;
        }
        let bend = if curvature < self.sharpest { (curvature / self.sharpest).atan() * (2.0 * FRAC_2_PI) } else { 1.0 };
        Mat3::from_axis_angle(forward, -self.bank * bend) * rotation
    }

    /// How much the way bends at most.
    fn sharpest_curve(&self) -> f32 {
        const SAMPLES: u8 = 20;
        let places = (0..self.last()).flat_map(|stretch| (0..=SAMPLES).map(move |sample| (stretch, sample)));
        let curvature = |(stretch, sample)| {
            let part = f32::from(sample) / f32::from(SAMPLES);
            let velocity = self.velocity(stretch, part);
            velocity.cross(self.acceleration(stretch, part)).length() / velocity.length_squared()
        };
        places.map(curvature).fold(0.0, f32::max)
    }
}

/// So much of one, and the rest of the other.
fn mix<T: Add<Output = T> + Mul<f32, Output = T>>(one: T, other: T, share: f32) -> T {
    one * share + other * (1.0 - share)
}

#[cfg(test)]
mod tests {
    use f4_formats::nif::Link;

    use super::*;

    #[test]
    fn progress_goes_around() {
        fn keys<T>(values: [T; 2]) -> Keys<T> {
            let key = |(time, value)| Key { time, value, tangents: None, tcb: None };
            Keys { curve: Curve::Linear, keys: [0.0, 1.0].into_iter().zip(values).map(key).collect() }
        }
        let none = Link(None);
        let block = PathInterpolator {
            flags: KEEPS_SPEED,
            bank_direction: 1,
            max_bank_angle: 0.0,
            smoothing: 0.0,
            axis: 0,
            path: none,
            progress: none,
        };
        let points = keys([Vec3::ZERO, Vec3::X * 10.0]);
        let mut path = Path::new(&block, &points, &keys([-0.25, 1.75])).unwrap();
        for (time, x) in [(0.0, 7.5), (0.25, 2.5), (0.625, 10.0), (0.75, 2.5), (1.0, 7.5)] {
            let Pose { translation: Some(place), rotation: None, scale: None } = path.at(Some(time)) else { panic!() };
            assert!(place.abs_diff_eq(Vec3::X * x, 1e-3), "{place} at {time}");
        }
    }
}
