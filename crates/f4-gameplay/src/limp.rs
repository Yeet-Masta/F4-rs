//! Limp bodies: ragdolls in the world of a cell, which go along with the behavior graphs of their actors.
//!
//! This is where animation and physics meet. `f4-animation` says what a ragdoll should do and knows no bodies, and
//! `f4-physics` moves bodies and knows no bones.
//!
//! | For | There is |
//! |---|---|
//! | Somebody gets a model with a ragdoll, or loses it | [`LimpBodies::add`], [`LimpBodies::remove`] |
//! | They turn limp, or get up again | [`LimpBodies::show`], [`LimpBodies::hide`], and [`world`] for layers and motions |
//! | A frame | [`LimpBodies::listen`], which [`CellPhysics::update`](f4_world::physics::CellPhysics::update) is given |
//! | Limbs that are stuck in a wall | [`walls`] |
//! | A graph that waits until something touches the ragdoll | [`LimpBodies::is_touched`] |
//! | The functions of scripts | [`scripts`] |
//!
//! # A frame
//!
//! 1. Graphs play. What came of it is a [`Played`] for each, in the order in which they played.
//! 2. [`CellPhysics::update`](f4_world::physics::CellPhysics::update) makes its steps, with what
//!    [`listen`](LimpBodies::listen) returns as its first listener. Before the first step, stuck limbs are looked for and
//!    graphs say what bodies do. After the last one, actors take over how their ragdolls lie.
//! 3. [`LimpBodies::taken`] has the new poses and places.

mod orders;
pub mod scripts;
#[cfg(test)]
mod tests;
mod touch;
pub mod walls;
pub mod world;

use std::sync::Arc;

use f4_animation::{
    Placement, Pose, Ragdoll,
    graph::RagdollControls,
    ragdoll::{Driver, Scene, Taken},
};
use f4_physics::{BodyKey, Change, Engine, Physics, SystemKey, Velocity, engine::Start};
use f4_world::{
    ActorKey,
    physics::{Listener, Moment, Pace, Steps},
};
use glam::Vec3;

pub use self::walls::{WallSettings, Walls};

/// The ragdolls of all actors that have one, in the world of one cell.
#[derive(Clone, Debug, Default)]
pub struct LimpBodies {
    /// In the order in which they came. There are never many.
    all: Vec<(ActorKey, LimpBody)>,
    settings: WallSettings,
    taken: Vec<(ActorKey, Taken)>,
}

/// The ragdoll of somebody, whose bodies exist as long as the model does.
#[derive(Clone, Debug)]
pub struct LimpBody {
    ragdoll: Arc<Ragdoll>,
    system: SystemKey,
    driver: Driver,
    /// Looks for limbs in walls, for a while after the ragdoll began.
    walls: Option<Walls>,
    /// Which bodies something has touched in this frame.
    touched: Vec<bool>,
}

/// What the graph of somebody has played for a frame.
#[derive(Clone, Copy, Debug)]
pub struct Played<'a> {
    /// Who it is.
    pub who: ActorKey,
    /// What the graph says about the ragdoll.
    pub controls: &'a RagdollControls,
    /// The bones of the actor, each in the space of its parent.
    pub pose: &'a Pose,
    /// Where the actor is in the world, and how large.
    pub place: Placement,
}

/// All ragdolls during the steps of a frame. See [`LimpBodies::listen`].
pub struct Listening<'a> {
    limp: &'a mut LimpBodies,
    played: &'a [Played<'a>],
    /// Whether something belongs to somebody, such as a weapon that they have just dropped.
    is_own: &'a dyn Fn(ActorKey, BodyKey) -> bool,
    /// How long the frame is, and how long each of its steps.
    steps: Steps,
    /// By how many seconds the picture of this frame is later than its last step.
    later: f32,
}

impl LimpBodies {
    /// No ragdolls yet.
    pub fn new(settings: WallSettings) -> Self {
        Self { settings, ..Self::default() }
    }

