//! Bars that are filled by some percent, such as the player's health.

use std::sync::Arc;

use f4_core::{name::Name, settings::settings};
use f4_forms::FormId;

use super::{
    message::{MeterKind, Order},
    panel::{Moment, Panel},
};
use crate::{
    movie::{Calls, Movie, Object},
    objects::{Clip, color::GameColors},
};

settings! {
    /// For how long one sees a meter after a change.
    pub struct Staying {
        /// In milliseconds.
        usually: i32 = Game("iHUDElementDisplayTime", 5000),
        /// The same for a few that are shown more often.
        shorter: i32 = Game("iHUDElementDisplayTimeShort", 2500),
    }
}

/// How much is left of something, in percent of what there would be without damage. `damage` is not positive.
///
/// If there is nothing that could be left, all of it is.
pub fn percent_left(value: f32, damage: f32) -> f32 {
    const ALMOST_NOTHING: f32 = 1e-4;
    let whole = value - damage;
    if whole > ALMOST_NOTHING { value.max(0.0) / whole * 100.0 } else { 100.0 }
}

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

/// A bar with a text and brackets around it.
#[derive(Clone, Debug)]
pub struct Bar {
    /// The whole of it.
    pub panel: Panel,
    text: Option<Clip>,
    /// What is filled.
    fill: Option<Clip>,
    /// A second bar behind it, which only some have.
    second: Option<Clip>,
    label: Option<Arc<str>>,
}

impl Bar {
    /// Finds the parts of a bar.
    pub fn new(movie: &mut dyn Movie, mut panel: Panel, colors: &GameColors) -> Self {
        let [text, fill, _, second] = ["DisplayText_tf", "MeterBar_mc", "Bracket_mc", "Optional_mc"]
            .map(|name| panel.add_part(movie, name, colors));
        Self { panel, text, fill, second, label: None }
    }

    /// Fills it by so many percent.
    pub fn fill(&self, movie: &mut dyn Movie, percent: f32) {
        fill(movie, self.fill.as_ref(), percent);
    }

    /// Fills the second bar by so many percent, if there is one.
    pub fn fill_second(&self, movie: &mut dyn Movie, percent: f32) {
        fill(movie, self.second.as_ref(), percent);
    }

    /// Writes a text beside it, if that is another one than before.
    pub fn set_label(&mut self, movie: &mut dyn Movie, label: &str, is_upper_case: bool, game: &mut dyn Calls) {
        if self.label.as_deref() == Some(label) {
            return;
        }
        self.label = Some(label.into());
        if let Some(text) = &self.text {
            let is_html = false;
            movie.invoke(text.object(), "SetText", &[label.into(), is_html.into(), is_upper_case.into()], game);
        }
    }

    /// Lets the bar blink, or stops that.
    pub fn set_flashing(&self, movie: &mut dyn Movie, is_flashing: bool, game: &mut dyn Calls) {
        let Some(bar) = &self.fill else { return };
        if is_flashing {
            bar.play_from(movie, "Flashing", game);
        } else {
            bar.stop_at(movie, 1_u32, game);
        }
    }
}

fn fill(movie: &mut dyn Movie, bar: Option<&Clip>, percent: f32) {
    if let Some(bar) = bar {
        movie.set_member(bar.object(), "Percent", (percent * 0.01).into());
    }
}

/// A bar that is shown for a while when it changes.
#[derive(Clone, Debug)]
pub struct Meter {
    /// The bar.
    pub bar: Bar,
    /// For how many milliseconds one sees it after a change.
    pub stays: u32,
    /// What others call it.
    kind: MeterKind,
    percent: f32,
    /// Whether it stays on the screen without a change.
    is_kept: bool,
}

impl Meter {
    /// A meter that is full.
    pub fn new(bar: Bar, kind: MeterKind, staying: &Staying) -> Self {
        Self { bar, stays: staying.usually.cast_unsigned(), kind, percent: 100.0, is_kept: false }
    }

    /// Shows a new percentage.
    pub fn set_percent(&mut self, movie: &mut dyn Movie, percent: f32, now: &Moment) {
        if percent != self.percent || self.is_kept {
            self.show_percent(movie, percent, now);
        }
    }

    /// Shows a percentage, also if it is the same as before.
    pub fn show_percent(&mut self, movie: &mut dyn Movie, percent: f32, now: &Moment) {
        self.percent = percent;
        self.bar.fill(movie, percent);
        self.bar.panel.show_for(self.stays, now);
    }

