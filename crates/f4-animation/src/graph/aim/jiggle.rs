//! Bones that swing after the rest of the body, such as an arm that hangs loose.

use std::sync::Arc;

use f4_formats::Result;
use glam::{Quat, Vec3};

use super::{Surroundings, bone, bone_list, from_around};
use crate::{
    graph::{blend::Output, variables::Slot},
    members::Members,
    pose::{Placement, turned},
    reach::{Children, MovingPose, turn::shortest},
    skeleton::Skeleton,
};

/// Lets bones follow their places in the animation like weights on springs.
#[derive(Clone, Debug)]
pub(in super::super) struct Jiggle {
    groups: Box<[Group]>,
    /// Whether the bones swing only if they move within the model, and not if the whole character moves.
    is_in_model: bool,
    /// The bones of all groups, one group after the other.
    swinging: Vec<Swinging>,
    /// How much time passed since the bones were moved the last time.
    seconds: f32,
    /// Whether it still has to find out where the bones are.
    is_new: bool,
}

/// Bones that swing in the same way.
#[derive(Clone, Debug)]
struct Group {
    bones: Arc<[i16]>,
    mass: f32,
    stiffness: f32,
    damping: f32,
    /// How much longer or shorter the way from a bone to the next one can become, as a part of its length.
    most_longer: f32,
    most_shorter: f32,
    /// Whether all that hangs from a bone moves with it. If not, the next bones only turn and come along as far as they
    /// must.
    moves_children: bool,
    /// Whether the other bones that hang from the same parent turn with it.
    moves_siblings: bool,
    /// Whether the parent turns toward a bone, so that the skin between them fits.
    turns_parent: bool,
}

/// What a variable can be bound to in a [`Group`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Setting {
    Bones,
    Mass,
    Stiffness,
    Damping,
    MostLonger,
    MostShorter,
    MovesChildren,
    MovesSiblings,
    TurnsParent,
}

impl Setting {
    pub(super) fn find(path: &str) -> Option<Self> {
        match path {
            "boneIndices" => Some(Self::Bones),
            "mass" => Some(Self::Mass),
            "stiffness" => Some(Self::Stiffness),
            "damping" => Some(Self::Damping),
            "maxElongation" => Some(Self::MostLonger),
            "maxCompression" => Some(Self::MostShorter),
            "propagateToChildren" => Some(Self::MovesChildren),
            "affectSiblings" => Some(Self::MovesSiblings),
            "rotateBonesForSkinning" => Some(Self::TurnsParent),
            _ => None,
        }
    }
}

/// Where a bone is that swings, and how fast it moves.
#[derive(Clone, Copy, Debug, Default)]
struct Swinging {
    place: Vec3,
    speed: Vec3,
}

impl Swinging {
    /// Lets time pass for a weight on a spring that pulls toward a place.
    fn swing(&mut self, goal: Vec3, group: &Group, seconds: f32) {
        let Group { mass, stiffness, damping, .. } = *group;
        let pull = ((self.place - goal) * -stiffness + self.speed * -damping) * seconds
            - self.speed * (stiffness * (seconds * seconds));
        self.speed += pull * (1.0 / (mass + damping * seconds + stiffness * (seconds * seconds)));
        self.place += self.speed * seconds;
    }
}

impl Group {
    fn read(members: Members) -> Result<Self> {
        Ok(Self {
            bones: bone_list(members, "boneIndices")?,
            mass: members.real("mass")?,
            stiffness: members.real("stiffness")?,
            damping: members.real("damping")?,
            most_longer: members.real("maxElongation")?,
            most_shorter: members.real("maxCompression")?,
            moves_children: members.flag("propagateToChildren")?,
            moves_siblings: members.flag("affectSiblings")?,
            turns_parent: members.flag("rotateBonesForSkinning")?,
        })
    }

    /// The point in the direction of another one that is about as far away as it should be.
    fn keep_length(&self, length: f32, from: Vec3, to: Vec3) -> Vec3 {
        let way = to - from;
        let [least, most] = [length * (1.0 - self.most_shorter), length * (1.0 + self.most_longer)];
        from + way.normalize_or_zero() * way.length().max(least).min(most)
    }
}

