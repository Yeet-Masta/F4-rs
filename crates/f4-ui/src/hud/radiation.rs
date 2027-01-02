//! Radiation: what the player gets now, how one reads and hears it, and how much of what kills they have.
//!
//! [`Exposure`] finds out the values and [`RadiationMeter`] shows one of them. The others are for the meter of health and
//! for the cockpit of power armor.

mod exposure;

use f4_core::settings::settings;

pub use self::exposure::{Change, Counter, Dosage, Exposure, Situation, Source, Ticking};
use super::{
    Make, Place, Scene, Widget,
    modes::Part,
    panel::Panel,
    values::{Knows, Watch},
};
use crate::objects::Clip;

/// How much radiation the player gets now, in each second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Radiation(pub f32);

/// How much of the radiation that kills the player has, from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RadiationShare(pub f32);

/// How many things around give off radiation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RadiationSources(pub u32);

settings! {
    /// How the number for radiation comes and goes.
    pub struct Appearing {
        /// For how many milliseconds it comes.
        fade_in: u32 = Ini("uRadCounterFadeInDurationMS:Interface", 100),
        /// For how many milliseconds it goes.
        fade_out: u32 = Ini("uRadCounterFadeOutDurationMS:Interface", 250),
    }
}

/// What the number for radiation needs of the game.
pub trait Host: super::Host + Knows<Radiation> {
    /// The settings.
    fn appearing(&self) -> Appearing;
}

/// The part of the HUD that is here, for [`kind`](super::kind).
pub fn parts<E: Host>() -> [(Place, Make<E>); 1] {
    [(Place::RadiationMeter, |scene, clip| Box::new(RadiationMeter::new(scene, clip)))]
}

/// Shows how much [`Radiation`] the player gets.
#[derive(Debug)]
pub struct RadiationMeter {
    panel: Panel,
    watch: Watch<Radiation>,
    number: Option<Clip>,
    /// What one reads now.
    text: String,
}

impl RadiationMeter {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let mut panel = scene.panel(clip, Part::RadiationMeter);
        let (colors, movie) = (scene.colors, &mut *scene.reach.movie);
        let [number, word, _] =
            ["RadsNumber_tf", "RADS_tf", "RadsIcon_mc"].map(|name| panel.add_part(movie, name, &colors));
        panel.set_warning(movie, true, &colors);
        for (clip, text) in [(&word, "$RADS"), (&number, "")] {
            if let Some(clip) = clip {
                clip.show_text(movie, text);
            }
        }
        Self { panel, watch: Watch::default(), number, text: String::new() }
    }

    fn show<E: Host>(&mut self, radiation: f32, scene: &mut Scene<'_, '_, E>) {
        self.panel.fade_speed = speed(scene.reach.engine.appearing().fade_in);
        self.panel.show();
        let text = text(radiation);
        if text != self.text {
            if let Some(number) = &self.number {
                number.show_text(scene.reach.movie, &text);
            }
            self.text = text;
        }
    }
}

/// How fast something fades that needs so many milliseconds for it, in percent for each second.
fn speed(milliseconds: u32) -> f32 {
    const PERCENT_TIMES_MILLISECONDS: f32 = 100_000.0;
    PERCENT_TIMES_MILLISECONDS / milliseconds as f32
}

/// What one reads about radiation, which is positive.
fn text(radiation: f32) -> String {
    const MOST: f32 = 9999.0;
    if radiation < 1.0 { String::from("<1") } else { format!("+{:.0}", radiation.min(MOST).floor()) }
}

impl<E: Host> Widget<E> for RadiationMeter {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        match scene.news(&mut self.watch) {
            Some(Some(Radiation(radiation))) if radiation > 0.0 => self.show(radiation, scene),
            // Nothing changes until it is known that there is none.
            Some(Some(_)) | None => {}
            Some(None) => {
                self.panel.fade_speed = speed(scene.reach.engine.appearing().fade_out);
                self.panel.hide();
            }
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}

#[cfg(test)]
mod tests {
    use super::text;

    #[test]
    fn parts_of_a_point_are_cut_off() {
        assert_eq!([0.01, 0.99, 1.0, 1.99, 9999.5, 1e9].map(text), ["<1", "<1", "+1", "+1", "+9999", "+9999"]);
    }
}
