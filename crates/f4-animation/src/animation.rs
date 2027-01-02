//! Animations: how each bone moves over time.
//!
//! An animation has tracks, each of which moves a bone. Two kinds of compression are in use: curves through few points
//! for nearly all animations, and frames without loss for some of weapons in the first person.

pub mod packed;

mod lossless;
mod spline;

use f4_formats::{Result, hkx::Object};

use self::{lossless::Lossless, spline::Spline};
use crate::{
    members::Members,
    motion::Motion,
    pose::{Placement, Pose},
    skeleton::Skeleton,
};

/// An animation and the bones that it moves.
#[derive(Clone, Debug)]
pub struct Animation {
    duration: f32,
    /// How many moments were stored, at even distances. At least one.
    frames: usize,
    layer: Layer,
    motion: Option<Motion>,
    /// Which bone each track moves.
    bones: Box<[Option<usize>]>,
    /// Which of the skeleton's slots each track of numbers changes.
    slots: Box<[Option<usize>]>,
    tracks: Tracks,
}

/// How a pose goes over another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// In the place of it.
    Replaces,
    /// Added to each bone, in the space of the bone itself. Most of these are for the first person.
    AddsToBone,
    /// Added to each bone, in the space of its parent. Few animations still use this older way.
    AddsToParent,
}

/// What an animation has stored.
#[derive(Clone, Debug)]
enum Tracks {
    Spline(Spline),
    Lossless(Lossless),
}

/// A time as a place between two stored frames.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Moment {
    /// The frame before it.
    frame: usize,
    /// How far it is to the next one, from 0 to 1.
    part: f32,
}

impl Layer {
    /// What becomes of a bone if `other` is put over it.
    #[must_use]
    pub fn apply(self, bone: &Placement, other: &Placement, weight: f32) -> Placement {
        let goal = match self {
            Self::Replaces => *other,
            Self::AddsToBone => *bone * *other,
            Self::AddsToParent => *other * *bone,
        };
        bone.blend(&goal, weight)
    }
}

impl Moment {
    /// The moment at a time. After the end, and also before the start, it is the last one.
    fn new(time: f32, duration: f32, frames: usize) -> Self {
        let last = frames - 1;
        let position = if duration > 0.0 { time / duration * last as f32 } else { 0.0 };
        if last == 0 {
            Self { frame: 0, part: 0.0 }
        } else if position >= 0.0 && position < last as f32 {
            Self { frame: position as usize, part: position.fract() }
        } else {
            Self { frame: last - 1, part: 1.0 }
        }
    }
}

impl Animation {
    /// Reads a `hkaAnimationBinding` with its animation.
    ///
    /// # Errors
    ///
    /// If the animation has another kind of compression than the game's files, or is broken. What is read without an
    /// error can be sampled at any time.
    pub fn read(binding: Object) -> Result<Self> {
        let binding = Members(binding);
        let object = binding.object("animation")?.ok_or_else(|| binding.invalid("a binding without an animation"))?;
        let members = Members(object);
        let frames = members.count("numFrames")?;
        if frames == 0 {
            return Err(members.invalid("an animation without a frame"));
        }
        let counts = Counts {
            frames,
            transforms: members.count("numberOfTransformTracks")?,
            numbers: members.count("numberOfFloatTracks")?,
        };
        let tracks = match object.class_name() {
            "hkaSplineCompressedAnimation" => Tracks::Spline(Spline::read(members, counts)?),
            "hkaLosslessCompressedAnimation" => Tracks::Lossless(Lossless::read(members, counts)?),
            class => return Err(members.invalid(format!("animations of class {class} are not supported"))),
        };
        Ok(Self {
            duration: members.real("duration")?,
            frames,
            layer: match binding.integer("blendHint")? {
                0 => Layer::Replaces,
                1 => Layer::AddsToParent,
                2 => Layer::AddsToBone,
                hint => return Err(binding.invalid(format!("there is no way {hint} to put an animation over another"))),
            },
            motion: members.object("extractedMotion")?.map(Motion::read).transpose()?,
            bones: targets(binding, "transformTrackToBoneIndices", counts.transforms)?,
            slots: targets(binding, "floatTrackToFloatSlotIndices", counts.numbers)?,
            tracks,
        })
    }

    /// How long it takes, in seconds.
    pub fn duration(&self) -> f32 {
        self.duration
    }

    /// How many moments were stored, at even distances from the start to the end.
    pub(crate) fn frames(&self) -> usize {
        self.frames
    }

    /// The last stored moment that is not after a time.
    pub(crate) fn frame(&self, time: f32) -> usize {
        Moment::new(time, self.duration, self.frames).frame
    }

