//! Bodies that are pushed towards a pose, each after the one that it hangs on.

use glam::{Quat, Vec3};

use crate::{
    BodyKey, METER, Pose, SystemKey, Velocity,
    engine::{Engine, body::Place},
};

/// How a body goes along with a pose. Parts are for each step, and do not depend on how long it is.
///
/// The speed of a body is made up in this order: some of its own is lost, then it gets the change of speed that the pose
/// has, then some of the speed that is missing, then some of the way that is missing, and at last a last push to where it
/// should be exactly.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Follow {
    /// How much a body goes by where the one above it really is, and not by where the pose has that, from 0 to 1.
    pub by_parent: f32,
    /// How much of its own speed it loses.
    pub damping: f32,
    /// How much of the change of speed of the pose it gets.
    pub acceleration: f32,
    /// How much of the speed that it lacks it gets.
    pub velocity: f32,
    /// How much of the way that it lacks it goes.
    pub position: f32,
    /// How fast it goes at most for that.
    pub position_speed: Most,
    /// How much of the way to its exact place it goes.
    pub snap: f32,
    /// How fast it goes at most for that.
    pub snap_speed: Most,
    /// How far it may be away from its exact place. Beyond that it is pushed less the farther it is, until it is pushed
    /// with the highest speed again.
    pub snap_distance: Most,
}

/// Something for the way of a body, and for its turning in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Most {
    /// For its way, in units of the game.
    pub linear: f32,
    /// For its turning.
    pub angular: f32,
}

/// A pose that bodies go along with.
#[derive(Clone, Copy, Debug)]
pub struct Following<'a> {
    /// Where each body should be, seen from the one that it hangs on.
    pub pose: &'a [Pose],
    /// The body that each hangs on, which comes before it.
    pub parents: &'a [Option<usize>],
    /// Where the whole is in the world.
    pub place: Pose,
    /// How each body goes along, and how much that counts, from 0 to 1.
    pub bodies: &'a [Option<(Follow, f32)>],
    /// How long the next step is.
    pub seconds: f32,
    /// Whether they begin with it now, so that what the pose did before is not known.
    pub is_new: bool,
}

/// What is remembered of a body that goes along with a pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Followed {
    /// Whether it went along with it at all in the last step.
    counted: bool,
    /// Where its center should have been.
    center: Vec3,
    rotation: Quat,
    velocity: Vec3,
    spin: Vec3,
}

/// Where a body should be.
#[derive(Clone, Copy, Debug)]
struct Goals {
    /// By the pose and by the body that it hangs on.
    center: Vec3,
    rotation: Quat,
    /// By the pose alone.
    exact: Placed,
}

/// Where something is, in meters.
#[derive(Clone, Copy, Debug)]
struct Placed {
    position: Vec3,
    rotation: Quat,
}

impl Placed {
    /// In units of the game.
    fn new(pose: &Pose) -> Self {
        Self { position: pose.position / METER, rotation: pose.rotation }
    }

    fn of(place: &Place) -> Self {
        Self { position: place.position, rotation: Quat::from_mat3(&place.rotation) }
    }

    fn then(&self, child: &Self) -> Self {
        Self { position: self.point(child.position), rotation: self.rotation * child.rotation }
    }

    fn point(&self, point: Vec3) -> Vec3 {
        self.position + self.rotation * point
    }
}

impl Engine {
    /// Gives bodies of a ragdoll the speed that lets them go along with a pose in the next step.
    pub fn follow(&mut self, system: SystemKey, following: &Following) {
        let members = self.world.bodies(system).to_vec();
        let goals = self.goals(&members, following);
        let Some(group) = self.groups.get_mut(system) else { return };
        let mut followed = std::mem::take(&mut group.followed);
        if following.is_new {
            followed.clear();
        }
        followed.resize(members.len(), None);
        for (index, (&body, followed)) in members.iter().zip(&mut followed).enumerate() {
            let weight = following.bodies.get(index).copied().flatten().map_or(0.0, |(_, weight)| weight);
            if followed.is_none_or(|followed| !followed.counted && weight != 0.0) {
                *followed = self.before(body);
            }
            let Some(before) = followed else { continue };
            before.counted = weight != 0.0;
            if let (Some((follow, _)), Some(goals)) = (following.bodies.get(index).copied().flatten(), goals[index])
                && let Some(now) = self.before(body)
            {
                let rotation =
                    self.bodies.get(body).map_or(Quat::IDENTITY, |body| Quat::from_mat3(&body.place.rotation));
                let speed = follow.speed(weight, before, &Followed { rotation, ..now }, &goals, following.seconds);
                self.set_speed(body, speed);
            }
        }
        if let Some(group) = self.groups.get_mut(system) {
            group.followed = followed;
        }
    }

    /// Where a body is and how it moves now, as if that had been the pose.
    fn before(&self, body: BodyKey) -> Option<Followed> {
        let motion = self.motion(body)?;
        let rotation = Quat::from_mat3(&self.bodies.get(body)?.place.rotation);
        let speed = motion.speed();
        Some(Followed { counted: false, center: motion.center, rotation, velocity: speed.linear, spin: speed.angular })
    }

