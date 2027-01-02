//! The bar that says what the buttons do.
//!
//! Each menu has a bar in its own movie, and says there what its buttons do. Most are not shown there but in a movie of
//! its own above all menus, `ButtonBarMenu`, which shows the bar of the menu on top. So a [`MenuBar`] reads the buttons
//! in the movie of its menu, and the [`ButtonBar`] makes them again in the other movie. What happens to one of them goes
//! to the other side as plain data: [`Request`]s to the bar, and clicks back.

mod bar;

use std::sync::Arc;

use f4_core::name::Name;

pub use self::bar::{ButtonBar, Host, SaveMessage, kind, opening};
use crate::{
    movie::{Calls, Movie, Object, Value},
    objects::{
        self,
        color::{Colored, Tint},
        hook::Hook,
    },
};

/// What one button does, as the class `Shared.AS3.BSButtonHintData` of the movies has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Button {
    /// What changes while the menu is open.
    pub state: State,
    /// The pictures for the button.
    pub icons: Icons,
    /// The pictures for a second button that the same text is for, if there is one.
    pub second_icons: Option<Icons>,
    /// On which side of the bar it is. The movie knows what the numbers mean.
    pub justification: u32,
    /// The class of something that moves and is shown in place of the picture, or nothing.
    pub animation: Arc<str>,
}

/// The pictures for a button, by what somebody plays with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Icons {
    /// The key.
    pub key: Arc<str>,
    /// The button of a gamepad by Sony.
    pub play_station: Arc<str>,
    /// The button of a gamepad by Microsoft.
    pub xbox: Arc<str>,
}

/// What can change about a [`Button`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// What the button does.
    pub text: Arc<str>,
    /// Whether it does nothing now.
    pub is_disabled: bool,
    /// Whether the second button does nothing now.
    pub is_second_disabled: bool,
    /// Whether it is shown.
    pub is_visible: bool,
    /// Whether it blinks.
    pub is_flashing: bool,
}

/// What a menu wants from the bar above all menus.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Show these buttons, and no others.
    Show {
        /// The menu that they belong to.
        menu: Name,
        /// The color of the menu's own bar.
        tint: Option<Tint>,
        /// The buttons, from the left.
        buttons: Vec<Button>,
    },
    /// Something about a button is different.
    Change {
        /// The menu that it belongs to.
        menu: Name,
        /// Which one of its buttons.
        index: usize,
        /// How it is now.
        state: State,
    },
    /// Show no buttons, if those of this menu are shown.
    Hide {
        /// The menu.
        menu: Name,
    },
}

impl State {
    /// Reads it from a button of a movie.
    pub fn read(movie: &mut dyn Movie, button: &Object) -> Self {
        let text = movie.member(button, "ButtonText").text();
        let mut is = |name| movie.member(button, name).is_true();
        Self {
            text,
            is_disabled: is("ButtonDisabled"),
            is_second_disabled: is("SecondaryButtonDisabled"),
            is_visible: is("ButtonVisible"),
            is_flashing: is("ButtonFlashing"),
        }
    }

    /// Gives it to a button of a movie, which redraws itself.
    pub fn write(&self, movie: &mut dyn Movie, button: &Object) {
        movie.set_member(button, "ButtonText", Arc::clone(&self.text).into());
        for (name, is) in [
            ("ButtonDisabled", self.is_disabled),
            ("SecondaryButtonDisabled", self.is_second_disabled),
            ("ButtonVisible", self.is_visible),
            ("ButtonFlashing", self.is_flashing),
        ] {
            movie.set_member(button, name, is.into());
        }
    }
}

impl Icons {
    fn read(movie: &mut dyn Movie, button: &Object, [key, play_station, xbox]: [&str; 3]) -> Self {
        let mut text = |name| movie.member(button, name).text();
        Self { key: text(key), play_station: text(play_station), xbox: text(xbox) }
    }

    fn to_values(&self) -> [Value; 3] {
        [&self.key, &self.play_station, &self.xbox].map(|name| Arc::clone(name).into())
    }

    /// Gives a button of a movie other pictures, as when the player has changed the keys.
    pub fn write(&self, movie: &mut dyn Movie, button: &Object, game: &mut dyn Calls) {
        movie.invoke(button, "SetButtons", &self.to_values(), game);
    }
}

impl Button {
    /// Reads a button of a movie.
    pub fn read(movie: &mut dyn Movie, button: &Object) -> Self {
        let has_second = movie.member(button, "hasSecondaryButton").is_true();
        let second_names = ["SecondaryPCKey", "SecondaryPSNButton", "SecondaryXenonButton"];
        Self {
            state: State::read(movie, button),
            icons: Icons::read(movie, button, ["PCKey", "PSNButton", "XenonButton"]),
            second_icons: has_second.then(|| Icons::read(movie, button, second_names)),
            justification: movie.member(button, "Justification").unsigned(),
            animation: movie.member(button, "DynamicMovieClipName").text(),
        }
    }

