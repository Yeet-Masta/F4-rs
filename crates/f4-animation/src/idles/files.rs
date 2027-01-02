//! What idles lead to, out of the files that the editor wrote.
//!
//! [`Known`] answers what [`interactions`](super::interactions) asks about files. [`Course`] says where a clip leads
//! somebody and when its events come, as far as one can know it before a graph plays it.

use f4_core::{
    maths::rotation::{AngleOrder, to_angles},
    name::Name,
};
use glam::{EulerRot, Mat3, Quat, Vec3};

use super::interactions::Files;
use crate::library::{Clips, Events, Found, GraphId};

/// What the files in `AnimTextData` say about clips and events.
#[derive(Clone, Copy, Debug)]
pub struct Known<'a, E> {
    /// Which clip comes after which event.
    pub events: &'a Events,
    /// What the clips play.
    pub clips: &'a Clips,
    /// Whether there is a file with this path below `Meshes`. Its extension does not have to be that of the file.
    pub exists: E,
}

impl<E: Fn(&str) -> bool> Files for Known<'_, E> {
    fn clip_for(&self, behavior: Name, event: Name) -> Option<Name> {
        self.events.first_clip(behavior, event)
    }

    fn has_clip(&self, graph: GraphId, clip: Name, animation: Option<Name>) -> bool {
        self.clips.find(graph, clip, animation).is_some()
    }

    fn exists(&self, path: &str) -> bool {
        (self.exists)(path)
    }
}

/// Where a clip leads somebody of ordinary size. Times are in seconds after its start.
///
/// The clip's own speed does not count, as in the original: only a graph that plays it knows how fast that is.
#[derive(Clone, Copy, Debug)]
pub struct Course<'a>(pub Found<'a>);

impl Course<'_> {
    /// How long it takes. What the clip leaves out at the start is not part of it.
    pub fn duration(&self) -> f32 {
        (self.0.track.duration - self.0.clip.start).max(0.0)
    }

    /// Where somebody is after this time, and how they are turned, seen from where they begin.
    pub fn at(&self, time: f32) -> (Vec3, Quat) {
        let (start, start_turn) = self.sample(0.0);
        let (place, turn) = self.sample(time);
        (place - start, turn * start_turn.inverse())
    }

    /// Where somebody is at the end.
    pub fn end(&self) -> (Vec3, Quat) {
        self.at(self.duration())
    }

    /// When an event comes for the first time. Unlike the other times, this counts from the start of the animation, also if
    /// the clip leaves out a part of it. So it is in the original.
    pub fn event(&self, name: Name) -> Option<f32> {
        self.0.event(name)
    }

    /// When the left and the right foot touch the ground for the first time, as far as the animation says it (`SyncLeft`,
    /// `SyncRight`). Times count as for [`event`](Self::event).
    pub fn steps(&self) -> [Option<f32>; 2] {
        ["SyncLeft", "SyncRight"].map(|name| self.event(Name::new(name)))
    }

    /// Place and turn in the animation itself, with left and right changed if the clip does that.
    fn sample(&self, time: f32) -> (Vec3, Quat) {
        let Found { clip, track, .. } = self.0;
        let time = time + clip.start;
        let mut place = track.place(time);
        let mut angles = to_angles(AngleOrder::Zxy, &Mat3::from_quat(track.turn(time)));
        if clip.is_mirrored {
            place.x = -place.x;
            angles.y = -angles.y;
            angles.z = -angles.z;
        }
        (place, from_game_angles(angles))
    }
}

/// The original puts angles together in another order than it took them apart, with the one about the y axis the wrong way
/// around. That changes nothing for those who stand upright.
fn from_game_angles(angles: Vec3) -> Quat {
    Quat::from_euler(EulerRot::ZYX, -angles.z, angles.y, -angles.x)
}