    /// Where each body should be.
    fn goals(&self, members: &[BodyKey], following: &Following) -> Vec<Option<Goals>> {
        let Following { pose, parents, place, bodies, .. } = following;
        let mut exact: Vec<Placed> = Vec::with_capacity(members.len());
        let mut goals = Vec::with_capacity(members.len());
        for (index, body) in members.iter().enumerate() {
            let parent = parents.get(index).copied().flatten().filter(|&parent| parent < index);
            let above = parent.map_or(Placed::new(place), |parent| exact[parent]);
            let Some(local) = pose.get(index).map(Placed::new) else {
                exact.push(above);
                goals.push(None);
                continue;
            };
            let own = above.then(&local);
            exact.push(own);
            let Some(center) = self.bodies.get(*body).map(|body| body.center) else {
                goals.push(None);
                continue;
            };
            let mut goal = own;
            let by_parent =
                bodies.get(index).copied().flatten().map_or(0.0, |(follow, weight)| follow.by_parent * weight);
            if let Some(parent) = parent.filter(|_| by_parent > 0.0)
                && let Some(parent) = self.bodies.get(members[parent])
            {
                let hung = Placed::of(&parent.place).then(&local);
                goal = Placed {
                    position: own.position.lerp(hung.position, by_parent),
                    rotation: between(own.rotation, hung.rotation, by_parent),
                };
            }
            goals.push(Some(Goals {
                center: goal.point(center),
                rotation: goal.rotation,
                exact: Placed { position: own.point(center), ..own },
            }));
        }
        goals
    }
}

impl Follow {
    /// The speed of a body for the next step, in meters. `before` is where the pose had it.
    fn speed(&self, weight: f32, before: &mut Followed, now: &Followed, goals: &Goals, seconds: f32) -> Velocity {
        let [acceleration, velocity, position, snap] =
            [self.acceleration, self.velocity, self.position, self.snap].map(|part| part * weight);
        let steps = seconds.recip();
        let push = |own: Vec3, before: Vec3, pose: Vec3, way: Vec3, exact: Vec3, most: [f32; 3]| {
            let [position_speed, snap_speed, snap_distance] = most;
            let mut speed = own * (1.0 - self.damping) + (pose - before) * acceleration;
            speed += (pose - speed) * velocity;
            speed += ((way * steps - speed) * position).clamp_length_max(position_speed);
            if snap > 0.0 {
                let missing = (exact * steps - speed) * snap;
                speed += eased(missing, snap_speed, snap_distance * steps * snap);
            }
            speed
        };
        let pose = Velocity {
            linear: (goals.center - before.center) * steps,
            angular: angle_to(before.rotation, goals.rotation) * steps,
        };
        let most = |of: fn(&Most) -> f32, unit: f32| {
            [self.position_speed, self.snap_speed, self.snap_distance].map(|most| of(&most) / unit)
        };
        let linear = push(
            now.velocity,
            before.velocity,
            pose.linear,
            goals.center - now.center,
            goals.exact.position - now.center,
            most(|most| most.linear, METER),
        );
        let angular = push(
            now.spin,
            before.spin,
            pose.angular,
            angle_to(now.rotation, goals.rotation),
            angle_to(now.rotation, goals.exact.rotation),
            most(|most| most.angular, 1.0),
        );
        *before = Followed {
            counted: before.counted,
            center: goals.center,
            rotation: goals.rotation,
            velocity: pose.linear,
            spin: pose.angular,
        };
        Velocity { linear, angular }
    }
}

/// A push that is at most as fast as `most`, unless it is for a long way: between `most` and `limit`, which stands for the
/// longest way, it becomes the slower the farther it is.
fn eased(push: Vec3, most: f32, limit: f32) -> Vec3 {
    let length_squared = push.length_squared();
    if length_squared <= most * most {
        push
    } else if length_squared > limit * limit {
        push * (most * most / length_squared).sqrt()
    } else {
        push * (most * limit / length_squared)
    }
}

/// The axis that leads from one rotation to another, as long as twice the sine of half the angle. For small angles this
/// is the angle.
fn angle_to(from: Quat, to: Quat) -> Vec3 {
    let (from_axis, to_axis) = (from.xyz(), to.xyz());
    let angle = 2.0 * (from_axis.cross(to_axis) - from_axis * to.w + to_axis * from.w);
    if from.dot(to) < 0.0 { -angle } else { angle }
}

/// A rotation between two others, at an even speed.
fn between(from: Quat, to: Quat, part: f32) -> Quat {
    /// Rotations whose cosine is above this are so close that a straight line will do.
    const CLOSE: f32 = 1.0 - 1e-3;
    let cosine = from.dot(to);
    let to = if cosine < 0.0 { -to } else { to };
    let cosine = cosine.abs();
    let (one, two) = if cosine < CLOSE {
        let angle = cosine.acos();
        let sine = (1.0 - cosine * cosine).sqrt();
        (((1.0 - part) * angle).sin() / sine, (part * angle).sin() / sine)
    } else {
        (1.0 - part, part)
    };
    (from * one + to * two).normalize()
}