    /// Takes the ragdoll of somebody, whose bodies are a system in the world of physics. If they had one, this is the new
    /// one.
    pub fn add(&mut self, who: ActorKey, ragdoll: Arc<Ragdoll>, system: SystemKey) {
        self.remove(who);
        let touched = Vec::new();
        self.all.push((who, LimpBody { ragdoll, system, driver: Driver::default(), walls: None, touched }));
    }

    /// Forgets the ragdoll of somebody, as when their model goes or gets another one. Its bodies stay with whoever added
    /// them.
    pub fn remove(&mut self, who: ActorKey) {
        self.all.retain(|(other, _)| *other != who);
        self.taken.retain(|(other, _)| *other != who);
    }

    /// The ragdoll of somebody, if they have one.
    pub fn get(&self, who: ActorKey) -> Option<&LimpBody> {
        self.all.iter().find(|(other, _)| *other == who).map(|(_, body)| body)
    }

    fn get_mut(&mut self, who: ActorKey) -> Option<&mut LimpBody> {
        self.all.iter_mut().find(|(other, _)| *other == who).map(|(_, body)| body)
    }

    /// Lets the ragdoll of somebody take part in the world. Its bodies go on from where they were and as fast as they
    /// were, and its graph begins anew to say what they do. Returns whether it is there then.
    ///
    /// Parts that are [off](f4_physics::Filter::is_off) stay out, such as limbs that came off.
    pub fn show(&mut self, engine: &mut Engine, who: ActorKey) -> bool {
        let Some(body) = self.get_mut(who) else { return false };
        if !body.is_there(engine) {
            body.driver = Driver::default();
            let parts: Vec<_> = body.bodies(engine).iter().copied().filter(|&part| !is_off(engine, part)).collect();
            engine.show_bodies(&parts, Start::Awake);
        }
        body.is_there(engine)
    }

    /// Takes the ragdoll of somebody out of the world, but keeps its bodies.
    pub fn hide(&mut self, engine: &mut Engine, who: ActorKey) {
        if let Some(body) = self.get(who).filter(|body| body.is_there(engine)) {
            engine.hide(body.system);
        }
    }

    /// Puts the ragdoll of somebody to where a pose of theirs has it, and lets it lie still there. Somebody who was already
    /// dead when their cell was loaded begins like this.
    pub fn put(&mut self, engine: &mut Engine, played: &Played) {
        let Some(body) = self.get_mut(played.who) else { return };
        body.driver = Driver::default();
        let size = played.place.scale.x;
        let place = Placement { scale: Vec3::ONE, ..played.place };
        let pose = body.ragdoll.model_from_actor(played.pose);
        for (part, bone) in body.bodies(engine).to_vec().into_iter().zip(pose.bones) {
            let there = place * Placement { translation: bone.translation * size, ..bone };
            engine.change(part, Change::Pose(orders::pose_of(&there)));
            engine.change(part, Change::Velocity(Velocity::default()));
        }
    }

    /// Begins to look for limbs of somebody that are stuck in walls, as whenever they turn limp.
    pub fn watch_walls(&mut self, engine: &mut Engine, who: ActorKey) {
        let seconds = self.settings.seconds;
        let Some(body) = self.get_mut(who) else { return };
        walls::free(engine, body.system);
        body.walls = Some(Walls::new(seconds));
    }

    /// Lets the ragdolls of everybody who has played go along with their graphs during the steps of a frame.
    ///
    /// `is_own` says whether something belongs to somebody, such as a weapon that they have just dropped. Touching that
    /// does not count.
    pub fn listen<'a>(
        &'a mut self,
        played: &'a [Played<'a>],
        pace: &Pace,
        steps: &Steps,
        is_own: &'a dyn Fn(ActorKey, BodyKey) -> bool,
    ) -> Listening<'a> {
        self.taken.clear();
        self.all.iter_mut().for_each(|(_, body)| body.touched.clear());
        Listening { limp: self, played, is_own, steps: *steps, later: pace.left() }
    }

    /// How everybody lies after the last steps, in the order in which their graphs played. Nobody is here whose graph did
    /// not ask for their ragdoll.
    pub fn taken(&self) -> &[(ActorKey, Taken)] {
        &self.taken
    }

    /// Whether something touched a bone of somebody in the last steps, by the number that their graph has for it. This is
    /// for [`Graph::touch`](f4_animation::graph::Graph::touch).
    pub fn is_touched(&self, who: ActorKey, bone: usize) -> bool {
        self.get(who).is_some_and(|body| body.touched.get(body.ragdoll.bone(bone)) == Some(&true))
    }
}

