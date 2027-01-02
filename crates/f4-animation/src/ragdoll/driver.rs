//! What a ragdoll does for an animation, and what the animation takes over from it.

use glam::Vec3;

use super::Ragdoll;
use crate::{
    graph::{Follow, PlaceMode, Power, RagdollControls},
    pose::{Placement, Pose},
};

/// Lets a ragdoll go along with the graph of its actor, and the actor with the ragdoll.
///
/// In each frame, first the graph plays, then [`drive`](Self::drive) says what the bodies do, then physics makes its steps,
/// and then [`take_over`](Self::take_over) gives the pose.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Driver {
    /// Whether bodies followed the pose in the last frame.
    was_following: bool,
    /// For how many seconds they have.
    following_for: f32,
    /// Whether joints can pull, and whether any did when a graph last asked for it.
    motors: Motors,
    /// Where the bones were in the world after the last step.
    pose: Option<Pose>,
    /// What the controls of this frame say, if they say anything.
    now: Option<Now>,
    /// How much following and pulling counted in the last frame.
    last_parts: [f32; 2],
}

/// Whether the motors of joints are there.
///
/// The original makes them in the first frame in which a graph lets joints pull. If all torques are 0 then, and nothing
/// else moves a bone, it makes none, and the ragdoll stays limp until the graph has stopped asking. Graphs of the game can
/// do that: somebody who falls is pulled with a torque of 0 first.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Motors {
    was_asked: bool,
    are_there: bool,
    did_pull: bool,
}

impl Motors {
    /// Goes on by a frame. `pulls` is whether a graph has a torque for any bone, if it lets joints pull at all, and
    /// `is_moved` whether anything else moves a bone. Says whether joints can pull.
    fn step(&mut self, pulls: Option<bool>, is_moved: bool) -> bool {
        let Some(pulls) = pulls else {
            (self.was_asked, self.are_there) = (false, false);
            return false;
        };
        // One frame more, to let go.
        let is_on = pulls || self.did_pull;
        self.did_pull = pulls;
        if !self.was_asked {
            self.are_there = is_on || is_moved;
        }
        self.was_asked = true;
        self.are_there
    }
}

/// What [`Driver::take_over`] has to know of [`Driver::drive`].
#[derive(Clone, Copy, Debug, PartialEq)]
struct Now {
    place: Option<PlaceMode>,
    /// Whether nothing but the animation moves any bone.
    is_all_held: bool,
}

/// What a graph plays for somebody with a ragdoll.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a> {
    /// The ragdoll.
    pub ragdoll: &'a Ragdoll,
    /// What the graph says about it.
    pub controls: &'a RagdollControls,
    /// The bones of the actor, each in the space of its parent.
    pub pose: &'a Pose,
    /// Where the actor is in the world, and how large.
    pub place: Placement,
}

/// What the bodies of a ragdoll have to do in the next step.
#[derive(Clone, Debug, PartialEq)]
pub struct Orders {
    /// Whether only the animation moves each body.
    pub held: Vec<bool>,
    /// Bodies that get the speed that brings them somewhere until the end of the step, and where that is.
    pub moved: Vec<(usize, Placement)>,
    /// Where the bones should be, each in the space of its parent.
    pub pose: Pose,
    /// Where the whole ragdoll should be. Its size is in the pose already.
    pub place: Placement,
    /// Bodies that are pushed towards the pose, if any are.
    pub followed: Option<Followed>,
    /// How the joint of each bone pulls it to how it is turned in the pose. Without that, motors are off.
    pub pulled: Vec<Option<Power>>,
}

/// See [`Orders::followed`].
#[derive(Clone, Debug, PartialEq)]
pub struct Followed {
    /// Whether that begins in this frame.
    pub is_new: bool,
    /// How each goes along, and how much that counts, from 0 to 1.
    pub bones: Vec<Option<(Follow, f32)>>,
}

/// What comes from a ragdoll.
#[derive(Clone, Debug, PartialEq)]
pub struct Taken {
    /// The bones of the actor, each in the space of its parent.
    pub pose: Pose,
    /// Where the actor is now, if the ragdoll says that.
    pub place: Option<Placement>,
}

