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
    experience::ExperienceMeter,
    fatigue::{FatigueWarning, TooTired},
    health::HealthMeter,
};
use super::{
    Make, Place, Scene,
    meter::{Amount, Staying},
    notifications::Counted,
    panel::Panel,
    radiation::RadiationShare,
    subtitles::WideSubtitle,
    values::Knows,
};
use crate::{
    movie::Movie,
    objects::color::{GameColors, Tint},
};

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
    + Knows<WideSubtitle>
    + Knows<RadiationShare>
    + Knows<MeleeReleased>
    + Knows<ActionPointCosts>
    + Knows<EnemyHealth>
    + Knows<Counted>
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

/// Lets a part make room for wide subtitles.
fn make_room<E: Host>(panel: &mut Panel, scene: &Scene<'_, '_, E>) {
    let is_wide: Option<&WideSubtitle> = scene.reach.engine.fact().get();
    panel.set_covered(is_wide == Some(&WideSubtitle(true)));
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
