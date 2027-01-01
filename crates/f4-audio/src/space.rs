//! Where sounds come from, and where one listens.

use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_6, PI, TAU};

use glam::Vec3;

use crate::{
    fade::between,
    speakers::{Levels, MAX_SPEAKERS, Speakers},
};

/// Closer than this, in game units, a sound comes from more than one direction.
pub const NEAR: f32 = 69.99;

/// Who hears all sounds: usually the camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listener {
    /// Where they are.
    pub position: Vec3,
    /// Where they look, as a unit vector.
    pub front: Vec3,
    /// Where the top of the head points, as a unit vector.
    pub top: Vec3,
    /// How fast they move, in game units in a second.
    pub velocity: Vec3,
}

impl Default for Listener {
    /// At the origin, looking north.
    fn default() -> Self {
        Self { position: Vec3::ZERO, front: Vec3::Y, top: Vec3::Z, velocity: Vec3::ZERO }
    }
}

/// Where a sound comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Right before the listener, wherever they go.
    Listener,
    /// A point in the world.
    Point(Vec3),
    /// All of a line between two points, such as a ray: it is heard from where that is closest.
    Line(Vec3, Vec3),
}

impl Place {
    /// The point that the listener hears it from.
    pub fn heard_from(self, listener: &Listener) -> Vec3 {
        match self {
            Self::Listener => listener.position + listener.front * NEAR,
            Self::Point(point) => point,
            Self::Line(start, end) => {
                let line = end - start;
                let along = (listener.position - start).dot(line);
                let length = line.length_squared();
                if along <= 0.0 {
                    start
                } else if length <= along {
                    end
                } else {
                    line * (along / length) + start
                }
            }
        }
    }
}

/// How much of a sound comes from each loudspeaker. Together that is all of it.
///
/// It comes from the two loudspeakers that are next to its direction. One that is closer than [`NEAR`] also comes from
/// the opposite ones, and then from all. How high it is makes no difference.
///
/// The original leaves this to a library of Windows. This gives what measurements of it gave.
pub fn directions(speakers: Speakers, listener: &Listener, point: Vec3) -> Levels {
    /// Closer than this, there is no direction.
    const SAME_PLACE: f32 = 1e-7;

    let mut levels = [0.0; MAX_SPEAKERS];
    let places = speakers.places();
    let offset = point - listener.position;
    let level_offset = offset - listener.top * listener.top.dot(offset);
    let distance = level_offset.length();
    let nearness = if distance <= SAME_PLACE { 0.0 } else { distance / NEAR };

    let everywhere = (1.0 - 2.0 * nearness).max(0.0);
    let here = if nearness <= 0.5 {
        between(0.0, FRAC_1_SQRT_2, 2.0 * nearness)
    } else {
        between(FRAC_1_SQRT_2, 1.0, 2.0 * (nearness - 0.5)).min(1.0)
    };
    for place in places {
        levels[place.index] += everywhere / places.len() as f32;
    }
    if nearness > 0.0 {
        let right = listener.front.cross(listener.top);
        let angle = right.dot(level_offset).atan2(listener.front.dot(level_offset));
        add_direction(&mut levels, speakers, angle, here);
        add_direction(&mut levels, speakers, angle + PI, 1.0 - everywhere - here);
    }
    levels
}

/// Adds a part of a sound that comes from an angle to the two loudspeakers next to it.
fn add_direction(levels: &mut Levels, speakers: Speakers, angle: f32, part: f32) {
    let places = speakers.places();
    let angle = angle.rem_euclid(TAU);
    let next = places.iter().position(|place| place.angle > angle).unwrap_or(0);
    let (before, next) = (places[(next + places.len() - 1) % places.len()], places[next]);
    let way = (next.angle - before.angle).rem_euclid(TAU);
    let share = if way > 0.0 { (angle - before.angle).rem_euclid(TAU) / way } else { 0.0 };
    levels[before.index] += (1.0 - share) * part;
    levels[next.index] += share * part;
}

/// How fast a filter for low frequencies follows a sound at a share of the distance at which it is not heard any more.
/// High frequencies get weaker on the way.
pub fn brightness(share: f32) -> f32 {
    /// What is left of it there.
    const FARTHEST: f32 = 0.75;
    2.0 * (FRAC_PI_6 * between(1.0, FARTHEST, share)).sin()
}

