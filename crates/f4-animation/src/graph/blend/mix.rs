//! Poses that are mixed. Each can lack bones, so that one can move the arms while another one moves the legs.

use std::sync::Arc;

use glam::{Quat, Vec3, Vec4};

use crate::{
    animation::Layer,
    graph::feet::{self, Controls},
    pose::{Placement, Pose},
    reach::MovingPose,
    skeleton::Skeleton,
};

/// What a part of a graph plays at one moment.
#[derive(Clone, Debug)]
pub(in super::super) struct Output {
    /// How the whole character moves in this step, seen from where it was before.
    pub motion: Placement,
    pub pose: PartialPose,
    pub captured: Captured,
    /// What feet and hands do after everything has played.
    pub controls: Controls,
}

/// Poses that modifiers kept for others that come later in the same step.
#[derive(Clone, Debug, Default)]
pub(in super::super) struct Captured {
    /// For looking at something.
    pub look: Option<Arc<Pose>>,
    /// For pointing at something.
    pub direct: Option<Arc<Pose>>,
}

impl Captured {
    /// What comes from several things that play. The last one counts, whatever its weight.
    fn of<'a>(all: impl Iterator<Item = &'a Self>) -> Self {
        all.fold(Self::default(), |before, next| Self {
            look: next.look.clone().or(before.look),
            direct: next.direct.clone().or(before.direct),
        })
    }
}

/// A pose that can lack bones.
#[derive(Clone, Debug)]
pub(in super::super) struct PartialPose {
    /// All bones of the skeleton. What is here for those that are missing means nothing.
    pub bones: Vec<Placement>,
    /// How much of each bone there is when it is mixed with others. Those with 0 are missing.
    pub weights: Vec<f32>,
    /// How it goes over others.
    pub layer: Layer,
}

/// Something that is mixed with others.
#[derive(Debug)]
pub(super) struct Part<'a> {
    pub output: Output,
    pub weight: f32,
    /// How much its movement counts, compared with its pose.
    pub motion_weight: f32,
    /// How much of each bone counts. Those beyond its end do in full.
    pub mask: &'a [f32],
}

/// Placements that are added up, each with a weight.
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct Sum {
    translation: Vec3,
    rotation: Quat,
    scale: Vec3,
    weight: f32,
}

impl Sum {
    pub const NOTHING: Self =
        Self { translation: Vec3::ZERO, rotation: Quat::from_xyzw(0.0, 0.0, 0.0, 0.0), scale: Vec3::ZERO, weight: 0.0 };

    pub fn add(&mut self, place: &Placement, weight: f32) {
        // A rotation and its opposite are the same, so the nearer of the two is taken.
        let rotation = if place.rotation.dot(self.rotation) < 0.0 { -place.rotation } else { place.rotation };
        self.translation += place.translation * weight;
        self.rotation += rotation * weight;
        self.scale += place.scale * weight;
        self.weight += weight;
    }

    /// The mean of everything that was added. There is none without a weight.
    pub fn mean(&self) -> Option<Placement> {
        let is_something = self.weight > 0.0;
        is_something.then(|| Placement {
            translation: self.translation / self.weight,
            // Only opposite rotations can cancel out. However small the weights are, all others count.
            rotation: Vec4::from(self.rotation).try_normalize().map_or(Quat::IDENTITY, Quat::from_vec4),
            scale: self.scale / self.weight,
        })
    }

    /// The mean for the movement of the whole character, which stands still if there is hardly any weight.
    fn motion(&self) -> Placement {
        let Some(mean) = self.mean().filter(|_| self.weight >= LEAST_WEIGHT) else { return Placement::IDENTITY };
        // The rotation is lost a little earlier, as in the original.
        let is_turned = self.rotation.length_squared() >= f32::EPSILON;
        Placement { rotation: if is_turned { mean.rotation } else { Quat::IDENTITY }, ..mean }
    }
}

/// Weights that are this small count as none.
const LEAST_WEIGHT: f32 = f32::EPSILON;

