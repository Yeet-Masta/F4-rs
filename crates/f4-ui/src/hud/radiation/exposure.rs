//! Which effects give the player radiation now, and how it sounds.

use f4_core::{name::Name, settings::settings};

use super::{Radiation, RadiationShare, RadiationSources};
use crate::hud::values::Fact;

settings! {
    /// How long one sees and hears radiation.
    pub struct Dosage {
        /// Whether food with radiation that is eaten soon after other food adds to it. Otherwise it takes its place.
        adds_up: bool = Ini("bAccumulateInstantDamage:Interface", false),
        /// For how many milliseconds food with radiation counts.
        food_counts: u32 = Ini("uInstantRadiationDisplayDurationMS:Interface", 1000),
        /// How many milliseconds after the last radiation one still sees the number.
        stays: u32 = Ini("uRadWarningDisplayTimeMS:Interface", 1000),
        /// In power armor, radiation from around is shown as so many times what it is.
        in_power_armor: f32 = Ini("fPowerArmorEnvironmentalRadsMultiplier:Interface", 5.0),
        /// How long a sound of the counter lasts, in milliseconds.
        sound_lasts: u32 = Ini("uRadiationSoundDurationMS:Interface", 2000),
        /// For how many milliseconds a sound of the counter fades when another one begins.
        sound_fades: u32 = Ini("uRadRadiationSoundFadeMS:Interface", 250),
    }
}

/// An effect that changes the actor value `Rads`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Source {
    /// Its magnitude.
    pub magnitude: f32,
    /// Whether radiation is the first actor value that it changes.
    pub is_first: bool,
    /// If radiation is the second actor value that it changes, the weight of that.
    pub second_weight: Option<f32>,
    /// Whether it works now.
    pub is_active: bool,
}

impl Source {
    /// How much radiation the player gets from it.
    pub fn radiation(&self) -> f32 {
        let first = if self.is_first { self.magnitude } else { 0.0 };
        first + self.second_weight.unwrap_or(0.0) * self.magnitude
    }
}

/// What has happened to an effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The player has got it.
    Began,
    /// The player does not have it any more.
    Ended,
    /// It works now, or does not any more.
    Switched,
}

/// What counts besides the effects.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Situation {
    /// What time it is, in milliseconds.
    pub now: u64,
    /// Whether the player looks at the Pip-Boy.
    pub sees_pipboy: bool,
    /// Whether the player is in power armor.
    pub wears_power_armor: bool,
    /// See [`RadiationShare`].
    pub share: f32,
    /// Whether the sound of the counter is paused. Then no other one begins.
    pub is_silent: bool,
}

/// What happens to the sound of the counter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    /// The sound that plays now fades for so many milliseconds.
    Fade(u32),
    /// This sound plays from now on.
    Play(Name),
}

/// When the counter ticks faster.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ticking {
    /// From the lowest to the highest.
    steps: Vec<f32>,
}

impl Ticking {
    /// Reads `sRadSoundTierThresholds`: amounts of radiation with commas between them, in any order. What comes behind
    /// something else than a number does not count.
    pub fn new(steps: &str) -> Self {
        /// There is a sound for each letter from A to Z.
        const MOST: usize = 26;
        let steps = steps.split(',').filter(|step| !step.is_empty());
        let mut steps: Vec<_> = steps.map_while(leading_number).take(MOST).collect();
        steps.sort_by(f32::total_cmp);
        Self { steps }
    }

    /// The sound for so much radiation.
    fn sound(&self, radiation: f32) -> Name {
        let step = self.steps.partition_point(|step| *step < radiation);
        // One more than there are steps, which is behind Z if a mod has all of them.
        let letter = (b'A'..=b'[').nth(step).unwrap_or(b'[');
        Name::new(&format!("UIPipboyRadiation{}SD", char::from(letter)))
    }
}

/// The number that a text begins with.
fn leading_number(text: &str) -> Option<f32> {
    let text = text.trim_start();
    let lengths = (1..=text.len()).rev().filter(|end| text.is_char_boundary(*end));
    lengths.filter_map(|end| text[..end].parse::<f64>().ok()).next().map(|number| number as f32)
}

/// What gives the player radiation. `K` names an effect.
#[derive(Debug)]
pub struct Exposure<K> {
    /// How much radiation the player gets.
    pub radiation: Fact<Radiation>,
    /// How much they have.
    pub share: Fact<RadiationShare>,
    /// How many things around give off radiation.
    pub sources: Fact<RadiationSources>,
    /// Effects of what is around the player.
    around: Vec<K>,
    /// Effects of what the player ate, with their radiation. They count also if they have ended since.
    eaten: Vec<(K, f32)>,
    /// When the food does not count any more.
    eaten_until: u64,
    /// Until when one sees the number, although there is no radiation any more.
    stays_until: u64,
    /// What one hears.
    sound: Option<Name>,
    /// When one hears it again.
    repeats_at: Option<u64>,
}

