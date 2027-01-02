//! What one looks at: its name, and what the keys would do with it.
//!
//! - [`sight`] is what the player looks at, as plain data.
//! - [`rules`] makes a [`Prompt`] of that, and says what the crosshair is for and whether using the thing is a crime.
//! - [`command`] has the words for what a companion would do.
//! - [`Finder`] keeps the answers for the HUD, and takes the two buttons that perks add.
//!
//! The [`Rollover`] is the part of the movie. Mods replace it, so the names of what it has and does are those of the game.

pub mod command;
mod finder;
pub mod rules;
pub mod sight;

use std::sync::Arc;

use f4_core::name::Name;

pub use self::{
    finder::{Finder, InReach, Told},
    rules::Prompt,
};
use super::{
    Make, Place, Scene, Widget,
    crosshair::IsCrime,
    modes::Part,
    panel::Panel,
    values::{Knows, Watch},
};
use crate::{
    buttons::Icons,
    movie::{Movie, Object},
    objects::Clip,
};

/// The button that uses things, and the one that does a second thing with them.
pub(super) const ACTIVATE: &str = "Activate";
pub(super) const READY_WEAPON: &str = "ReadyWeapon";

/// The player has changed which button does what.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Remapped;

/// What the prompts of the HUD need of the game.
pub trait Host: super::Host + Knows<Remapped> {
    /// The pictures of the buttons for an action. A gamepad has the same name for both makers: see
    /// [`ButtonNames`](crate::hints::ButtonNames).
    fn icons(&self, action: Name) -> Icons;
}

/// The part for what one looks at, with its place.
pub fn parts<E: Host + Knows<Prompt> + Knows<IsCrime>>() -> [(Place, Make<E>); 1] {
    [(Place::Rollover, |scene, clip| Box::new(Rollover::new(scene, clip)))]
}

/// One of the buttons in a prompt, a `BSButtonHintData` of the movie.
#[derive(Clone, Debug)]
pub(super) struct PromptButton(Option<Object>);

impl PromptButton {
    /// The one that a part of the HUD has under this name.
    pub fn of(movie: &mut dyn Movie, part: &Clip, name: &str) -> Self {
        Self(movie.member(part.object(), name).object().cloned())
    }

    /// Says whether it is shown.
    pub fn set_shown(&self, movie: &mut dyn Movie, is_shown: bool) {
        self.set(movie, "ButtonVisible", is_shown);
    }

    /// Shows it with a text, and whether it works now.
    pub fn show(&self, movie: &mut dyn Movie, text: &str, works: bool) {
        self.set_shown(movie, true);
        self.set_text(movie, text);
        self.set(movie, "ButtonDisabled", !works);
    }

    /// Changes what it says.
    pub fn set_text(&self, movie: &mut dyn Movie, text: &str) {
        if let Self(Some(button)) = self {
            movie.set_member(button, "ButtonText", text.into());
        }
    }

    /// Says whether it works now.
    pub fn set_working(&self, movie: &mut dyn Movie, works: bool) {
        self.set(movie, "ButtonDisabled", !works);
    }

    /// Gives it the pictures for an action.
    pub fn set_action<E: Host>(&self, scene: &mut Scene<'_, '_, E>, action: &str) {
        let icons = scene.reach.engine.icons(Name::new(action));
        if let Self(Some(button)) = self {
            scene.with_movie(|movie, game| icons.write(movie, button, game));
        }
    }

    fn set(&self, movie: &mut dyn Movie, name: &str, is: bool) {
        if let Self(Some(button)) = self {
            movie.set_member(button, name, is.into());
        }
    }
}

/// The part of the HUD that says what one looks at.
#[derive(Debug)]
pub struct Rollover {
    panel: Panel,
    name: Option<Clip>,
    legendary: Option<Clip>,
    tagged: Option<Clip>,
    first: PromptButton,
    second: PromptButton,
    prompt: Watch<Prompt>,
    is_crime: Watch<IsCrime>,
    remapped: Watch<Remapped>,
}

