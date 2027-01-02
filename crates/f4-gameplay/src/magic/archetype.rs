//! What each kind of effect needs when it works.

use bitflags::bitflags;
use f4_formats::plugin::Tag;
use f4_forms::{FormId, magic::Archetype};

/// What the game knows about all effects of one [`Archetype`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nature {
    /// What is special about them.
    pub traits: Traits,
    /// What the form is that they work with. The effect says which one.
    pub associated: Option<Associated>,
    /// The actor value that they change if the effect does not name one.
    pub fixed_value: Option<FormId>,
}

bitflags! {
    /// What is special about the effects of an [`Archetype`].
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Traits: u8 {
        /// They change an actor value.
        const CHANGES_VALUE = 1;
        /// If the same magic hits somebody again, the earlier effect goes on beside the new one. Others end it.
        const STACKS = 1 << 1;
        /// They decide themselves when their caster learns something.
        const TEACHES_ITS_OWN_WAY = 1 << 2;
        /// Their caster learns something even if they hit nobody.
        const TEACHES_WITHOUT_TARGET = 1 << 3;
        /// They work on their caster and not on whom they hit.
        const WORKS_ON_CASTER = 1 << 4;
    }
}

/// What an effect works with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Associated {
    /// A script of the kind that older games had. This one has no such forms, and attaches scripts to the effect.
    Script,
    /// The light that shines.
    Light,
    /// The weapon that appears in the caster's hand.
    Weapon,
    /// Who appears.
    Person,
    /// What is put on the ground.
    Hazard,
    /// The label that tells effects apart of which only the strongest counts.
    Keyword,
    /// The spell that hits whoever is near.
    Spell,
    /// What the weapon gets.
    Enchantment,
    /// The kind of damage.
    DamageType,
}

impl Associated {
    /// The type of its record.
    pub fn tag(self) -> Tag {
        Tag(match self {
            Self::Script => *b"SCPT",
            Self::Light => *b"LIGH",
            Self::Weapon => *b"WEAP",
            Self::Person => *b"NPC_",
            Self::Hazard => *b"HAZD",
            Self::Keyword => *b"KYWD",
            Self::Spell => *b"SPEL",
            Self::Enchantment => *b"ENCH",
            Self::DamageType => *b"DMGT",
        })
    }
}

/// Actor values that the game itself defines.
mod value {
    use f4_forms::FormId;

    pub const AGGRESSION: FormId = FormId(0x2bc);
    pub const CONFIDENCE: FormId = FormId(0x2bd);
    pub const HEALTH: FormId = FormId(0x2d4);
    pub const PARALYSIS: FormId = FormId(0x2f2);
    pub const INVISIBILITY: FormId = FormId(0x2f3);
    pub const NIGHT_EYE: FormId = FormId(0x2f4);
    pub const WEAPON_SPEED: FormId = FormId(0x312);
}

impl Nature {
    /// The nature of effects of this archetype.
    pub fn of(archetype: Archetype) -> Self {
        let plain = Self { traits: Traits::empty(), associated: None, fixed_value: None };
        let with = |associated| Self { associated: Some(associated), ..plain };
        let changes = |value| Self { traits: Traits::CHANGES_VALUE, fixed_value: Some(value), ..plain };
        let changes_any = Traits::CHANGES_VALUE | Traits::STACKS | Traits::TEACHES_ITS_OWN_WAY;
        match archetype {
            Archetype::ValueModifier | Archetype::DualValueModifier | Archetype::AccumulatingMagnitude => {
                Self { traits: changes_any, ..plain }
            }
            Archetype::Stimpak => Self { traits: changes_any, ..changes(value::HEALTH) },
            Archetype::PeakValueModifier => {
                Self { traits: Traits::CHANGES_VALUE | Traits::TEACHES_ITS_OWN_WAY, ..with(Associated::Keyword) }
            }
            Archetype::Absorb | Archetype::Jetpack => Self { traits: Traits::CHANGES_VALUE, ..plain },
            Archetype::Calm | Archetype::Frenzy => changes(value::AGGRESSION),
            Archetype::Demoralize | Archetype::TurnUndead | Archetype::Rally | Archetype::Banish => {
                changes(value::CONFIDENCE)
            }
            Archetype::Invisibility | Archetype::Chameleon => changes(value::INVISIBILITY),
            Archetype::NightEye => changes(value::NIGHT_EYE),
            Archetype::Paralyze => Self { traits: Traits::CHANGES_VALUE | Traits::STACKS, ..changes(value::PARALYSIS) },
            Archetype::EnhanceWeapon => {
                Self { associated: Some(Associated::Enchantment), ..changes(value::WEAPON_SPEED) }
            }
            Archetype::BoundWeapon => {
                Self { traits: Traits::STACKS | Traits::TEACHES_ITS_OWN_WAY, ..with(Associated::Weapon) }
            }
            Archetype::SummonCreature => {
                Self { traits: Traits::STACKS | Traits::TEACHES_ITS_OWN_WAY, ..with(Associated::Person) }
            }
            Archetype::Light => Self { traits: Traits::TEACHES_WITHOUT_TARGET, ..with(Associated::Light) },
            Archetype::Script | Archetype::SlowTime | Archetype::SpawnScriptedReference => with(Associated::Script),
            Archetype::Guide | Archetype::SpawnHazard => with(Associated::Hazard),
            Archetype::Cloak => with(Associated::Spell),
            Archetype::Damage | Archetype::Immunity => with(Associated::DamageType),
            Archetype::DetectLife | Archetype::Telekinesis | Archetype::PermanentReanimate => {
                Self { traits: Traits::TEACHES_ITS_OWN_WAY, ..plain }
            }
            Archetype::Reanimate => Self { traits: Traits::TEACHES_ITS_OWN_WAY | Traits::WORKS_ON_CASTER, ..plain },
            Archetype::Dispel
            | Archetype::CureDisease
            | Archetype::Disarm
            | Archetype::CommandSummoned
            | Archetype::Darkness
            | Archetype::Lock
            | Archetype::Open
            | Archetype::SoulTrap
            | Archetype::Unused1
            | Archetype::CureParalysis
            | Archetype::CureAddiction
            | Archetype::CurePoison
            | Archetype::Concussion
            | Archetype::Stagger
            | Archetype::Unused2
            | Archetype::Etherealize
            | Archetype::Disguise => plain,
        }
    }
}
