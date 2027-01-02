//! What a graph wants of a ragdoll, in the terms of the engine.

use f4_animation::{
    Placement, Ragdoll,
    graph::{Follow, Power},
    ragdoll::{Followed, Orders},
};
use f4_physics::{
    Change, Engine, METER, Physics, Pose, SystemKey,
    body::Motor,
    engine::drive::{self, Following, Most, Pulled},
};

/// Lets the bodies of a ragdoll do in the next steps what its graph wants.
pub fn obey(engine: &mut Engine, system: SystemKey, ragdoll: &Ragdoll, orders: &Orders, seconds: f32) {
    let bodies = engine.bodies(system).to_vec();
    for (body, is_held) in bodies.iter().zip(&orders.held) {
        engine.hold(*body, *is_held);
    }
    if let Some(followed) = &orders.followed {
        follow(engine, system, ragdoll, orders, followed, seconds);
    }
    let bones = orders.pulled.iter().zip(&orders.pose.bones);
    let pulled = bones.map(|(power, bone)| Some(Pulled { rotation: bone.rotation, motor: motor(power.as_ref()?) }));
    engine.pull(system, &pulled.collect::<Vec<_>>());
    for (bone, there) in &orders.moved {
        if let Some(body) = bodies.get(*bone) {
            engine.change(*body, Change::MoveTo { pose: pose_of(there), seconds });
        }
    }
}

fn follow(
    engine: &mut Engine,
    system: SystemKey,
    ragdoll: &Ragdoll,
    orders: &Orders,
    followed: &Followed,
    seconds: f32,
) {
    let bodies = followed.bones.iter().map(|bone| bone.map(|(way, weight)| (way_of(&way), weight)));
    let following = Following {
        pose: &orders.pose.bones.iter().map(pose_of).collect::<Vec<_>>(),
        parents: &ragdoll.parents().collect::<Vec<_>>(),
        place: pose_of(&orders.place),
        bodies: &bodies.collect::<Vec<_>>(),
        seconds,
        is_new: followed.is_new,
    };
    engine.follow(system, &following);
}

/// How a body follows. Graphs have speeds and distances in meters.
fn way_of(follow: &Follow) -> drive::Follow {
    let most = |[linear, angular]: [f32; 2]| Most { linear: linear * METER, angular };
    drive::Follow {
        by_parent: follow.by_parent,
        damping: follow.damping,
        acceleration: follow.acceleration,
        velocity: follow.velocity,
        position: follow.position,
        position_speed: most(follow.position_speed),
        snap: follow.snap,
        snap_speed: most(follow.snap_speed),
        snap_distance: most(follow.snap_distance),
    }
}

/// How a joint pulls. Graphs have torques in newton meters.
fn motor(power: &Power) -> Motor {
    let torque = power.torque * METER * METER;
    Motor {
        torque: (-torque, torque),
        stiffness: power.stiffness,
        damping: power.damping,
        speed_by_distance: power.speed_by_distance,
        least_speed: power.least_speed,
    }
}

/// Where a body is whose bone is somewhere. Bodies have no size of their own.
pub fn pose_of(place: &Placement) -> Pose {
    Pose { position: place.translation, rotation: place.rotation }
}