impl Output {
    /// A pose that the character stands still in.
    pub fn still(pose: PartialPose) -> Self {
        Self { motion: Placement::IDENTITY, pose, captured: Captured::default(), controls: Controls::default() }
    }

    /// The pose, ready for single bones to be moved. Bones that are missing are at rest.
    pub fn moving<'a>(&self, skeleton: &'a Skeleton) -> MovingPose<'a> {
        let mut pose = self.pose.clone();
        pose.fill(&skeleton.rest_pose());
        MovingPose::new(skeleton, &Pose { bones: pose.bones })
    }

    /// Puts all bones where a pose has them. None is missing then.
    pub fn take_all(&mut self, pose: Pose) {
        self.pose.bones = pose.bones;
        self.pose.weights.fill(1.0);
    }

    /// Puts missing bones to rest. They count then, and all others in full.
    pub fn complete(&mut self, skeleton: &Skeleton) {
        self.pose.fill(&skeleton.rest_pose());
        self.pose.count_all();
    }

    /// This one turning into another one, of whose pose and movement there are the given parts.
    pub fn fade(self, other: &Self, part: f32, motion_part: f32) -> Self {
        let (one, two) = (self.pose, &other.pose);
        let mut sums = vec![Sum::NOTHING; one.bones.len()];
        one.add_to(&mut sums, 1.0 - part, &[]);
        two.add_to(&mut sums, part, &[]);
        let layer = if one.layer == two.layer { one.layer } else { Layer::Replaces };
        let mut motion = Sum::NOTHING;
        motion.add(&self.motion, 1.0 - motion_part);
        motion.add(&other.motion, motion_part);
        let captured = Captured::of([&self.captured, &other.captured].into_iter());
        let controls = [feet::Part(&self.controls, 1.0 - part), feet::Part(&other.controls, part)];
        let controls = Controls::mix(controls.into_iter(), false);
        Self { motion: motion.motion(), pose: PartialPose::mean_of(&sums, layer), captured, controls }
    }

    /// The mean of several, by their weights. What is to be added to others goes over the result.
    ///
    /// Bones that nothing moves are as in `rest`. They still count as missing unless it `has_all_bones`.
    pub(super) fn blend(parts: Vec<Part>, rest: &Pose, has_all_bones: bool) -> Self {
        let parts = match <[Part; 1]>::try_from(parts) {
            Ok([only]) => return only.alone(rest, has_all_bones),
            Err(parts) => parts,
        };
        let is_added = |part: &Part| part.output.pose.layer != Layer::Replaces;
        let are_all_added = !parts.is_empty() && parts.iter().all(is_added);
        let layer = if are_all_added { common_layer(&parts) } else { Layer::Replaces };
        let counts = |part: &Part| part.weight > LEAST_WEIGHT;
        let (added, mut replacing): (Vec<_>, Vec<_>) =
            parts.into_iter().filter(|part| counts(part) || !is_added(part)).partition(is_added);

        // Graphs have parts that play only to capture a pose, with next to no weight.
        let captured = Captured::of(replacing.iter().chain(&added).map(|part| &part.output.captured));
        let controls = Controls::of(replacing.iter().chain(&added), false);
        replacing.retain(counts);

        let mut motion = Sum::NOTHING;
        let mut pose = if are_all_added {
            PartialPose::unmoved(rest.bones.len())
        } else {
            let mut sums = vec![Sum::NOTHING; rest.bones.len()];
            for Part { output, weight, motion_weight, mask } in &replacing {
                output.pose.add_to(&mut sums, *weight, mask);
                motion.add(&output.motion, weight * motion_weight);
            }
            let mut pose = PartialPose::mean_of(&sums, Layer::Replaces);
            pose.fill(rest);
            if has_all_bones {
                pose.count_all();
            }
            pose
        };
        for Part { output, weight, mask, .. } in &added {
            let over = &output.pose;
            let weights: Vec<_> = over.masked(mask).map(|there_is| weight * there_is).collect();
            pose.put(over, over.layer, &weights);
        }
        Self { motion: motion.motion(), pose: PartialPose { layer, ..pose }, captured, controls }
    }

    /// Puts several over each other, the last one on top. Each bone is filled up from the top until there is all of it.
    pub(super) fn layers(parts: Vec<Part>, count: usize) -> Self {
        let parts = match <[Part; 1]>::try_from(parts) {
            Ok([only]) => return only.alone(&Pose::default(), false),
            Err(parts) => parts,
        };
        let motion = motion_of_layers(&parts);
        let active = parts.iter().rev().filter(|part| part.weight > 0.0);
        let captured = Captured::of(active.clone().map(|part| &part.output.captured));
        let controls = Controls::of(active, true);
        let mut sums = vec![Sum::NOTHING; count];
        let mut added = PartialPose::unmoved(count);
        // How much room there still is in each bone, for what replaces others and for what is added to them.
        let (mut room, mut added_room) = (vec![1.0_f32; count], vec![1.0_f32; count]);
        let mut replaces = false;
        for Part { output, weight, mask, .. } in parts.iter().rev().filter(|part| part.weight > 0.0) {
            let pose = &output.pose;
            let is_added = pose.layer != Layer::Replaces;
            let room = if is_added { &mut added_room } else { &mut room };
            let weights: Vec<f32> = pose
                .masked(mask)
                .zip(room.iter_mut())
                .map(|(there_is, room)| {
                    let taken = room.min(weight * there_is);
                    *room -= taken;
                    taken
                })
                .collect();
            if !weights.iter().any(|weight| *weight > 0.0) {
                continue;
            }
            if is_added {
                added.put(pose, pose.layer, &weights);
                added.layer = pose.layer;
            } else {
                replaces = true;
                for ((sum, bone), weight) in sums.iter_mut().zip(&pose.bones).zip(weights) {
                    sum.add(bone, weight);
                }
            }
        }
        if !replaces && added.layer != Layer::Replaces {
            return Self { motion, pose: added, captured, controls };
        }
        let mut pose = PartialPose::mean_of(&sums, Layer::Replaces);
        if added.layer != Layer::Replaces {
            pose.put(&added, added.layer, &added.weights);
        }
        Self { motion, pose, captured, controls }
    }

    /// Takes the bones of a mask from another one. Their sizes stay.
    pub fn take_bones(&mut self, from: &PartialPose, mask: &[f32]) {
        let wanted = mask.iter().zip(&from.weights).map(|(wanted, there_is)| *wanted != 0.0 && *there_is != 0.0);
        let bones = self.pose.bones.iter_mut().zip(&mut self.pose.weights);
        for (((bone, weight), other), is_wanted) in bones.zip(&from.bones).zip(wanted) {
            if is_wanted {
                (bone.translation, bone.rotation, *weight) = (other.translation, other.rotation, 1.0);
            }
        }
    }
}

