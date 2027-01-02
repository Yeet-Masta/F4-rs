//! What somebody who fights, or a group of them, keeps in mind: times, timers and things that matter for a while.
//!
//! A [`Board`] has a value for each [`Key`], or none. Three kinds of boards use the same keys: each fighter has one,
//! each group has one, and one is for all fights together. [`Flags`] are on a board too.
//!
//! Saves name each value, so the names of the keys are part of their format.

mod save;

use std::marker::PhantomData;

use bitflags::bitflags;
use f4_world::{
    ActorKey, ReferenceKey,
    time::{TimeStamp, Timer},
};

pub(in crate::combat) use self::save::{load_time, load_timer, save_time, save_timer};
pub use self::save::{load_timers, save_timers};

slotmap::new_key_type! {
    /// Holds on to a place behind cover.
    pub struct CoverKey;
    /// Holds on to covering fire that somebody asked for.
    pub struct SuppressionKey;
}

bitflags! {
    /// What is true of a fighter for now.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Flags: u32 {
        /// They may look for ways that are safe from fire, step by step.
        const CAN_TUNNEL = 1;
        /// They hide.
        const HIDING = 1 << 1;
        /// They have just begun to fight and show it.
        const INITIAL_FLOURISH = 1 << 2;
        /// They do not move because others ask them to.
        const NO_MOVEMENT_REQUESTS = 1 << 3;
    }
}

/// The door through which somebody fled last.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FleeDoor {
    /// The door, if it is still there.
    pub door: Option<ReferenceKey>,
    /// When they used it.
    pub used_at: TimeStamp,
}

/// Anything that can be on a [`Board`].
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Something that lasts for some seconds.
    Timer(Timer),
    /// When something happened.
    Time(TimeStamp),
    /// Some things, each once, in the order in which they came.
    References(Vec<ReferenceKey>),
    /// Some people, each once, in the order in which they came.
    Actors(Vec<ActorKey>),
    /// A door.
    FleeDoor(FleeDoor),
    /// Where somebody has cover.
    Cover(Option<CoverKey>),
    /// Covering fire.
    Suppression(Option<SuppressionKey>),
}

/// A type that can be on a [`Board`]: what is in one of the variants of [`Value`].
pub trait Kept: Sized {
    /// Puts it in its variant.
    fn into_value(self) -> Value;
    /// Finds it in its variant.
    fn of(value: &Value) -> Option<&Self>;
    /// Finds it in its variant, to change it.
    fn of_mut(value: &mut Value) -> Option<&mut Self>;
}

macro_rules! kept {
    ($($type:ty => $variant:ident),* $(,)?) => {$(
        impl Kept for $type {
            fn into_value(self) -> Value {
                Value::$variant(self)
            }

            fn of(value: &Value) -> Option<&Self> {
                if let Value::$variant(value) = value { Some(value) } else { None }
            }

            fn of_mut(value: &mut Value) -> Option<&mut Self> {
                if let Value::$variant(value) = value { Some(value) } else { None }
            }
        }
    )*};
}
kept! {
    Timer => Timer,
    TimeStamp => Time,
    Vec<ReferenceKey> => References,
    Vec<ActorKey> => Actors,
    FleeDoor => FleeDoor,
    Option<CoverKey> => Cover,
    Option<SuppressionKey> => Suppression,
}

/// Names a value of type `T` on a [`Board`]. All are in [`keys`].
#[derive(Debug)]
pub struct Key<T> {
    name: &'static str,
    /// A key has no value, so it can be shared whatever `T` is.
    value: PhantomData<fn() -> T>,
}

// A derive would ask the same of `T`.
impl<T> Clone for Key<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Key<T> {}

impl<T> Key<T> {
    const fn new(name: &'static str) -> Self {
        Self { name, value: PhantomData }
    }

    /// The name that saves have for it.
    pub const fn name(self) -> &'static str {
        self.name
    }
}

/// All keys.
pub mod keys {
    use f4_world::{
        ActorKey, ReferenceKey,
        time::{TimeStamp, Timer},
    };

    use super::{CoverKey, FleeDoor, Kept, Key, SuppressionKey, Value};

