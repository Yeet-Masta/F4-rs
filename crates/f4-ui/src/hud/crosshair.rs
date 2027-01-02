//! The crosshair, with its spread.
//!
//! The movie has the pictures and the animations between them. It gets only the name of what to show, and how far the
//! lines are from the middle.

use f4_core::settings::settings;

use super::{
    DEGREES_IN_RADIAN, Make, Place, Scene, Widget,
    markers::Area,
    modes::Part,
    panel::Panel,
    values::{Knows, Watch},
};
use crate::{
    movie::Movie,
    objects::{
        Clip,
        color::{Colored, GameColors},
    },
};

settings! {
    /// How the crosshair looks.
    pub struct Settings {
        /// Whether the player wants to see it.
        is_shown: bool = Preferences("bCrosshairEnabled", true),
        /// How little transparent it is, in percent.
        alpha: f32 = Ini("fCrosshairAlphaPercent:Interface", 100.0),
    }
}

/// What the crosshair is for now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Aim {
    /// The weapon is not drawn.
    Holstered,
    /// A weapon to strike with is drawn.
    Melee,
    /// The player fights with their fists.
    Fists,
    /// A gun is drawn, and the player does not aim along it.
    Gun,
    /// The player aims along a gun without a scope.
    Sights,
    /// The player looks through a scope.
    Scope,
    /// The player tells a companion what to do.
    Command,
    /// There is something to use.
    Activate,
}

/// Whether using what the player looks at is a crime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IsCrime(pub bool);

/// How far shots can go astray, as half of the angle of a cone in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spread {
    /// At the least.
    pub least: f32,
    /// At the most.
    pub most: f32,
    /// Now.
    pub now: f32,
}

/// How large an angle is on the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lens {
    /// How many pixels wide the picture of the world is.
    pub picture_width: u32,
    /// How many degrees that is.
    pub field_of_view: f32,
}

impl Lens {
    /// How many pixels of the picture an angle in radians is, in the middle.
    pub fn pixels(&self, angle: f32) -> f32 {
        angle * (DEGREES_IN_RADIAN * (self.picture_width as f32 / self.field_of_view))
    }
}

/// How pixels of the screen become those of the movie.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measure {
    /// How many pixels wide the screen was when the HUD opened.
    pub screen_width: f32,
    /// What one saw of the movie then.
    pub area: Area,
}

impl Measure {
    /// How far the lines of the crosshair are from the middle, in pixels of the movie.
    pub fn radius(&self, spread: &Spread, lens: &Lens) -> f32 {
        let Area { first: [left, _], last: [right, _] } = self.area;
        let width = right - left;
        let share = 1.0 / self.screen_width;
        // If the movie is wider than the screen, `left` is not 0, and this is a little beside what one would expect.
        let in_movie = |angle: f32| (width - left) * (share * lens.pixels(angle)) + left;
        let [least, most, now] = [spread.least, spread.most, spread.now].map(in_movie);
        if now > most {
            most
        } else if now < least {
            least
        } else {
            now
        }
    }
}

/// What the crosshair needs of the game.
pub trait Host: super::Host + Knows<Aim> + Knows<IsCrime> {
    /// The settings.
    fn crosshair(&self) -> &Settings;

    /// Whether the player rides on something.
    fn is_mounted(&self) -> bool;

    /// How far shots of the player's weapon go astray, if it is one that shoots.
    fn spread(&self) -> Option<Spread>;

    /// How the camera sees the world.
    fn lens(&self) -> Lens;

    /// How many pixels wide the screen is.
    fn screen_width(&self) -> u32;

    /// The part of the HUD's movie that one sees: [`Stage::visible_frame`](crate::movie::screen::Stage::visible_frame).
    fn visible_area(&self) -> Area;
}

/// The part of the HUD that is here, for [`kind`](super::kind).
pub fn parts<E: Host>() -> [(Place, Make<E>); 1] {
    [(Place::Crosshair, |scene, clip| Box::new(Crosshair::new(scene, clip)))]
}

/// The pictures of the crosshair, by the names that the movie has for them.
mod picture {
    pub const NONE: &str = "None";
    /// Four lines, which are further apart the more shots go astray.
    pub const STANDARD: &str = "Standard";
    pub const DOT: &str = "Dot";
    pub const COMMAND: &str = "Command";
    pub const ACTIVATE: &str = "Activate";
}

impl Aim {
    /// What the movie shows for it.
    fn picture(self, is_first_person: bool, is_mounted: bool) -> &'static str {
        match self {
            Self::Holstered | Self::Melee | Self::Fists => picture::DOT,
            Self::Gun if !is_first_person && is_mounted => picture::NONE,
            Self::Gun => picture::STANDARD,
            // One sees the sights of the gun itself.
            Self::Sights if is_first_person => picture::NONE,
            Self::Sights => picture::DOT,
            Self::Scope => picture::NONE,
            Self::Command => picture::COMMAND,
            Self::Activate => picture::ACTIVATE,
        }
    }
}

