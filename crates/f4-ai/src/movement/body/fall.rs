//! Jumping, falling, and what it costs.

use f4_core::{random::Random, settings::settings};

use super::Nature;
use crate::{
    life::{Depths, Flight, Movement},
    movement::speed::Runner,
};

/// What carries somebody, as physics sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Support {
    /// They stand on something.
    #[default]
    Ground = 0,
    /// They have just jumped.
    Jump = 1,
    /// Nothing.
    Air = 2,
    /// They climb. Nothing in the game does.
    Climbing = 3,
    /// Wings.
    Flight = 4,
    /// Water.
    Water = 5,
    /// Whatever keeps those up who float.
    Floating = 6,
}

impl Support {
    /// What ought to carry somebody. In power armor, one walks on the ground of the water.
    pub fn wanted(movement: Movement, flight: Flight, nature: Nature, wears_power_armor: bool) -> Self {
        if movement.contains(Movement::SWIMS) && !wears_power_armor {
            Self::Water
        } else if nature.floats {
            Self::Floating
        } else if super::is_airborne(flight) {
            Self::Flight
        } else {
            Self::Ground
        }
    }

    /// Whether somebody is in a jump or a fall. Who floats but is not made for it, as with a jetpack, is too.
    pub fn is_jumping(self, nature: Nature) -> bool {
        matches!(self, Self::Jump | Self::Air) || self == Self::Floating && !nature.floats
    }

    /// Whether somebody falls so fast that it counts as falling. `rise` is how fast they go up, in game units per
    /// second.
    pub fn is_falling(self, rise: f32) -> bool {
        const LEAST: f32 = 700.0;
        self == Self::Air && rise < -LEAST
    }
}

/// Whether the animation of a fall begins: for who was in the air before this frame as well, and goes down now.
/// `rise` is how fast they go up.
pub fn begins_to_fall(was_in_air: bool, support: Support, rise: f32) -> bool {
    was_in_air && matches!(support, Support::Air | Support::Jump) && rise < 0.0
}

/// Somebody who wants to jump.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Jumper {
    /// How many of their legs are crippled.
    pub crippled_legs: u8,
    /// Whether whoever controls them keeps them from it.
    pub is_restricted: bool,
    /// What carries them. Nothing for those without a body in the world of physics, who never jump.
    pub support: Option<Support>,
    /// Whether they fight somebody now.
    pub fights: bool,
}

impl Jumper {
    /// Whether the animation of a jump can begin.
    pub fn can_begin(&self) -> bool {
        self.crippled_legs != Runner::TOO_MANY_CRIPPLED_LEGS && self.support.is_some() && !self.is_restricted
    }

    /// Whether they leave the ground. `has_animation` is whether the animation did begin. In water and in a fight, one
    /// jumps without it.
    pub fn jumps(&self, has_animation: bool) -> bool {
        self.can_begin() && (has_animation || self.support == Some(Support::Water) || self.fights)
    }
}

settings! {
    /// Jumps.
    pub struct Jumps {
        /// How high somebody jumps, in game units.
        height: f32 = Game("fJumpHeightMin", 64.0),
        /// The factor for a jump out of water.
        from_water: f32 = Game("fJumpSwimmingMult", 2.0),
        /// How much of its charge a power armor loses.
        battery_drain: f32 = Game("fPowerArmorPowerDrainPerJump", 5.0),
    }
}

impl Jumps {
    /// How high somebody jumps. `wanted` counts if it is more than 0. `modifier` is the actor value that changes
    /// jumps, where 0 changes nothing.
    pub fn height(&self, wanted: f32, scale: f32, support: Support, modifier: f32) -> f32 {
        if wanted > 0.0 {
            return wanted;
        }
        let height = scale * self.height;
        let height = if support == Support::Water { height * self.from_water } else { height };
        if modifier == 0.0 { height } else { height * modifier }
    }
}

settings! {
    /// The harm of falls.
    pub struct Falls {
        /// How far the player can fall without harm, in game units.
        player_least: f32 = Game("fJumpFallHeightMin", 600.0),
        /// The factor for what is beyond that.
        player_factor: f32 = Game("fJumpFallHeightMult", 0.1),
        /// The power to which that is raised.
        player_exponent: f32 = Game("fJumpFallHeightExponent", 1.65),
        /// The same for everybody else.
        least: f32 = Game("fJumpFallHeightMinNPC", 300.0),
        /// The same for everybody else.
        factor: f32 = Game("fJumpFallHeightMultNPC", 0.1),
        /// The same for everybody else.
        exponent: f32 = Game("fJumpFallHeightExponentNPC", 1.65),
        /// How much of the harm each leg also takes.
        leg_factor: f32 = Game("fFallLegDamageMult", 0.5),
        /// How often a leg does, in percent.
        leg_chance: i32 = Game("iFallLegDamageChance", 50),
        /// With more harm than this, one hears that the player landed hard.
        hard_landing: f32 = Ini("fHardLandingDamageThreshold:Audio", 500.0),
    }
}

/// How far somebody fell who was at a height of `start` and is now at `feet`. A start of 0 is none.
pub fn distance(start: f32, feet: f32) -> f32 {
    let distance = start - feet;
    if start != 0.0 && distance > 0.0 { distance } else { 0.0 }
}

/// How a fall ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    /// How much health is lost.
    pub harm: f32,
    /// By how much the condition of the left and the right leg falls.
    pub legs: [Option<f32>; 2],
    /// Whether one hears a heavy sound and not a light one. Only for the player.
    pub is_heavy: bool,
}

impl Falls {
    /// For bodies that physics moves, this part of the harmless distance is left.
    pub const LIMP: f32 = 0.25;

    /// The harm of a fall, before perks change it. Nothing if there is none: who falls into water deep enough to swim
    /// in is not hurt. `tolerance` is a factor for how far somebody can fall without harm, either 1 or [`LIMP`](Self::LIMP).
    pub fn harm(&self, distance: f32, depth: f32, is_player: bool, tolerance: f32, depths: &Depths) -> Option<f32> {
        let (least, factor, exponent) = if is_player {
            (self.player_least, self.player_factor, self.player_exponent)
        } else {
            (self.least, self.factor, self.exponent)
        };
        let least = least * tolerance;
        let counts = distance > 0.0 && !depths.has_to_swim(depth) && distance > least;
        counts.then(|| ((distance - least) * factor).powf(exponent))
    }

    /// What follows from the harm of a fall, after perks have changed it.
    pub fn landing(&self, harm: f32, random: &mut Random) -> Option<Landing> {
        // With a negative factor, the harm of a fall is not a number, and then nobody is hurt.
        let harm = Some(harm).filter(|harm| *harm > 0.0)?;
        // The original compares without signs: with a negative chance, legs are always hurt.
        let chance = self.leg_chance as u32;
        let legs =
            [(); 2].map(|()| ((random.integer_between(0, 100) as u32) < chance).then_some(self.leg_factor * harm));
        Some(Landing { harm, legs, is_heavy: harm > self.hard_landing })
    }
}

/// Whether somebody can be hurt by a fall at all: not if their race flies, or while their cell is only kept in memory.
pub fn can_be_hurt(nature: Nature, is_cell_persistent: bool) -> bool {
    !nature.flies && !is_cell_persistent
}
