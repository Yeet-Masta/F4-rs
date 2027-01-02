//! What interpolators give at a time: places, numbers, colors, and whether something is on.

use f4_formats::nif::{Block, Link, Nif, animation::ValueInterpolator};
use glam::{Quat, Vec3};

use super::{
    keys::{Switches, Timeline, Track, Turns},
    path::Path,
};

/// Where something is, as far as that is known. The rest stays as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    /// Where it is.
    pub translation: Option<Vec3>,
    /// How it is turned.
    pub rotation: Option<Quat>,
    /// How large it is.
    pub scale: Option<f32>,
}

/// An interpolator with its keys.
///
/// It remembers what it gave for the last time, and gives that again for the same one.
#[derive(Clone, Debug)]
pub enum Source {
    /// Each part of a place has its own keys.
    Pose {
        known: Known<Pose>,
        translation: Option<Track<Vec3>>,
        rotation: Option<Turns>,
        scale: Option<Track<f32>>,
    },
    /// Somewhere on a way.
    Path {
        known: Known<Pose>,
        path: Box<Path>,
    },
    Number {
        known: Known<Option<f32>>,
        track: Option<Track<f32>>,
    },
    Color {
        known: Known<Option<Vec3>>,
        track: Option<Track<Vec3>>,
    },
    Switch {
        known: Known<Option<bool>>,
        switches: Option<Switches>,
    },
    Timeline {
        known: Known<Option<bool>>,
        timeline: Option<Timeline>,
    },
}

/// What something gave at the last time that was asked for.
#[derive(Clone, Debug)]
pub struct Known<T> {
    value: T,
    time: Option<f32>,
}

impl<T: Copy> Known<T> {
    fn new(value: T) -> Self {
        Self { value, time: None }
    }

    /// The value, which `change` brings up to date if the time is another one.
    fn at(&mut self, time: Option<f32>, change: impl FnOnce(&mut T)) -> T {
        if time != self.time {
            change(&mut self.value);
            self.time = time;
        }
        self.value
    }
}

impl Source {
    /// The interpolator in a block, or nothing if it is none that has values of its own.
    pub fn new(mesh: &Nif, interpolator: Link) -> Option<Self> {
        Some(match mesh.get(interpolator)? {
            Block::NiTransformInterpolator(block) => {
                let pose = Pose {
                    translation: (block.translation.x != f32::MIN).then_some(block.translation),
                    rotation: (block.rotation.x != f32::MIN).then_some(block.rotation),
                    scale: (block.scale != f32::MIN).then_some(block.scale),
                };
                let keys = match mesh.get(block.keys) {
                    Some(Block::NiTransformData(keys)) => Some(&**keys),
                    _ => None,
                };
                Self::Pose {
                    known: Known::new(pose),
                    translation: keys.and_then(|keys| Track::new(&keys.translations)),
                    rotation: keys.and_then(|keys| Turns::new(&keys.rotations)),
                    scale: keys.and_then(|keys| Track::new(&keys.scales)),
                }
            }
            Block::NiPathInterpolator(block) => {
                let (Block::NiPosData(points), Block::NiFloatData(progress)) =
                    (mesh.get(block.path)?, mesh.get(block.progress)?)
                else {
                    return None;
                };
                Self::Path { known: Known::new(Pose::default()), path: Box::new(Path::new(block, points, progress)?) }
            }
            Block::NiFloatInterpolator(block) => {
                let track = match mesh.get(block.keys) {
                    Some(Block::NiFloatData(keys)) => Track::new(keys),
                    _ => None,
                };
                Self::Number { known: Known::new((block.value != f32::MIN).then_some(block.value)), track }
            }
            Block::NiPoint3Interpolator(block) => {
                let track = match mesh.get(block.keys) {
                    Some(Block::NiPosData(keys)) => Track::new(keys),
                    _ => None,
                };
                Self::Color { known: Known::new((block.value != Vec3::MIN).then_some(block.value)), track }
            }
            Block::NiBoolInterpolator(block) => {
                let switches = match mesh.get(block.keys) {
                    Some(Block::NiBoolData(keys)) => Switches::new(keys),
                    _ => None,
                };
                Self::Switch { known: known_switch(block), switches }
            }
            Block::NiBoolTimelineInterpolator(block) => {
                let timeline = match mesh.get(block.keys) {
                    Some(Block::NiBoolData(keys)) => Timeline::new(keys),
                    _ => None,
                };
                Self::Timeline { known: known_switch(block), timeline }
            }
            _ => return None,
        })
    }

    /// Something that stays where it is.
    pub fn still(pose: Pose) -> Self {
        Self::Pose { known: Known::new(pose), translation: None, rotation: None, scale: None }
    }

    /// A number that stays the same.
    pub fn constant(number: f32) -> Self {
        Self::Number { known: Known::new(Some(number)), track: None }
    }

    /// A color that stays the same.
    pub fn tinted(color: Vec3) -> Self {
        Self::Color { known: Known::new(Some(color)), track: None }
    }

    /// Something that stays on or off.
    pub fn always(is_on: bool) -> Self {
        Self::Switch { known: Known::new(Some(is_on)), switches: None }
    }

    /// Where something is. Without a time, this is what the first keys say.
    pub fn pose(&mut self, time: Option<f32>) -> Option<Pose> {
        match self {
            Self::Pose { known, translation, rotation, scale } => Some(known.at(time, |pose| {
                if let Some(track) = translation {
                    pose.translation = Some(track.at(time));
                }
                if let Some(turns) = rotation {
                    pose.rotation = Some(turns.at(time));
                }
                if let Some(track) = scale {
                    pose.scale = Some(track.at(time));
                }
            })),
            Self::Path { known, path } => Some(known.at(time, |pose| *pose = path.at(time))),
            _ => None,
        }
    }

    /// A number.
    pub fn number(&mut self, time: Option<f32>) -> Option<f32> {
        let Self::Number { known, track } = self else { return None };
        let value = known.at(time, |value| *value = track.as_mut().map(|track| track.at(time)).or(*value));
        // One file of the game has a key that is no number. It changes nothing.
        value.filter(|value| !value.is_nan())
    }

    /// A color.
    pub fn color(&mut self, time: Option<f32>) -> Option<Vec3> {
        let Self::Color { known, track } = self else { return None };
        known.at(time, |value| *value = track.as_mut().map(|track| track.at(time)).or(*value))
    }

    /// Whether something is on.
    pub fn switch(&mut self, time: Option<f32>) -> Option<bool> {
        match self {
            Self::Switch { known, switches } => {
                known.at(time, |value| *value = switches.as_mut().map(|switches| switches.at(time)).or(*value))
            }
            Self::Timeline { known, timeline } => {
                known.at(time, |value| *value = timeline.as_mut().map(|timeline| timeline.at(time)).or(*value))
            }
            _ => None,
        }
    }
}

fn known_switch(block: &ValueInterpolator<u8>) -> Known<Option<bool>> {
    const NO_VALUE: u8 = 2;
    Known::new((block.value != NO_VALUE).then_some(block.value != 0))
}