/// A pose of a character that is somewhere in the world.
struct Body<'a> {
    world: Placement,
    pose: MovingPose<'a>,
}

impl Body<'_> {
    fn place(&mut self, bone: usize) -> Vec3 {
        self.world.translation + turned(self.world.rotation, self.pose.in_model(bone).translation)
    }

    fn set_place(&mut self, bone: usize, place: Vec3, children: Children) {
        let translation = from_around(&self.world, place);
        let moved = Placement { translation, ..self.pose.in_model(bone) };
        self.pose.set_in_model(bone, moved, children);
    }

    fn turn(&mut self, bone: usize, turn: Quat, children: Children) {
        let now = self.pose.in_model(bone);
        let around = self.world.rotation;
        let moved = Placement { rotation: around.conjugate() * (turn * (around * now.rotation)), ..now };
        self.pose.set_in_model(bone, moved, children);
    }

    /// Turns a bone so that the first of its children is in the direction where it was before, and puts all children back.
    fn face(&mut self, bone: usize, children: &[(usize, Placement)]) {
        let Some((child, before)) = children.first() else { return };
        let here = self.place(bone);
        let now = self.place(*child);
        let before = self.world.translation + turned(self.world.rotation, before.translation);
        self.turn(bone, turn_toward(here, now, before), Children::Stay);
        for (child, before) in children {
            self.pose.set_in_model(*child, *before, Children::Follow);
        }
    }
}

/// The turn about a point that brings the direction of one thing to that of another.
fn turn_toward(center: Vec3, from: Vec3, to: Vec3) -> Quat {
    shortest((from - center).normalize_or_zero(), (to - center).normalize_or_zero())
}

fn children_if(follow: bool) -> Children {
    if follow { Children::Follow } else { Children::Stay }
}

/// The bones that hang directly from one.
fn children_of(skeleton: &Skeleton, bone: usize) -> Vec<usize> {
    let bones = skeleton.bones().iter().enumerate();
    bones.filter(|(_, child)| child.parent == Some(bone)).map(|(child, _)| child).collect()
}

impl Jiggle {
    pub(super) fn read(members: Members) -> Result<Self> {
        const IN_MODEL: i64 = 1;
        let groups = members.objects("jigglerGroups")?.into_iter().map(|group| Group::read(Members(group)));
        Ok(Self {
            groups: groups.collect::<Result<_>>()?,
            is_in_model: members.integer("jiggleCoordinates")? == IN_MODEL,
            swinging: Vec::new(),
            seconds: 0.0,
            is_new: true,
        })
    }

