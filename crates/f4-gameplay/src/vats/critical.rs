//! Critical hits that the player saves up.

use f4_ai::perks::Place;
use f4_core::{random::Random, settings::settings};

settings! {
    /// When the meter is full.
    pub struct MeterSettings {
        /// The charge that one critical hit needs.
        full: f32 = Game("fVATSCriticalChargeLimit", 100.0),
    }
}

/// Places where perks fill the meter. Each of them gives 0 without a perk.
pub mod places {
    use super::Place;

    /// More than 0 if a hit fills the meter at once.
    pub const FILL_ON_HIT: Place = Place(0x6c);
    /// The chance that the meter is full again after one critical hit was put aside, from 0 to 1.
    pub const FILL_ON_SAVING: Place = Place(0x89);
    /// The chance that it is full again after one was used, from 0 to 1.
    pub const FILL_ON_USE: Place = Place(0x8a);
    /// More than 0 if the meter is full when the player gets all action points back for killing somebody.
    pub const FILL_ON_ACTION_POINTS: Place = Place(0x8b);
    /// More than 0 if the Mysterious Stranger fills the meter.
    pub const FILL_ON_STRANGER: Place = Place(0x8c);
}

/// The meter for critical hits.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meter {
    /// How far it is charged.
    pub charge: f32,
    /// How many critical hits are put aside.
    pub saved: u32,
    /// How many can be put aside.
    pub room: u32,
}

impl Meter {
    /// Whether the player can use a critical hit.
    pub fn is_ready(&self, settings: &MeterSettings) -> bool {
        self.charge >= settings.full || self.saved > 0
    }

    /// Adds to the charge, and fills the meter if `fills`. Whenever a full meter is put aside, `perks` says what perks
    /// make of 0 at [`places::FILL_ON_SAVING`].
    pub fn add(
        &mut self,
        settings: &MeterSettings,
        amount: f32,
        fills: bool,
        perks: impl FnMut() -> f32,
        random: &mut Random,
    ) {
        let full = settings.full;
        let mut charge = amount + self.charge;
        if charge >= full && self.has_room() {
            self.put_aside(&mut charge, full, perks, random);
            if fills && charge >= full {
                self.saved = (self.saved + 1).min(self.room);
            }
        }
        self.charge = limited(if fills { full } else { charge }, full);
    }

    /// Adds what a hit gives: [`CriticalCharge::of_hit`](f4_core::formulas::items::CriticalCharge::of_hit). `perks` says
    /// what perks make of 0 at a place. Says whether the player sees that a perk has filled the meter.
    pub fn add_hit(
        &mut self,
        settings: &MeterSettings,
        amount: f32,
        mut perks: impl FnMut(Place) -> f32,
        random: &mut Random,
    ) -> bool {
        let before = *self;
        let fills = perks(places::FILL_ON_HIT) > 0.0;
        self.add(settings, amount, fills, || perks(places::FILL_ON_SAVING), random);
        fills && (self.charge > before.charge || self.saved > before.saved)
    }

    /// Takes a critical hit: the one in the meter, or else one that was put aside. `perks` says what perks make of 0 at
    /// a place.
    pub fn spend(&mut self, settings: &MeterSettings, mut perks: impl FnMut(Place) -> f32, random: &mut Random) {
        let full = settings.full;
        if self.charge >= full {
            self.charge = limited(0.0, full);
        } else {
            self.saved = self.saved.saturating_sub(1);
        }
        let chance = perks(places::FILL_ON_USE);
        if random.unit() > chance {
            return;
        }
        let mut charge = full + self.charge;
        if charge >= full && self.has_room() {
            self.put_aside(&mut charge, full, || perks(places::FILL_ON_SAVING), random);
        }
        self.charge = limited(charge, full);
    }

    fn has_room(&self) -> bool {
        self.saved < self.room
    }

    /// Puts critical hits aside as long as there is charge for them and room.
    fn put_aside(&mut self, charge: &mut f32, full: f32, mut perks: impl FnMut() -> f32, random: &mut Random) {
        while *charge > full && self.has_room() {
            self.saved += 1;
            *charge -= full;
            let chance = perks();
            if random.unit() <= chance {
                *charge += full;
            }
        }
    }
}

/// The charge that the meter keeps of one.
fn limited(charge: f32, full: f32) -> f32 {
    if charge > full { full } else { charge.max(0.0) }
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;

    use super::{Meter, MeterSettings, places};

    #[test]
    fn a_full_meter_is_put_aside_if_there_is_room() {
        let settings = MeterSettings::default();
        let mut random = Random::new(1);
        let mut add = |mut meter: Meter, amount| {
            meter.add(&settings, amount, false, || -1.0, &mut random);
            (meter.charge, meter.saved)
        };
        let meter = Meter { charge: 90.0, saved: 0, room: 0 };
        assert_eq!(add(meter, 30.0), (100.0, 0));
        assert_eq!(add(Meter { room: 1, ..meter }, 30.0), (20.0, 1));
        assert_eq!(add(Meter { room: 1, saved: 1, ..meter }, 30.0), (100.0, 1));
    }

    #[test]
    fn the_one_in_the_meter_goes_first() {
        let settings = MeterSettings::default();
        let mut random = Random::new(1);
        let mut meter = Meter { charge: 100.0, saved: 1, room: 2 };
        meter.spend(&settings, |_| -1.0, &mut random);
        assert_eq!((meter.charge, meter.saved), (0.0, 1));
        meter.spend(&settings, |_| -1.0, &mut random);
        assert_eq!((meter.charge, meter.saved), (0.0, 0));
        assert!(!meter.is_ready(&settings));
    }

    #[test]
    fn a_perk_fills_the_meter_at_a_hit() {
        let settings = MeterSettings::default();
        let mut random = Random::new(1);
        let lucky = |place| if place == places::FILL_ON_HIT { 1.0 } else { -1.0 };
        let mut meter = Meter { charge: 10.0, saved: 0, room: 0 };
        assert!(!meter.add_hit(&settings, 5.0, |_| -1.0, &mut random));
        assert_eq!(meter.charge, 15.0);
        assert!(meter.add_hit(&settings, 5.0, lucky, &mut random));
        assert_eq!(meter.charge, 100.0);
        // Nobody is told of a meter that was full already.
        assert!(!meter.add_hit(&settings, 5.0, lucky, &mut random));
    }
}