impl Controls {
    /// What comes from several things that play, by their weights.
    fn of<'a, 'b: 'a>(parts: impl Iterator<Item = &'a Part<'b>> + Clone, fills_up: bool) -> Self {
        let total: f32 = parts.clone().map(|part| part.weight).sum();
        let parts = parts.map(|part| feet::Part(&part.output.controls, part.weight));
        Self::mix(parts, fills_up).scaled(if total == 0.0 { 1.0 } else { total.recip() })
    }
}

/// How the character moves if several things play over each other.
fn motion_of_layers(parts: &[Part]) -> Placement {
    let mut motion = Sum::NOTHING;
    let (mut room, mut added_room) = (1.0_f32, 1.0_f32);
    for Part { output, weight, motion_weight, .. } in parts.iter().rev().filter(|part| part.weight > 0.0) {
        if room <= 0.0 {
            break;
        }
        let room = if output.pose.layer == Layer::Replaces { &mut room } else { &mut added_room };
        let taken = room.min(weight * motion_weight);
        *room -= taken;
        motion.add(&output.motion, taken);
    }
    motion.motion()
}

/// How something goes over others that was made of several which are added. Two ways of adding do not mix.
fn common_layer(parts: &[Part]) -> Layer {
    let mut layers = parts.iter().map(|part| part.output.pose.layer);
    let first = layers.next().unwrap_or(Layer::Replaces);
    if layers.all(|layer| layer == first) { first } else { Layer::Replaces }
}

