//! What crimes need to know about people.

use f4_forms::{FormId, Link, faction::Faction};
use f4_world::{ActorKey, ReferenceKey, ownership::Who};

use crate::factions::{Factions, Member};

/// What crimes need to know about people and things. Other parts of the game answer.
pub trait People {
    /// The player.
    fn player(&self) -> ActorKey;

    /// The factions of people of whom there is only one.
    fn factions(&self) -> &Factions;

    /// Somebody, as far as factions go.
    fn member(&self, who: ActorKey) -> Member<'_>;

    /// How somebody is.
    fn condition(&self, who: ActorKey) -> Condition;

    /// Those near the player, whom the game looks at most closely, always in the same order.
    fn near(&self) -> &[ActorKey];

    /// All whom the game moves at all, also those who are further away.
    fn loaded(&self) -> &[ActorKey];

    /// The only actor with a base of which there is only one, if they exist.
    fn only_one(&self, person: FormId) -> Option<ActorKey>;

    /// How well somebody notices somebody else. They do not if it is 0 or less.
    fn detection(&self, observer: ActorKey, other: ActorKey) -> i32;

    /// How well the player is noticed by whoever near them notices them best.
    fn best_detection_of_player(&self) -> i32;

    /// Whether it was worked out already if somebody notices somebody else.
    fn has_looked_for(&self, observer: ActorKey, other: ActorKey) -> bool;

    /// Whether somebody attacks somebody else.
    fn would_attack(&self, who: ActorKey, whom: ActorKey, cause: Cause) -> bool;

    /// Whether somebody helps somebody else in a fight.
    fn would_help(&self, who: ActorKey, whom: ActorKey) -> bool;

    /// Whom a person or thing belongs to, with its [surroundings](f4_world::ownership::Around).
    fn owner(&self, what: ReferenceKey) -> Option<Who>;

    /// The actor with this number, if they are in the world.
    fn numbered(&self, actor: FormId) -> Option<ActorKey>;

    /// The actor that a reference is, if it is one.
    fn as_actor(&self, what: ReferenceKey) -> Option<ActorKey>;

    /// Whether somebody is close enough to the player to want a fine for something that belongs to their faction.
    fn is_close_to_player(&self, who: ActorKey) -> bool;

    /// What it costs the player in favors to use a thing.
    fn favor_cost(&self, what: ReferenceKey) -> f32;

    /// The faction that wants to know of thefts where the player is, even if nobody saw them.
    fn faction_of_place(&self) -> Option<Link<Faction>>;
}

/// Why somebody may attack somebody else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// Nothing special.
    None,
    /// The other one hurt them or stole from them.
    Crime,
    /// The other one came too close.
    TooClose,
}

/// What somebody warns of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warning {
    /// Something was stolen from them.
    Theft,
    /// They noticed a hand in their pocket.
    Pickpocket,
}

/// How somebody is now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Condition {
    /// They are dead.
    pub is_dead: bool,
    /// They are dead, or essential and wait until they are well again.
    pub is_down: bool,
    /// They are unconscious.
    pub is_unconscious: bool,
    /// They are not there for now, or for good.
    pub is_gone: bool,
    /// They are paralyzed.
    pub is_paralyzed: bool,
    /// Somebody rides on them.
    pub is_ridden: bool,
    /// Somebody else commands them, such as after a spell.
    pub is_commanded: bool,
    /// They follow the player.
    pub is_teammate: bool,
    /// They guard a place for a faction.
    pub is_guard: bool,
    /// They fight.
    pub is_in_combat: bool,
    /// They fight against a guard.
    pub fights_guard: bool,
    /// They are alarmed because of a crime.
    pub is_alarmed: bool,
    /// They warn somebody, and do not do more yet.
    pub warns_of: Option<Warning>,
    /// They look for an enemy whom they lost.
    pub is_searching: bool,
    /// They carry something in front of them. Only the player can.
    pub is_carrying: bool,
    /// They are in the middle of a kill that the camera follows.
    pub is_in_kill_move: bool,
    /// They belong to a faction whose members fight each other without that being a crime.
    pub is_combatant: bool,
    /// They are allowed to say something.
    pub can_talk: bool,
    /// They take part in a scene.
    pub is_in_scene: bool,
    /// They sneak so well that nobody can catch them.
    pub sneaks_perfectly: bool,
    /// The game looks at them most closely, as they are near the player.
    pub is_near: bool,
    /// There is only one of them.
    pub is_unique: bool,
    /// Quests do not hear if something happens to them.
    pub is_unimportant: bool,
}