impl Driver {
    /// Says what the bodies do in the next step. There is nothing if the graph does not ask for the ragdoll, or if no time
    /// passes. Then all bodies go on as they are, but no joint pulls any more.
    pub fn drive(&mut self, scene: &Scene, seconds: f32) -> Option<Orders> {
        let Scene { ragdoll, controls, place, .. } = scene;
        let count = ragdoll.skeleton().bones().len();
        let RagdollControls { followed, powered, .. } = controls;
        self.now = None;
        if followed.is_none() && powered.is_none() {
            self.was_following = false;
            self.motors.step(None, false);
            return None;
        }
        if seconds <= 0.0 {
            self.now = Some(Now { place: controls.place, is_all_held: false });
            return None;
        }

        // Where both are wanted neither happens and the bone hangs limp, unless following counts for more than all.
        // Then the two share the bone.
        let [follow_part, power_part] = controls.parts();
        let is_shared = follow_part > 1.0 && power_part <= 1.0;
        let follow_of = |bone: usize| followed.as_ref().and_then(|followed| followed.get(bone));
        let power_of = |bone: usize| powered.as_ref().and_then(|powered| powered.get(bone));
        let mut orders = Orders {
            held: vec![false; count],
            moved: Vec::new(),
            pose: Pose::default(),
            place: Placement { scale: Vec3::ONE, ..*place },
            followed: None,
            pulled: vec![None; count],
        };
        let mut follows = vec![None; count];
        for bone in 0..count {
            orders.held[bone] = controls.holds(bone);
            let (follow, power) = (follow_of(bone), power_of(bone));
            let parts = match (&follow, &power) {
                (None, None) => {
                    orders.held[bone] = true;
                    continue;
                }
                (Some(_), None) => [1.0, 0.0],
                (None, Some(_)) => [0.0, 1.0],
                (Some(_), Some(_)) if is_shared => [1.0 - power_part, power_part],
                (Some(_), Some(_)) => [0.0; 2],
            };
            let has_both = follow.is_some() && power.is_some();
            follows[bone] = follow.filter(|_| !has_both || is_shared).map(|follow| (follow, parts[0]));
            orders.pulled[bone] = power.map(|power| power.scaled(parts[1])).filter(|power| power.torque > 0.0);
        }
        let follows_any = follows.iter().any(Option::is_some);
        let pulls_any = powered.as_ref().map(|all| all.bones.iter().flatten().any(|power| power.torque != 0.0));
        if !self.motors.step(pulls_any, follows_any || orders.held.contains(&true)) {
            orders.pulled.fill(None);
        }

        let size = place.scale.x;
        let mut pose = ragdoll.from_actor(scene.pose);
        if follows_any {
            let begin = controls.begin.unwrap_or_default();
            if self.pose.is_none() {
                self.following_for = begin;
            }
            if let Some(last) = self.pose.as_ref().filter(|_| self.following_for < begin) {
                let last = last.seen_from(place).in_parents(ragdoll.skeleton());
                pose = last.blend(&pose, self.following_for / begin);
            }
            self.following_for += seconds;
            orders.followed = Some(Followed { is_new: !self.was_following, bones: follows });
        } else {
            self.following_for = 0.0;
        }
        self.was_following = follows_any;
        pose.stretch(size);

        let mut in_world = pose.in_model(ragdoll.skeleton());
        in_world.bones.iter_mut().for_each(|bone| *bone = orders.place * *bone);
        let held = (0..count).filter(|&bone| orders.held[bone]);
        orders.moved = held.map(|bone| ragdoll.bone(bone)).map(|bone| (bone, in_world.bones[bone])).collect();
        orders.pose = pose;
        self.now = Some(Now { place: controls.place, is_all_held: orders.moved.len() == count });
        Some(orders)
    }

