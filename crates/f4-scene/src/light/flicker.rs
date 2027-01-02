//! Lamps that flicker like fire, or get brighter and darker evenly.

use std::{f32::consts::TAU, sync::LazyLock};

use f4_core::{maths::Transform, random::Random};
use f4_forms::light::Light;
use f4_render::light::Lamp;
use glam::Vec3;

/// How a kind of lamp changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Like fire, with random numbers.
    Flicker,
    /// Evenly, as a wave. Records have two kinds of this, which do the same.
    Pulse,
}

impl Change {
    /// How lamps of this kind change, or nothing if they shine evenly.
    pub fn of(light: &Light) -> Option<Self> {
        const FLICKERS: u32 = 8;
        const PULSES: u32 = 0x80 | 0x100;
        if light.flags & FLICKERS != 0 {
            Some(Self::Flicker)
        } else if light.flags & PULSES != 0 {
            Some(Self::Pulse)
        } else {
            None
        }
    }
}

/// How far a lamp is in its flicker: three angles that go around at different speeds. A new one begins at 0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flicker {
    /// In radians. Only the first one counts for lamps that pulse.
    pub angles: [f32; 3],
}

/// What is different about a lamp at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    /// A factor for its strength.
    pub strength: f32,
    /// How far it has moved from its place, as the node that it hangs on is turned and scaled.
    pub offset: Vec3,
}

impl Glow {
    /// The lamp at this moment. `place` is that of the node that it hangs on.
    #[must_use]
    pub fn on(&self, lamp: &Lamp, place: &Transform) -> Lamp {
        Lamp { position: place.point(self.offset), strength: self.strength * lamp.strength, ..*lamp }
    }
}

impl Flicker {
    /// Goes on by so many seconds, and says what the lamp is like then. Lamps that flicker use up three random numbers.
    pub fn update(&mut self, change: Change, light: &Light, seconds: f32, random: &mut Random) -> Glow {
        let step = seconds * light.flicker_rate;
        match change {
            Change::Flicker => {
                const SPEEDS: [[f32; 2]; 3] = [[1.1, 13.1], [1.2, 13.2], [1.3, 19.3]];
                for (angle, [slowest, fastest]) in self.angles.iter_mut().zip(SPEEDS) {
                    *angle = turned(*angle, random.between(slowest, fastest) * step);
                }
                self.flickering(light)
            }
            Change::Pulse => {
                self.angles[0] = turned(self.angles[0], step);
                self.pulsing(light)
            }
        }
    }

    fn flickering(&self, light: &Light) -> Glow {
        let [first, second, third] = [self.angles[0] + 1.7, self.angles[1] + 0.5, self.angles[2] + 0.3];
        let waves = Vec3::new(sine(first), sine(second), sine(third));
        let reach = light.flicker_movement;
        let way = reach * waves.x * waves.y * 0.5;
        let way = if way + reach > 0.0 { way } else { 0.0 };

        // Each of them goes from 0 to 1.
        let [one, other] = [second * 1.3, first * 1.1].map(|angle| (sine(angle) + 1.0) * 0.5);
        let wave = one * other * 0.333_333_3 + sine(third * 3.0) * 0.2;
        Glow { strength: dimmed(light, wave.clamp(-1.0, 1.0)), offset: waves * way }
    }

    fn pulsing(&self, light: &Light) -> Glow {
        let [sine, cosine] = [sine(self.angles[0]), cosine(self.angles[0])];
        let offset = Vec3::new(cosine, sine, sine * cosine) * light.flicker_movement;
        Glow { strength: dimmed(light, cosine), offset }
    }
}

/// The factor for the strength of a lamp, with a wave from -1 to 1. At 1 it has its full strength.
fn dimmed(light: &Light, wave: f32) -> f32 {
    let half = light.flicker_strength * 0.5;
    half * wave + (1.0 - half)
}

