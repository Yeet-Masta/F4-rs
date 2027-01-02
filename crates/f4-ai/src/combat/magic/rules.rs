//! The settings for magic in a fight.

use f4_core::settings::settings;

use crate::combat::{
    formulas::casting::{ConcentrationCast, Healing, ImmediateCast},
    state::Engagement,
};

settings! {
    /// How somebody casts.
    pub struct Casting {
        /// How many units a foot has, in which areas of magic are.
        foot: f32 = Game("fMagicUnitsPerFoot", 22.0),
        /// How wide the arc is in which the target has to be, in degrees.
        arc: f32 = Game("fCombatMagicProjectileFiringArc", 30.0),
        /// How much wider it is for magic that is held already.
        held_arc: f32 = Game("fCombatMagicConcentrationFiringArcMult", 1.5),
        /// How badly people aim with magic that is released.
        inaccuracy: f32 = Game("fCombatMagicImmediateAimVariance", 0.5),
        /// How badly they aim with magic that they hold.
        held_inaccuracy: f32 = Game("fCombatMagicConcentrationAimVariance", 0.0),
        /// The part of the chance to cast something that is for both hands.
        both_hands: f32 = Game("fCombatMagicDualCastChance", 0.33),
        /// After so many seconds the right hand lets go of what it holds, so that both can cast.
        let_go: f32 = Game("fCombatMagicDualCastInterruptTime", 2.5),
        /// For so many seconds, magic that is held counts when it is compared with other magic.
        held_worth: f32 = Game("fCombatMagicConcentrationScoreDuration", 3.0),
        /// How much better weapons out of nothing are rated, which does not count against real ones.
        bound_bonus: f32 = Game("fCombatBoundWeaponDPSBonus", 100_000.0),
    }

    /// From which duration on magic is used in another way, in seconds.
    pub struct Spans {
        /// What works longer is used as soon as the target is noticed.
        long: f32 = Game("fCombatMagicDefaultLongDuration", 30.0),
        /// What works longer is used once the fight is on.
        short: f32 = Game("fCombatMagicDefaultShortDuration", 15.0),
        /// What works at least so long is used ahead of time.
        tactical: f32 = Game("fCombatMagicTacticalDuration", 30.0),
    }

    /// For how many seconds somebody has to be able to pay for magic that they hold.
    pub struct LeastTimes {
        /// For anything else.
        others: f32 = Game("fCombatMagicDefaultMinCastTime", 1.0),
        /// To hurt others.
        offensive: f32 = Game("fCombatMagicOffensiveMinCastTime", 3.0),
        /// To ward off.
        ward: f32 = Game("fCombatMagicWardMinCastTime", 1.5),
        /// To call somebody who helps.
        summon: f32 = Game("fCombatMagicSummonMinCastTime", 15.0),
        /// To hurt those who come near.
        cloak: f32 = Game("fCombatMagicCloakMinCastTime", 5.0),
        /// To make light.
        light: f32 = Game("fCombatMagicLightMinCastTime", 10.0),
        /// To be invisible.
        invisibility: f32 = Game("fCombatMagicInvisibilityMinCastTime", 15.0),
        /// To be hard to see.
        chameleon: f32 = Game("fCombatMagicChameleonMinCastTime", 10.0),
        /// To be protected.
        armor: f32 = Game("fCombatMagicArmorMinCastTime", 15.0),
        /// To do something else to the target.
        target_effect: f32 = Game("fCombatMagicTargetEffectMinCastTime", 10.0),
        /// To wake the dead.
        reanimate: f32 = Game("fCombatMagicReanimateMinCastTime", 15.0),
        /// To keep others from moving.
        paralyze: f32 = Game("fCombatMagicParalyzeMinCastTime", 2.0),
    }

    /// How somebody wards off attacks.
    pub struct WardUse {
        /// They need more than this part of their action points to begin.
        least_to_begin: f32 = Game("fCombatMagicWardMagickaEquipLimit", 0.5),
        /// They stop below this part.
        least_to_go_on: f32 = Game("fCombatMagicWardMagickaCastLimit", 0.25),
        /// How much nearer the target still has to come before its attacks reach them.
        margin: f32 = Game("fCombatMagicWardAttackRangeDistance", 384.0),
        /// For so many seconds they go on after the last attack.
        linger: f32 = Game("fCombatMagicWardCooldownTime", 1.0),
        /// Nobody shoots from farther away.
        most_for_shots: f32 = Game("fCombatMaximumProjectileRange", 6400.0),
        /// How wide the arc is in which somebody with a gun can hit, in degrees.
        gun_arc: f32 = Game("fCombatRangedBowProjectileFiringArc", 30.0),
    }

    /// How many seconds somebody waits before they use the same kind of magic again.
    pub struct Pauses {
        /// After they called somebody.
        summon: f32 = Game("fCombatMagicSummonRestrictTime", 30.0),
        /// At least, after they made somebody stagger.
        least_stagger: f32 = Game("fCombatMagicStaggerRestrictTimeMin", 7.5),
        /// At most, after that.
        most_stagger: f32 = Game("fCombatMagicStaggerRestrictTimeMax", 15.0),
        /// After they disarmed somebody.
        disarm: f32 = Game("fCombatMagicDisarmRestrictTime", 30.0),
        /// After they woke somebody dead.
        reanimate: f32 = Game("fCombatMagicReanimateRestrictTime", 30.0),
        /// After they kept somebody from moving.
        paralyze: f32 = Game("fCombatMagicParalyzeRestrictTime", 30.0),
    }

    /// At which distances magic is of use.
    pub struct Distances {
        /// Beyond both bodies, where it makes somebody stagger who does nothing in particular.
        stagger: f32 = Game("fCombatMagicStaggerDistance", 256.0),
        /// Beyond the range of a weapon that is to be taken away.
        disarm: f32 = Game("fCombatMagicDisarmDistance", 256.0),
        /// Beyond what a cloak reaches, when somebody begins with it.
        cloak: f32 = Game("fCombatMagicCloakDistanceMin", 128.0),
        /// The same when they stop.
        cloak_end: f32 = Game("fCombatMagicCloakDistanceMax", 384.0),
        /// Whoever wants to strike walks so far or farther without being seen.
        invisibility: f32 = Game("fCombatMagicInvisibilityDistance", 1024.0),
        /// Beyond the range of a weapon out of nothing.
        bound_item: f32 = Game("fCombatMagicBoundItemDistance", 1024.0),
        /// Beyond the range of the target's weapons, when somebody protects themselves.
        armor: f32 = Game("fCombatMagicArmorDistanceMin", 256.0),
        /// The same when they stop.
        armor_end: f32 = Game("fCombatMagicArmorDistanceMax", 512.0),
        /// How far away the dead can lie.
        reanimate: f32 = Game("fCombatMagicReanimateDistance", 1024.0),
        /// Beyond the ranges of both sides, where the target is kept from moving.
        paralyze: f32 = Game("fCombatMagicParalyzeDistance", 384.0),
    }

    /// How much is healed.
    pub struct Restoring {
        /// Who heals already goes on until they have so much more than the part below which they begin.
        surplus: f32 = Game("fCombatRestoreStopCastThreshold", 0.25),
        /// For so many seconds magic that heals is held at least, if it has to stop.
        least_time: f32 = Game("fCombatMagicConcentrationMinCastTime", 2.0),
    }
}

/// All settings for magic in a fight.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rules {
    /// How somebody casts.
    pub casting: Casting,
    /// What counts as long.
    pub spans: Spans,
    /// How long magic is held at least.
    pub least_times: LeastTimes,
    /// How somebody wards off attacks.
    pub ward: WardUse,
    /// How long somebody waits.
    pub pauses: Pauses,
    /// How near something has to be.
    pub distances: Distances,
    /// How much is healed.
    pub restoring: Restoring,
    /// When somebody heals.
    pub healing: Healing,
    /// How somebody hurts others with magic that is released.
    pub immediate: ImmediateCast,
    /// How somebody hurts others with magic that is held.
    pub held: ConcentrationCast,
    /// When a fight is on.
    pub engagement: Engagement,
}