    /// Takes an order, and says whether it was for this meter alone.
    pub fn take(&mut self, order: &Order) -> bool {
        match order {
            Order::KeepMeter { meter, is_kept } if *meter == self.kind => {
                self.is_kept = *is_kept;
                true
            }
            Order::KeepMeter { .. }
            | Order::SetMode { .. }
            | Order::FlashMeter(_)
            | Order::RefreshMeters
            | Order::ShowHit
            | Order::ShowLocation(_) => false,
        }
    }

    /// Shows how it is now, and lets it fade.
    pub fn update(&mut self, movie: &mut dyn Movie, percent: f32, now: &Moment) {
        self.set_percent(movie, percent, now);
        self.bar.panel.update(movie, now);
    }
}

/// The sounds of a bar that blinks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FlashSounds {
    /// When it begins.
    pub start: Option<Name>,
    /// Each time that it is bright.
    pub bright: Option<Name>,
    /// Each time that it is dark.
    pub dark: Option<Name>,
}

/// The meter of an actor value. It blinks if the player wants to do something for which there is not enough.
#[derive(Clone, Debug)]
pub struct ValueMeter {
    /// The meter.
    pub meter: Meter,
    /// What one hears when it blinks.
    pub sounds: FlashSounds,
    value: FormId,
    blinking: Option<Clip>,
    is_flashing: bool,
}

/// What the movie calls while a bar blinks.
const BRIGHT: &str = "onBarFlashedBright";
const DARK: &str = "onBarFlashedDark";
const DONE: &str = "onBarFlashingDone";

impl ValueMeter {
    /// A meter for an actor value. `name_of` says which name the HUD knows a function of this part by.
    pub fn new(movie: &mut dyn Movie, meter: Meter, value: FormId, name_of: impl Fn(&str) -> String) -> Self {
        let blinking = meter.bar.fill.clone().and_then(|fill| fill.part(movie, "MeterBarInternal_mc"));
        if let Some(bar) = &blinking {
            for function in [DARK, BRIGHT, DONE] {
                add_function(movie, bar.object(), function, &name_of);
            }
        }
        Self { meter, sounds: FlashSounds::default(), value, blinking, is_flashing: false }
    }

    /// Takes an order, and says whether it was for this meter alone. `percent` is how it is now.
    ///
    /// The answer has the sound that is heard now.
    pub fn take(
        &mut self,
        movie: &mut dyn Movie,
        order: &Order,
        percent: f32,
        now: &Moment,
        game: &mut dyn Calls,
    ) -> Taken {
        match order {
            Order::FlashMeter(value) if *value == self.value => {
                Taken { is_taken: true, sound: self.flash(movie, now, game) }
            }
            Order::RefreshMeters => {
                self.meter.show_percent(movie, percent, now);
                Taken::default()
            }
            Order::FlashMeter(_)
            | Order::KeepMeter { .. }
            | Order::SetMode { .. }
            | Order::ShowHit
            | Order::ShowLocation(_) => Taken { is_taken: self.meter.take(order), sound: None },
        }
    }

    /// Lets it blink, and gives the sound for it.
    pub fn flash(&mut self, movie: &mut dyn Movie, now: &Moment, game: &mut dyn Calls) -> Option<Name> {
        let sound = self.sounds.start.filter(|_| self.meter.bar.panel.can_be_seen(now));
        if !self.is_flashing
            && let Some(bar) = &self.blinking
        {
            bar.play_from(movie, "Start", game);
        }
        self.is_flashing = true;
        sound
    }

    /// Takes a call of the movie, and gives the sound for it.
    pub fn call(&mut self, function: &str, now: &Moment) -> Option<Name> {
        let sound = match function {
            BRIGHT => self.sounds.bright,
            DARK => self.sounds.dark,
            DONE => {
                self.is_flashing = false;
                None
            }
            _ => None,
        };
        sound.filter(|_| self.meter.bar.panel.can_be_seen(now))
    }
}

/// What became of an order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Taken {
    /// Whether nobody else needs it.
    pub is_taken: bool,
    /// What is heard.
    pub sound: Option<Name>,
}

/// Gives something in the movie a function that the game answers. The HUD learns by what `name_of` gives which one it is.
pub(super) fn add_function(movie: &mut dyn Movie, object: &Object, function: &str, name_of: impl Fn(&str) -> String) {
    let ours = movie.create_function(&name_of(function));
    movie.set_member(object, function, ours);
}

#[cfg(test)]
mod tests {
    use super::percent_left;

    #[test]
    fn damage_is_what_is_missing() {
        assert_eq!(percent_left(75.0, -25.0), 75.0);
        assert_eq!(percent_left(-5.0, -105.0), 0.0);
        assert_eq!(percent_left(0.0, 0.0), 100.0);
    }
}