    /// Gives the actor the pose of the ragdoll. `bodies` has where each bone is in the world, and `is_off` which of them
    /// do not count, such as what came off.
    ///
    /// There is nothing if the graph did not ask for the ragdoll, or held all of it.
    pub fn take_over(&mut self, scene: &Scene, bodies: &Pose, is_off: &dyn Fn(usize) -> bool) -> Option<Taken> {
        let Some(now) = self.now.take() else {
            self.last_parts = [0.0; 2];
            return None;
        };
        let Scene { ragdoll, controls, pose, place } = scene;
        let skeleton = ragdoll.skeleton();
        let world = normalized(bodies, scene, now.place);
        let parts = controls.parts();
        let last_parts = std::mem::replace(&mut self.last_parts, parts);
        self.pose = Some(world.clone());
        if now.is_all_held {
            return None;
        }

        let mut new_place = *place;
        let is_new = match now.place {
            Some(PlaceMode::Matched(marks)) => {
                let marks = marks.and_then(|marks| ragdoll.marks(marks));
                let found = marks.map(|marks| marks.place(&ragdoll.model_from_actor(pose), &world));
                found.map(|found| new_place = found).is_some()
            }
            Some(PlaceMode::Root) => {
                new_place = Placement { scale: Vec3::splat(place.scale.x), ..world.bones[0] };
                true
            }
            Some(PlaceMode::Kept) | None => false,
        };

        let mut model = world.seen_from(&new_place);
        if (0..skeleton.bones().len()).any(is_off) {
            let mut local = model.in_parents(skeleton);
            for (bone, rest) in skeleton.bones().iter().enumerate().filter(|(bone, _)| is_off(*bone)) {
                local.bones[bone] = rest.rest;
            }
            model = local.in_model(skeleton);
        }
        let taken = ragdoll.to_actor(&model, pose);
        let mut taken = pose.blend(&taken, controls.part_of_ragdoll() * fading(last_parts, parts));
        // What is between two rotations or two sizes is none of the ragdoll's business: each bone keeps its size.
        taken.bones.iter_mut().zip(&pose.bones).for_each(|(bone, own)| bone.scale = own.scale);
        Some(Taken { pose: taken, place: is_new.then_some(new_place) })
    }
}

/// How much is left of a ragdoll that is being left, when following and pulling count less than in the last frame.
fn fading(last: [f32; 2], [follow, power]: [f32; 2]) -> f32 {
    let is_less = [follow < last[0], power < last[1]];
    let is_left = match is_less {
        [true, true] => true,
        [true, false] => power == 0.0,
        [false, true] => follow == 0.0,
        [false, false] => false,
    };
    if is_left { follow.max(power) } else { 1.0 }
}

/// The bones of a ragdoll in the world, as far apart as if the actor had its usual size.
fn normalized(bodies: &Pose, scene: &Scene, mode: Option<PlaceMode>) -> Pose {
    let skeleton = scene.ragdoll.skeleton();
    let size = if scene.place.scale.x > 0.0 { scene.place.scale.x } else { 1.0 };
    let place = match (mode, bodies.bones.first()) {
        (Some(PlaceMode::Root), Some(root)) => *root,
        _ => scene.place,
    };
    let place = Placement { scale: Vec3::ONE, ..place };
    let mut local = bodies.seen_from(&place).in_parents(skeleton);
    local.stretch(size.recip());
    let mut world = local.in_model(skeleton);
    world.bones.iter_mut().for_each(|bone| *bone = place * *bone);
    world
}

#[cfg(test)]
mod tests {
    use glam::{Quat, Vec3};

    use super::{Driver, Orders, Scene};
    use crate::{
        graph::{Follow, PlaceMode, Power, RagdollControls, Shares},
        pose::{Placement, Pose},
        ragdoll::Ragdoll,
    };

    const SECONDS: f32 = 0.25;
    const POWER: Power =
        Power { torque: 100.0, stiffness: 0.5, damping: 1.0, speed_by_distance: 2.0, least_speed: 1.0 };
    const LIMP: Power = Power { torque: 0.0, ..POWER };

