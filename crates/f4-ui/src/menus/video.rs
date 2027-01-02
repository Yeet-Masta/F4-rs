//! Videos that fill the screen.
//!
//! [`VideoMenu`] is the menu `PlayBinkMenu`. It asks [`Host::play_video`] to show a video, and lets the player skip it. If
//! nobody can show one, the menu closes again as if the video were over.

use std::time::Duration;

use f4_core::settings::settings;
use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind, Payload};

use super::{
    fader,
    lock::Bar,
    message_parts::{Parcels, message},
};
use crate::{
    menu::{Action, Depth, Display, Features, Menu, MenuKind, Reach, Reaction, Surface},
    movie::{Object, Value},
    names::{GameMenu, Named, Word},
};

/// The action that skips a video, after any other key.
const SKIP: &str = "YButton";
/// The path to what the menu is in the movie.
const ROOT: &str = "root1.Menu_mc";

settings! {
    /// How videos are skipped.
    pub struct Settings {
        /// For how many milliseconds the menu waits for the second press of a key, after the first one.
        skip_window: u32 = Ini("uPlayBinkMenuSkipWindow:Interface", 3000),
    }
}

/// What the menu needs from the rest of the game.
pub trait Host: fader::Host {
    /// The settings.
    fn settings(&self) -> Settings;

    /// The videos that were sent and did not arrive yet.
    fn videos(&mut self) -> &mut Parcels<Video>;

    /// Begins a video, with the voices of the player's language. See [`Video::can_player_end_it`] for `is_skippable`.
    /// Who cannot do it does nothing, and the menu closes.
    fn play_video(&mut self, file: &str, is_skippable: bool);

    /// Ends the video.
    fn stop_video(&mut self);

    /// Whether a video runs.
    fn is_video_running(&self) -> bool;

    /// Silences the sounds of the game, or lets them go on.
    fn pause_sounds(&mut self, is_paused: bool);

    /// The same for music.
    fn pause_music(&mut self, is_paused: bool);
}

/// A video.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Video {
    /// The name of its file in the folder `Video`.
    pub file: Box<str>,
    /// Whether the player can skip it.
    pub can_be_skipped: bool,
    /// Whether whoever plays the video may end it, too. What the original's player of videos makes of this was not looked
    /// at.
    pub can_player_end_it: bool,
    /// Whether the sounds of the game are silent meanwhile.
    pub pauses_sounds: bool,
    /// The same for music.
    pub pauses_music: bool,
    /// Whether the screen is white when it is over.
    pub ends_white: bool,
}

/// Shows a video.
pub fn play(video: Video, host: &mut impl Host) {
    let message = host.videos().wrap(GameMenu::PlayBink.name(), MessageKind::Show, video);
    host.send(message);
}

/// The game's half of `PlayBinkMenu`.
///
/// A message of the kind [`MessageKind::Custom`] with a number says which button was clicked in the bar above all menus.
#[derive(Debug, Default)]
pub struct VideoMenu {
    /// The menu in the movie.
    root: Option<Object>,
    bar: Bar,
    /// What is shown, until it is over.
    video: Option<Video>,
    /// How long ago a key was pressed for the first time, which offers to skip the video.
    pressed: Option<Duration>,
    /// Whether the menu has asked to be closed.
    is_over: bool,
}

/// How the menu is registered.
pub fn kind<E: Host>() -> MenuKind<E> {
    const FUNCTIONS: [&str; 0] = [];
    let features = Features::PAUSES
        | Features::NAVIGATES
        | Features::BLOCKS_PAUSE_MENU
        | Features::HIDES_OTHERS
        | Features::HAS_BUTTONS;
    let menu = GameMenu::PlayBink.text();
    let mut kind = MenuKind::new(menu, ROOT, Depth::Standard, features, FUNCTIONS, |_| Box::new(VideoMenu::default()));
    kind.behavior.keys = Some(Context::Video);
    kind.behavior.surface = Surface::Model(Word::FlatScreenModel.name());
    kind
}

impl VideoMenu {
    fn open<E: Host>(&mut self, payload: &Payload, reach: &mut Reach<'_, E>) -> Reaction {
        let Some(video) = reach.engine.videos().unwrap(payload) else { return Reaction::Refused };
        self.root = reach.movie.variable(ROOT).object().cloned();
        if let Some(root) = self.root.clone() {
            self.bar = Bar::open(GameMenu::PlayBink.text(), &root, self, reach);
        }
        if video.pauses_sounds {
            reach.engine.pause_sounds(true);
        }
        if video.pauses_music {
            reach.engine.pause_music(true);
        }
        reach.engine.play_video(&video.file, video.can_player_end_it);
        self.video = Some(video);
        Reaction::Handled
    }

    /// The video is over.
    fn end(&self, host: &mut impl Host) {
        if self.video.as_ref().is_some_and(|video| video.ends_white) {
            fader::Request::White.send(host);
        }
        host.send(message(GameMenu::PlayBink, MessageKind::Hide));
    }

    /// Shows in the movie how to skip the video, or not any more.
    fn offer_skipping<E: Host>(&self, is_offered: bool, reach: &mut Reach<'_, E>) {
        if let Some(root) = &self.root {
            reach.movie.set_member(root, "allowConfirm", is_offered.into());
        }
    }
}

impl<E: Host> Menu<E> for VideoMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        self.bar.call(function, arguments, reach);
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match (message.kind, &message.payload) {
            (MessageKind::Show, payload) => return self.open(payload, reach),
            (MessageKind::Hide | MessageKind::ForceHide, _) => {
                reach.engine.stop_video();
                if let Some(video) = self.video.take() {
                    if video.pauses_sounds {
                        reach.engine.pause_sounds(false);
                    }
                    if video.pauses_music {
                        reach.engine.pause_music(false);
                    }
                }
                self.bar.close(reach);
            }
            (MessageKind::Custom, Payload::Unsigned(button)) => {
                Bar::click(*button, self, |menu| &mut menu.bar, reach);
            }
            _ => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        let can_be_skipped = self.video.as_ref().is_some_and(|video| video.can_be_skipped);
        if !can_be_skipped || !reach.engine.is_video_running() || !action.is_released() {
            return false;
        }
        if self.pressed.is_none() {
            // Any key offers to skip the video, and then only one does it.
            self.offer_skipping(true, reach);
            self.pressed = Some(Duration::ZERO);
            true
        } else if *action.name == *SKIP {
            reach.engine.stop_video();
            true
        } else {
            false
        }
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        let window = Duration::from_millis(Host::settings(&*reach.engine).skip_window.into());
        let passed = Duration::try_from_secs_f32(seconds).unwrap_or_default();
        self.pressed = self.pressed.map(|pressed| pressed.saturating_add(passed));
        let is_running = reach.engine.is_video_running();
        if !is_running || self.pressed.is_some_and(|pressed| pressed > window) {
            self.pressed = None;
            self.offer_skipping(false, reach);
        }
        if !is_running && !self.is_over && self.video.is_some() {
            self.is_over = true;
            self.end(reach.engine);
        }
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        self.bar.set_on_top(display.is_shown && display.has_buttons, reach);
    }
}
