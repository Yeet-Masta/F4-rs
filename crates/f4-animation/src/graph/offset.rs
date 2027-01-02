//! A shift of bones that an animation gives, such as for the body of somebody who is thin or heavy.
//!
//! The animation does not play. A variable says where in it the shift is.

use super::{
    Graph,
    blend::Output,
    family::Source,
    node::Kind,
    running::{NodeId, State},
    variables::limit,
};
use crate::{
    animation::{Animation, Layer},
    pose::Placement,
};

/// The state of something that is shifted.
#[derive(Clone, Debug)]
pub(super) struct OffsetState {
    /// Where between the ends of its range the shift is.
    pub place: f32,
    /// How far along the animation the shift was taken from, and from which of its frames.
    part: f32,
    frame: Option<usize>,
    /// How much each bone is shifted, for those that are.
    shifts: Vec<(usize, Placement)>,
}

impl OffsetState {
    pub fn new(place: f32) -> Self {
        Self { place, part: 0.0, frame: None, shifts: Vec::new() }
    }

    fn update(&mut self, range: [f32; 2], source: &Source) {
        let length = range[1] - range[0];
        let part = limit(if length > f32::EPSILON { self.place / length } else { 0.0 }, 0.0, 1.0);
        if self.frame.is_some() && (part - self.part).abs() <= f32::EPSILON {
            return;
        }
        self.part = part;
        let Some(animation) = source.animation.as_ref().filter(|animation| animation.layer() == Layer::AddsToBone)
        else {
            self.shifts.clear();
            return;
        };
        // The first frame is not a part of it.
        let frame = animation.duration() / animation.frames().saturating_sub(1) as f32;
        let time = (animation.duration() - frame) * part + frame;
        // The shift jumps from frame to frame, but it can be from anywhere between two.
        let frame = Some(animation.frame(time));
        if frame != self.frame {
            self.frame = frame;
            self.shifts = shifts(animation, time);
        }
    }

    /// Shifts what was played.
    pub fn apply(&self, output: &mut Output) {
        for (bone, shift) in &self.shifts {
            if let Some(place) = output.pose.bones.get_mut(*bone)
                && output.pose.weights[*bone] != 0.0
            {
                *place = *place * *shift;
            }
        }
    }
}

/// The bones that an animation shifts at a time.
fn shifts(animation: &Animation, time: f32) -> Vec<(usize, Placement)> {
    let bones = animation.bones().iter().zip(animation.tracks(time));
    bones.filter_map(|(bone, shift)| Some(((*bone)?, shift))).filter(|(_, shift)| !is_nothing(shift)).collect()
}

/// Whether a shift is so small that it does not count.
fn is_nothing(shift: &Placement) -> bool {
    const SMALL: f32 = 1e-3;
    let Placement { translation, rotation, scale } = Placement::IDENTITY;
    shift.translation.abs_diff_eq(translation, SMALL)
        && shift.rotation.abs_diff_eq(rotation, SMALL)
        && shift.scale.abs_diff_eq(scale, SMALL)
}

impl Graph {
    pub(super) fn update_offset(&mut self, node: NodeId) {
        let Some(home) = self.home(node) else { return };
        if let Some(Kind::Offset { clip: Some(clip), range, .. }) = home.kind()
            && let Some((_, source)) = home.beside(*clip).clip()
            && let Some(State::Offset(state)) = self.nodes.get_mut(node).map(|running| &mut running.state)
        {
            state.update(*range, source);
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::{Quat, Vec3};

    use super::*;
    use crate::{graph::blend::PartialPose, pose::Pose};

    #[test]
    fn only_bones_that_are_there_are_shifted() {
        let turned = Placement { rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), ..Placement::IDENTITY };
        let pose = PartialPose {
            weights: vec![1.0, 0.0],
            ..PartialPose::whole(Pose { bones: vec![turned; 2] }, Layer::Replaces)
        };
        let mut output = Output::still(pose);
        let shift = Placement { translation: Vec3::X, scale: Vec3::splat(2.0), ..Placement::IDENTITY };
        let state = OffsetState { shifts: vec![(0, shift), (1, shift), (9, shift)], ..OffsetState::new(0.0) };
        state.apply(&mut output);
        // It is a shift in the space of the bone.
        assert!(output.pose.bones[0].translation.abs_diff_eq(Vec3::Y, 1e-6), "{output:?}");
        assert_eq!(output.pose.bones[0].scale, Vec3::splat(2.0));
        assert_eq!(output.pose.bones[1], turned);
    }

    #[test]
    fn a_little_does_not_count() {
        let shift = |x: f32| Placement { translation: Vec3::X * x, ..Placement::IDENTITY };
        assert!(is_nothing(&shift(5e-4)));
        assert!(!is_nothing(&shift(2e-3)));
        assert!(!is_nothing(&Placement { scale: Vec3::splat(1.1), ..Placement::IDENTITY }));
    }
}
