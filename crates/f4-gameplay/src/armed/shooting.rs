//! What one shot sets off, and how strong a weapon is that was charged.

use f4_core::formulas::archery::Bow;
use f4_forms::equipment::{Shooting, Weapon, WeaponKind, WeaponStats};
use glam::Vec2;

use super::{Deed, Others, has, is_thrown, muzzle::Start, traits};

/// What others do for a shot, beside their [deeds](Others).
pub trait Gunner: Others {
    /// The directions of all projectiles that leave the weapon at once, as [`Spread::directions`] spreads them. Nothing
    /// for a weapon that does not spread its shots.
    ///
    /// [`Spread::directions`]: f4_ai::combat::aim::spread::Spread::directions
    fn spread(&mut self, aim: Vec2, count: u8) -> Option<Vec<Vec2>>;

    /// Lets a projectile go. Returns whether it came into the world, and then whether it costs a round.
    fn launch(&mut self, start: Start) -> Option<bool>;
}

/// A weapon that somebody, or something, shoots with.
#[derive(Clone, Copy, Debug)]
pub struct Trigger<'a> {
    /// What the weapon can do, with its parts.
    pub stats: &'a WeaponStats,
    /// How it shoots, if that is not as usual.
    pub shooting: Option<&'a Shooting>,
    /// Whether somebody holds it. Otherwise it is a trap or the like.
    pub is_held: bool,
    /// Whether the player does, with ammunition, and no menu is open.
    pub shakes_gamepad: bool,
    /// Whether the shot has to hit, as an animation or V.A.T.S. wants it. Then it does not go astray.
    pub always_hits: bool,
}

/// How a gamepad shakes for a shot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rumble {
    /// How strongly the large motor on the left and the small one on the right shake, from 0 to 1.
    pub strength: [f32; 2],
    /// For how many seconds.
    pub seconds: f32,
    /// In which pattern, and for how many milliseconds that lasts. Nothing if it shakes evenly.
    pub pattern: Option<(u32, u32)>,
}

impl Trigger<'_> {
    /// Fires once: the sound, all projectiles of the shot, the kick, and what becomes of the round.
    ///
    /// A weapon that needs ammunition has to have some.
    ///
    /// Returns how many rounds the shot takes, which goes to [`Loader::spend`]. A trap has no end to them. Before that, whoever throws something
    /// has lost it from their hand ([`Deed::RemoveThrown`]), and after it come [`Deed::MakeNoise`] and the empty case
    /// ([`Trigger::finish`]).
    ///
    /// [`Loader::spend`]: super::loading::Loader::spend
    pub fn fire(&self, start: Start, others: &mut impl Gunner) -> u32 {
        others.act(Deed::PlayShot);
        let count = self.shooting.map_or(1, |shooting| shooting.projectiles);
        let spread = if self.always_hits { None } else { others.spread(start.aim, count) }.unwrap_or_default();
        let mut costs = None;
        for pellet in 0..usize::from(count) {
            let aim = spread.get(pellet).copied().unwrap_or(start.aim);
            let launched = others.launch(Start { aim, ..start });
            costs = costs.or(launched);
        }
        others.act(Deed::TellFired);
        others.act(Deed::Kick);
        if let Some(rumble) = self.rumble() {
            others.act(Deed::Rumble(rumble));
        }
        if self.is_held && is_thrown(self.stats) {
            others.act(Deed::RemoveThrown);
        }
        u32::from(costs == Some(true))
    }

    /// What comes after the round was taken.
    pub fn finish(&self, others: &mut impl Others) {
        if self.is_held {
            others.act(Deed::MakeNoise(self.stats.loudness));
        }
        // A bolt throws the case out later, when somebody pulls it.
        if !has(self.stats, Weapon::HAS_BOLT) && !has(self.stats, traits::DROPS_NO_CASES) {
            others.act(Deed::EjectCase);
        }
    }

    fn rumble(&self) -> Option<Rumble> {
        let shooting = self.shooting.copied().unwrap_or_default();
        (self.shakes_gamepad && shooting.rumble_seconds > 0.0).then(|| Rumble {
            strength: shooting.rumble,
            seconds: shooting.rumble_seconds,
            pattern: (shooting.rumble_pattern != 0).then_some((shooting.rumble_pattern, shooting.rumble_period)),
        })
    }
}

/// How somebody charges a weapon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Charging {
    /// The player holds the trigger of a weapon that is charged like that.
    Trigger {
        /// For how many seconds.
        held: f32,
        /// Whether there is anything to shoot.
        is_loaded: bool,
        /// How fast the weapon is, with all that changes it. This is for bows.
        speed: f32,
    },
    /// The weapon charges by itself since the last shot, which is this many milliseconds ago. Nothing if that is not
    /// known.
    Alone(Option<f32>),
}

impl Charging {
    /// How strong the next shot is, from 0 to 1. Weapons that are not charged always have all their strength, and so has
    /// everything while V.A.T.S. shows what was chosen (`is_in_vats`).
    ///
    /// The trigger only counts for weapons of the player that get stronger [while one holds
    /// it](Weapon::HOLD_FOR_POWER).
    pub fn power(self, weapon: &WeaponStats, bow: &Bow, is_in_vats: bool) -> f32 {
        let needed = weapon.full_power_seconds;
        let is_bow = weapon.kind == Some(WeaponKind::Bow);
        if is_in_vats || !(is_bow || needed > 0.0) {
            return 1.0;
        }
        let power = match self {
            Self::Trigger { is_loaded: false, .. } => 0.0,
            Self::Trigger { held, speed, .. } if is_bow => bow.power(held, speed),
            Self::Trigger { held, .. } => held / needed,
            Self::Alone(Some(since)) if needed > 0.0 => since / (needed * 1000.0),
            Self::Alone(_) => 1.0,
        };
        // No number at all counts as none.
        if power > 1.0 {
            1.0
        } else if power >= 0.0 {
            power
        } else {
            0.0
        }
    }
}