impl Part<'_> {
    /// What comes out if nothing else plays. Then its own weight does not matter.
    fn alone(self, rest: &Pose, has_all_bones: bool) -> Output {
        let Self { mut output, motion_weight, mask, .. } = self;
        if motion_weight == 0.0 {
            output.motion = Placement::IDENTITY;
        }
        output.pose.weights = output.pose.masked(mask).collect();
        if has_all_bones {
            if output.pose.layer == Layer::Replaces {
                output.pose.fill(rest);
            } else {
                output.pose.fill(&Pose { bones: vec![Placement::IDENTITY; rest.bones.len()] });
            }
            output.pose.count_all();
        }
        output
    }
}

impl PartialPose {
    /// A pose with all bones.
    pub fn whole(pose: Pose, layer: Layer) -> Self {
        Self { weights: vec![1.0; pose.bones.len()], bones: pose.bones, layer }
    }

    /// A pose without any.
    pub fn missing(count: usize) -> Self {
        Self { bones: vec![Placement::IDENTITY; count], weights: vec![0.0; count], layer: Layer::Replaces }
    }

    /// What changes nothing if it is added to others.
    fn unmoved(count: usize) -> Self {
        Self::whole(Pose { bones: vec![Placement::IDENTITY; count] }, Layer::Replaces)
    }

    fn mean_of(sums: &[Sum], layer: Layer) -> Self {
        Self {
            bones: sums.iter().map(|sum| sum.mean().unwrap_or_default()).collect(),
            weights: sums.iter().map(|sum| sum.weight).collect(),
            layer,
        }
    }

    /// How much of each bone there is under a mask.
    fn masked(&self, mask: &[f32]) -> impl Iterator<Item = f32> {
        let mask = mask.iter().copied().chain(std::iter::repeat(1.0));
        self.weights.iter().zip(mask).map(|(weight, mask)| weight * mask)
    }

    fn add_to(&self, sums: &mut [Sum], weight: f32, mask: &[f32]) {
        for ((sum, bone), there_is) in sums.iter_mut().zip(&self.bones).zip(self.masked(mask)) {
            sum.add(bone, weight * there_is);
        }
    }

    /// Puts another pose over this one.
    fn put(&mut self, other: &Self, layer: Layer, weights: &[f32]) {
        for ((bone, other), &weight) in self.bones.iter_mut().zip(&other.bones).zip(weights) {
            *bone = layer.apply(bone, other, weight);
        }
    }

    /// Puts missing bones where another pose has them. They still count as missing.
    pub fn fill(&mut self, rest: &Pose) {
        for ((bone, weight), rest) in self.bones.iter_mut().zip(&self.weights).zip(&rest.bones) {
            if *weight == 0.0 {
                *bone = *rest;
            }
        }
    }

