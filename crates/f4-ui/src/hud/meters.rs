//! Meters of the HUD: health, action points, critical hits, experience, tiredness, and the health of an enemy.
//!
//! What they show of the player is in [`Vitals`]. The rest are [values](super::values) that others keep.

mod action_points;
mod critical;
mod enemy;
mod experience;
mod fatigue;
mod health;
pub mod target;

use std::sync::Arc;

use f4_core::settings::settings;

pub use self::{
    action_points::{ActionPointCosts, ActionPointsMeter, MeleeReleased},
    critical::CriticalMeter,
    enemy::{EnemyHealth, EnemyHealthMeter},
    experience::{Experience, ExperienceGain, ExperienceMeter},
    fatigue::{FatigueWarning, TooTired},
    health::HealthMeter,
};
use super::{
    Make, Place, Scene,
    meter::{Staying, percent_left},
    modes::Mode,
    panel::{Moment, Panel},
    radiation::RadiationShare,
    values::{Knows, Watch},
};
use crate::{
    movie::Movie,
    objects::color::{Colored, GameColors, Tint},
};

/// How much there is of something that damage takes away.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Amount {
    /// What is left.
    pub value: f32,
    /// What damage has taken away, which is not positive.
    pub damage: f32,
}

impl Amount {
    /// See [`percent_left`].
    pub fn percent_left(self) -> f32 {
        percent_left(self.value, self.damage)
    }
}

/// What the meters show of the player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vitals {
    /// The actor value `Health`.
    pub health: Amount,
    /// The share of all health that effects such as that of a stimpak will still give back.
    pub coming_health: f32,
    /// The actor value `ActionPoints`.
    pub action_points: Amount,
    /// The actor value `Fatigue`.
    pub fatigue: f32,
    /// How far the next critical hit is filled, in percent.
    pub critical: f32,
    /// How many critical hits are saved up.
    pub critical_hits: u32,
    /// How many can be saved up.
    pub most_critical_hits: u32,
    /// The level.
    pub level: u16,
}

settings! {
    /// When meters come and go, and what fills them.
    pub struct Tuning {
        /// The fatigue at which the meter of action points is covered by it.
        lethal_fatigue: f32 = Game("fLethalFatigue", 1000.0),
        /// For how many milliseconds one reads that the player is tired.
        fatigue_stays: u32 = Ini("uFatigueWarningDisplayDurationMS:Interface", 1000),
        /// How many pixels are between the star of a legendary enemy and the skull.
        between_icons: f32 = Ini("fSpacingBetweenStarAndSkull:Interface", 4.0),
        /// Whether the bar for experience begins anew after each level. Otherwise it stays full.
        wraps_levels: bool = Ini("bWrapLevelPercentBetween:Interface", true),
        /// By how many percent experience for a quest gets more transparent in a second.
        quest_fade_speed: f32 = Ini("fQuestFadePerSecond:Interface", 150.0),
    }
}

/// The settings of the meters.
#[derive(Clone, Debug)]
pub struct Settings {
    /// How long they stay.
    pub staying: Staying,
    /// The rest.
    pub tuning: Tuning,
    /// `sFatigueWarningString`: that the player is tired.
    pub too_tired: Arc<str>,
    /// `sHUDXP`: the word for experience.
    pub experience: Arc<str>,
    /// `sHUDLevelUp`: what one reads beside the bar at a new level.
    pub level_up: Arc<str>,
}

/// What the meters need of the game.
pub trait Host:
    super::Host
    + Knows<WideSubtitles>
    + Knows<RadiationShare>
    + Knows<MeleeReleased>
    + Knows<ActionPointCosts>
    + Knows<EnemyHealth>
    + Knows<Experience>
    + Knows<TooTired>
{
    /// How the player is.
    fn vitals(&self) -> Vitals;

    /// The settings.
    fn meter_settings(&self) -> &Settings;

    /// A new level is shown beside the bar for experience. The game puts `message` into the corner of the HUD, without a
    /// sound, and explains how to choose a perk if the player has not seen that yet.
    fn show_new_level(&mut self, message: String);
}

/// The parts of the HUD that are here, for [`kind`](super::kind).
pub fn parts<E: Host>() -> [(Place, Make<E>); 6] {
    [
        (Place::HealthMeter, |scene, clip| Box::new(HealthMeter::new(scene, clip))),
        (Place::ActionPointsMeter, |scene, clip| Box::new(ActionPointsMeter::new(scene, clip))),
        (Place::CriticalMeter, |scene, clip| Box::new(CriticalMeter::new(scene, clip))),
        (Place::EnemyHealthMeter, |scene, clip| Box::new(EnemyHealthMeter::new(scene, clip))),
        (Place::ExperienceMeter, |scene, clip| Box::new(ExperienceMeter::new(scene, clip))),
        (Place::FatigueWarning, |scene, clip| Box::new(FatigueWarning::new(scene, clip))),
    ]
}

/// Whether subtitles are so wide that they need the place of the meters beside them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WideSubtitles(pub bool);

/// Lets a part make room for [`WideSubtitles`].
#[derive(Debug, Default)]
struct Yielding {
    subtitles: Watch<WideSubtitles>,
    modes: Watch<Vec<Mode>>,
    is_needed: bool,
}

impl Yielding {
    /// The moment as the part has to see it, which is like that of a dead player while the subtitles need its place.
    fn moment<E: Host>(&mut self, panel: &mut Panel, scene: &mut Scene<'_, '_, E>) -> Moment {
        if let Some(subtitles) = scene.news(&mut self.subtitles) {
            self.is_needed = subtitles == Some(WideSubtitles(true));
        }
        let now = Moment { player_is_dead: scene.now.player_is_dead || self.is_needed, ..scene.now };
        // The HUD has shown or hidden the part for its new modes, and does not know about the subtitles.
        if let Some(Some(modes)) = self.modes.news(scene.reach.engine.modes())
            && self.is_needed
        {
            panel.set_modes(scene.reach.movie, modes, &now);
        }
        now
    }
}

/// A number between nothing and `most`. What is no number counts as nothing.
fn limited(number: f32, most: f32) -> f32 {
    if number.is_nan() { 0.0 } else { number.clamp(0.0, most) }
}

/// Gives parts of a panel their colors, by their paths.
fn paint_parts(panel: &mut Panel, movie: &mut dyn Movie, colors: &GameColors, tints: &[(&str, Tint)]) {
    for (path, tint) in tints {
        let Some(clip) = panel.clip().clone().part(movie, path) else { continue };
        if let Some(part) = panel.colored.parts.iter_mut().find(|part| part.clip.object() == clip.object()) {
            part.paint(movie, *tint, 1.0, colors);
        }
    }
}

/// Takes away the color of a whole panel whose parts have colors of their own. The HUD gives one to each panel.
pub(super) fn paint_only_parts(panel: &mut Panel, movie: &mut dyn Movie, colors: &GameColors) {
    if panel.colored.tint().is_some() {
        panel.colored.paint(movie, Tint::White, 1.0, colors);
        let parts = std::mem::take(&mut panel.colored.parts);
        panel.colored = Colored::new(movie, panel.clip().clone(), colors);
        panel.colored.parts = parts;
    }
}