impl Rollover {
    /// Takes over the part of the movie. It shows nothing yet.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        /// What the second button does is different for each thing, but the movie has it only for tapes.
        const SECOND: &str = "PlayHolotapeButton";

        let mut panel = scene.panel(clip, Part::ActivatePrompt);
        let colors = scene.colors;
        let movie = &mut *scene.reach.movie;
        let name = panel.add_part(movie, "RolloverName_tf", &colors);
        panel.add_part(movie, "ButtonHintBar_mc", &colors);
        let [legendary, tagged] =
            ["LegendaryIcon_mc", "TaggedForSearchIcon_mc"].map(|name| panel.clip().part(movie, name));
        let [first, second] = ["ActivateButton", SECOND].map(|name| PromptButton::of(movie, panel.clip(), name));
        let rollover = Self {
            panel,
            name,
            legendary,
            tagged,
            first,
            second,
            prompt: Watch::default(),
            is_crime: Watch::default(),
            remapped: Watch::default(),
        };
        rollover.hide_parts(movie);
        rollover.set_icons(scene);
        rollover
    }

    fn hide_parts(&self, movie: &mut dyn Movie) {
        set_visible(movie, self.name.as_ref(), false);
        self.first.set_shown(movie, false);
        self.second.set_shown(movie, false);
    }

    fn set_icons<E: Host>(&self, scene: &mut Scene<'_, '_, E>) {
        self.first.set_action(scene, ACTIVATE);
        self.second.set_action(scene, READY_WEAPON);
    }

    fn show<E: Host>(&mut self, prompt: &Prompt, scene: &mut Scene<'_, '_, E>) {
        /// The text for tapes, which the movie translates.
        const PLAY: &str = "$PLAY";

        self.panel.show();
        let movie = &mut *scene.reach.movie;
        if prompt.button.is_empty() {
            self.first.set_shown(movie, false);
        } else {
            self.first.show(movie, &prompt.button, prompt.is_enabled);
        }
        set_visible(movie, self.name.as_ref(), !prompt.name.is_empty());
        if let Some(name) = self.name.as_ref().filter(|_| !prompt.name.is_empty()) {
            let (is_html, is_upper_case) = (false, true);
            let arguments = [prompt.name.as_str().into(), is_html.into(), is_upper_case.into()];
            scene.with_movie(|movie, game| movie.invoke(name.object(), "SetText", &arguments, game));
        }
        let movie = &mut *scene.reach.movie;
        if !prompt.second_button.is_empty() {
            self.second.show(movie, &prompt.second_button, prompt.is_second_enabled);
        } else if prompt.is_holotape {
            self.second.show(movie, PLAY, prompt.is_enabled);
        } else {
            self.second.set_shown(movie, false);
        }
        set_visible(movie, self.legendary.as_ref(), prompt.is_legendary);
        set_visible(movie, self.tagged.as_ref(), prompt.is_tagged);
        let part = self.panel.clip().object().clone();
        scene.with_movie(|movie, game| movie.invoke(&part, "AdjustRolloverPositions", &[], game));
    }
}

/// Switches a part on or off, if the movie has it.
fn set_visible(movie: &mut dyn Movie, part: Option<&Clip>, is_visible: bool) {
    if let Some(part) = part {
        part.place(movie, |placement| placement.is_visible = is_visible);
    }
}

impl<E: Host + Knows<Prompt> + Knows<IsCrime>> Widget<E> for Rollover {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        match scene.news(&mut self.prompt) {
            Some(Some(prompt)) => self.show(&prompt, scene),
            Some(None) => {
                self.hide_parts(scene.reach.movie);
                self.panel.hide();
            }
            None => {}
        }
        if let Some(Some(IsCrime(is_crime))) = scene.news(&mut self.is_crime) {
            self.panel.set_warning(scene.reach.movie, is_crime, &scene.colors);
        }
        if scene.news(&mut self.remapped).is_some() {
            self.set_icons(scene);
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}

/// A text, or nothing if it is empty.
fn filled(text: &str) -> Option<&str> {
    Some(text).filter(|text| !text.is_empty())
}

/// A text of a setting.
pub(super) type Text = Arc<str>;