    fn shares<T: Copy>(part: f32, bones: [Option<T>; 3]) -> Option<Shares<T>> {
        Some(Shares { part, bones: bones.to_vec() })
    }

    fn drive(driver: &mut Driver, ragdoll: &Ragdoll, controls: &RagdollControls, pose: &Pose) -> Option<Orders> {
        driver.drive(&Scene { ragdoll, controls, pose, place: Placement::IDENTITY }, SECONDS)
    }

    fn standing() -> (Ragdoll, Pose) {
        let ragdoll = Ragdoll::standing(vec![0, 1, 2]);
        let pose = ragdoll.skeleton().rest_pose();
        (ragdoll, pose)
    }

    #[test]
    fn a_bone_that_nobody_wants_is_held_and_one_that_two_want_is_limp() {
        let (ragdoll, pose) = standing();
        let follow = Follow { position: 1.0, ..Follow::default() };
        let controls = RagdollControls {
            followed: shares(1.0, [None, Some(follow), None]),
            powered: shares(1.0, [None, Some(POWER), Some(POWER)]),
            ..RagdollControls::default()
        };
        let orders = drive(&mut Driver::default(), &ragdoll, &controls, &pose).unwrap();
        assert_eq!(orders.held, [true, false, false]);
        assert_eq!(orders.pulled, [None, None, Some(POWER)]);
        assert!(orders.followed.is_none_or(|followed| followed.bones.iter().all(Option::is_none)));
    }

    #[test]
    fn two_share_a_bone_if_following_counts_for_more_than_all() {
        let (ragdoll, pose) = standing();
        let follow = Follow { position: 1.0, ..Follow::default() };
        let controls = RagdollControls {
            followed: shares(1.5, [Some(follow); 3]),
            powered: shares(0.25, [None, Some(POWER), None]),
            ..RagdollControls::default()
        };
        let orders = drive(&mut Driver::default(), &ragdoll, &controls, &pose).unwrap();
        assert_eq!(orders.followed.unwrap().bones, [Some((follow, 1.0)), Some((follow, 0.75)), Some((follow, 1.0))]);
        assert_eq!(orders.pulled, [None, Some(Power { torque: 25.0, ..POWER }), None]);
    }

    /// A bug of the original that is kept: see `Motors`.
    #[test]
    fn who_is_limp_at_first_stays_so() {
        let (ragdoll, pose) = standing();
        let controls = |power| RagdollControls { powered: shares(1.0, [Some(power); 3]), ..RagdollControls::default() };
        let mut driver = Driver::default();
        for power in [LIMP, POWER, POWER] {
            let orders = drive(&mut driver, &ragdoll, &controls(power), &pose).unwrap();
            assert_eq!(orders.pulled, [None; 3]);
        }
        assert_eq!(drive(&mut driver, &ragdoll, &RagdollControls::default(), &pose), None);
        let orders = drive(&mut driver, &ragdoll, &controls(POWER), &pose).unwrap();
        assert_eq!(orders.pulled, [Some(POWER); 3]);
    }

    #[test]
    fn held_bones_go_by_the_numbers_of_the_ragdoll() {
        let ragdoll = Ragdoll::standing(vec![0, 2, 1]);
        let pose = ragdoll.skeleton().rest_pose();
        let controls = RagdollControls {
            powered: shares(1.0, [Some(POWER); 3]),
            held: Some((1.0, vec![0.0, 1.0, 0.0])),
            ..RagdollControls::default()
        };
        let orders = drive(&mut Driver::default(), &ragdoll, &controls, &pose).unwrap();
        // The original lets one bone go and moves another one. Only with the same order is that the same one.
        assert_eq!(orders.held, [false, true, false]);
        let [(bone, place)] = orders.moved.as_slice() else { panic!("{:?}", orders.moved) };
        assert_eq!((*bone, place.translation), (2, Vec3::new(5.0, 0.0, -10.0)));
    }