impl<K> Default for Exposure<K> {
    fn default() -> Self {
        Self {
            radiation: Fact::default(),
            share: Fact::default(),
            sources: Fact::default(),
            around: Vec::new(),
            eaten: Vec::new(),
            eaten_until: 0,
            stays_until: 0,
            sound: None,
            repeats_at: None,
        }
    }
}

impl<K: Copy + PartialEq> Exposure<K> {
    /// Takes note that something happened to an effect of the player that changes `Rads`. When a game is loaded, each has
    /// [begun](Change::Began).
    ///
    /// It `is_eaten` if the resistance against it is the one for radiation in food.
    pub fn change(&mut self, key: K, source: &Source, is_eaten: bool, change: Change, dosage: &Dosage, now: u64) {
        match (change, source.is_active) {
            (Change::Began | Change::Switched, true) if is_eaten => {
                if !dosage.adds_up {
                    self.eaten.clear();
                }
                self.eaten.push((key, source.radiation()));
                self.eaten_until = now + u64::from(dosage.food_counts);
            }
            (Change::Began | Change::Switched, true) => {
                if !self.around.contains(&key) {
                    self.around.push(key);
                }
            }
            (Change::Ended, true) | (Change::Switched, false) => self.around.retain(|other| *other != key),
            (Change::Began | Change::Ended, false) => {}
        }
    }

    /// Finds out how it is now. `find` gives an effect, if the player still has it.
    pub fn update(
        &mut self,
        find: impl Fn(K) -> Option<Source>,
        situation: &Situation,
        dosage: &Dosage,
        ticking: &Ticking,
    ) -> Vec<Tick> {
        let Situation { now, sees_pipboy, wears_power_armor, share, is_silent } = *situation;
        // The Pip-Boy has a place of its own for it, but not in power armor.
        let shows_around = !self.around.is_empty() && (!sees_pipboy || wears_power_armor);
        let sources = if shows_around { u32::try_from(self.around.len()).unwrap_or(u32::MAX) } else { 0 };
        self.sources.update(RadiationSources(sources));
        if shows_around {
            self.stays_until = now + u64::from(dosage.stays);
        }

        if shows_around || !self.eaten.is_empty() {
            for (key, radiation) in &mut self.eaten {
                *radiation = find(*key).map_or(*radiation, |source| source.radiation());
            }
            let mut radiation = self.eaten.iter().map(|(_, radiation)| radiation).sum();
            if shows_around {
                let strength = if wears_power_armor { dosage.in_power_armor } else { 1.0 };
                radiation += self.radiation_around(find) * strength;
            }
            self.radiation.update(Radiation(radiation));
        } else if now >= self.stays_until {
            self.radiation.forget();
        }
        self.share.update(RadiationShare(share));

        if now >= self.eaten_until {
            self.eaten.clear();
        }
        self.tick(now, is_silent, dosage, ticking)
    }

    /// Adds up the radiation around, and forgets what gives none any more.
    fn radiation_around(&mut self, find: impl Fn(K) -> Option<Source>) -> f32 {
        let mut all = 0.0;
        self.around.retain(|key| {
            let radiation = find(*key).filter(|source| source.is_active).map_or(0.0, |source| source.radiation());
            let gives_some = radiation > 0.0;
            if gives_some {
                all += radiation;
            }
            gives_some
        });
        all
    }

    /// Plays the sound for how much radiation there is, again and again.
    fn tick(&mut self, now: u64, is_silent: bool, dosage: &Dosage, ticking: &Ticking) -> Vec<Tick> {
        let mut ticks = Vec::new();
        let wanted = self.radiation.get().map(|Radiation(radiation)| ticking.sound(*radiation));
        let is_same = self.sound == wanted;
        if !is_same {
            ticks.push(Tick::Fade(dosage.sound_fades));
            if wanted.is_none() {
                self.repeats_at = None;
            }
        }
        if is_same && self.repeats_at.is_none_or(|then| now < then) {
            return ticks;
        }
        self.sound = wanted;
        if let Some(sound) = wanted
            && !is_silent
        {
            ticks.push(Tick::Play(sound));
            self.repeats_at = Some(now + u64::from(dosage.sound_lasts));
        }
        ticks
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::Ticking;

    #[test]
    fn steps_end_where_something_else_than_a_number_begins() {
        assert_eq!(Ticking::new("1,5,10,17,25,35").steps, [1.0, 5.0, 10.0, 17.0, 25.0, 35.0]);
        assert_eq!(Ticking::new("7,, 2.5x,3").steps, [2.5, 3.0, 7.0]);
        assert_eq!(Ticking::new("4,none,2").steps, [4.0]);
        assert!(Ticking::new("").steps.is_empty());
    }

    #[test]
    fn a_step_belongs_to_what_is_below_it() {
        let ticking = Ticking::new("1,5");
        let sounds = [0.5, 1.0, 1.5, 5.0, 6.0].map(|radiation| ticking.sound(radiation));
        let letters = ["A", "A", "B", "B", "C"];
        assert_eq!(sounds, letters.map(|letter| Name::new(&format!("UIPipboyRadiation{letter}SD"))));
    }
}