/// How much higher a sound is because it and the listener move. `speed_of_sound` is in game units in a second.
pub fn doppler(listener: &Listener, point: Vec3, velocity: Vec3, speed_of_sound: f32) -> f32 {
    let way = listener.position - point;
    let distance = way.length();
    if distance == 0.0 {
        return 1.0;
    }
    // Nothing is faster than sound.
    let towards = |velocity: Vec3| (way.dot(velocity) / distance).min(speed_of_sound);
    let factor = (speed_of_sound - towards(listener.velocity)) / (speed_of_sound - towards(velocity));
    if factor.is_nan() { 1.0 } else { factor.clamp(0.5, 4.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stereo(point: Vec3) -> [f32; 2] {
        let levels = directions(Speakers::Stereo, &Listener::default(), point);
        [levels[0], levels[1]]
    }

    #[test]
    fn a_sound_in_the_east_comes_from_the_right_when_one_looks_north() {
        let close = |levels: [f32; 2], expected: [f32; 2]| {
            assert!(levels.iter().zip(expected).all(|(level, expected)| (level - expected).abs() < 1e-5), "{levels:?}");
        };
        close(stereo(Vec3::new(500.0, 0.0, 0.0)), [0.0, 1.0]);
        close(stereo(Vec3::new(-500.0, 0.0, 300.0)), [1.0, 0.0]);
        close(stereo(Vec3::new(0.0, 500.0, 0.0)), [0.5, 0.5]);
        close(stereo(Vec3::new(500.0, 500.0, 0.0)), [0.25, 0.75]);
        close(stereo(Vec3::ZERO), [0.5, 0.5]);
        // Half of the way to where a sound has one direction, much of it comes from the other side.
        close(stereo(Vec3::new(NEAR / 2.0, 0.0, 0.0)), [1.0 - FRAC_1_SQRT_2, FRAC_1_SQRT_2]);
    }

    /// What `F3DAudioCalculate` of `FAudio` 24.02 gives, whose authors measured the library of Windows. It is the same
    /// for 200,000 other places as well, up to 0.000003.
    #[test]
    #[expect(clippy::approx_constant, reason = "a measured volume is near a constant by chance")]
    fn more_loudspeakers_get_what_they_get_from_faudio() {
        let ahead = Vec3::new(300.0, 400.0, 50.0);
        let close = Vec3::new(-20.0, -10.0, 0.0);
        let left = Vec3::new(-900.0, -100.0, 0.0);
        let cases: [(Speakers, Vec3, &[f32]); 9] = [
            (Speakers::Quad, ahead, &[0.0903, 0.9097, 0.0, 0.0]),
            (Speakers::Quad, close, &[0.1828, 0.2391, 0.4495, 0.1286]),
            (Speakers::Quad, left, &[0.4296, 0.0, 0.5704, 0.0]),
            (Speakers::FivePointOne, ahead, &[0.0, 0.8193, 0.1807, 0.0, 0.0, 0.0]),
            (Speakers::FivePointOne, close, &[0.0722, 0.1827, 0.0722, 0.0, 0.4573, 0.2156]),
            (Speakers::FivePointOne, left, &[0.0, 0.0, 0.0, 0.0, 0.9648, 0.0352]),
            (Speakers::SevenPointOne, ahead, &[0.0, 0.8193, 0.1807, 0.0, 0.0, 0.0, 0.0, 0.0]),
            (Speakers::SevenPointOne, close, &[0.0516, 0.1621, 0.0516, 0.0, 0.3183, 0.0516, 0.2367, 0.1282]),
            (Speakers::SevenPointOne, left, &[0.0, 0.0, 0.0, 0.0, 0.1409, 0.0, 0.8591, 0.0]),
        ];
        for (speakers, point, expected) in cases {
            let levels = directions(speakers, &Listener::default(), point);
            for (level, expected) in levels[..speakers.count()].iter().zip(expected) {
                assert!((level - expected).abs() < 6e-5, "{speakers:?} at {point}: {levels:?}");
            }
        }
    }

    #[test]
    fn a_line_is_heard_from_its_nearest_point() {
        let listener = Listener::default();
        let heard = |start, end| Place::Line(start, end).heard_from(&listener);
        let (west, east) = (Vec3::new(-10.0, 5.0, 0.0), Vec3::new(30.0, 5.0, 0.0));
        assert_eq!(heard(west, east), Vec3::new(0.0, 5.0, 0.0));
        assert_eq!(heard(east, east * 2.0), east);
        assert_eq!(heard(east * 2.0, east), east);
        assert_eq!(heard(east, east), east);
    }

    #[test]
    fn what_comes_near_is_higher() {
        let listener = Listener::default();
        let at = Vec3::new(0.0, 100.0, 0.0);
        let factor = |velocity| doppler(&listener, at, velocity, 1000.0);
        assert_eq!(factor(Vec3::ZERO), 1.0);
        assert_eq!(factor(Vec3::new(0.0, -500.0, 0.0)), 2.0);
        assert_eq!(factor(Vec3::new(0.0, 1000.0, 0.0)), 0.5);
        assert_eq!(factor(Vec3::new(0.0, -5000.0, 0.0)), 4.0);
        assert_eq!(doppler(&listener, Vec3::ZERO, at, 1000.0), 1.0);
    }
}
