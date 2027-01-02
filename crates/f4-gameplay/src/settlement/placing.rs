//! What the player does with a thing while building: it is held, turned and moved, stands on the ground, snaps to other
//! parts, and is put down where it may stand.
//!
//! [`Item`] is what does not change while a thing is held. [`Placing::frame`] finds its place in each picture. What is
//! around it comes from [`Surroundings`].

mod deal;
mod frame;
mod ground;
mod group;
pub mod hands;
mod hold;
mod item;
pub mod looking;
mod magnet;
mod proxy;
mod snap;
pub mod steps;
mod support;
mod wall;
pub mod wire;

use std::fmt::Debug;

use f4_core::{maths::Transform, settings::settings};
use f4_physics::{BodyKey, Bounds, Filter, Hit, Physics, Ray, Sought};
use glam::Vec3;

pub use self::{
    deal::{Offer, Origin, Price, Settled, redundant_wires},
    frame::{Carried, Frame, Obstacle, Placing},
    ground::{Ceiling, Footing, Purpose},
    group::{Follower, Group, Load, Member, Selection, expand},
    hold::{Held, Hold, View},
    item::{Block, Description, Item, Traits},
    snap::{Joined, joined_at, shares_power_with},
    support::{Fall, Loose, Unsupported, goes_along, wait_to_fall},
};
use super::snapping::Point;

settings! {
    /// How building works.
    pub struct Rules {
        /// How steep something can be to stand on it, as the upward part of its normal.
        flattest: f32 = Ini("fWorkshopShapeCastMinNormal:Workshop", 0.8),
        /// How large a thing for walls counts at the most, in meters from its middle.
        wall_size: f32 = Ini("fWorkshopForwardCastMaxXYBound:Workshop", 0.75),
        /// How far above the ground the search for support begins.
        support_start: f32 = Ini("fWorkshopSupportedItemRayCastStart:Workshop", 16.0),
        /// How long it goes on down from there.
        support_length: f32 = Ini("fWorkshopSupportedItemRayCastLength:Workshop", 64.0),
        /// Which part of its size a thing needs support for.
        support_part: f32 = Ini("fWorkshopSupportedItemBoundsMult:Workshop", 0.9),
        /// Things that are not as high as this look for a ceiling above the eyes of the player.
        thin: f32 = Ini("fWorkshopThinItemCeilingCheckHeight:Workshop", 16.0),
        /// How uneven the lower side of a thing can be before its higher parts do not count, in meters.
        uneven: f32 = Ini("fWorkshopDropProxyMaxZDelta:Workshop", 1.0),
        /// How far a thing drops to the ground by itself, in meters.
        drop: f32 = Ini("fDropModeCastDist:Workshop", 1.0),
        /// How far away a point can be to snap to it, if the thing does not say so.
        snap_reach: f32 = Ini("fWorkshopItemConnectPointQueryRadius:Workshop", 48.0),
        /// How much smaller a thing counts on each side when it snaps.
        snap_margin: f32 = Ini("fWorkshopSnapIntersectAdjust:Workshop", 8.0),
        /// How far apart points of things that touch can be to count as snapped.
        touching: f32 = Ini("fWorkshopItemWouldBeSnappedDistance:Workshop", 8.0),
        /// Things with as many points as this do not look for others to snap to.
        most_points: u32 = Ini("uWorkshopSnapTargetOnlyThreshold:Workshop", 75),
        /// Whether things without points are laid on a grid beside others.
        uses_grid: bool = Ini("bWorkshopEnableGridBasedSnapping:Workshop", false),
        /// Whether components have to be there, but are not used up.
        keeps_components: bool = Ini("bInfiniteItems:Workshop", false),
        /// How far a thing can be held away.
        farthest: f32 = Game("fMaxPushAwayDistance", 1024.0),
        /// How far it is moved at once.
        move_speed: f32 = Ini("fItemHoldDistantSpeed:Workshop", 10.0),
        /// How far it is turned at once, in degrees.
        turn_speed: f32 = Ini("fItemRotationSpeed:Workshop", 5.0),
    }
}

/// What is around a thing that is being placed.
///
/// The thing itself and what moves along with it are not in the world of [`physics`](Self::physics).
pub trait Surroundings {
    /// Names something that stands there.
    type Thing: Copy + Debug + PartialEq;

    /// The bodies.
    fn physics(&self) -> &dyn Physics;
    /// What a body belongs to. Joined meshes and the ground can belong to nothing.
    fn owner(&self, body: BodyKey) -> Option<Self::Thing>;
    /// What something is like, or nothing if it is gone.
    fn neighbor(&self, thing: Self::Thing) -> Option<Neighbor<'_>>;
    /// Whether the player sees a place, or almost.
    fn is_in_view(&self, place: Vec3) -> bool;
    /// Whether a place is inside the settlement.
    fn is_inside(&self, place: Vec3) -> bool;
    /// What a surface is, by the number of its [material](f4_physics::Material::surface).
    fn soil(&self, surface: u32) -> Soil;
    /// How high the water is at a place, or that which the thing is in.
    fn water(&self, place: Vec3) -> Option<f32>;
    /// Whether a place is deep enough under water to count as such.
    fn is_under_water(&self, place: Vec3) -> bool;
    /// What the player looks at, if it could be moved.
    fn looked_at(&self) -> Option<Self::Thing>;
}

/// What a surface is for somebody who builds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Soil {
    /// Whether plants grow on it, and it can be stood on wherever it is.
    pub is_dirt: bool,
    /// Whether things can sink into it.
    pub is_soft: bool,
}

