//! What places and targets have to know of the world.

use f4_forms::{Any, FormId, Link, cell::Cell, keyword::Keyword, placed::Shape, quest::Quest, world::World};
use f4_world::ReferenceKey;
use glam::Vec3;

/// Answers what places and targets have to know of the world.
pub trait Surroundings {
    /// The reference with a number, if it is in the world now.
    fn reference(&self, id: FormId) -> Option<ReferenceKey>;

    /// The number of a reference, if it is still there.
    fn id(&self, reference: ReferenceKey) -> Option<FormId>;

    /// What is known of a reference, if it is still there.
    fn presence(&self, reference: ReferenceKey) -> Option<Presence>;

    /// What a reference is linked to for a keyword, or without one.
    fn linked(&self, reference: ReferenceKey, keyword: Option<Link<Keyword>>) -> Option<ReferenceKey>;

    /// Where the editor put a reference.
    fn origin(&self, reference: ReferenceKey) -> Option<Spot>;

    /// Where somebody was when their package began.
    ///
    /// Whoever begins the package has to note that first. Without a note it is the place where they are now, in no
    /// [space](Spot::space).
    fn package_start(&self, reference: ReferenceKey) -> Spot;

    /// Who or what an alias of a quest stands for.
    fn alias(&self, quest: Link<Quest>, alias: u32) -> Option<ReferenceKey>;

    /// One of those that an alias for several references stands for, counted from 0.
    fn alias_member(&self, quest: Link<Quest>, alias: u32, index: u32) -> Option<ReferenceKey>;

    /// The marker of the location that an alias stands for.
    fn alias_marker(&self, quest: Link<Quest>, alias: u32) -> Option<ReferenceKey>;

    /// Whether a cell is a room or a part of a world, if it exists.
    fn space(&self, cell: Link<Cell>) -> Option<Space>;

    /// Where somebody arrives who goes to a cell without a door.
    fn entrance(&self, cell: Link<Cell>) -> Vec3;

    /// The world whose land a world has, which can be itself.
    fn land(&self, world: Link<World>) -> Link<World>;

    /// The ground at a position in the cell of a reference.
    ///
    /// Only ground that one can walk on counts, at most so far above or below the position.
    fn ground(&self, reference: ReferenceKey, position: Vec3, above: f32, below: f32) -> Option<Vec3>;

    /// Whether somebody is in a trigger. There is no answer for what cannot be a trigger at all.
    fn is_in_trigger(&self, trigger: ReferenceKey, reference: ReferenceKey) -> Option<bool>;
}

/// What can contain things: two of them are only near each other if they are in the same one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    /// A room.
    Room(Link<Cell>),
    /// A world outdoors.
    World(Link<World>),
}

/// A position somewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// Where it is.
    pub position: Vec3,
    /// The direction in which somebody looks there, as an angle from north in radians.
    pub heading: f32,
    /// What it is in, if that is known.
    pub space: Option<Space>,
}

/// What is known of a reference that is in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Presence {
    /// Where it is.
    pub position: Vec3,
    /// How it is turned around each axis, in radians.
    pub angle: Vec3,
    /// How many times as large as its model it is.
    pub scale: f32,
    /// The cell that it is in.
    pub cell: Option<Link<Cell>>,
    /// The room or the world that it is in.
    pub space: Option<Space>,
    /// Whether its cell is loaded.
    pub is_cell_loaded: bool,
    /// What it is one of.
    pub base: Option<Link<Any>>,
    /// What it is for those who go there.
    pub kind: Kind,
    /// Its shape, if it is an area that cannot be seen.
    pub shape: Option<Shape>,
    /// How large it is around its middle.
    pub radius: f32,
    /// Whether it is deleted, or is not there for now.
    pub is_absent: bool,
    /// Whether it can move.
    pub can_move: bool,
    /// Whether it floats in the air, as some creatures do.
    pub floats: bool,
}

/// What a reference is for those who go there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A marker without a direction.
    Marker,
    /// A marker that says where to look.
    HeadingMarker,
    /// A marker where people do something for a while.
    IdleMarker,
    /// Something to sit, sleep or work at.
    Furniture,
    /// Somebody.
    Actor,
    /// Anything else.
    Object,
}
