//! What explosions ask about the world.

use f4_ai::perks::Place;
use f4_forms::{Any, Link, physics::MaterialType, projectile::Projectile};
use f4_physics::BodyKey;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Explosion, Movable, Origin, Owner, Touched, TouchedLimb};
use crate::hit;

/// What explosions ask about the world.
pub trait Surroundings {
    /// What perks of the player's make of a number: of the [size](PLAYER_SCALE) of their explosions, and of the
    /// [damage](SHOT_IN_VATS) of explosives that they shoot at in V.A.T.S.
    fn ask_player_perks(&mut self, place: Place, number: f32) -> f32;

    /// Whether V.A.T.S. runs, and then the camera.
    fn vats_camera(&self) -> Option<Vec3>;

    /// The player.
    fn player(&self) -> (ReferenceKey, Vec3);

    /// How the model is now. It is asked for in each frame until one sees it.
    fn model(&mut self, explosion: &Explosion) -> Model;

    /// Begins to play one of its sounds, and gives whether that works.
    fn play(&mut self, explosion: &Explosion, sound: Link<Any>) -> bool;

    /// How many seconds its longest sound has, once that is known for all of them.
    fn seconds_of_sounds(&self, explosion: &Explosion) -> Option<f32>;

    /// The sounds of the explosion that one hears below water, which is one of the default objects.
    fn sounds_under_water(&self) -> [Option<Link<Any>>; 2];

    /// How high the water of its cell is.
    fn water_level(&self, place: Vec3) -> Option<f32>;

    /// The places of all objects at a place that are water.
    fn water_objects(&self, place: Vec3) -> Vec<Vec3>;

    /// Every body within a ball around a place, the nearest first.
    fn touch(&mut self, middle: Vec3, radius: f32) -> Vec<Touched>;

    /// The parts of somebody's body near that ball.
    fn touch_limbs(&mut self, who: ReferenceKey, middle: Vec3, radius: f32) -> Vec<TouchedLimb>;

    /// Whether an explosion spares somebody: ghosts, and those whom its owner cannot hurt.
    fn is_spared(&self, who: ReferenceKey, owner: Option<ReferenceKey>) -> bool;

    /// Whether something cannot be hurt any more, as it is gone or switched off.
    fn is_gone(&self, who: ReferenceKey) -> bool;

    /// Where something is.
    fn place(&self, who: ReferenceKey) -> Vec3;

    /// The middle of the model of somebody or something, or of the pose of somebody. Nothing if it has none.
    fn middle(&self, who: ReferenceKey) -> Option<Vec3>;

    /// What a line meets on its way to somebody, the nearest first, apart from the explosion itself: which part of the
    /// way is before it, and what it belongs to.
    fn on_way(&self, way: [Vec3; 2], to: ReferenceKey) -> Vec<(f32, Option<ReferenceKey>)>;

    /// How somebody is who was reached.
    fn person(&self, who: ReferenceKey) -> Person;

    /// Whether an object has health of its own that can be used up.
    fn is_breakable(&self, what: ReferenceKey) -> bool;

    /// Hurts somebody with so much of the full power, and gives how much health that took:
    /// [`Bout::explosion`](hit::Bout::explosion), with the [`blast`](Explosion::blast).
    fn hurt(&mut self, explosion: &Explosion, who: ReferenceKey, blast: &hit::Blast<'static>) -> f32;

    /// The body and mass of something that it pushes. Nothing if that is gone.
    fn movable(&self, body: BodyKey) -> Option<Movable>;

    /// Everything that a line meets, the nearest first.
    fn look(&self, from: Vec3, direction: Vec3, length: f32) -> Vec<Seen>;

    /// How much the skill is that a weapon depends on. Nothing if it depends on none, or nobody has it.
    fn skill(&self, owner: Owner, weapon: Origin) -> Option<f32>;

    /// Everybody within a distance of a place, as the owner of a chain sees them.
    fn people_near(&self, place: Vec3, distance: f32, owner: Owner) -> Vec<Candidate>;

    /// Whether no wall is between a place and somebody, as explosions of magic look for it.
    fn is_open(&self, place: Vec3, who: ReferenceKey) -> bool;

    /// Where somebody stands, and how tall they are. Nothing if they are gone.
    fn stands(&self, who: ReferenceKey) -> Option<(Vec3, f32)>;

    /// Where something has to be aimed that flies from a place to somebody: heading and pitch.
    fn aim(&self, projectile: Link<Projectile>, from: Vec3, to: ReferenceKey) -> [f32; 2];
}

/// Where perks change how large the explosions of the player are.
pub const PLAYER_SCALE: Place = Place(100);
/// Where perks change how much explosives do that the player shoots at in V.A.T.S.
pub const SHOT_IN_VATS: Place = Place(144);

/// The model of an explosion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Model {
    /// It has none. Nothing happens then, as in the original.
    None,
    /// It is not loaded yet.
    Loading,
    /// It is there.
    Ready {
        /// How far from its middle the model says that it reaches.
        blast_radius: Option<f32>,
        /// How many seconds its animation takes.
        seconds: Option<f32>,
        /// After how many seconds it reaches others.
        reaches_at: f32,
    },
}

/// How somebody is whom an explosion reaches.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Person {
    /// Whether they are dead, or will be.
    pub is_dead: bool,
    /// Whether they cannot be knocked down.
    pub stands_firm: bool,
    /// Their health now.
    pub health: f32,
    /// Their health without wounds and effects.
    pub full_health: f32,
    /// Whether they turn into a puddle, so that nothing pushes them.
    pub is_melting: bool,
}

/// Somebody near the last one in a chain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    /// Who.
    pub key: ReferenceKey,
    /// Where they stand.
    pub place: Vec3,
    /// How tall they are.
    pub height: f32,
    /// Whether nothing can come of it, as they have no model, are a ghost or are dead.
    pub is_out: bool,
    /// Whether they are with the player.
    pub is_with_player: bool,
    /// Whether the owner of the chain may attack them.
    pub is_enemy: bool,
}

/// Something that a line meets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    /// The body.
    pub body: BodyKey,
    /// The direction away from its surface. It can be undefined.
    pub normal: Vec3,
    /// Whether it was met from the inside.
    pub is_inside: bool,
    /// Whether it belongs to somebody.
    pub is_person: bool,
    /// What it is made of.
    pub material: Option<Link<MaterialType>>,
}
