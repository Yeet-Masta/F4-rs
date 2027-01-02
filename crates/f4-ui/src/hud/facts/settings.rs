//! The settings of everything that the HUD shows.

use f4_core::settings::{self, Source, Value};

use super::Facts;
use crate::hud::{
    self, ammo, colors, compass, crosshair, effects, indicators, meters, notifications, panel, power_armor,
    quick_container, radiation, subtitles, widgets,
};

/// The settings of the HUD and of who finds out what it shows.
///
/// `Default` has the numbers of the game without any file. Its texts are empty, and come from the game's settings with the
/// names that are beside them.
#[derive(Clone, Debug)]
pub struct Settings {
    /// Those of the HUD itself and of its small parts.
    pub hud: hud::Settings,
    /// The colors of all menus.
    pub palette: colors::Palette,
    /// The meters.
    pub meters: meters::Settings,
    /// How the number for radiation comes and goes.
    pub appearing: radiation::Appearing,
    /// How long radiation counts.
    pub dosage: radiation::Dosage,
    /// `sRadSoundTierThresholds`: when the counter ticks faster.
    pub ticking: radiation::Ticking,
    /// How long one sees ammunition.
    pub ammunition: ammo::Showing,
    /// Which effects have a picture.
    pub effects: effects::Choice,
    /// The colors of these pictures.
    pub effect_colors: effects::Colors,
    /// The compass and what floats.
    pub compass: compass::Settings,
    /// What is on the compass.
    pub nearby: compass::Showing,
    /// The crosshair.
    pub crosshair: crosshair::Settings,
    /// The small list of a container.
    pub list: quick_container::Settings,
    /// What the instruments of power armor measure against.
    pub scales: power_armor::Scales,
    /// Which hits and explosives are shown.
    pub warning: indicators::Warning,
    /// Whose health is shown.
    pub choosing: meters::target::Choosing,
    /// Which subtitles the player reads.
    pub reading: subtitles::Reading,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hud: hud::Settings {
                fading: panel::Fading::default(),
                naming: widgets::Naming::default(),
                recovering: widgets::Recovering::default(),
                pointing: widgets::Pointing::default(),
                no_power: "".into(),
            },
            palette: colors::Palette::default(),
            meters: meters::Settings {
                staying: hud::meter::Staying::default(),
                tuning: meters::Tuning::default(),
                too_tired: "".into(),
                experience: "".into(),
                level_up: "".into(),
            },
            appearing: radiation::Appearing::default(),
            dosage: radiation::Dosage::default(),
            ticking: radiation::Ticking::default(),
            ammunition: ammo::Showing::default(),
            effects: effects::Choice::default(),
            effect_colors: effects::Colors::default(),
            compass: compass::Settings::default(),
            nearby: compass::Showing::default(),
            crosshair: crosshair::Settings::default(),
            list: quick_container::Settings::default(),
            scales: power_armor::Scales::default(),
            warning: indicators::Warning::default(),
            choosing: meters::target::Choosing::default(),
            reading: subtitles::Reading::default(),
        }
    }
}

impl Facts {
    /// Shows `visit` every number among the settings of the HUD, as `Settings::visit` of `f4_core` does for one group. A few
    /// names come twice, as two parts read them.
    pub fn visit_settings(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>)) {
        macro_rules! visit_all {
            ($($group:expr),* $(,)?) => {$(settings::Settings::visit(&mut $group, visit);)*};
        }
        let Settings { hud, meters, compass, .. } = &mut self.settings;
        visit_all!(hud.fading, hud.naming, hud.recovering, hud.pointing, meters.staying, meters.tuning);
        visit_all!(compass.strip, compass.markers, compass.floating);
        let Settings { palette, appearing, dosage, ammunition, effects, effect_colors, .. } = &mut self.settings;
        visit_all!(*palette, *appearing, *dosage, *ammunition, *effects, *effect_colors);
        let Settings { nearby, crosshair, list, scales, warning, choosing, reading, .. } = &mut self.settings;
        visit_all!(*nearby, *crosshair, *list, *scales, *warning, *choosing, *reading);
        let notifications::Settings { messages, timing, pauses, counting, perks, subtitles } = &mut self.told.settings;
        visit_all!(*messages, *timing, *pauses, *counting, *perks, *subtitles);
    }
}

#[cfg(test)]
mod tests {
    use f4_core::settings::Value;

    use super::Facts;

    #[test]
    fn a_file_reaches_the_settings_of_every_part() {
        let mut facts = Facts::default();
        let mut count = 0;
        facts.visit_settings(&mut |_, name, value| {
            count += 1;
            match (name, value) {
                ("fLethalRads", Value::Float(rads)) => *rads = 500.0,
                ("uHUDMessageThrottleTimeMS:Interface", Value::Unsigned(pause)) => *pause = 7,
                ("fQuestFadePerSecond:Interface", Value::Float(speed)) => *speed = 1.0,
                _ => {}
            }
        });
        assert!(count > 100, "{count}");
        assert_eq!(facts.settings.scales.lethal_radiation, 500.0);
        assert_eq!(facts.told.settings.messages.pause, 7);
        // Two parts read this one.
        assert_eq!((facts.settings.meters.tuning.quest_fade_speed, facts.told.settings.timing.fade_speed), (1.0, 1.0));
    }
}