    /// Makes the button in a movie. Gives nothing if the movie does not have the class.
    pub fn create(&self, movie: &mut dyn Movie, game: &mut dyn Calls) -> Option<Object> {
        let [key, play_station, xbox] = self.icons.to_values();
        let text = Arc::clone(&self.state.text).into();
        let arguments = [text, key, play_station, xbox, self.justification.into(), Value::Undefined];
        let button = movie.construct("Shared.AS3.BSButtonHintData", &arguments).object()?.clone();
        if let Some(icons) = &self.second_icons {
            movie.invoke(&button, "SetSecondaryButtons", &icons.to_values(), game);
            movie.set_member(&button, "SecondaryButtonDisabled", self.state.is_second_disabled.into());
        }
        if !self.animation.is_empty() {
            movie.set_member(&button, "DynamicMovieClipName", Arc::clone(&self.animation).into());
        }
        for (name, is) in [
            ("ButtonDisabled", self.state.is_disabled),
            ("ButtonVisible", self.state.is_visible),
            ("ButtonFlashing", self.state.is_flashing),
        ] {
            movie.set_member(&button, name, is.into());
        }
        Some(button)
    }
}

/// The function that stands for `SetButtonHintData` of a bar in the movie of a menu.
const SET_BUTTONS: &str = "ButtonBar.set";
/// The functions by which a menu's movie says that one of its buttons is different. The number of the button follows.
const CHANGED: &str = "ButtonBar.changed.";

/// The bar in the movie of a menu.
///
/// If the movie wants it with `bRedirectToButtonBarMenu`, the bar above all menus shows its buttons. Otherwise the movie
/// does so itself, and nothing here does anything.
#[derive(Debug)]
pub struct MenuBar {
    /// The bar itself.
    pub colored: Colored,
    menu: Name,
    /// The function of the movie that we answer, if the bar is shown elsewhere.
    redirection: Option<Hook>,
    is_on_top: bool,
    /// What the movie last gave to `SetButtonHintData`.
    list: Value,
    /// The buttons of the bar above all menus, with the function by which each says that it is different.
    shown: Vec<(Object, Hook)>,
}

/// Keeps what the movie says about its buttons while the bar is taken over. Everything else is for the game.
struct FirstButtons<'a> {
    list: Value,
    game: &'a mut dyn Calls,
}

impl Calls for FirstButtons<'_> {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        if function != SET_BUTTONS {
            return self.game.call(movie, function, arguments);
        }
        self.list = arguments.first().cloned().unwrap_or_default();
        Value::Undefined
    }
}

impl MenuBar {
    /// Takes over the bar of a menu. Movies that have said already what their buttons do say it again now.
    pub fn new(movie: &mut dyn Movie, colored: Colored, menu: Name, game: &mut dyn Calls) -> Self {
        let bar = colored.clip.object().clone();
        let is_redirected = movie.member(&bar, "bRedirectToButtonBarMenu").is_true();
        let mut first = FirstButtons { list: Value::Undefined, game };
        let redirection = is_redirected.then(|| {
            let hook = Hook::install(movie, &bar, "SetButtonHintData", SET_BUTTONS);
            movie.invoke(&bar, "onAcquiredByNativeCode", &[], &mut first);
            hook
        });
        Self { colored, menu, redirection, is_on_top: false, list: first.list, shown: Vec::new() }
    }

    /// Says whether the menu is the one on top, whose buttons are shown.
    pub fn set_on_top(&mut self, movie: &mut dyn Movie, is_on_top: bool) -> Option<Request> {
        self.is_on_top = is_on_top;
        self.redirection.is_some().then(|| self.request(movie))
    }

    /// Answers a function that the movie calls, if it is one of this bar, with what the bar above all menus is to do.
    pub fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Option<Request> {
        if function == SET_BUTTONS {
            self.list = arguments.first().cloned().unwrap_or_default();
            return Some(self.request(movie));
        }
        let index = function.strip_prefix(CHANGED)?.parse().ok()?;
        let (button, _) = self.shown.get(index)?;
        Some(Request::Change { menu: self.menu, index, state: State::read(movie, button) })
    }

    /// Tells the movie that one of its buttons was clicked in the bar above all menus.
    pub fn click(&self, movie: &mut dyn Movie, index: usize, game: &mut dyn Calls) {
        if let Some((button, _)) = self.shown.get(index) {
            movie.invoke(button, "onTextClick", &[], game);
        }
    }

    /// Gives the movie its functions back, before the menu closes.
    pub fn release(mut self, movie: &mut dyn Movie) -> Request {
        self.forget_buttons(movie);
        if let Some(redirection) = self.redirection.take() {
            redirection.remove(movie);
        }
        Request::Hide { menu: self.menu }
    }

    fn request(&mut self, movie: &mut dyn Movie) -> Request {
        self.forget_buttons(movie);
        let menu = self.menu;
        if !self.is_on_top {
            return Request::Hide { menu };
        }
        let list = self.list.object().cloned();
        let items = list.map_or_else(Vec::new, |list| objects::items(movie, &list));
        let mut buttons = Vec::with_capacity(items.len());
        for item in items {
            let Value::Object(button) = item else { continue };
            buttons.push(Button::read(movie, &button));
            let function = format!("{CHANGED}{}", self.shown.len());
            let hook = Hook::install(movie, &button, "onAnnounceDataChange", &function);
            self.shown.push((button, hook));
        }
        Request::Show { menu, tint: self.colored.tint().map(|paint| paint.tint), buttons }
    }

    fn forget_buttons(&mut self, movie: &mut dyn Movie) {
        for (_, hook) in self.shown.drain(..) {
            hook.remove(movie);
        }
    }
}