/// The crosshair.
#[derive(Debug)]
pub struct Crosshair {
    panel: Panel,
    /// What has the pictures. Mods put their own things in there.
    base: Option<Clip>,
    crime: Watch<IsCrime>,
    picture: &'static str,
    /// The setting, within its limits.
    alpha: f32,
    measure: Measure,
    /// How far shots went astray when the movie was told last, in pixels.
    spread: f32,
}

impl Crosshair {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        /// What the movie begins with, in pixels.
        const FIRST_SPREAD: f32 = 10.0;

        let mut panel = scene.panel(clip, Part::Crosshair);
        let engine = &*scene.reach.engine;
        let Settings { is_shown, alpha } = *engine.crosshair();
        let (screen_width, area) = (engine.screen_width() as f32, engine.visible_area());
        panel.set_shown(is_shown);

        let movie = &mut *scene.reach.movie;
        let base = panel.clip().part(movie, "CrosshairBase_mc");
        if let Some(base) = &base {
            panel.colored.parts.push(with_parts(movie, base, &scene.colors));
        }
        let alpha = within_percent(alpha);
        let crosshair = Self {
            panel,
            base,
            crime: Watch::default(),
            picture: picture::NONE,
            alpha,
            measure: Measure { screen_width, area },
            spread: FIRST_SPREAD,
        };
        crosshair.show_alpha(movie);
        crosshair
    }

    fn show_alpha(&self, movie: &mut dyn Movie) {
        if let Some(base) = &self.base {
            base.place(movie, |placement| placement.set_alpha(self.alpha));
        }
    }

    /// Tells the movie what to show, and how far the lines are apart.
    fn request<E: Host>(&mut self, scene: &mut Scene<'_, '_, E>) {
        let engine = &*scene.reach.engine;
        let aim: Option<Aim> = engine.fact().get().copied();
        let picture = aim.map_or(self.picture, |aim| aim.picture(engine.is_first_person(), engine.is_mounted()));
        if picture != self.picture {
            self.picture = picture;
            self.tell(scene.reach.movie, "requestedState", picture);
        }

        let engine = &*scene.reach.engine;
        if self.picture == picture::STANDARD
            && let Some(spread) = engine.spread()
        {
            let lens = engine.lens();
            let now = lens.pixels(spread.now);
            if now != self.spread {
                self.spread = now;
                self.tell(scene.reach.movie, "requestedRadius", self.measure.radius(&spread, &lens));
            }
        }
    }

    fn tell(&self, movie: &mut dyn Movie, name: &str, value: impl Into<crate::movie::Value>) {
        if let Some(base) = &self.base {
            movie.set_member(base.object(), name, value.into());
        }
    }
}

impl<E: Host> Widget<E> for Crosshair {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        let Settings { is_shown, alpha } = *scene.reach.engine.crosshair();
        self.panel.set_shown(is_shown);
        if let Some(crime) = scene.news(&mut self.crime) {
            self.panel.set_warning(scene.reach.movie, crime == Some(IsCrime(true)), &scene.colors);
        }
        let alpha = within_percent(alpha);
        if alpha != self.alpha {
            self.alpha = alpha;
            self.show_alpha(scene.reach.movie);
        }
        self.panel.update(scene.reach.movie, &scene.now);
        self.request(scene);
    }
}

/// The pictures with all that the renderer draws by itself.
fn with_parts(movie: &mut dyn Movie, base: &Clip, colors: &GameColors) -> Colored {
    const LINES: [&str; 4] = ["Up", "Down", "Left", "Right"];

    let mut colored = Colored::new(movie, base.clone(), colors);
    if let Some(ticks) = base.part(movie, "CrosshairTicks_mc") {
        let lines = LINES.map(|name| ticks.part(movie, name));
        let mut ticks = Colored::new(movie, ticks, colors);
        ticks.parts = lines.into_iter().flatten().map(|line| Colored::new(movie, line, colors)).collect();
        colored.parts.push(ticks);
    }
    if let Some(clips) = base.part(movie, "CrosshairClips_mc") {
        colored.parts.push(Colored::new(movie, clips, colors));
    }
    colored
}

/// What is no number stays so, and counts as 0 for the movie.
fn within_percent(alpha: f32) -> f32 {
    alpha.clamp(0.0, 100.0)
}

#[cfg(test)]
mod tests {
    use super::Aim;

    #[test]
    fn nobody_sees_a_crosshair_in_front_of_sights() {
        let pictures =
            |aim: Aim| [(true, false), (false, false), (false, true)].map(|(eyes, rides)| aim.picture(eyes, rides));
        assert_eq!(pictures(Aim::Sights), ["None", "Dot", "Dot"]);
        assert_eq!(pictures(Aim::Gun), ["Standard", "Standard", "None"]);
        assert_eq!(pictures(Aim::Scope), ["None"; 3]);
        assert_eq!(pictures(Aim::Holstered), ["Dot"; 3]);
    }
}
