//! The settings that only some kinds of effects need.

use f4_core::{formulas::magic::GrowingEffects, settings::settings};
use f4_world::lock::LockLevels;

/// The settings for what effects do.
#[derive(Clone, Copy, Debug)]
pub struct Tuning {
    /// Numbers that stand for themselves.
    pub limits: Limits,
    /// How fast wards and the like grow.
    pub growth: GrowingEffects,
    /// Which locks magic opens.
    pub locks: LockLevels,
    /// How jetpacks fly.
    pub flight: Flight,
    /// How things are moved by telekinesis.
    pub telekinesis: TelekinesisTuning,
}

settings! {
    /// Numbers that only one kind of effect needs each.
    pub struct Limits {
        /// How long a ward does not grow after something hit it, in seconds.
        ward_rest: f32 = Game("fMagicAccumulatingModifierEffectHoldDuration", 0.5),
        /// How much magic may cost that an effect dispels, for each point of its strength.
        dispelled_cost: f32 = Game("fMagicDispelMagnitudeMult", 5.0),
        /// How many seconds lie between two times that a cloak looks who is near. Only whole seconds count.
        cloak_interval: f32 = Ini("fCloakEffectUpdateInterval:General", 0.5),
        /// How many lights from magic there can be before one more is too many.
        lights: i32 = Game("iMagicLightMaxCount", 4),
        /// How many hazards show a way at most.
        waypoints: i32 = Game("iMagicGuideWaypoints", 10),
        /// How far they are apart, in game units.
        waypoint_spacing: f32 = Game("fMagicGuideSpacing", 500.0),
        /// How fast time goes by for the player while magic slows it down for all others.
        slow_time_for_player: f32 = Game("fVATSPlayerMagicTimeSlowdownMult", 0.8),
        /// How much the air bends around somebody who is nearly seen.
        most_refraction: f32 = Game("fInvisibilityMaxRefraction", 1.0),
        /// How much it bends around somebody who is not seen at all.
        least_refraction: f32 = Game("fInvisibilityMinRefraction", 0.01),
        /// Closer than this to who summons them, people look for a place that is farther away, in game units.
        summoning_distance: f32 = Game("fSummonDistanceCheckThreshold", 750.0),
        /// How long it takes at most until they are there, in seconds.
        arrival: f32 = Game("fMagicSummonMaxAppearTime", 4.0),
        /// How far around a place is looked for one where they have room, in game units.
        summoning_search: f32 = Game("fSummonedCreatureSearchRadius", 512.0),
        /// From this width on, people need the wide ways.
        large: f32 = Ini("fPathingLargeActorRadius:Pathfinding", 80.0),
    }
}

settings! {
    /// How jetpacks fly.
    pub struct Flight {
        /// How strongly it pushes at first. 100 holds somebody where they are.
        first_thrust: f32 = Game("fJetpackThrustInitial", 350.0),
        /// How strongly it pushes after that.
        later_thrust: f32 = Game("fJetpackThrustSustained", 85.0),
        /// How much of the whole value it uses each second at first, in percent.
        first_drain: f32 = Game("fJetpackDrainInital", 45.0),
        /// How much it uses after that.
        later_drain: f32 = Game("fJetpackDrainSustained", 16.0),
        /// How long it takes from the first to the second, in seconds.
        change: f32 = Game("fJetpackTimeToSustained", 0.6),
        /// How much has to be there to begin, in percent.
        least_fuel: f32 = Game("fJetpackMinFuelRequired", 3.0),
        /// Whether it only pushes strongly once until somebody lands.
        pushes_once: bool = Game("bJetpackInitialThrustOnlyOnTakeoff", true),
        /// How much power of the armor each action point takes.
        power: f32 = Game("fPowerArmorPowerDrainPerActionPoint", 0.5),
    }
}

settings! {
    /// How things are moved by telekinesis.
    pub struct TelekinesisTuning {
        /// How fast they come closer at first, in game units per second.
        first_speed: f32 = Game("fMagicTelekinesisMoveBase", 50.0),
        /// How much faster they get each second.
        acceleration: f32 = Game("fMagicTelekinesisMoveAccelerate", 400.0),
        /// How fast they get.
        highest_speed: f32 = Game("fMagicTelekinesisMoveMax", 1000.0),
        /// How close they come, in game units.
        least_distance: f32 = Game("fMagicTelekinesisDistanceMin", 48.0),
        /// How far away they can be, as a part of how far telekinesis reaches.
        reach: f32 = Game("fMagicTelekinesiDistanceMult", 1.0),
        /// How fast they fly away, in game units per second.
        throw: f32 = Game("fMagicTelekinesisThrow", 1000.0),
        /// How much faster they can fly if they were held for longer.
        longest_throw: f32 = Game("fMagicTelekinesisThrowMax", 30.0),
        /// How much faster that gets each second.
        throw_acceleration: f32 = Game("fMagicTelekinesisThrowAccelerate", 10.0),
        /// How much faster they fly with both hands.
        both_hands_throw: f32 = Game("fMagicTelekinesisDualCastThrowMult", 2.0),
        /// How much they hurt.
        damage: f32 = Game("fMagicTelekinesisDamageMult", 1.0),
        /// How much they hurt with both hands.
        both_hands_damage: f32 = Game("fMagicTelekinesisDualCastDamageMult", 2.0),
    }
}