    /// How its poses go over others.
    pub fn layer(&self) -> Layer {
        self.layer
    }

    /// How it moves the whole actor, if it does.
    pub fn motion(&self) -> Option<&Motion> {
        self.motion.as_ref()
    }

    /// Which bone of the skeleton each track moves. A track can be without one.
    pub fn bones(&self) -> &[Option<usize>] {
        &self.bones
    }

    /// The placement that each track has at a time, in the space of the parent of its bone.
    ///
    /// Any time after the end gives the last moment, **and so does any time before the start**, as in the original.
    pub fn tracks(&self, time: f32) -> Vec<Placement> {
        let moment = Moment::new(time, self.duration, self.frames);
        match &self.tracks {
            Tracks::Spline(spline) => spline.transforms(moment),
            Tracks::Lossless(lossless) => lossless.transforms(moment),
        }
    }

    /// The value that each track of numbers has at a time.
    pub fn numbers(&self, time: f32) -> Vec<f32> {
        let moment = Moment::new(time, self.duration, self.frames);
        match &self.tracks {
            Tracks::Spline(spline) => spline.numbers(moment),
            Tracks::Lossless(lossless) => lossless.numbers(moment),
        }
    }

    /// The pose of a skeleton at a time.
    ///
    /// Bones that the animation does not move are at rest. If it is to be [added](Self::layer) to another pose, it leaves
    /// them alone.
    pub fn pose(&self, time: f32, skeleton: &Skeleton) -> Pose {
        let mut pose = match self.layer {
            Layer::Replaces => skeleton.rest_pose(),
            Layer::AddsToBone | Layer::AddsToParent => {
                Pose { bones: vec![Placement::IDENTITY; skeleton.bones().len()] }
            }
        };
        put(&mut pose.bones, &self.bones, self.tracks(time));
        pose
    }

    /// The values of the skeleton's slots at a time. Those that the animation does not change are at rest.
    pub fn slots(&self, time: f32, skeleton: &Skeleton) -> Vec<f32> {
        let mut slots: Vec<_> = skeleton.slots.iter().map(|slot| slot.rest).collect();
        put(&mut slots, &self.slots, self.numbers(time));
        slots
    }
}

/// How much there is in an animation.
#[derive(Clone, Copy, Debug)]
struct Counts {
    /// Moments that were stored.
    frames: usize,
    /// Tracks that move bones.
    transforms: usize,
    /// Tracks of numbers.
    numbers: usize,
}

/// What each track changes. Without a list, each has the one with its own number.
fn targets(binding: Members, name: &str, tracks: usize) -> Result<Box<[Option<usize>]>> {
    let targets = binding.integers(name)?;
    if targets.is_empty() {
        Ok((0..tracks).map(Some).collect())
    } else if targets.len() == tracks {
        Ok(targets.into_iter().map(|target| usize::try_from(target).ok()).collect())
    } else {
        Err(binding.invalid(format!("{name} has {} entries for {tracks} tracks", targets.len())))
    }
}

/// Puts the value of each track where it belongs. Tracks for more than there is are left out.
fn put<T>(places: &mut [T], targets: &[Option<usize>], values: Vec<T>) {
    for (target, value) in targets.iter().zip(values) {
        if let Some(place) = target.and_then(|target| places.get_mut(target)) {
            *place = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Moment, put};

    #[test]
    fn moments_are_between_two_frames() {
        let at = |time| Moment::new(time, 2.0, 5);
        assert_eq!(at(0.0), Moment { frame: 0, part: 0.0 });
        assert_eq!(at(0.5), Moment { frame: 1, part: 0.0 });
        assert_eq!(at(1.75), Moment { frame: 3, part: 0.5 });
        for outside in [2.0, 100.0, -0.1, f32::INFINITY, f32::NAN] {
            assert_eq!(at(outside), Moment { frame: 3, part: 1.0 });
        }
    }

    #[test]
    fn one_frame_or_no_duration_has_only_a_start() {
        for time in [-1.0, 0.0, 1.0] {
            assert_eq!(Moment::new(time, 2.0, 1), Moment { frame: 0, part: 0.0 });
            assert_eq!(Moment::new(time, 0.0, 5), Moment { frame: 0, part: 0.0 });
        }
    }

    #[test]
    fn values_go_where_their_tracks_belong() {
        let mut places = [1, 2, 3];
        put(&mut places, &[Some(2), None, Some(7), Some(0)], vec![10, 20, 30, 40]);
        assert_eq!(places, [40, 2, 10]);
    }
}
