//! What the use of magic asks about somebody who fights, and about those around them.

use f4_forms::{Any, Link, actor_value::ActorValue, combat::EquipSlot, magic::MagicEffect, projectile::Projectile};
use f4_world::ActorKey;
use glam::Vec3;

use super::KnownMagic;
use crate::{
    combat::{
        aim::{Aim, Shot},
        controller::{AimKey, KeptKey},
        formulas::Temper,
        state::ThreatId,
        weapons::{Item, Object, Purse},
    },
    life::LifeState,
};

/// From where somebody casts. The numbers are those of saves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Source {
    /// The left hand, which is the one for most magic.
    Left = 0,
    /// The right hand.
    Right = 1,
    /// Neither, as with the voice.
    Other = 2,
    /// Nothing at all: it works at once.
    Instant = 3,
}

impl Source {
    /// All of them.
    pub const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Other, Self::Instant];
}

/// How far somebody is with what they cast.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Progress {
    /// They cast nothing.
    #[default]
    Idle,
    /// They want to cast, and the animation has to begin.
    Requested,
    /// It takes time before it can be released.
    Charging,
    /// It can be released.
    Ready,
    /// The animation that releases it has begun.
    Starting,
    /// It leaves the hand.
    Releasing,
    /// It hits. Magic that is held stays here.
    Hitting,
    /// It ended in another way.
    Failed,
}

/// Which of somebody's weapons count when it is asked how far they reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum With {
    /// Everything with which one can hurt others.
    Anything,
    /// Weapons with which one strikes.
    MeleeWeapons,
    /// All weapons but staffs, and bare hands.
    Weapons,
    /// Everything that can hurt others and that one sees in a menu.
    Items,
}

/// Somebody who fights and uses magic.
///
/// "They" are always this fighter. The methods stand in the order of the topics, and most answers are somewhere in the
/// program already: about magic in `f4_gameplay::magic`, about ranges and blows in the questions of combat.
pub trait Mage {
    /// Gives a key that nobody else has, for a new plan.
    fn new_key(&mut self) -> KeptKey;
    /// Takes back the key of a plan that is gone.
    fn drop_key(&mut self, key: KeptKey);
    /// An item of theirs, from [`Weapons::item`](crate::combat::weapons::Weapons::item).
    fn item(&self, key: KeptKey) -> Option<Item>;

    /// The magic in something: the spell itself, the enchantment of a staff, a potion.
    fn magic(&self, object: Object) -> Option<KnownMagic<'_>>;
    /// What their magic costs them.
    fn cost(&self, object: Object) -> f32;
    /// What something costs for both hands that costs so much for one.
    fn cost_for_both(&self, cost: f32) -> f32;
    /// From what magic is paid, if they cast it from there. Nothing if it is free.
    fn purse(&self, object: Object, source: Source) -> Option<Purse>;
    /// Whether magic is paid bit by bit while they hold it in their left hand.
    fn is_paid_while_held(&self, object: Object) -> bool;
    /// Whether an effect of magic could work on somebody: its conditions hold, and its archetype has nothing against
    /// them. Nobody at all can be asked about, too.
    fn suits(&self, object: Object, effect: u32, target: Option<ActorKey>) -> bool;
    /// Whether some magic works on somebody already.
    fn is_under(&self, person: ActorKey, magic: Link<Any>) -> bool;
    /// The part of an effect that somebody does not resist.
    fn part_let_through(&self, target: ActorKey, object: Object, effect: u32) -> f32;

    /// How much somebody has of an actor value.
    fn value(&self, person: ActorKey, value: Link<ActorValue>) -> f32;
    /// Which part of the whole that is.
    fn part(&self, person: ActorKey, value: Link<ActorValue>) -> f32;
    /// How much somebody has of it by nature.
    fn base_value(&self, person: ActorKey, value: Link<ActorValue>) -> f32;
    /// How much they have of it in the long run.
    fn permanent_value(&self, value: Link<ActorValue>) -> f32;
    /// How boldly they fight.
    fn temper(&self) -> Temper;

