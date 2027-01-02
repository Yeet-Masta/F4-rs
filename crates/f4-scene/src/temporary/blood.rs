//! Blood on a weapon, which fades after some time.

use f4_core::settings::settings;

settings! {
    /// How long blood stays on weapons, and how it looks.
    pub struct BloodSettings {
        /// How long it stays after the last time that some was added, in seconds.
        lifetime: f32 = Game("fWeaponBloodLifetime", 10.0),
        /// How long it takes to fade after that, in seconds.
        fade_time: f32 = Game("fWeaponBloodFadeDuration", 2.0),
        /// For the shader: how much of the picture is there at once.
        falloff: f32 = Game("fWeaponBloodFalloffThreshold", 0.3),
        /// For the shader: how much the color follows how thick the blood is.
        thickness_to_color: f32 = Game("fWeaponBloodAlphaToRGBScale", 0.85),
    }
}

/// The blood on a weapon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blood {
    /// How much there is, from 0 to 1.
    amount: f32,
    age: f32,
    /// When it begins to fade.
    end: f32,
}

impl Blood {
    /// A weapon without blood that may get some.
    pub fn new(settings: &BloodSettings) -> Self {
        Self { amount: 0.0, age: 0.0, end: settings.lifetime }
    }

    /// How much there is, from 0 to 1.
    pub fn amount(&self) -> f32 {
        self.amount
    }

    /// Adds some, and lets all of it stay longer.
    pub fn add(&mut self, amount: f32, settings: &BloodSettings) {
        self.set(self.amount + amount, settings);
    }

    /// Changes how much there is, and lets it stay longer.
    pub fn set(&mut self, amount: f32, settings: &BloodSettings) {
        self.amount = amount.clamp(0.0, 1.0);
        self.end = settings.lifetime + self.age;
    }

    /// Lets there be at most this much, as rain and water do. It does not stay longer.
    pub fn wash(&mut self, most: f32) {
        self.amount = self.amount.min(most.clamp(0.0, 1.0));
    }

    /// Goes on with the time, and says whether any of it can still be there.
    #[must_use]
    pub fn update(&mut self, seconds: f32, settings: &BloodSettings) -> bool {
        self.age += seconds;
        let over = self.age - self.end;
        if over <= 0.0 {
            return true;
        }
        if over > settings.fade_time {
            return false;
        }
        self.wash((settings.fade_time - over) / settings.fade_time);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blood_fades_after_the_last_blow() {
        let settings = BloodSettings::default();
        let mut blood = Blood::new(&settings);
        blood.add(0.75, &settings);
        assert!(blood.update(9.0, &settings));
        blood.add(0.5, &settings);
        assert_eq!(blood.amount(), 1.0);
        assert!(blood.update(10.0, &settings) && blood.amount() == 1.0);
        assert!(blood.update(0.5, &settings) && blood.amount() == 0.75);
        assert!(blood.update(1.5, &settings) && blood.amount() == 0.0);
        assert!(!blood.update(0.5, &settings));
    }
}
