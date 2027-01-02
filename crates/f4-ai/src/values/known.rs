//! Values that the rules of the game know by name.

use bitflags::bitflags;
use f4_forms::{FormId, Link, actor_value::ActorValue};

macro_rules! known {
    ($($(#[$about:meta])* $name:ident = $number:literal,)*) => {
        /// A value that something in the game depends on. Its number is the old one, from before values were forms.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[expect(missing_docs, reason = "the names are those of the game's data")]
        #[repr(u32)]
        pub enum Known {
            $($(#[$about])* $name = $number,)*
        }

        impl Known {
            const ALL: &[Self] = &[$(Self::$name),*];
        }
    };
}

known! {
    Aggression = 0,
    Confidence = 1,
    Energy = 2,
    Morality = 3,
    Assistance = 5,
    Strength = 6,
    Perception = 7,
    Endurance = 8,
    Charisma = 9,
    Intelligence = 10,
    Agility = 11,
    Luck = 12,
    Experience = 13,
    AttackConditionAlt1 = 14,
    AttackConditionAlt2 = 15,
    RotationSpeedCondition = 18,
    WeaponReloadSpeed = 23,
    Health = 24,
    ActionPoints = 25,
    Stamina = 26,
    HealRate = 27,
    ActionPointsRate = 28,
    ConditionRate = 29,
    Speed = 30,
    RadsRate = 31,
    CarryWeight = 32,
    MeleeDamage = 34,
    UnarmedDamage = 35,
    Rads = 37,
    VoiceRate = 38,
    DamageResistance = 39,
    /// The health that radiation leaves.
    RadHealthMax = 50,
    /// How whole the helmet of power armor is, in percent.
    PowerArmorHeadCondition = 51,
    PowerArmorTorsoCondition = 52,
    PowerArmorLeftArmCondition = 53,
    Paralysis = 54,
    Invisibility = 55,
    IgnoreCrippledLimbs = 60,
    WardPower = 64,
    RightItemCharge = 65,
    BowSpeedBonus = 79,
    LeftItemCharge = 83,
    ShoutRecoveryMult = 87,
    Telekinesis = 89,
    CombatHealthRecovery = 135,
    Fatigue = 147,
    /// The action points that fatigue leaves.
    FatigueActionPointsMax = 148,
    FatigueRate = 149,
    FatigueRateFactor = 150,
    RadsRateFactor = 153,
    /// Keeps dragons on the ground. It is from an older game, and nothing in this one has it.
    Dragonrend = 154,
    HealRateFactor = 156,
    ActionPointsRateFactor = 157,
    ConditionRateFactor = 158,
    PowerArmorBattery = 160,
    PowerArmorRightArmCondition = 161,
    PowerArmorLeftLegCondition = 162,
    ReflectDamage = 163,
    PerceptionCondition = 176,
    EnduranceCondition = 177,
    LeftAttackCondition = 178,
    RightAttackCondition = 179,
    LeftMobilityCondition = 180,
    RightMobilityCondition = 181,
    BrainCondition = 182,
    PowerArmorRightLegCondition = 204,
}

impl Known {
    /// The form of the value with the number 0.
    const FIRST: u32 = 700;

    /// The form of the value.
    pub fn link(self) -> Link<ActorValue> {
        Link::new(FormId(Self::FIRST + self as u32))
    }

    /// Which of these a value is, if it is one.
    pub fn of(value: Link<ActorValue>) -> Option<Self> {
        Self::ALL.iter().copied().find(|known| known.link() == value)
    }

    /// The values that are worked out from this one. If it changes, they are worked out again.
    pub fn dependents(self) -> &'static [Self] {
        match self {
            Self::Health | Self::Rads => &[Self::RadHealthMax],
            Self::ActionPoints | Self::Fatigue => &[Self::FatigueActionPointsMax],
            Self::Strength => &[Self::CarryWeight, Self::MeleeDamage, Self::UnarmedDamage],
            Self::Endurance => &[Self::Health, Self::RadHealthMax],
            Self::Agility => &[Self::ActionPoints, Self::FatigueActionPointsMax],
            _ => &[],
        }
    }
}

bitflags! {
    /// How a value behaves: the [flags](ActorValue::flags) that matter here.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Traits: u32 {
        /// The game no longer uses it.
        const DISABLED = ActorValue::DISABLED;
        /// The least and the highest value count wherever it is asked for, and not only for some formulas.
        const ALWAYS_LIMITED = 1 << 6;
        /// The base begins with 0.
        const STARTS_AT_0 = ActorValue::STARTS_AT_0;
        /// The base begins with 1.
        const STARTS_AT_1 = ActorValue::STARTS_AT_1;
        /// The base begins with 100.
        const STARTS_AT_100 = ActorValue::STARTS_AT_100;
        /// The base begins with the [default](ActorValue::default).
        const STARTS_AT_DEFAULT = 1 << 13;
        /// The base is worked out from other values, also for others than the player.
        const DERIVED = 1 << 15;
        /// The record of a person can have it ready, as it follows from class and level.
        const AUTOMATIC = 1 << 16;
        /// It is 1 at least.
        const AT_LEAST_1 = 1 << 20;
        /// It is between 0 and 10.
        const UP_TO_10 = 1 << 21;
        /// It is between 0 and 100.
        const UP_TO_100 = 1 << 22;
        /// Damage cannot take more than there is.
        const DAMAGE_ENDS_AT_0 = 1 << 25;
        /// Harm makes it larger, as for radiation.
        const GROWS_WITH_HARM = 1 << 26;
        /// Players who cannot be harmed lose nothing of it.
        const SAFE_WITH_CHEAT = 1 << 27;
        /// It does not recover by itself with the other limbs.
        const DOES_NOT_RECOVER = 1 << 28;

        const _ = !0;
    }
}

impl Traits {
    /// The value within its limits.
    pub fn limit(self, value: f32) -> f32 {
        const HIGHEST_PERCENTAGE: f32 = 100.0;
        const HIGHEST_ATTRIBUTE: f32 = 10.0;

        let least = if self.contains(Self::AT_LEAST_1) { 1.0 } else { 0.0 };
        if self.contains(Self::UP_TO_100) {
            value.clamp(0.0, HIGHEST_PERCENTAGE)
        } else if self.contains(Self::UP_TO_10) {
            value.clamp(least, HIGHEST_ATTRIBUTE)
        } else if self.contains(Self::AT_LEAST_1) {
            value.max(least)
        } else {
            value
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use f4_forms::Forms;

    use super::{Known, Traits};

    #[test]
    fn known_values_are_in_the_game() {
        let forms = Forms::default();
        for &known in Known::ALL {
            assert!(forms.get(known.link()).is_some(), "{known:?}");
            assert_eq!(Known::of(known.link()), Some(known));
        }
        for (known, name) in [
            (Known::Aggression, "Aggression"),
            (Known::Health, "Health"),
            (Known::WeaponReloadSpeed, "WeapReloadSpeedMult"),
            (Known::BrainCondition, "BrainCondition"),
        ] {
            assert_eq!(forms.named(Name::new(name)), Some(known.link().id));
        }
    }

    #[test]
    fn limits() {
        assert_eq!([-1.0, 5.0, 11.0].map(|value| Traits::UP_TO_10.limit(value)), [0.0, 5.0, 10.0]);
        let attribute = Traits::UP_TO_10 | Traits::AT_LEAST_1;
        assert_eq!([-1.0, 0.5, 5.0, 11.0].map(|value| attribute.limit(value)), [1.0, 1.0, 5.0, 10.0]);
        assert_eq!([-1.0, 50.0, 101.0].map(|value| Traits::UP_TO_100.limit(value)), [0.0, 50.0, 100.0]);
        assert_eq!([0.5, 500.0].map(|value| Traits::AT_LEAST_1.limit(value)), [1.0, 500.0]);
    }
}