    /// Whether somebody is the player.
    fn is_player(&self, person: ActorKey) -> bool;
    /// Whom their group fights, in its order, as far as they are still there.
    fn opponents(&self) -> Vec<ActorKey>;
    /// Whom somebody fights.
    fn target_of(&self, person: ActorKey) -> Option<ActorKey>;
    /// Everybody near enough to the player to be fully there, in the game's order, without the player.
    fn neighbors(&self) -> Vec<ActorKey>;
    /// The player.
    fn player(&self) -> Option<ActorKey>;
    /// Whether their group searches for somebody.
    fn is_searching(&self) -> bool;
    /// Whether they stand in cover.
    fn is_in_cover(&self) -> bool;
    /// Whether they can get so near to their target.
    fn can_reach_target(&self, range: f32) -> bool;
    /// Whether it is so dark that they need light.
    fn is_dark(&self) -> bool;
    /// Whether a danger is something that flies.
    fn flies(&self, danger: ThreatId) -> bool;

    /// How alive somebody is.
    fn life(&self, person: ActorKey) -> LifeState;
    /// Whether somebody is there and not turned off or deleted.
    fn is_present(&self, person: ActorKey) -> bool;
    /// Somebody's level.
    fn level(&self, person: ActorKey) -> u16;
    /// Whether somebody staggers.
    fn is_staggering(&self, person: ActorKey) -> bool;
    /// Whether one of somebody's limbs is crippled.
    fn is_crippled(&self, person: ActorKey) -> bool;
    /// Whether magic can wake somebody, who has to be dead for it.
    fn can_be_woken(&self, person: ActorKey) -> bool;
    /// Whether somebody has something in their hands that can be taken away.
    fn can_be_disarmed(&self, person: ActorKey) -> bool;
    /// How high somebody is.
    fn height(&self, person: ActorKey) -> f32;

    /// Where somebody stands.
    fn place(&self, person: ActorKey) -> Vec3;
    /// The square of the distance between two people.
    fn distance_squared(&self, one: ActorKey, other: ActorKey) -> f32;
    /// The square of the distance between somebody and a place.
    fn distance_squared_to(&self, person: ActorKey, place: Vec3) -> f32;
    /// How far the bodies of two people reach together.
    fn extents(&self, one: ActorKey, other: ActorKey) -> f32;
    /// Whether an explosion at a place would reach somebody.
    fn blast_reaches(&self, place: Vec3, person: ActorKey) -> bool;
    /// Whether somebody looks at a place. `cone` is the whole angle that they see, in radians.
    fn faces(&self, person: ActorKey, place: Vec3, cone: f32) -> bool;
    /// Whether somebody aims at somebody else, within an arc in radians.
    fn aims_at(&self, person: ActorKey, other: ActorKey, arc: f32) -> bool;

