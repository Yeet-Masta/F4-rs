//! What the world of physics makes of somebody: as what their parts count, what moves them, and what hangs on them.
//!
//! | Somebody | [Layer](Filter::layer) | What moves their parts |
//! |---|---|---|
//! | Walks around | [`Layers::BIPED`] | Their animation |
//! | Sits, or never leaves their place | [`Layers::BIPED_ALONE`] | Their animation |
//! | Is limp and lives | [`Layers::BIPED`] | They fall |
//! | Is dead | [`Layers::DEAD_BIPED`] | They fall |

use f4_physics::{BodyKey, Change, Engine, Filter, Layers, METER, Motion, Physics, Velocity};
use f4_world::{ActorKey, body::Bodies, physics::CellPhysics};
use glam::Vec3;

use super::LimpBodies;

/// What somebody is to the world of physics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Presence {
    /// An animation moves them.
    Animated {
        /// Whether they sit, lie or stand somewhere for good, where they may be in something.
        stays: bool,
    },
    /// They are a ragdoll that falls.
    Limp {
        /// Whether they are dead.
        is_dead: bool,
    },
}

impl Presence {
    /// As what others touch their parts.
    pub fn layer(self) -> u8 {
        match self {
            Self::Animated { stays: false } | Self::Limp { is_dead: false } => Layers::BIPED,
            Self::Animated { stays: true } => Layers::BIPED_ALONE,
            Self::Limp { is_dead: true } => Layers::DEAD_BIPED,
        }
    }

    /// What moves their parts.
    pub fn motion(self) -> Motion {
        match self {
            Self::Animated { .. } => Motion::Keyframed,
            Self::Limp { .. } => Motion::Dynamic,
        }
    }
}

impl LimpBodies {
    /// Changes what somebody is to the world of physics, with all that hangs on them. `group` is that of the capsule that
    /// they walk with, if they have one: nothing of one person touches another part of them by accident.
    ///
    /// This is for when they die, are knocked down or get up, and for when their cell is loaded. Their ragdoll comes or
    /// goes, and limbs in walls are looked for.
    pub fn become_present(
        &mut self,
        world: &mut CellPhysics,
        thing: &mut Bodies,
        who: ActorKey,
        presence: Presence,
        group: Option<u16>,
    ) {
        let engine = &mut world.engine;
        thing.change_filter(engine, 0, |filter| Filter {
            layer: presence.layer(),
            group: group.unwrap_or(filter.group),
            ..filter
        });
        match presence {
            Presence::Limp { .. } => {
                thing.set_motion_below(engine, 0, Motion::Dynamic);
                self.watch_walls(engine, who);
                self.show(engine, who);
            }
            Presence::Animated { .. } => thing.set_motion_below(engine, 0, Motion::Keyframed),
        }
        self.follow_graph(engine, thing, who, matches!(presence, Presence::Limp { .. }));
    }

    /// Says whether the graph of somebody puts their bones to where the ragdoll lies. Otherwise, each bone and its body
    /// follow each other.
    pub fn follow_graph(&self, engine: &Engine, thing: &mut Bodies, who: ActorKey, is_graph: bool) {
        let Some(limp) = self.get(who) else { return };
        let bodies = limp.bodies(engine);
        for part in 0..thing.parts().len() {
            if thing.body(engine, part).is_some_and(|body| bodies.contains(&body)) {
                thing.set_part_following(part, !is_graph);
            }
        }
    }

    /// Lets something else move what hangs on somebody and is no part of their ragdoll, such as a weapon or the plates of
    /// their armor. What is held together with a part of the ragdoll goes along with that.
    pub fn move_attachments(&self, engine: &mut Engine, thing: &mut Bodies, who: ActorKey, motion: Motion) {
        /// What falls has at least this speed, in meters a second, or else gets it. So it does not rest in the air.
        const LEAST: Vec3 = Vec3::new(0.0, 0.0, 0.5);

        let Some(limp) = self.get(who) else { return };
        let own = limp.bodies(engine).to_vec();
        for part in 0..thing.parts().len() {
            let Some(body) = thing.body(engine, part).filter(|body| !is_held_with_any(engine, *body, &own)) else {
                continue;
            };
            let falls = |engine: &Engine| engine.body(body).is_some_and(|body| body.motion == Motion::Dynamic);
            let fell = falls(engine) && motion == Motion::Dynamic;
            thing.set_motion(engine, part, motion);
            if !fell {
                thing.jump(engine, part);
            }
            let Some(state) = engine.body(body).filter(|_| motion == Motion::Dynamic && falls(engine)) else {
                continue;
            };
            let Velocity { linear, angular } = state.velocity;
            if (linear / METER).length_squared() < LEAST.length_squared() {
                let linear = linear + LEAST * METER;
                engine.change(body, Change::Velocity(Velocity { linear, angular }));
            }
        }
    }

    /// Lets each part of a ragdoll weigh as much as its model says, whatever was done to it, and lets go of those that an
    /// animation held. This comes before somebody gets up.
    pub fn restore_mass(&self, engine: &mut Engine, who: ActorKey) {
        let Some(limp) = self.get(who) else { return };
        for body in limp.bodies(engine).to_vec() {
            engine.hold(body, false);
            let own = engine.details(body).map(|body| body.weight).filter(|weight| weight.is_known());
            if let Some(weight) = own {
                engine.change(body, Change::Mass(weight.kilograms));
            }
        }
    }

    /// Lets the joints of somebody be bent as far as they are now, and takes that back within some seconds. An animation
    /// can bend them more than they allow.
    pub fn ease_joints(&self, engine: &mut Engine, who: ActorKey) {
        /// For how many seconds.
        const SECONDS: f32 = 3.0;

        if let Some(limp) = self.get(who) {
            engine.ease_joints(limp.system(), SECONDS);
        }
    }

    /// The box around all parts of the ragdoll of somebody, in which a camera should have them.
    pub fn bounds(&self, engine: &Engine, who: ActorKey) -> Option<f4_physics::Bounds> {
        let bounds = self.get(who)?.bodies(engine).iter().filter_map(|&body| Some(engine.body(body)?.bounds));
        bounds.reduce(|one, other| f4_physics::Bounds { min: one.min.min(other.min), max: one.max.max(other.max) })
    }
}

/// Whether a body is one of some, or held together with one for good.
fn is_held_with_any(engine: &Engine, body: BodyKey, some: &[BodyKey]) -> bool {
    some.contains(&body)
        || engine.motion(body).is_some_and(|motion| motion.bodies.iter().any(|other| some.contains(other)))
}
