//! What the rules for using things ask the rest of the game.

use f4_forms::{Any, FormId, Link, condition::Conditions, keyword::Keyword};
use f4_world::{ActorKey, ReferenceKey, lock::Difficulty};

use crate::furnishings::opening::Movement;

/// What other parts of the game know about people and things.
///
/// Nothing changes while something is used, except for what is asked about locks: their keys are known by the record.
pub trait Surroundings {
    /// The state of somebody.
    fn user(&self, who: ActorKey) -> User;
    /// The name of a thing that players see.
    fn name(&self, thing: ReferenceKey) -> String;
    /// The name of whom something belongs to, if it belongs to anybody, as [`f4_world::References::owner`] finds them.
    fn owner_name(&self, thing: ReferenceKey) -> Option<String>;
    /// Whether a form has a label.
    fn base_has_keyword(&self, base: FormId, keyword: Link<Keyword>) -> bool;
    /// Whether a thing has a label: from its base, from a quest or from a script.
    fn has_keyword(&self, thing: ReferenceKey, keyword: Link<Keyword>) -> bool;
    /// Whose ashes something is.
    fn body_of(&self, ashes: ReferenceKey) -> Option<ReferenceKey>;
    /// Whether nothing is in a container or on a body.
    fn is_empty(&self, thing: ReferenceKey) -> bool;
    /// Whether the weapon, shield or light that somebody dropped as they died still lies there.
    fn has_dropped_something(&self, body: ReferenceKey) -> bool;
    /// Whether somebody has an item.
    fn has_item(&self, who: ActorKey, item: Link<Any>) -> bool;
    /// Whether somebody may use something: it is theirs, or that of a faction or friend. What belongs to nobody is for
    /// everybody, unless it `needs_owner`.
    fn may_use(&self, who: ActorKey, thing: ReferenceKey, needs_owner: bool) -> bool;
    /// Whether somebody can go through a door although it is locked. Not every lock that one may pass on the way can
    /// also be opened by using the door.
    fn can_pass_lock(&self, who: ActorKey, door: ReferenceKey, is_using: bool, is_moving: bool) -> bool;
    /// Whether somebody notices what somebody else does.
    fn is_seen(&self, who: ActorKey) -> bool;
    /// What is behind a door, if that is a cell.
    fn cell_behind(&self, door: ReferenceKey) -> Option<CellBehind>;
    /// The name that the map or the door itself has for the place behind it.
    fn place_behind(&self, door: ReferenceKey) -> String;
    /// The level of the place of something, or that of the player without one.
    fn level(&self, place: Option<ReferenceKey>) -> u16;
    /// Whether the perks of the player are enough for a lock.
    fn can_pick(&self, difficulty: Difficulty) -> bool;
    /// Whether the perks of the player are enough for a terminal.
    fn can_hack(&self, difficulty: Difficulty) -> bool;
    /// Whether a terminal does not let the player try again yet.
    fn is_locked_out(&self, terminal: ReferenceKey) -> bool;
    /// Whether something is near enough for the player to use it.
    fn is_in_reach(&self, thing: ReferenceKey) -> bool;
    /// Whether the player can take something from here while a companion waits for a command.
    fn can_be_taken_from_here(&self, thing: ReferenceKey) -> bool;
    /// Whether one can use the places of something, as with furniture, which needs its model for that.
    fn is_furniture(&self, thing: ReferenceKey) -> bool;
    /// Whether a place at furniture is free.
    fn has_free_place(&self, furniture: ReferenceKey) -> bool;
    /// Whether somebody else is at furniture.
    fn is_used_by_others(&self, furniture: ReferenceKey, who: ActorKey) -> bool;
    /// Whether somebody has an animation for furniture.
    fn knows_how_to_use(&self, who: ActorKey, furniture: ReferenceKey) -> bool;
    /// Whether a thing that physics moves did not fall over.
    fn is_upright(&self, thing: ReferenceKey) -> bool;
    /// Whether conditions are true for somebody and a thing.
    fn conditions_hold(&self, conditions: &Conditions, who: ActorKey, thing: ReferenceKey) -> bool;
    /// Whether the player has anything that can be changed at a workbench.
    fn has_something_to_modify(&self, workbench: ReferenceKey) -> bool;
    /// Whether an item tells the player something when they take it, and did not do so yet.
    fn will_be_featured(&self, item: ReferenceKey) -> bool;
    /// Whether a radio is on.
    fn is_radio_on(&self, radio: ReferenceKey) -> bool;
    /// Whether the player has something to say to a thing that talks. Otherwise the thing begins.
    fn can_address(&self, thing: ReferenceKey) -> bool;
    /// How many of a plant's fruits somebody gets, with perks.
    fn harvest_count(&self, who: ActorKey, product: Link<Any>) -> f32;
    /// How something is moving that opens and closes. `None` if it has no such animations.
    fn movement(&self, thing: ReferenceKey) -> Option<Movement>;
}

/// The player, as far as it matters for using things.
#[derive(Clone, Copy, Debug)]
pub struct Player {
    /// Who it is.
    pub key: ActorKey,
    /// Whether nothing can be used now because of what the camera does.
    pub cannot_use_anything: bool,
    /// Whether the player is a child.
    pub is_child: bool,
    /// The companion who waits for a command.
    pub commanded: Option<ActorKey>,
    /// Whether the player is choosing what the companion has to do something with.
    pub is_choosing_target: bool,
    /// Whether the player was sent to jail, and the time there is not over.
    pub is_sentenced: bool,
    /// Whether the player is breaking out of jail.
    pub is_escaping: bool,
    /// Whether the player can sleep or wait now.
    pub can_pass_time: bool,
    /// Whether the player sleeps or rests, during which others move without being seen.
    pub is_asleep: bool,
    /// Whether the game makes the player use something. Then they can go through doors although they ride.
    pub is_made_to_use: bool,
    /// Seconds until the next greeting can begin.
    pub greeting_pause: f32,
}

/// Somebody who uses something.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct User {
    /// Whether they think at all. Some people only stand there. Without a mind, they never fade, and have no orders.
    pub has_mind: bool,
    /// Whether they are near enough to be seen in everything that they do.
    pub is_near: bool,
    /// Whether they fight.
    pub is_in_combat: bool,
    /// Whether they appear or vanish.
    pub fade: Option<Fade>,
    /// The furniture that they are at, or on the way to.
    pub furniture: Option<ReferenceKey>,
    /// Whether they sit or sleep, or are about to, or get up.
    pub is_seated: bool,
    /// Whether an animation with a thing goes on.
    pub is_interacting: bool,
    /// Whether they ride.
    pub is_riding: bool,
    /// Whether they are told to take something.
    pub is_told_to_take: bool,
    /// Whether their race cannot open doors.
    pub cannot_open_doors: bool,
}

/// How somebody appears or vanishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fade {
    /// They appear.
    In,
    /// They vanish.
    Out,
    /// They come out of a door.
    Arriving,
    /// They go through a door.
    Leaving,
}

/// A cell behind a door.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellBehind {
    /// Whether it belongs to somebody.
    pub has_owner: bool,
    /// Whether it is a room.
    pub is_interior: bool,
    /// Whether everybody may go in.
    pub is_public: bool,
    /// Whether it belongs to the player, or to somebody who lets them in.
    pub is_for_player: bool,
}