    #[test]
    fn an_actor_takes_over_only_the_part_that_is_not_animated() {
        let (ragdoll, pose) = standing();
        let bent = Quat::from_rotation_x(1.0);
        let mut bodies = pose.in_model(ragdoll.skeleton());
        bodies.bones[1].rotation = bent;
        let mut driver = Driver::default();
        for (animation, expected) in [(None, 1.0), (Some(0.25), 0.75), (Some(1.0), 0.0)] {
            let powered = shares(1.0, [Some(POWER); 3]);
            let controls = RagdollControls { powered, animation, ..RagdollControls::default() };
            drive(&mut driver, &ragdoll, &controls, &pose).unwrap();
            let scene = Scene { ragdoll: &ragdoll, controls: &controls, pose: &pose, place: Placement::IDENTITY };
            let taken = driver.take_over(&scene, &bodies, &|_| false).unwrap();
            let angle = taken.pose.bones[1].rotation.angle_between(Quat::IDENTITY);
            assert!((angle - expected).abs() < 1e-2, "{animation:?}: {angle}");
            assert_eq!(taken.place, None);
            // What came off stays as it is at rest.
            drive(&mut driver, &ragdoll, &controls, &pose).unwrap();
            let taken = driver.take_over(&scene, &bodies, &|bone| bone == 1).unwrap();
            assert!(taken.pose.bones[1].rotation.angle_between(Quat::IDENTITY) < 1e-3);
        }
    }

    #[test]
    fn an_actor_goes_where_the_ragdoll_lies() {
        let (ragdoll, pose) = standing();
        let there = Placement {
            translation: Vec3::new(3.0, 4.0, 5.0),
            rotation: Quat::from_rotation_y(0.5),
            ..Placement::IDENTITY
        };
        let mut bodies = pose.in_model(ragdoll.skeleton());
        bodies.bones.iter_mut().for_each(|bone| *bone = there * *bone);
        for mode in [PlaceMode::Root, PlaceMode::Matched(Some([0, 1, 2]))] {
            let powered = shares(1.0, [Some(POWER); 3]);
            let controls = RagdollControls { powered, place: Some(mode), ..RagdollControls::default() };
            let mut driver = Driver::default();
            drive(&mut driver, &ragdoll, &controls, &pose).unwrap();
            let scene = Scene { ragdoll: &ragdoll, controls: &controls, pose: &pose, place: Placement::IDENTITY };
            let taken = driver.take_over(&scene, &bodies, &|_| false).unwrap();
            let place = taken.place.unwrap();
            assert!(place.translation.distance(there.translation) < 1e-3, "{mode:?}: {place:?}");
            assert!(place.rotation.angle_between(there.rotation) < 1e-3, "{mode:?}: {place:?}");
            assert!(taken.pose.bones[2].translation.distance(pose.bones[2].translation) < 1e-3);
        }
    }

    #[test]
    fn following_begins_where_the_ragdoll_lay() {
        let (ragdoll, pose) = standing();
        let mut bodies = pose.in_model(ragdoll.skeleton());
        bodies.bones[1].rotation = Quat::from_rotation_x(1.0);
        let limp = RagdollControls { powered: shares(1.0, [Some(LIMP); 3]), ..RagdollControls::default() };
        let mut driver = Driver::default();
        drive(&mut driver, &ragdoll, &limp, &pose).unwrap();
        let scene = Scene { ragdoll: &ragdoll, controls: &limp, pose: &pose, place: Placement::IDENTITY };
        driver.take_over(&scene, &bodies, &|_| false);

        let followed = shares(1.0, [Some(Follow::default()); 3]);
        let controls = RagdollControls { followed, begin: Some(1.0), ..RagdollControls::default() };
        // After a part of the time, it is that part of the way.
        for expected in [1.0, 0.75, 0.5, 0.25, 0.0] {
            let orders = drive(&mut driver, &ragdoll, &controls, &pose).unwrap();
            let angle = orders.pose.bones[1].rotation.angle_between(Quat::IDENTITY);
            assert!((angle - expected).abs() < 1e-2, "{angle} and not {expected}");
            assert_eq!(orders.followed.unwrap().is_new, expected == 1.0);
        }
    }
}
