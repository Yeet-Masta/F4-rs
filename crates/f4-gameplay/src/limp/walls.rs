//! Limbs that are stuck in walls, and how they get out.
//!
//! An animation moves bones through anything. When somebody turns limp then, a hand may be behind a wall with the rest of
//! them before it, and joints would pull forever. So for some seconds, a ray goes from each bone to the one that hangs on
//! it. If something is in the way, all bones from there on go [through](Engine::let_through) everything, and the bone
//! before the wall is pushed away from it. As soon as no ray meets anything, that is over for good.

use f4_core::settings::settings;
use f4_physics::{BodyKey, Change, Engine, Filter, Hit, Layers, METER, Motion, Physics, Ray, Sought, SystemKey};
use glam::Vec3;

use super::{LimpBody, is_off};

settings! {
    /// How ragdolls are kept out of walls.
    pub struct WallSettings {
        /// For how many seconds limbs are looked for.
        seconds: f32 = Ini("fDetectionUpdateTimeSec:RagdollAnim", 5.0),
        /// How fast a bone should leave a wall, in meters a second.
        speed: f32 = Ini("fDesiredVel:RagdollAnim", 1.5),
        /// How hard it is pushed at most, as kilograms times meters a second.
        longest_push: f32 = Ini("fImpulseLimit:RagdollAnim", 15.0),
    }
}

/// Looks for limbs that are stuck.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walls {
    /// For how many seconds it still does.
    left: f32,
    /// Whether any limb may still be stuck.
    is_stuck: bool,
}

/// What is known of a bone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Bone {
    #[default]
    Free,
    /// Something is between it and a bone that hangs on it.
    Stuck(Wall),
    /// It hangs on one that is stuck.
    Behind,
}

/// Where a ray met something.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wall {
    point: Vec3,
    normal: Vec3,
}

impl Walls {
    /// Looks for stuck limbs for some seconds.
    pub fn new(seconds: f32) -> Self {
        Self { left: seconds, is_stuck: true }
    }
}

/// Lets all parts of a ragdoll touch things again.
pub fn free(engine: &mut Engine, system: SystemKey) {
    for body in engine.bodies(system).to_vec() {
        engine.let_through(body, false);
    }
}

impl LimpBody {
    /// Looks for limbs that are stuck and pushes them out, as long as it is time for that. `seconds` is how long the frame
    /// is.
    pub(super) fn keep_out_of_walls(&mut self, engine: &mut Engine, settings: &WallSettings, seconds: f32) {
        let Some(walls) = self.walls else { return };
        if walls.left <= 0.0 {
            free(engine, self.system);
            self.walls = None;
            return;
        }
        let mut is_stuck = walls.is_stuck;
        if is_stuck && self.is_there(engine) && self.is_loose(engine) {
            let bones = self.find_stuck(engine);
            is_stuck = bones.iter().any(|bone| *bone != Bone::Free);
            for (body, bone) in self.bodies(engine).to_vec().into_iter().zip(bones) {
                engine.let_through(body, bone != Bone::Free);
                if let Bone::Stuck(wall) = bone {
                    push_out(engine, body, wall, settings);
                }
            }
        }
        self.walls = Some(Walls { left: walls.left - seconds, is_stuck });
    }

    /// Whether no part is held by the game.
    fn is_loose(&self, engine: &Engine) -> bool {
        let is_dynamic = |&body: &BodyKey| engine.body(body).is_none_or(|body| body.motion == Motion::Dynamic);
        self.bodies(engine).iter().all(is_dynamic)
    }

    fn find_stuck(&self, engine: &Engine) -> Vec<Bone> {
        let bodies = self.bodies(engine);
        let parents: Vec<_> = self.ragdoll.parents().collect();
        let mut places = Vec::with_capacity(parents.len());
        for (&body, parent) in bodies.iter().zip(&parents) {
            let own = engine.body(body).map_or(Vec3::ZERO, |body| body.pose.position);
            // What came off is where it was, and not on the way to anywhere.
            let is_gone = is_off(engine, body) || engine.details(body).is_none_or(|body| !body.is_added);
            places.push(parent.filter(|_| is_gone).map_or(own, |parent: usize| places[parent]));
        }
        let group = bodies.first().and_then(|&body| engine.world().filter(body)).map_or(0, |filter| filter.group);

        let mut bones = vec![Bone::Free; parents.len()];
        let mut walls = vec![None; parents.len()];
        for (bone, parent) in parents.iter().enumerate() {
            let Some(parent) = *parent else { continue };
            // Of several, the last one counts.
            walls[parent] = wall_between(engine, places[parent], places[bone], group).or(walls[parent]);
        }
        for (bone, parent) in parents.iter().enumerate() {
            let hangs_on_stuck = parent.is_some_and(|parent| bones[parent] != Bone::Free);
            bones[bone] = match walls[bone] {
                _ if hangs_on_stuck => Bone::Behind,
                Some(wall) => Bone::Stuck(wall),
                None => Bone::Free,
            };
        }
        bones
    }
}

/// What is between two bones, as seen from the first one or else from the second one.
fn wall_between(engine: &Engine, from: Vec3, to: Vec3, group: u16) -> Option<Wall> {
    if from == to {
        return None;
    }
    let sought = Sought { filter: Filter { layer: Layers::DEAD_BIPED, group, ..Filter::default() }, layers: None };
    [(from, to), (to, from)].into_iter().find_map(|(from, to)| {
        let mut hits = Vec::new();
        engine.world().ray_all(&Ray { from, to, sought }, &mut hits);
        let hit = hits.into_iter().find(|hit| is_wall(engine, hit))?;
        Some(Wall { point: hit.point, normal: hit.normal })
    })
}

/// Whether limbs can be stuck in something. They cannot in people, in water and in triggers.
fn is_wall(engine: &Engine, hit: &Hit) -> bool {
    /// The groups of things that nothing is stuck in. The first one is that of water. It is not known what has the second.
    const NO_WALLS: [u16; 2] = [2, 5];
    const PEOPLE: [u8; 3] = [Layers::BIPED, Layers::DEAD_BIPED, Layers::BIPED_ALONE];

    let filter = engine.world().filter(hit.body).unwrap_or_default();
    !PEOPLE.contains(&filter.layer) && !NO_WALLS.contains(&filter.group) && !engine.triggers().contains(&hit.body)
}

/// Pushes a bone away from a wall, so that it leaves it with the speed that it should have.
fn push_out(engine: &mut Engine, body: BodyKey, wall: Wall, settings: &WallSettings) {
    let Some(motion) = engine.motion(body) else { return };
    if motion.inverse_mass <= 0.0 {
        return;
    }
    let speed = motion.velocity_at(wall.point / METER).dot(wall.normal);
    let impulse = (settings.speed - speed) / motion.inverse_mass;
    let impulse = impulse.clamp(-settings.longest_push, settings.longest_push);
    engine.change(body, Change::Push { impulse: wall.normal * impulse * METER, at: Some(wall.point) });
}
