//! The flash where a shot leaves the weapon: a model and a light that are there for a moment.

use f4_core::maths::Transform;
use f4_forms::{FormId, Link, projectile::Projectile as Record};
use f4_world::ReferenceKey;

/// How many seconds a flash is off before the next one.
const PAUSE: f32 = 0.1;

/// The flash of one weapon. It stays as long as the weapon does, and goes on and off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flash {
    /// How many seconds each flash takes, as the record of the projectile says.
    duration: f32,
    /// How many seconds are left of this one.
    left: f32,
    /// How many seconds have to pass until the next one. It counts on below 0.
    pause: f32,
    is_on: bool,
    /// Whether its particles were added to those that are drawn.
    has_particles: bool,
    /// Whether its light was ever switched.
    was_lit: bool,
}

/// What a moment changes about a flash.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown {
    /// Whether one sees its model.
    pub is_visible: bool,
    /// Whether its particles come (`true`) or go. Nothing if they stay as they are.
    pub particles: Option<bool>,
    /// How bright its light is, from 0 to 1. Nothing as long as it was never on.
    pub light: Option<f32>,
}

impl Flash {
    /// One that is off, and can go on at once.
    pub fn new(duration: f32) -> Self {
        Self { duration, left: duration, pause: f32::MIN, is_on: false, has_particles: false, was_lit: false }
    }

    /// Whether it is on.
    pub fn is_on(&self) -> bool {
        self.is_on
    }

    /// How many seconds have to pass until it can flash again, which may be over, and how many are left of this flash.
    pub fn times(&self) -> [f32; 2] {
        [self.pause, self.left]
    }

    /// Lets it flash for a shot. Nothing happens if the last one has only just ended.
    pub fn fire(&mut self) {
        if self.pause <= 0.0 {
            self.is_on = true;
            self.was_lit = true;
            self.left = self.duration;
        }
    }

    /// Lets time pass. What it gives is what one sees in this frame, before that.
    ///
    /// While V.A.T.S. slows down time, `seconds` are those of a clock that it does not slow down.
    pub fn update(&mut self, seconds: f32) -> Shown {
        let shown = Shown {
            is_visible: self.is_on,
            particles: (self.is_on != self.has_particles).then_some(self.is_on),
            light: self.was_lit.then_some(if self.is_on { 1.0 } else { 0.0 }),
        };
        self.has_particles = self.is_on;
        self.pause -= seconds;
        if self.is_on {
            self.left -= seconds;
            if self.left <= 0.0 {
                self.is_on = false;
                self.pause = PAUSE;
                self.left = self.duration;
            }
        }
        shown
    }
}

/// Where the model of a flash goes. `muzzle` is the node of the weapon where shots leave it. For the player's own view,
/// `view` is the model of their arms, which the flash then is a part of.
pub fn place(muzzle: &Transform, view: Option<&Transform>) -> Transform {
    view.map_or(*muzzle, |view| view.inverse() * *muzzle)
}

/// Whose flash it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Muzzle {
    /// That of what somebody holds.
    Held {
        /// Who.
        by: ReferenceKey,
        /// The number of the place where they hold it.
        slot: u32,
    },
    /// That of something else that fires, such as a trap.
    Thing {
        /// What.
        by: ReferenceKey,
        /// What it fires.
        projectile: Link<Record>,
        /// With which weapon.
        weapon: Option<FormId>,
    },
}

impl Muzzle {
    /// Who or what it belongs to.
    pub fn owner(&self) -> ReferenceKey {
        match *self {
            Self::Held { by, .. } | Self::Thing { by, .. } => by,
        }
    }
}

/// The flashes of all weapons that have fired.
#[derive(Clone, Debug, Default)]
pub struct Flashes {
    all: Vec<(Muzzle, Flash)>,
}

impl Flashes {
    /// Lets the weapon flash for a shot whose record says for how long. A weapon that somebody holds keeps the flash of
    /// its first shot until it is [taken away](Self::remove).
    pub fn fire(&mut self, muzzle: Muzzle, duration: f32) {
        let place = self.all.iter().position(|(other, _)| *other == muzzle).unwrap_or_else(|| {
            self.all.push((muzzle, Flash::new(duration)));
            self.all.len() - 1
        });
        self.all[place].1.fire();
    }

    /// Lets time pass for all, and says what one sees of each.
    pub fn update(&mut self, seconds: f32, mut each: impl FnMut(Muzzle, Shown)) {
        for (muzzle, flash) in &mut self.all {
            each(*muzzle, flash.update(seconds));
        }
    }

    /// Takes the flash of a weapon away, as when somebody puts it aside. Gives it, as its model and light have to go.
    pub fn remove(&mut self, muzzle: Muzzle) -> Option<Flash> {
        let place = self.all.iter().position(|(other, _)| *other == muzzle)?;
        Some(self.all.remove(place).1)
    }

    /// Takes all flashes of somebody or something away.
    pub fn remove_all_of(&mut self, owner: ReferenceKey) {
        self.all.retain(|(muzzle, _)| muzzle.owner() != owner);
    }
}

#[cfg(test)]
mod tests {
    use f4_world::ReferenceKey;
    use slotmap::KeyData;

    use super::{Flash, Flashes, Muzzle, Shown};

    #[test]
    fn a_flash_ends_and_waits() {
        let mut flash = Flash::new(0.25);
        assert_eq!(flash.update(0.125), Shown::default());
        flash.fire();
        let on = flash.update(0.125);
        assert_eq!(on, Shown { is_visible: true, particles: Some(true), light: Some(1.0) });
        assert_eq!(flash.update(0.125), Shown { particles: None, ..on });
        assert_eq!(flash.update(0.0625), Shown { is_visible: false, particles: Some(false), light: Some(0.0) });
        // Less than a tenth of a second has passed.
        flash.fire();
        assert!(!flash.is_on());
        flash.update(0.0625);
        flash.fire();
        assert!(flash.is_on());
    }

    #[test]
    fn each_weapon_has_one_flash() {
        let by = ReferenceKey::from(KeyData::from_ffi(1));
        let [left, right] = [0, 1].map(|slot| Muzzle::Held { by, slot });
        let mut flashes = Flashes::default();
        [left, right, left].into_iter().for_each(|muzzle| flashes.fire(muzzle, 1.0));
        let mut seen = Vec::new();
        flashes.update(0.1, |muzzle, shown| seen.push((muzzle, shown.is_visible)));
        assert_eq!(seen, [(left, true), (right, true)]);
        assert!(flashes.remove(left).is_some_and(|flash| flash.is_on()));
        flashes.remove_all_of(by);
        assert!(flashes.remove(right).is_none());
    }
}