/// An angle after a turn. If it is more than a full turn then, one is taken off. More than one can come after a long
/// frame, and stays.
fn turned(angle: f32, by: f32) -> f32 {
    let angle = angle + by;
    if angle > TAU { angle - TAU } else { angle }
}

/// How many sines and cosines the original has for a full turn.
const STEPS: usize = 512;

fn sine(angle: f32) -> f32 {
    static SINES: LazyLock<[f32; STEPS]> = LazyLock::new(|| angles().map(f32::sin));
    SINES[step(angle)]
}

fn cosine(angle: f32) -> f32 {
    static COSINES: LazyLock<[f32; STEPS]> = LazyLock::new(|| angles().map(f32::cos));
    COSINES[step(angle)]
}

/// The angles of the table. The original adds them up, which is not the same as multiplying them.
fn angles() -> [f32; STEPS] {
    let mut angles = [0.0; STEPS];
    for index in 1..STEPS {
        angles[index] = angles[index - 1] + TAU / STEPS as f32;
    }
    angles
}

/// The place in the table of the angle just below this one.
fn step(angle: f32) -> usize {
    (STEPS as f32 / TAU * angle) as i32 as usize % STEPS
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use glam::Mat3;

    use super::*;

    fn light(flags: u32) -> Light {
        Light { flags, flicker_rate: 0.5, flicker_strength: 0.8, flicker_movement: 3.0, ..Light::default() }
    }

    #[test]
    fn the_record_says_how_lamps_change() {
        for (flags, expected) in [
            (1, None),
            (8, Some(Change::Flicker)),
            (0x80, Some(Change::Pulse)),
            (0x100, Some(Change::Pulse)),
            (0x88, Some(Change::Flicker)),
        ] {
            assert_eq!(Change::of(&light(flags)), expected, "{flags:#x}");
        }
    }

    #[test]
    fn pulses_go_from_bright_to_dark() {
        let mut flicker = Flicker::default();
        let mut at = |seconds| flicker.update(Change::Pulse, &light(0x80), seconds, &mut Random::new(1));
        assert_eq!(at(0.0), Glow { strength: 1.0, offset: Vec3::new(3.0, 0.0, 0.0) });
        // At half the speed, this is half a turn and a bit more, so that it is not just before the step.
        let Glow { strength, offset } = at(2.0 * PI + 0.001);
        assert!((strength - 0.2).abs() < 1e-5, "{strength}");
        // The angles of the table are a little off by then, as they are added up.
        assert!(offset.abs_diff_eq(Vec3::new(-3.0, 0.0, 0.0), 1e-4), "{offset}");
    }

    #[test]
    fn flickering_lamps_stay_near_their_place() {
        let random = &mut Random::new(7);
        let mut flicker = Flicker::default();
        let glows: Vec<_> = (0..1000).map(|_| flicker.update(Change::Flicker, &light(8), 1.0 / 30.0, random)).collect();
        assert!(glows.iter().all(|glow| (0.2..=1.0).contains(&glow.strength) && glow.offset.length() <= 3.0));
        let brightest = glows.iter().map(|glow| glow.strength).fold(0.0, f32::max);
        let darkest = glows.iter().map(|glow| glow.strength).fold(1.0, f32::min);
        assert!(brightest > 0.7 && darkest < 0.6, "{darkest} {brightest}");
    }

    #[test]
    fn lamps_move_with_their_node() {
        let place = Transform { rotation: Mat3::from_rotation_z(FRAC_PI_2), translation: Vec3::Z, scale: 2.0 };
        let lamp = Lamp { strength: 3.0, position: Vec3::Z, ..Lamp::default() };
        let lamp = Glow { strength: 0.5, offset: Vec3::X }.on(&lamp, &place);
        assert_eq!(lamp.strength, 1.5);
        assert!(lamp.position.abs_diff_eq(Vec3::new(0.0, 2.0, 1.0), 1e-6));
    }
}