    /// How far somebody can attack somebody else with what they have, from the middle of one body to that of the
    /// other. 0 if they have nothing for it.
    fn range(&self, attacker: ActorKey, victim: ActorKey, with: With) -> f32;
    /// How far somebody would like to be from somebody else to attack them.
    fn wanted_range(&self, attacker: ActorKey, victim: ActorKey) -> f32;
    /// Whether somebody can attack somebody else from where they stand, or could after they came nearer by `margin`.
    fn is_in_range(&self, attacker: ActorKey, victim: ActorKey, margin: f32) -> bool;
    /// How far something flies.
    fn flight_range(&self, projectile: Link<Projectile>) -> f32;
    /// Whether somebody has a weapon to strike with, or nothing.
    fn fights_hand_to_hand(&self, person: ActorKey) -> bool;
    /// Whether somebody attacks, in whatever way.
    fn is_attacking(&self, person: ActorKey) -> bool;
    /// Whether somebody strikes.
    fn is_striking(&self, person: ActorKey) -> bool;
    /// Whether a blow of somebody has just begun.
    fn begins_to_strike(&self, person: ActorKey) -> bool;
    /// Whether the blow of somebody will hit somebody else, as far as its direction goes.
    fn strikes_at(&self, attacker: ActorKey, victim: ActorKey) -> bool;
    /// Whether somebody shoots, or is about to.
    fn is_shooting(&self, person: ActorKey) -> bool;
    /// How far somebody is with each of their weapons.
    fn attack_stages(&self, person: ActorKey) -> Vec<u32>;
    /// Whether somebody protects themselves with a weapon or a shield.
    fn is_blocking(&self, person: ActorKey) -> bool;
    /// Whether somebody casts anything.
    fn is_casting(&self, person: ActorKey) -> bool;
    /// What somebody casts from somewhere, and how far they are with it.
    fn casts(&self, person: ActorKey, source: Source) -> (Option<KnownMagic<'_>>, Progress);

    /// The score that a weapon out of nothing would have. See
    /// [`Weapons::score_of`](crate::combat::weapons::Weapons::score_of).
    fn score(&self, weapon: Link<Any>) -> f32;
    /// How far such a weapon would reach.
    fn weapon_range(&self, weapon: Link<Any>) -> f32;
    /// How far up an effect explodes, as a part of the height of whoever has it.
    fn explosion_height(&self, effect: &MagicEffect) -> Option<f32>;

    /// The hand or what else they cast from, for something in a slot.
    fn source_of(&self, slot: Option<Link<EquipSlot>>) -> Source;
    /// Whether a spell is the one that they have chosen for their right hand.
    fn has_in_right_hand(&self, magic: Link<Any>) -> bool;
    /// What they cast from somewhere at the moment.
    fn cast_now(&self, source: Source) -> Option<Link<Any>>;
    /// How far they are with it.
    fn progress(&self, source: Source) -> Progress;
    /// For how many seconds they have held it.
    fn held_seconds(&self, source: Source) -> f32;
    /// What it costs them.
    fn cost_now(&self, source: Source) -> f32;
    /// Whether they can cast from there: nothing keeps them from it, and their hand is ready.
    fn can_cast(&self, source: Source) -> bool;
    /// Whether they cast with both hands.
    fn casts_with_both(&self) -> bool;
    /// How many seconds the animation takes until what they cast leaves the hand, if it says so.
    fn release_seconds(&self, source: Source) -> Option<f32>;
    /// Begins to cast at somebody, without paying for it yet. Says whether that worked.
    fn begin_cast(&mut self, source: Source, magic: Link<Any>, target: Option<ActorKey>) -> bool;
    /// Begins to cast what both hands have.
    fn begin_cast_with_both(&mut self, target: Option<ActorKey>) -> bool;
    /// Casts something that works at once.
    fn cast_at_once(&mut self, magic: Link<Any>, target: Option<ActorKey>);
    /// Releases what is ready.
    fn release(&mut self, source: Source);
    /// Breaks off what they cast.
    fn interrupt(&mut self, source: Source);

    /// What they would shoot with if they cast something from there.
    fn shot(&self, projectile: Option<Link<Projectile>>, magic: Link<Any>, source: Source, range: f32) -> Shot;
    /// Gives them another aim.
    fn add_aim(&mut self, aim: Aim) -> AimKey;
    /// Brings an aim up to date, if it is time for that. See [`Aim::update_if_due`].
    fn update_aim(&mut self, aim: AimKey);
    /// Takes an aim away.
    fn remove_aim(&mut self, aim: AimKey);
    /// An aim of theirs, to change it.
    fn aim_mut(&mut self, aim: AimKey) -> Option<&mut Aim>;
    /// Whether the target is in range. See [`Aim::is_in_range`].
    fn is_aim_in_range(&mut self, aim: AimKey) -> bool;
    /// Whether the target can be hit within an arc in degrees. See [`Aim::can_hit`].
    fn can_aim_hit(&mut self, aim: AimKey, arc: f32) -> bool;

    /// Whether they are in the middle of something that keeps them from drinking: an action begins, or an animation
    /// moves them.
    fn is_busy(&self) -> bool;
    /// Takes a potion with the animation for it, if it is one that has any. Says whether that began.
    fn take_with_animation(&mut self, potion: Object) -> bool;
    /// Takes a potion at once. Says whether that worked.
    fn take(&mut self, potion: Object) -> bool;
}
