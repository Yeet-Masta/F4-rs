//! One part of the HUD in the movie, which fades in and out.

use f4_core::settings::settings;

use super::modes::{Mode, Shown};
use crate::{
    movie::Movie,
    objects::{
        Clip,
        color::{Colored, GameColors, Tint},
    },
};

settings! {
    /// How parts of the HUD come and go.
    pub struct Fading {
        /// By how many percent they get less transparent in a second.
        speed: f32 = Ini("fDefaultFadePerSecond:Interface", 1000.0),
    }
}

/// When something happens, by the clock that also runs while the game is paused.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moment {
    /// Since the program began.
    pub milliseconds: u64,
    /// How long the last frame took.
    pub seconds: f32,
    /// Whether the player is dead, and sees nothing of the HUD.
    pub player_is_dead: bool,
}

/// Whether there is something to show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Wanted {
    #[default]
    No,
    Yes,
    /// Until this time, in milliseconds.
    Until(u64),
}

/// How far a part has come and gone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Fade {
    #[default]
    Shown,
    Hidden,
    In,
    Out,
}

/// A part of the HUD in the movie. It is seen if somebody wants it, and if the player does something that it goes with.
#[derive(Clone, Debug)]
pub struct Panel {
    /// What it is in the movie, with the parts that have the same color.
    pub colored: Colored,
    /// By how many percent it gets less transparent in a second.
    pub fade_speed: f32,
    /// Whether it gets the color for warnings when it is [painted](Self::paint) next.
    pub warns: bool,
    modes: Shown<'static>,
    fits_mode: bool,
    wanted: Wanted,
    /// Whether something else needs its place, so that one does not see it.
    is_covered: bool,
    fade: Fade,
}

impl Panel {
    /// A part that nobody wants to see yet.
    pub fn new(colored: Colored, modes: Shown<'static>, fading: &Fading) -> Self {
        Self {
            colored,
            fade_speed: fading.speed,
            warns: false,
            modes,
            fits_mode: false,
            wanted: Wanted::No,
            is_covered: false,
            fade: Fade::Shown,
        }
    }

    /// What it is in the movie.
    pub fn clip(&self) -> &Clip {
        &self.colored.clip
    }

    /// Something in it, which gets the same color.
    pub fn add_part(&mut self, movie: &mut dyn Movie, path: &str, colors: &GameColors) -> Option<Clip> {
        let part = self.clip().clone().part(movie, path)?;
        self.colored.parts.push(Colored::new(movie, part.clone(), colors));
        Some(part)
    }

    /// Wants it to be seen from now on.
    pub fn show(&mut self) {
        self.wanted = Wanted::Yes;
    }

    /// Wants it to be seen for so many milliseconds.
    pub fn show_for(&mut self, milliseconds: u32, now: &Moment) {
        self.wanted = Wanted::Until(now.milliseconds + u64::from(milliseconds));
    }

    /// Wants it to go.
    pub fn hide(&mut self) {
        self.wanted = Wanted::No;
    }

    /// Wants it to be seen, or to go.
    pub fn set_shown(&mut self, is_shown: bool) {
        self.wanted = if is_shown { Wanted::Yes } else { Wanted::No };
    }

    /// Whether somebody wants it to be seen.
    pub fn is_wanted(&self, now: &Moment) -> bool {
        match self.wanted {
            Wanted::No => false,
            Wanted::Yes => true,
            Wanted::Until(end) => now.milliseconds < end,
        }
    }

    /// Lets something else have its place from now on, or gives the place back. Until then it fades out and stays away,
    /// whoever wants to see it.
    pub fn set_covered(&mut self, is_covered: bool) {
        self.is_covered = is_covered;
    }

    /// Whether it should be seen now.
    pub fn can_be_seen(&self, now: &Moment) -> bool {
        self.would_be_seen(now) && !self.is_covered
    }

    /// Whether it should be seen now, or would be if it were not [covered](Self::set_covered).
    pub fn would_be_seen(&self, now: &Moment) -> bool {
        self.is_wanted(now) && self.fits_mode && !now.player_is_dead
    }

    /// Whether nobody wants it to be seen any more, and it has faded out.
    pub fn has_gone(&self, now: &Moment) -> bool {
        self.fade == Fade::Hidden && !self.is_wanted(now)
    }

    /// The player does something else, of which the last mode counts. What does not go with that is gone at once.
    pub fn set_modes(&mut self, movie: &mut dyn Movie, open: &[Mode], now: &Moment) {
        self.fits_mode = self.modes.is_shown(open);
        let is_seen = self.can_be_seen(now);
        self.clip().place(movie, |placement| placement.set_alpha(if is_seen { 100.0 } else { 0.0 }));
        self.fade = if is_seen { Fade::Shown } else { Fade::Hidden };
    }

    /// Gives it the color for warnings or the usual one, if it has the other.
    pub fn set_warning(&mut self, movie: &mut dyn Movie, warns: bool, colors: &GameColors) {
        if self.warns != warns {
            self.warns = warns;
            self.paint(movie, colors);
        }
    }

    /// Gives it its color.
    pub fn paint(&mut self, movie: &mut dyn Movie, colors: &GameColors) {
        let tint = if self.warns { Tint::Warning } else { Tint::Hud };
        self.colored.paint(movie, tint, 1.0, colors);
    }

    /// Lets it fade a little more.
    pub fn update(&mut self, movie: &mut dyn Movie, now: &Moment) {
        let step = now.seconds * self.fade_speed;
        let fading = match self.fade {
            Fade::Shown | Fade::Hidden => None,
            Fade::In => Some((step, Fade::Shown)),
            Fade::Out => Some((-step, Fade::Hidden)),
        };
        if let Some((change, after)) = fading {
            let end = if change > 0.0 { 100.0 } else { 0.0 };
            if self.change_alpha(movie, change) == end {
                self.fade = after;
            }
        }
        self.fade = match (self.can_be_seen(now), self.fade) {
            (true, Fade::Shown) => Fade::Shown,
            (true, _) => Fade::In,
            (false, Fade::Hidden) => Fade::Hidden,
            (false, _) => Fade::Out,
        };
    }

    fn change_alpha(&self, movie: &mut dyn Movie, by: f32) -> f32 {
        let mut alpha = 0.0;
        self.clip().place(movie, |placement| alpha = placement.change_alpha(by));
        alpha
    }
}