/// Something that stands in the world.
#[derive(Clone, Copy, Debug)]
pub struct Neighbor<'a> {
    /// What it is.
    pub kind: Kind,
    /// Where it is.
    pub place: Transform,
    /// The box around its model, in the space of the model.
    pub bounds: Bounds,
    /// The points of its mesh.
    pub points: &'a [Point<'a>],
    /// Whether it gives power to what it is snapped to.
    pub shares_power: bool,
    /// Whether parts can snap to it where a joined mesh is, or something else.
    pub ignores_others: bool,
    /// Whether it belongs to the settlement.
    pub is_member: bool,
    /// Whether it is moved along with the thing that is being placed.
    pub is_carried: bool,
    /// Whether what stands on it goes along when it is moved: it can be built or scrapped, and cannot be carried.
    pub takes_along: bool,
    /// How much room it [keeps clear](super::placement::ClearLimits::radius) around it. 0 for most things.
    pub clear: f32,
}

/// What something is, as far as it matters for building.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The ground outside.
    Land,
    /// Something that does not move, or a container.
    Solid {
        /// Whether things may be put on it. Otherwise, they can only stand on it where it is dirt.
        is_stackable: bool,
    },
    /// A tree. Things only stand on it where it is dirt.
    Tree,
    /// Grass or a plant, which is never in the way.
    Plant,
    /// A wire.
    Wire,
    /// A door.
    Door {
        /// Whether it has parts for the frame too.
        has_frame: bool,
    },
    /// Somebody.
    Person,
    /// The player.
    Player,
    /// Water that somebody has put there.
    Water,
    /// Anything else. Nothing stands on it.
    Other,
}

/// Layers of the game that decide about building. `f4_physics::Layers` has the others.
mod layer {
    pub const STATIC: u8 = 1;
    pub const ANIMATED: u8 = 2;
    pub const TRANSPARENT: u8 = 3;
    pub const CLUTTER: u8 = 4;
    pub const BIPED: u8 = 8;
    pub const TREES: u8 = 9;
    pub const PROPS: u8 = 10;
    pub const WATER: u8 = 11;
    pub const TRIGGER: u8 = 12;
    pub const TERRAIN: u8 = 13;
    pub const NOT_COLLIDABLE: u8 = 15;
    pub const GROUND: u8 = 17;
    pub const ACTOR_ZONE: u8 = 22;
    pub const TRANSPARENT_SMALL: u8 = 26;
    pub const LARGE_CLUTTER: u8 = 29;
    pub const CHARACTER: u8 = 30;
    pub const STAIR_HELPER: u8 = 31;
    pub const DEAD_BIPED: u8 = 32;
    pub const BIPED_ALONE: u8 = 33;
    pub const NAVIGATION_CUT: u8 = 49;
}

/// The group of all questions here. Nothing has it.
const QUESTIONS: u16 = 6;
/// The group of joined meshes.
const JOINED: u16 = 7;

/// Asks for bodies in some layers.
fn sought(layers: &[u8]) -> Sought {
    let layers = layers.iter().fold(0, |all, layer| all | 1_u64 << layer);
    Sought { filter: Filter { group: QUESTIONS, ..Filter::default() }, layers: Some(layers) }
}

/// What things can stand on.
fn floors() -> Sought {
    use layer::{ANIMATED, CLUTTER, GROUND, LARGE_CLUTTER, STATIC, TERRAIN, TRANSPARENT};
    sought(&[STATIC, ANIMATED, TRANSPARENT, CLUTTER, TERRAIN, GROUND, LARGE_CLUTTER])
}

/// Parts of people and what is around them, which is never in the way.
fn is_of_people(layer: u8) -> bool {
    use layer::{ACTOR_ZONE, BIPED, BIPED_ALONE, CHARACTER, DEAD_BIPED};
    matches!(layer, BIPED | ACTOR_ZONE | CHARACTER | DEAD_BIPED | BIPED_ALONE)
}

/// The filter of the body that was hit.
fn filter_of(around: &impl Surroundings, hit: &Hit) -> Filter {
    around.physics().body(hit.body).map(|body| body.filter).unwrap_or_default()
}

/// What a hit means for a thing that is held there.
enum InTheWay<T> {
    /// Nothing: grass, people, or what moves along.
    Never,
    /// Something that stands there.
    Thing(T, Kind),
    /// Something that is no thing, such as a joined mesh or the ground.
    Part,
}

/// What somebody who builds cares about in a hit.
fn in_the_way<S: Surroundings>(around: &S, hit: &Hit) -> InTheWay<S::Thing> {
    if is_of_people(filter_of(around, hit).layer) {
        return InTheWay::Never;
    }
    let Some(thing) = around.owner(hit.body) else { return InTheWay::Part };
    match around.neighbor(thing) {
        None => InTheWay::Never,
        Some(Neighbor { is_carried: true, .. } | Neighbor { kind: Kind::Plant | Kind::Player, .. }) => InTheWay::Never,
        Some(Neighbor { kind, .. }) => InTheWay::Thing(thing, kind),
    }
}

/// Everything that a line meets, the nearest first.
fn along(around: &impl Surroundings, [from, to]: [Vec3; 2], sought: Sought) -> Vec<Hit> {
    let mut hits = Vec::new();
    around.physics().ray_all(&Ray { from, to, sought }, &mut hits);
    hits
}

/// Adds something if it is not there yet.
fn add_new<T: PartialEq>(things: &mut Vec<T>, thing: T) {
    if !things.contains(&thing) {
        things.push(thing);
    }
}
