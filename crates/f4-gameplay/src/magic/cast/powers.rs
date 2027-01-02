//! Powers that somebody used.

use f4_forms::{FormId, magic::SpellKind};
use f4_save::{LongList, actor::UsedPower};

/// Powers that somebody used, and how long each still has to rest, in seconds.
///
/// [`Powers::update`] has to be called in each frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Powers(Vec<(FormId, f32)>);

impl Powers {
    /// How long a power has to rest, in seconds of the player: a day of the game for powers, and a moment for lesser
    /// ones. `time_scale` is how many times faster the clock of the game runs.
    pub fn rest_of(kind: SpellKind, time_scale: f32) -> f32 {
        const SECONDS_OF_HOUR: f32 = 3600.0;
        const HOURS_OF_DAY: f32 = 24.0;
        const OF_LESSER: f32 = 3.0;
        match kind {
            SpellKind::Power => SECONDS_OF_HOUR / time_scale * HOURS_OF_DAY,
            SpellKind::LesserPower => OF_LESSER,
            _ => 0.0,
        }
    }

    /// Somebody used a power. Only the player has to wait for lesser ones.
    pub fn add(&mut self, power: FormId, kind: SpellKind, is_player: bool, time_scale: f32) {
        if (kind == SpellKind::Power || is_player) && !self.contains(power) {
            self.0.insert(0, (power, Self::rest_of(kind, time_scale)));
        }
    }

    /// Whether a power has to rest.
    pub fn contains(&self, power: FormId) -> bool {
        self.0.iter().any(|&(used, _)| used == power)
    }

    /// A power can be used again, as when somebody loses it and gets it back.
    pub fn remove(&mut self, power: FormId) {
        self.0.retain(|&(used, _)| used != power);
    }

    /// All powers can be used again.
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Lets time go by. A power can be used again in the update after its time was over.
    pub fn update(&mut self, seconds: f32) {
        self.0.retain_mut(|(_, left)| {
            let rests = *left >= 0.0;
            *left -= seconds;
            rests
        });
    }

    /// What a save has of them.
    pub fn saved(&self) -> LongList<UsedPower> {
        LongList(self.0.iter().map(|&(power, left)| UsedPower { power, left }).collect())
    }

    /// Those of a save.
    pub fn from_saved(saved: &LongList<UsedPower>) -> Self {
        let mut powers = Self::default();
        for used in &saved.0 {
            if !powers.contains(used.power) {
                powers.0.insert(0, (used.power, used.left));
            }
        }
        powers
    }
}
