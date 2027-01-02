//! Spells, staffs, potions and scrolls among the things that somebody can use in a fight.
//!
//! What magic does, when it is time for it and what it costs is somebody else's topic. Here is what the choice of weapons
//! needs of it, and by which numbers saves know it.

use f4_core::settings::settings;

use super::{Category, Kind};
use crate::combat::{controller::Class, formulas::Range};

/// What has the magic in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Vessel {
    /// Nothing: whoever knows the spell casts it.
    Spell,
    /// A staff.
    Staff,
    /// Something to drink or to take.
    Potion,
    /// Something that is used up with the spell.
    Scroll,
}

/// The ways in which people use magic in a fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Caster {
    /// Protects like armor.
    Armor,
    /// Makes a weapon out of nothing.
    BoundItem,
    /// Makes somebody hard to see.
    Chameleon,
    /// Hurts those who come near.
    Cloak,
    /// Makes others drop their weapons.
    Disarm,
    /// Makes somebody invisible.
    Invisibility,
    /// Makes light.
    Light,
    /// Hurts the target.
    Offensive,
    /// Keeps the target from moving.
    Paralyze,
    /// Lets the dead fight.
    Reanimate,
    /// Heals.
    Restore,
    /// Does what a script says.
    Script,
    /// Makes the target stagger.
    Stagger,
    /// Calls somebody who helps.
    Summon,
    /// Does something else to the target.
    TargetEffect,
    /// Protects from magic.
    Ward,
}

impl Vessel {
    /// All of them.
    pub const ALL: [Self; 4] = [Self::Spell, Self::Staff, Self::Potion, Self::Scroll];

    /// The kind that it is among all things.
    pub fn kind(self) -> Kind {
        match self {
            Self::Spell => Kind::Spell,
            Self::Staff => Kind::Staff,
            Self::Potion => Kind::Potion,
            Self::Scroll => Kind::Scroll,
        }
    }

    fn class_name(self) -> &'static str {
        match self {
            Self::Spell => "CombatInventoryItemMagic",
            Self::Staff => "CombatInventoryItemStaff",
            Self::Potion => "CombatInventoryItemPotion",
            Self::Scroll => "CombatInventoryItemScroll",
        }
    }
}

impl Caster {
    /// All of them.
    pub const ALL: [Self; 16] = [
        Self::Armor,
        Self::BoundItem,
        Self::Chameleon,
        Self::Cloak,
        Self::Disarm,
        Self::Invisibility,
        Self::Light,
        Self::Offensive,
        Self::Paralyze,
        Self::Reanimate,
        Self::Restore,
        Self::Script,
        Self::Stagger,
        Self::Summon,
        Self::TargetEffect,
        Self::Ward,
    ];

    /// The name of its class, of which saves have the checksum.
    pub(in crate::combat) fn class_name(self) -> &'static str {
        match self {
            Self::Armor => "CombatMagicCasterArmor",
            Self::BoundItem => "CombatMagicCasterBoundItem",
            Self::Chameleon => "CombatMagicCasterChameleon",
            Self::Cloak => "CombatMagicCasterCloak",
            Self::Disarm => "CombatMagicCasterDisarm",
            Self::Invisibility => "CombatMagicCasterInvisibility",
            Self::Light => "CombatMagicCasterLight",
            Self::Offensive => "CombatMagicCasterOffensive",
            Self::Paralyze => "CombatMagicCasterParalyze",
            Self::Reanimate => "CombatMagicCasterReanimate",
            Self::Restore => "CombatMagicCasterRestore",
            Self::Script => "CombatMagicCasterScript",
            Self::Stagger => "CombatMagicCasterStagger",
            Self::Summon => "CombatMagicCasterSummon",
            Self::TargetEffect => "CombatMagicCasterTargetEffect",
            Self::Ward => "CombatMagicCasterWard",
        }
    }
}

settings! {
    /// From which duration on magic is used ahead of time.
    pub struct Durations {
        /// Magic that works at least so long is for planning, in seconds.
        tactical: f32 = Game("fCombatMagicTacticalDuration", 30.0),
        /// A ward that works at least so long is put up before it is needed.
        buff: f32 = Game("fCombatMagicBuffDuration", 30.0),
        /// The same as `tactical` for magic that keeps others from moving.
        paralyze: f32 = Game("fCombatParalyzeTacticalDuration", 10.0),
    }
}

/// Magic that somebody can use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Magic {
    /// What has it in it.
    pub vessel: Vessel,
    /// How it is used.
    pub caster: Caster,
    /// Which of its effects is the one that counts, by its place. Nothing if there is none, and then it cannot be used.
    pub effect: Option<u32>,
    /// How long it works, in seconds.
    pub duration: f32,
    /// How strong it is.
    pub magnitude: f32,
    /// What it costs.
    pub cost: f32,
    /// How near and how far away the target can be.
    pub range: Range,
}

impl Magic {
    /// Magic of which nothing is known yet.
    pub(super) fn empty(vessel: Vessel, caster: Caster) -> Self {
        Self { vessel, caster, effect: None, duration: 0.0, magnitude: 0.0, cost: 0.0, range: Range::default() }
    }

    /// What it is good for. `lasts` says that it has no end, as when somebody rises from the dead for good.
    pub fn category(&self, lasts: bool, durations: &Durations) -> Category {
        let is_long = |least| lasts || self.duration >= least;
        let planned = |is_long| if is_long { Category::Tactical } else { Category::Support };
        match self.caster {
            Caster::Offensive => Category::Offensive,
            Caster::Restore => Category::Restore,
            Caster::Ward if self.duration >= durations.buff => Category::Buff,
            Caster::Ward => Category::Defensive,
            Caster::Disarm | Caster::Light => Category::Tactical,
            Caster::Script if self.duration >= durations.tactical => Category::Tactical,
            Caster::Script => Category::Offensive,
            Caster::Paralyze => planned(self.duration >= durations.paralyze),
            Caster::TargetEffect => planned(self.duration >= durations.tactical || self.duration == 0.0),
            Caster::Reanimate => planned(is_long(durations.tactical)),
            Caster::Armor
            | Caster::BoundItem
            | Caster::Chameleon
            | Caster::Cloak
            | Caster::Invisibility
            | Caster::Stagger
            | Caster::Summon => planned(self.duration >= durations.tactical),
        }
    }

    /// What saves have for its class: the numbers of both names and that of the template, joined.
    pub fn class(&self) -> Class {
        let number = |name| Class::named(name).0;
        Class(number("CombatInventoryItemMagicT") ^ number(self.vessel.class_name()) ^ number(self.caster.class_name()))
    }

    /// The magic with nothing in it that belongs to a class.
    pub(super) fn of_class(class: Class) -> Option<Self> {
        let all =
            Vessel::ALL.iter().flat_map(|&vessel| Caster::ALL.iter().map(move |&caster| Self::empty(vessel, caster)));
        all.into_iter().find(|magic| magic.class() == class)
    }
}
