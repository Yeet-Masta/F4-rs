//! Where somebody looks, and how they lean.
//!
//! Angles are as in [`f4_navigation::walk::angles`]: `x` is how far down somebody looks, `y` how far they lean, and `z`
//! their heading.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use f4_core::settings::settings;
use glam::Vec3;

use super::{Nature, is_airborne};
use crate::life::{Flight, KnockedDown, LifeState, Weapon};

/// How far somebody can look up and lean whose race is not known, in degrees.
const USUAL_LIMIT: f32 = 90.0;

settings! {
    /// How far up and down somebody can look, in degrees.
    pub struct LookLimits {
        /// Down, for a mount whose rider has a weapon in the hand.
        mounted_down: f32 = Game("fMountedMaxLookingDown", 40.0),
        /// Down, in furniture.
        sitting_down: f32 = Game("fSittingMaxLookingDown", 40.0),
        /// Up, for a mount.
        mount_up: f32 = Game("fHorseMaxUpwardPitch", 25.0),
        /// Up, for the player.
        player_up: f32 = Ini("fPlayerMaxLookUp:Controls", 80.0),
        /// Down, for the player. This one is negative.
        player_down: f32 = Ini("fPlayerMaxLookDown:Controls", -80.0),
    }
}

/// Somebody who looks up or down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Looker {
    /// Whether this is the player.
    pub is_player: bool,
    /// How far up and down their race can look, in degrees. Nothing without a race.
    pub highest_pitch: Option<f32>,
    /// Where the weapon of somebody is who rides on them.
    pub rider: Option<Weapon>,
    /// Whether the camera decides where the player looks.
    pub camera_leads: bool,
    /// Whether they sit in furniture, or are about to get up.
    pub sits: bool,
}

impl LookLimits {
    /// The angle closest to `pitch` that somebody can look at, in radians.
    pub fn limit(&self, pitch: f32, looker: &Looker) -> f32 {
        let highest = looker.highest_pitch.unwrap_or(USUAL_LIMIT).to_radians();
        let (mut down, mut up) = (highest, -highest);
        if let Some(weapon) = looker.rider {
            if matches!(weapon, Weapon::Out | Weapon::WantsToPutAway | Weapon::PuttingAway) {
                down = self.mounted_down.to_radians();
            }
            up = -self.mount_up.to_radians();
        } else if !looker.camera_leads && looker.sits {
            down = self.sitting_down.to_radians();
        }

        let pitch = between(pitch, up, down);
        if looker.is_player {
            between(pitch, -self.player_up.to_radians(), -self.player_down.to_radians())
        } else {
            pitch
        }
    }
}

/// The angle closest to `roll` at which somebody can lean, in radians. `highest` is the limit of their race, in
/// degrees.
pub fn limit_roll(roll: f32, highest: Option<f32>) -> f32 {
    let highest = highest.unwrap_or(USUAL_LIMIT).to_radians();
    between(roll, -highest, highest)
}

/// A number between two others. Mods can set the limits so that the lower one is higher, and then that is not reached
/// by what is above the other.
fn between(number: f32, low: f32, high: f32) -> f32 {
    if number > high {
        high
    } else if number < low {
        low
    } else {
        number
    }
}

/// A heading between 0 and a full turn.
pub fn full_turn(heading: f32) -> f32 {
    let heading = heading % TAU;
    if heading < 0.0 { heading + TAU } else { heading }
}

/// The quarter into which a direction points, seen from the body: 0 is ahead, 1 right, 2 back and 3 left. Another full
/// turn counts on.
pub fn quarter(direction: f32) -> u32 {
    let angle = FRAC_PI_4 + direction;
    let angle = if angle > TAU {
        angle % TAU
    } else if angle < 0.0 {
        angle % TAU + TAU
    } else {
        angle
    };
    (angle / FRAC_PI_2) as u32
}

/// Who has a say in which way somebody faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steering {
    /// Whether the game holds them in their heading. What sets this is not known.
    pub is_held: bool,
    /// Whether something knocked them down.
    pub knocked: KnockedDown,
    /// Whether the game moves them now, and not an animation. Nothing if they have nobody who steers them. See
    /// [`Drive`](super::course::Drive).
    pub game_moves: Option<bool>,
}

impl Steering {
    /// Whether they keep their heading. Who is held or falls only turns with an animation.
    pub fn is_fixed(&self) -> bool {
        let falls = !matches!(self.knocked, KnockedDown::No | KnockedDown::Down);
        (self.is_held || falls) && self.game_moves.unwrap_or(true)
    }

    /// Whether somebody can be given another heading. Dead and unconscious people cannot, and who is tied up only in
    /// furniture.
    pub fn can_face(&self, life: LifeState, is_in_furniture: bool) -> bool {
        let is_awake = match life {
            LifeState::Alive | LifeState::Reanimated | LifeState::EssentialDown | LifeState::BleedingOut => true,
            LifeState::Restrained => is_in_furniture,
            LifeState::Dying | LifeState::Dead | LifeState::Unconscious | LifeState::Recycled => false,
        };
        is_awake && !self.is_fixed()
    }
}

/// How the ground tilts somebody who stands on it with four legs, in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tilt {
    /// Forward.
    pub pitch: f32,
    /// To the side.
    pub roll: f32,
}

/// Somebody with the angles that they are given.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Poise {
    /// Whether this is the player.
    pub is_player: bool,
    /// The angles that they are given.
    pub angles: Vec3,
    /// What the ground adds. Nothing for those without a body in the world of physics.
    pub tilt: Option<Tilt>,
    /// Whether they fly.
    pub flight: Flight,
    /// What their race can do.
    pub nature: Nature,
}

impl Poise {
    /// How far down they look, with what the ground adds.
    pub fn pitch(&self) -> f32 {
        let counts = !is_airborne(self.flight) && !self.nature.is_fixed;
        let ground = self.tilt.filter(|_| counts).map_or(0.0, |tilt| tilt.pitch);
        ground + self.angles.x
    }

    /// The angles in which their model stands. `heading` is where the body faces, which for the player in furniture is
    /// not where they look. The model of the player does not bend with their look, and who was placed dead lies as they
    /// were placed.
    pub fn of_model(&self, heading: f32, was_placed_dead: bool) -> Vec3 {
        if was_placed_dead {
            return self.angles;
        }
        let pitch = match self.tilt {
            Some(tilt) if self.is_player => tilt.pitch,
            _ => self.pitch(),
        };
        let roll = if self.nature.is_fixed { self.angles.y } else { self.tilt.map_or(0.0, |tilt| tilt.roll) };
        Vec3::new(pitch, roll, heading)
    }

    /// Whether they hang from a ceiling, as turrets do.
    pub fn is_on_ceiling(&self) -> bool {
        const TOLERANCE: f32 = f32::to_radians(5.0);

        let is_level = |angle: f32| angle.abs() <= TOLERANCE;
        let is_upside_down = |angle: f32| is_level(angle.abs() - PI);
        let Vec3 { x: pitch, y: roll, .. } = self.angles;
        self.nature.is_fixed && (is_upside_down(pitch) && is_level(roll) || is_upside_down(roll) && is_level(pitch))
    }

    /// What they keep of a `rotation` that they are given. Only the player and those who float look up and down by it.
    pub fn allowed(&self, rotation: Vec3) -> Vec3 {
        let pitches = self.is_player || self.nature.floats;
        Vec3 {
            x: if pitches { rotation.x } else { 0.0 },
            y: if self.nature.stays_upright { 0.0 } else { rotation.y },
            z: rotation.z,
        }
    }
}