    /// A setting of a group that a variable is bound to.
    pub(super) fn slot(&mut self, group: usize, setting: Setting) -> Option<Slot<'_>> {
        let group = self.groups.get_mut(group)?;
        Some(match setting {
            Setting::Bones => Slot::Bones(&mut group.bones),
            Setting::Mass => Slot::Real(&mut group.mass),
            Setting::Stiffness => Slot::Real(&mut group.stiffness),
            Setting::Damping => Slot::Real(&mut group.damping),
            Setting::MostLonger => Slot::Real(&mut group.most_longer),
            Setting::MostShorter => Slot::Real(&mut group.most_shorter),
            Setting::MovesChildren => Slot::Bool(&mut group.moves_children),
            Setting::MovesSiblings => Slot::Bool(&mut group.moves_siblings),
            Setting::TurnsParent => Slot::Bool(&mut group.turns_parent),
        })
    }

    pub(super) fn activate(&mut self) {
        let count = self.groups.iter().map(|group| group.bones.len()).sum();
        self.swinging.clear();
        self.swinging.resize(count, Swinging::default());
        (self.seconds, self.is_new) = (0.0, true);
    }

    pub(super) fn update(&mut self, seconds: f32) {
        self.seconds += seconds;
    }

    pub(super) fn modify(&mut self, output: &mut Output, surroundings: &Surroundings) {
        let skeleton = surroundings.skeleton;
        let world = surroundings.around.place * output.motion;
        // Around the world, or around the model if only that counts.
        let around = if self.is_in_model { world } else { Placement::IDENTITY };
        let mut body = Body { world, pose: output.moving(skeleton) };
        let seconds = std::mem::take(&mut self.seconds);
        let bones = self.groups.iter().flat_map(|group| group.bones.iter().map(move |number| (group, *number)));
        let count = skeleton.bones().len();
        let is_new = std::mem::take(&mut self.is_new);
        let mut has_moved = false;
        for ((group, number), swinging) in bones.zip(&mut self.swinging) {
            let Some(bone) = bone(number).filter(|bone| *bone < count) else {
                // The original begins anew in each step as long as a bone is missing.
                self.is_new |= is_new;
                continue;
            };
            let goal = body.place(bone);
            if is_new {
                swinging.place = from_around(&around, goal);
                continue;
            }
            let mut now = Swinging { place: around.translation + turned(around.rotation, swinging.place), ..*swinging };
            now.swing(goal, group, seconds);
            now.place = move_bone(&mut body, group, bone, goal, now.place);
            *swinging = Swinging { place: from_around(&around, now.place), ..now };
            has_moved = true;
        }
        if has_moved {
            let moved = body.pose.into_pose().bones;
            let bones = output.pose.bones.iter_mut().zip(&output.pose.weights).zip(moved);
            for ((place, _), moved) in bones.filter(|((_, weight), _)| **weight > 0.0) {
                *place = moved;
            }
        }
    }
}