    /// Lets all bones count in full if one is missing.
    fn count_all(&mut self) {
        if self.weights.contains(&0.0) {
            self.weights.fill(1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use super::*;

    fn at(x: f32) -> Placement {
        Placement { translation: Vec3::new(x, 0.0, 0.0), ..Placement::IDENTITY }
    }

    /// Something with its bones at the places, which moves the character by 1.
    fn output(places: &[f32], weights: &[f32], layer: Layer) -> Output {
        let bones = places.iter().map(|&x| at(x)).collect();
        Output { motion: at(1.0), ..Output::still(PartialPose { bones, weights: weights.to_vec(), layer }) }
    }

    fn part(output: Output, weight: f32, mask: &[f32]) -> Part<'_> {
        Part { output, weight, motion_weight: 1.0, mask }
    }

    fn places(output: &Output) -> Vec<f32> {
        output.pose.bones.iter().map(|bone| bone.translation.x).collect()
    }

    fn rest() -> Pose {
        Pose { bones: vec![at(-1.0); 3] }
    }

    #[test]
    fn rotations_are_added_on_the_nearer_side() {
        let turn = Quat::from_rotation_z(FRAC_PI_2);
        let mut sum = Sum::NOTHING;
        sum.add(&Placement { rotation: turn, ..at(2.0) }, 1.0);
        sum.add(&Placement { rotation: -turn, ..at(6.0) }, 3.0);
        let mean = sum.mean().unwrap();
        assert_eq!((mean.translation.x, mean.scale), (5.0, Vec3::ONE));
        assert!(mean.rotation.abs_diff_eq(turn, 1e-6));
        assert_eq!(Sum::NOTHING.mean(), None);
        // However little there is of something, it is all that there is.
        let mut little = Sum::NOTHING;
        little.add(&Placement { rotation: turn, ..at(2.0) }, 1e-6);
        assert!(little.mean().unwrap().rotation.abs_diff_eq(turn, 1e-6));
    }

    #[test]
    fn only_bones_that_are_there_are_mixed() {
        let one = output(&[2.0, 2.0, 2.0], &[1.0, 1.0, 0.0], Layer::Replaces);
        let two = output(&[6.0, 6.0, 6.0], &[1.0, 0.0, 0.0], Layer::Replaces);
        let mixed = Output::blend(vec![part(one, 0.25, &[]), part(two, 0.75, &[])], &rest(), false);
        assert_eq!(places(&mixed), [5.0, 2.0, -1.0]);
        assert_eq!(mixed.pose.weights, [1.0, 0.25, 0.0]);
        assert_eq!(mixed.motion, at(1.0));
    }

    #[test]
    fn masks_leave_out_bones() {
        let one = || output(&[2.0; 3], &[1.0; 3], Layer::Replaces);
        let two = || output(&[6.0; 3], &[1.0; 3], Layer::Replaces);
        // The third bone is beyond the end of the mask.
        let mixed = Output::blend(vec![part(one(), 0.5, &[1.0, 0.0]), part(two(), 0.5, &[])], &rest(), false);
        assert_eq!(places(&mixed), [4.0, 6.0, 4.0]);
        let alone = Output::blend(vec![part(one(), 0.5, &[0.5, 0.0])], &rest(), false);
        assert_eq!(alone.pose.weights, [0.5, 0.0, 1.0]);
        let filled = Output::blend(vec![part(one(), 0.5, &[0.5, 0.0])], &rest(), true);
        assert_eq!((places(&filled), filled.pose.weights), (vec![2.0, -1.0, 2.0], vec![1.0; 3]));
    }

    #[test]
    fn a_child_without_movement_keeps_the_character_in_place() {
        let still = Part { motion_weight: 0.0, ..part(output(&[2.0], &[1.0], Layer::Replaces), 1.0, &[]) };
        assert_eq!(Output::blend(vec![still], &rest(), false).motion, Placement::IDENTITY);
    }

    #[test]
    fn what_is_added_goes_over_the_mean() {
        let base = || part(output(&[2.0, 2.0, 2.0], &[1.0; 3], Layer::Replaces), 1.0, &[]);
        let added = || part(output(&[4.0, 4.0, 4.0], &[1.0, 1.0, 0.0], Layer::AddsToBone), 0.5, &[]);
        let mixed = Output::blend(vec![added(), base()], &rest(), false);
        assert_eq!((places(&mixed), mixed.pose.layer), (vec![4.0, 4.0, 2.0], Layer::Replaces));
        // Several that are added make one that is added.
        let both = Output::blend(vec![added(), added()], &rest(), false);
        assert_eq!((places(&both), both.pose.layer), (vec![4.0, 4.0, 0.0], Layer::AddsToBone));
        assert_eq!((both.pose.weights.as_slice(), both.motion), (&[1.0; 3][..], Placement::IDENTITY));
    }

    #[test]
    fn nothing_that_plays_is_the_pose_at_rest() {
        let none = Output::blend(Vec::new(), &rest(), false);
        assert_eq!((places(&none), none.pose.weights), (vec![-1.0; 3], vec![0.0; 3]));
    }

    #[test]
    fn layers_are_filled_up_from_the_top() {
        let low = || part(output(&[2.0; 3], &[1.0; 3], Layer::Replaces), 1.0, &[]);
        let high = |mask| part(output(&[6.0; 3], &[1.0; 3], Layer::Replaces), 0.75, mask);
        let mixed = Output::layers(vec![low(), high(&[1.0, 0.0])], 3);
        assert_eq!(places(&mixed), [5.0, 2.0, 5.0]);
        let added = part(output(&[1.0; 3], &[1.0; 3], Layer::AddsToBone), 1.0, &[]);
        assert_eq!(places(&Output::layers(vec![low(), added], 3)), [3.0; 3]);
    }

    #[test]
    fn the_top_layer_moves_the_character_first() {
        let layer = |way: f32, weight| {
            let output = output(&[0.0], &[1.0], Layer::Replaces);
            part(Output { motion: at(way), ..output }, weight, &[])
        };
        // What the top leaves is a quarter.
        assert_eq!(Output::layers(vec![layer(2.0, 1.0), layer(6.0, 0.75)], 1).motion, at(5.0));
        assert_eq!(Output::layers(vec![layer(2.0, 1.0), layer(6.0, 1.0)], 1).motion, at(6.0));
    }

    #[test]
    fn a_fade_keeps_bones_that_only_one_side_has() {
        let from = output(&[2.0, 2.0], &[1.0, 1.0], Layer::Replaces);
        let to = output(&[6.0, 6.0], &[1.0, 0.0], Layer::Replaces);
        let half = from.fade(&to, 0.5, 1.0);
        assert_eq!((places(&half), half.pose.weights), (vec![4.0, 2.0], vec![1.0, 0.5]));
    }

    #[test]
    fn bones_of_a_mask_are_taken_without_their_size() {
        let mut body = output(&[1.0, 1.0, 1.0], &[1.0, 0.0, 1.0], Layer::Replaces);
        let mut arm = output(&[3.0, 3.0, 3.0], &[1.0, 1.0, 0.0], Layer::Replaces).pose;
        arm.bones[0].scale = Vec3::splat(2.0);
        body.take_bones(&arm, &[1.0, 1.0, 1.0]);
        assert_eq!(places(&body), [3.0, 3.0, 1.0]);
        assert_eq!((body.pose.bones[0].scale, body.pose.weights), (Vec3::ONE, vec![1.0; 3]));
    }

    #[test]
    fn a_captured_pose_comes_through_with_hardly_any_weight() {
        let capturing = || {
            let mut output = output(&[2.0; 3], &[1.0; 3], Layer::Replaces);
            output.captured.direct = Some(Arc::new(rest()));
            output
        };
        let plain = || output(&[4.0; 3], &[1.0; 3], Layer::Replaces);
        let parts = || vec![part(plain(), 1.0, &[]), part(capturing(), 0.0, &[])];
        let mixed = Output::blend(parts(), &rest(), false);
        assert_eq!(places(&mixed), [4.0; 3]);
        assert!(mixed.captured.direct.is_some() && mixed.captured.look.is_none());
        // Layers without a weight are left out.
        assert!(Output::layers(parts(), 3).captured.direct.is_none());
        assert!(capturing().fade(&plain(), 1.0, 1.0).captured.direct.is_some());
    }

    #[test]
    fn of_several_captured_poses_the_last_one_counts() {
        let captured = |x: f32| {
            let pose = Arc::new(Pose { bones: vec![at(x)] });
            Captured { look: Some(Arc::clone(&pose)), direct: (x > 2.0).then_some(pose) }
        };
        let all = [captured(3.0), captured(1.0), Captured::default()];
        let Captured { look, direct } = Captured::of(all.iter());
        assert_eq!([look, direct].map(|pose| pose.unwrap().bones[0]), [at(1.0), at(3.0)]);
    }
}