impl LimpBody {
    /// Its bodies, of which the first ones are the bones.
    pub fn bodies<'a>(&self, engine: &'a Engine) -> &'a [BodyKey] {
        engine.bodies(self.system)
    }

    /// The system of its bodies.
    pub fn system(&self) -> SystemKey {
        self.system
    }

    /// Whether it takes part in the world now.
    pub fn is_there(&self, engine: &Engine) -> bool {
        self.bodies(engine).iter().any(|&body| engine.details(body).is_some_and(|body| body.is_added))
    }

    /// Whether it still looks for limbs in walls.
    pub fn watches_walls(&self) -> bool {
        self.walls.is_some()
    }

    /// Where its bones are in the world some seconds after the last step.
    fn bones(&self, engine: &Engine, later: f32) -> Pose {
        let place = |&body: &BodyKey| {
            let pose =
                if later == 0.0 { engine.body(body).map(|body| body.pose) } else { engine.predicted(body, later) };
            pose.map_or(Placement::IDENTITY, |pose| Placement {
                translation: pose.position,
                rotation: pose.rotation,
                scale: Vec3::ONE,
            })
        };
        Pose { bones: self.bodies(engine).iter().take(self.ragdoll.skeleton().bones().len()).map(place).collect() }
    }

    /// What the graph has played, as its driver wants it.
    fn scene<'a>(&'a self, played: &Played<'a>) -> Scene<'a> {
        Scene { ragdoll: &self.ragdoll, controls: played.controls, pose: played.pose, place: played.place }
    }

    /// Lets the bodies do what the graph wants in the next steps.
    fn drive(&mut self, engine: &mut Engine, played: &Played, seconds: f32) {
        let mut driver = std::mem::take(&mut self.driver);
        let orders = driver.drive(&self.scene(played), seconds);
        self.driver = driver;
        match orders {
            Some(orders) => orders::obey(engine, self.system, &self.ragdoll, &orders, seconds),
            // Motors would go on pulling to where they last did.
            None => engine.pull(self.system, &vec![None; self.ragdoll.skeleton().bones().len()]),
        }
    }

    /// Gives the actor the pose in which the ragdoll lies.
    fn take_over(&mut self, engine: &Engine, played: &Played, later: f32) -> Option<Taken> {
        let bones = self.bones(engine, later);
        let bodies = self.bodies(engine);
        let is_off = |bone: usize| bodies.get(bone).is_some_and(|&body| is_off(engine, body));
        let mut driver = std::mem::take(&mut self.driver);
        let taken = driver.take_over(&self.scene(played), &bones, &is_off);
        self.driver = driver;
        taken
    }
}

/// Whether a part touches nothing and does not count, as one of a limb that came off.
fn is_off(engine: &Engine, body: BodyKey) -> bool {
    engine.world().filter(body).is_none_or(|filter| filter.is_off)
}

impl Listener for Listening<'_> {
    fn before_all(&mut self, engine: &mut Engine) {
        let settings = self.limp.settings;
        for (_, body) in &mut self.limp.all {
            body.keep_out_of_walls(engine, &settings, self.steps.time);
        }
        for played in self.played {
            if let Some(body) = self.limp.get_mut(played.who).filter(|body| body.is_there(engine)) {
                body.drive(engine, played, self.steps.seconds);
            }
        }
    }

    fn between(&mut self, engine: &mut Engine, _: Moment) {
        touch::find(&mut self.limp.all, engine, self.is_own);
    }

    fn after_all(&mut self, engine: &mut Engine) {
        for played in self.played {
            let body = self.limp.get_mut(played.who).filter(|body| body.is_there(engine));
            if let Some(taken) = body.and_then(|body| body.take_over(engine, played, self.later)) {
                self.limp.taken.push((played.who, taken));
            }
        }
    }
}