/// Moves a bone away from its goal, turns what is around it, and gives where it really got to.
fn move_bone(body: &mut Body, group: &Group, bone: usize, goal: Vec3, mut place: Vec3) -> Vec3 {
    let skeleton = body.pose.skeleton();
    // Without these, children just follow.
    let children = if group.moves_children { Vec::new() } else { children_of(skeleton, bone) };
    if let Some(parent) = skeleton.bones()[bone].parent.filter(|_| group.turns_parent) {
        let joint = body.place(parent);
        place = group.keep_length((goal - joint).length(), joint, place);
        let turn = turn_toward(joint, goal, place);
        let before: Vec<_> = children.iter().map(|child| (*child, body.pose.in_model(*child))).collect();
        body.turn(parent, turn, children_if(group.moves_siblings));
        if group.moves_siblings {
            body.set_place(bone, place, Children::Follow);
        } else {
            let follow = children_if(group.moves_children || !children.is_empty());
            body.turn(bone, turn, follow);
            body.set_place(bone, place, follow);
        }
        body.face(bone, &before);
    } else {
        body.set_place(bone, place, children_if(group.moves_children));
    }
    for child in children {
        let wanted = body.place(child);
        let kept = group.keep_length((goal - wanted).length(), place, wanted);
        body.set_place(child, kept, Children::Follow);
    }
    place
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_4;

    use super::{
        super::{Around, tests::*},
        *,
    };

    fn loose(bones: &[i16]) -> Group {
        Group {
            bones: bones.into(),
            mass: 1.0,
            stiffness: 100.0,
            damping: 10.0,
            most_longer: 0.0,
            most_shorter: 0.0,
            moves_children: false,
            moves_siblings: false,
            turns_parent: true,
        }
    }

    fn jiggle(is_in_model: bool, group: Group) -> Jiggle {
        let mut jiggle =
            Jiggle { groups: Box::new([group]), is_in_model, swinging: Vec::new(), seconds: 0.0, is_new: true };
        jiggle.activate();
        jiggle
    }

    /// The place of a bone after one more step, for a character that is somewhere.
    fn step(jiggle: &mut Jiggle, place: Vec3, bone: usize) -> Vec3 {
        let skeleton = spine();
        let around = Around { place: Placement { translation: place, ..Placement::IDENTITY }, ..Around::default() };
        let mut output = at_rest(&skeleton);
        jiggle.update(1.0 / 30.0);
        jiggle.modify(&mut output, &surroundings(&skeleton, &around));
        output.moving(&skeleton).in_model(bone).translation
    }

    #[test]
    fn a_weight_on_a_spring_comes_to_rest_at_its_goal() {
        let (mut swinging, group) = (Swinging::default(), loose(&[]));
        // By hand for one step: 100 / 10 to pull for 0.1 s, slowed down by 1 + 1 + 1.
        swinging.swing(Vec3::X, &group, 0.1);
        assert!(swinging.speed.abs_diff_eq(Vec3::X * 10.0 / 3.0, 1e-5), "{swinging:?}");
        assert!(swinging.place.abs_diff_eq(Vec3::X / 3.0, 1e-5));
        (0..200).for_each(|_| swinging.swing(Vec3::X, &group, 0.1));
        assert!(swinging.place.abs_diff_eq(Vec3::X, 1e-4) && swinging.speed.abs_diff_eq(Vec3::ZERO, 1e-3));
    }

    #[test]
    fn a_bone_stays_behind_and_keeps_its_distance() {
        let mut jiggle = jiggle(false, loose(&[2]));
        assert_eq!(step(&mut jiggle, Vec3::ZERO, 2), Vec3::Z * 2.0);
        let behind = step(&mut jiggle, Vec3::Y, 2);
        assert!(behind.y < -0.1, "{behind}");
        assert!((behind.distance(Vec3::Z) - 1.0).abs() < 1e-5, "{behind}");
        for _ in 0..200 {
            step(&mut jiggle, Vec3::Y, 2);
        }
        assert!(step(&mut jiggle, Vec3::Y, 2).abs_diff_eq(Vec3::Z * 2.0, 1e-3));
    }

    #[test]
    fn variables_can_change_every_setting_of_a_group() {
        let mut jiggle = jiggle(false, loose(&[2]));
        let numbers = ["mass", "stiffness", "damping", "maxElongation", "maxCompression"];
        for (path, value) in numbers.into_iter().zip([2.0, 3.0, 4.0, 5.0, 6.0]) {
            let Some(Slot::Real(number)) = jiggle.slot(0, Setting::find(path).unwrap()) else { panic!("{path}") };
            *number = value;
        }
        // At first, a bone moves nothing but its parent.
        for path in ["propagateToChildren", "affectSiblings", "rotateBonesForSkinning"] {
            let Some(Slot::Bool(flag)) = jiggle.slot(0, Setting::find(path).unwrap()) else { panic!("{path}") };
            *flag = !*flag;
        }
        let Group { mass, stiffness, damping, most_longer, most_shorter, .. } = jiggle.groups[0];
        assert_eq!([mass, stiffness, damping, most_longer, most_shorter], [2.0, 3.0, 4.0, 5.0, 6.0]);
        let Group { moves_children, moves_siblings, turns_parent, .. } = jiggle.groups[0];
        assert_eq!([moves_children, moves_siblings, turns_parent], [true, true, false]);
        assert!(jiggle.slot(1, Setting::Mass).is_none());
    }

    #[test]
    fn a_character_that_moves_as_a_whole_need_not_shake() {
        let mut jiggle = jiggle(true, loose(&[2]));
        step(&mut jiggle, Vec3::ZERO, 2);
        assert!(step(&mut jiggle, Vec3::new(5.0, 3.0, 1.0), 2).abs_diff_eq(Vec3::Z * 2.0, 1e-5));
    }

    #[test]
    fn lengths_stay_within_their_limits() {
        let group = Group { most_longer: 0.5, most_shorter: 0.25, ..loose(&[]) };
        let kept = |far: f32| group.keep_length(2.0, Vec3::X, Vec3::X + Vec3::Y * far);
        assert_eq!([1.0, 2.5, 9.0].map(kept), [1.5, 2.5, 3.0].map(|far| Vec3::new(1.0, far, 0.0)));
    }

    #[test]
    fn a_turn_brings_one_direction_to_another() {
        let turn = turn_toward(Vec3::Z, Vec3::Z + Vec3::Y * 3.0, Vec3::new(1.0, 1.0, 1.0));
        assert!(turn.abs_diff_eq(Quat::from_rotation_z(-FRAC_PI_4), 1e-5), "{turn}");
    }
}
