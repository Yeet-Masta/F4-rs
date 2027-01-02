//! What the tests of the modifiers share. That they act as in the original is shown by `f4-oracle`.

use f4_core::name::Name;

use super::*;
use crate::{
    animation::Layer,
    graph::blend::PartialPose,
    skeleton::{Bone, Skeleton},
};

/// A bone that hangs from another one, and where it is from there.
pub fn hanging(parent: Option<usize>, place: Vec3) -> Bone {
    let rest = Placement { translation: place, ..Placement::IDENTITY };
    Bone { name: Name::new("bone"), parent, rest, is_position_locked: false }
}

/// Four bones, each 1 above the last one.
pub fn spine() -> Skeleton {
    let bones = (0..4_usize).map(|index| hanging(index.checked_sub(1), if index == 0 { Vec3::ZERO } else { Vec3::Z }));
    Skeleton::of(bones.collect())
}

/// Somebody who stands still, with all bones at rest.
pub fn at_rest(skeleton: &Skeleton) -> Output {
    Output::still(PartialPose::whole(skeleton.rest_pose(), Layer::Replaces))
}

pub fn surroundings<'a>(skeleton: &'a Skeleton, around: &'a Around) -> Surroundings<'a> {
    Surroundings { skeleton, mirror: None, around, is_enabled: true, played: 0.0 }
}

/// Which way a bone looks that looked along y at rest.
pub fn looks(output: &Output, skeleton: &Skeleton, bone: usize) -> Vec3 {
    output.moving(skeleton).in_model(bone).rotation * Vec3::Y
}

#[test]
fn angles_to_the_left_and_up_are_positive() {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
    let is_about = |one: f32, other: f32| (one - other).abs() < 1e-6;
    assert!(is_about(heading_between(Vec3::Y, -Vec3::X), FRAC_PI_2));
    assert!(is_about(heading_between(Vec3::Y, Vec3::new(1.0, 1.0, 0.0)), -FRAC_PI_4));
    assert!(is_about(pitch_between(Vec3::Y, Vec3::new(0.0, 1.0, 1.0)), FRAC_PI_4));
    // Across the back it is the short way.
    let [left, right] = [-0.1, 0.1].map(|aside| Vec3::new(aside, -1.0, 0.0));
    assert!(is_about(heading_between(left, right), 2.0 * 0.1_f32.atan()));
}

#[test]
fn a_pose_is_captured_once() {
    let skeleton = spine();
    let wish = LocalEvent(1);
    let mut capture = Capture { wanted: Some(wish), is_at_start: false, is_for: CaptureFor::Direct, is_due: false };
    let mut modifier = BoneModifier::Capture(capture);
    assert!(!modifier.hear(LocalEvent(0)));
    assert!(modifier.hear(wish));
    let BoneModifier::Capture(heard) = modifier else { unreachable!("it was made above") };
    capture = heard;
    let mut output = at_rest(&skeleton);
    capture.modify(&mut output, &skeleton);
    assert!(output.captured.look.is_none());
    assert_eq!(*output.captured.direct.unwrap(), skeleton.rest_pose());
    let mut next = at_rest(&skeleton);
    capture.modify(&mut next, &skeleton);
    assert!(next.captured.direct.is_none());
}