    macro_rules! keys {
        ($($(#[$doc:meta])* $key:ident: $type:ty = $name:literal;)*) => {
            $($(#[$doc])* pub const $key: Key<$type> = Key::new($name);)*

            /// The name of each key, and a first value of its type.
            pub(super) const ALL: &[(&str, fn() -> Value)] =
                &[$(($name, || <$type as Kept>::into_value(Default::default()))),*];

            /// The names of all keys.
            pub fn names() -> impl Iterator<Item = &'static str> {
                ALL.iter().map(|&(name, _)| name)
            }
        };
    }

    keys! {
        /// Until then the fighter does not look for something to pick up.
        ACQUIRE_OBJECT: Timer = "AcquireObjectTimer";
        /// When the fighter lost their weapon.
        DISARMED: TimeStamp = "CombatDisarmedTimeStamp";
        /// When somebody threw a grenade last.
        GRENADE_THROWN: TimeStamp = "LastGrenadeThrowTimeStamp";
        /// When the fighter attacked last with an animation that moved them.
        ANIMATED_ATTACK: TimeStamp = "LastAnimationDrivenAttackTimeStamp";
        /// When there was no place to attack from.
        ATTACK_LOCATION_FAILED: TimeStamp = "FindAttackLocationFailedTimeStamp";
        /// When the fighter left the navigation mesh.
        OFF_NAVMESH: TimeStamp = "CombatOffNavmeshTimeStamp";
        /// The door through which the fighter fled last.
        FLEE_DOOR: FleeDoor = "LastFleeDoor";

        /// Where the fighter has cover.
        COVER: Option<CoverKey> = "CombatCurrentCoverLocation";
        /// Until then the fighter does not look for cover, as there was none.
        COVER_FAILED: Timer = "CoverSearchFailedTimer";
        /// Until then the fighter does not go from cover to the side of the target.
        COVER_FLANK: Timer = "CoverFlankRestrictionTimer";
        /// Until then the fighter does not look for a way that is safe from fire.
        TUNNEL_PATH: Timer = "CombatTunnelPathRestrictTimer";
        /// The covering fire of the fighter.
        SUPPRESSION: Option<SuppressionKey> = "SuppressiveFireBehavior";

        /// The middles of areas that the group cannot hold.
        LOST_AREAS: Vec<ReferenceKey> = "CombatAreaInvalidatedAreaSet";
        /// Who of the group was killed.
        KILLED_MEMBERS: Vec<ActorKey> = "CombatGroupMemberKilledSet";

        /// Until then nobody uses magic that disarms.
        MAGIC_DISARM: Timer = "MagicDisarmRestrictionTimer";
        /// Until then nobody uses magic that paralyzes.
        MAGIC_PARALYZE: Timer = "MagicParalyzeRestrictionTimer";
        /// Until then nobody uses magic that wakes the dead.
        MAGIC_REANIMATE: Timer = "MagicReanimateRestrictionTimer";
        /// Until then nobody uses magic that heals.
        MAGIC_RESTORE: Timer = "MagicRestoreRestrictionTimer";
        /// Until then nobody uses magic that runs a script.
        MAGIC_SCRIPT: Timer = "MagicScriptRestrictionTimer";
        /// Until then nobody uses magic that staggers.
        MAGIC_STAGGER: Timer = "MagicStaggerRestrictionTimer";
        /// Until then nobody uses magic that summons.
        MAGIC_SUMMON: Timer = "MagicSummonRestrictionTimer";

        /// Until then nobody says something about an attack.
        SAY_ATTACK: Timer = "DialogueAttackTimer";
        /// Until then nobody says that they flee.
        SAY_FLEE: Timer = "DialogueFleeTimer";
        /// Until then nobody says that they bleed out.
        SAY_BLEEDOUT: Timer = "DialogueBleedoutTimer";
        /// Until then nobody warns of a danger.
        SAY_AVOID_THREAT: Timer = "DialogueAvoidThreatTimer";
        /// Until then nobody taunts.
        SAY_TAUNT: Timer = "DialogueTauntTimer";
        /// Until then nobody says something about a friend who died.
        SAY_ALLY_KILLED: Timer = "DialogueAllyKilledTimer";
        /// Until then nobody gives orders.
        SAY_ORDER: Timer = "DialogueOrderTimer";
        /// Until then nobody asks for help.
        SAY_REQUEST_SUPPORT: Timer = "DialogueRequestSupportTimer";
        /// Until then nobody offers help.
        SAY_PROVIDE_SUPPORT: Timer = "DialogueProvideSupportTimer";
        /// Until then nobody says something while they search.
        SAY_SEARCHING: Timer = "DialogueDetectionIdleTimer";
        /// Until then nobody says that they noticed something.
        SAY_SEARCH_BEGINS: Timer = "DialogueDetectionStartTimer";
        /// Until then nobody says that they found or lost the target.
        SAY_SEARCH_CHANGES: Timer = "DialogueDetectionTransitionTimer";
        /// Until then nobody says that they give up.
        SAY_SEARCH_ENDS: Timer = "DetectionDialogueEndTimer";
    }
}

/// Values by [`Key`], and [`Flags`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Board {
    /// What is true for now.
    pub flags: Flags,
    /// In the order in which they came. There are only a few.
    values: Vec<(&'static str, Value)>,
}

impl Board {
    /// A value, if there is one.
    pub fn get<T: Kept>(&self, key: Key<T>) -> Option<&T> {
        self.values.iter().find(|(name, _)| *name == key.name).and_then(|(_, value)| T::of(value))
    }

    /// A value, or what its type has at first: a time that is long ago, or a timer that is over.
    pub fn value<T: Kept + Clone + Default>(&self, key: Key<T>) -> T {
        self.get(key).cloned().unwrap_or_default()
    }

    /// Puts a value there instead of what there was.
    pub fn set<T: Kept>(&mut self, key: Key<T>, value: T) {
        self.put(key.name, value.into_value());
    }

    /// Takes a value away.
    pub fn remove<T: Kept>(&mut self, key: Key<T>) {
        self.values.retain(|(name, _)| *name != key.name);
    }

    /// Adds something to a list, which has each thing once.
    pub fn add<T: PartialEq>(&mut self, key: Key<Vec<T>>, item: T)
    where
        Vec<T>: Kept,
    {
        match self.values.iter_mut().find(|(name, _)| *name == key.name).and_then(|(_, value)| Vec::of_mut(value)) {
            Some(list) => add_once(list, item),
            None => self.set(key, vec![item]),
        }
    }

    /// Whether something is in a list.
    pub fn has<T: PartialEq>(&self, key: Key<Vec<T>>, item: &T) -> bool
    where
        Vec<T>: Kept,
    {
        self.get(key).is_some_and(|list| list.contains(item))
    }

    /// Takes in what another board has, as when two groups become one. The flags stay as they are.
    ///
    /// Of two times the later one counts, and of two timers the one that is over first. Lists get what they do not have.
    /// Of two doors the one from this board stays, with the later of the two times, as in the original.
    pub fn merge(&mut self, other: &Self) {
        for (name, theirs) in &other.values {
            match self.values.iter_mut().find(|(known, _)| known == name) {
                Some((_, ours)) => ours.merge(theirs),
                None => self.values.push((*name, theirs.clone())),
            }
        }
    }

    fn put(&mut self, name: &'static str, value: Value) {
        match self.values.iter_mut().find(|(known, _)| *known == name) {
            Some((_, known)) => *known = value,
            None => self.values.push((name, value)),
        }
    }
}

impl Value {
    fn merge(&mut self, other: &Self) {
        match (self, other) {
            (Self::Timer(ours), Self::Timer(theirs)) => *ours = ours.sooner(*theirs),
            (Self::Time(ours), Self::Time(theirs)) => *ours = ours.later(*theirs),
            (Self::References(ours), Self::References(theirs)) => {
                theirs.iter().for_each(|&reference| add_once(ours, reference));
            }
            (Self::Actors(ours), Self::Actors(theirs)) => theirs.iter().for_each(|&actor| add_once(ours, actor)),
            (Self::FleeDoor(ours), Self::FleeDoor(theirs)) => ours.used_at = ours.used_at.later(theirs.used_at),
            // Only fighters have the last two, and their boards do not merge. And no key has two types.
            (
                Self::Timer(_)
                | Self::Time(_)
                | Self::References(_)
                | Self::Actors(_)
                | Self::FleeDoor(_)
                | Self::Cover(_)
                | Self::Suppression(_),
                _,
            ) => {}
        }
    }
}

impl Default for FleeDoor {
    fn default() -> Self {
        Self { door: None, used_at: TimeStamp::NEVER }
    }
}

fn add_once<T: PartialEq>(list: &mut Vec<T>, item: T) {
    if !list.contains(&item) {
        list.push(item);
    }
}
