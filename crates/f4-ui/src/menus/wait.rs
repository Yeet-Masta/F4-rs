//! Letting time go by.
//!
//! Whoever sits down can wait: [`SitMenu`], `SitWaitMenu`, offers it at the edge of the screen. [`RestMenu`],
//! `SleepWaitMenu`, asks for how many hours, also in a bed, and counts them down. What happens in the world meanwhile is
//! up to whoever implements [`Host`].

mod sit;

use std::sync::Arc;

use f4_core::settings::settings;
use f4_world::{Message, MessageKind, Payload, ReferenceKey, message::Order};

pub use self::sit::{Seat, SitMenu, kind as sit_kind, sit_down, stand_up};
use super::message_parts::{Basics, Painted, Parcels, message, set_mode};
use crate::{
    hud::modes::Mode,
    menu::{Action, Depth, Display, Features, Menu, MenuKind, Reach, Reaction, Surface},
    menus::lock::Bar,
    movie::{Object, Value},
    names::{GameMenu, Named, Word},
    objects::{
        Clip,
        color::{Backdrop, Colored, Tint},
    },
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1.Menu_mc";
/// How many seconds go by for each step of the time in the world.
const STEP: f32 = 1.0;

settings! {
    /// What the menu begins with.
    pub struct Settings {
        /// How many hours are chosen at first.
        hours: i32 = Ini("iDefaultWaitHours:Interface", 1),
    }
}

/// What the menus need from the rest of the game.
pub trait Host: Basics {
    /// The settings.
    fn settings(&self) -> Settings;

    /// The rests that [`toggle`] has asked for.
    fn rests(&mut self) -> &mut Parcels<Rest>;

    /// Whether the player can wait or sleep now, without an enemy near and so on. It tells them why not.
    fn can_rest(&mut self) -> bool;

    /// The time and the date, as people read it.
    fn now_as_text(&self) -> Arc<str>;

    /// Begins to wait, or to sleep in the bed if [`Rest::is_sleep`] is set.
    fn begin_rest(&mut self, rest: &Rest, hours: i32);

    /// Lets a step of time go by, if the player still rests.
    fn go_on_resting(&mut self);

    /// How many hours are left, with the one that has begun. 0 is the end.
    fn hours_left(&self) -> u32;

    /// Ends the rest before its time.
    fn stop_rest(&mut self);

    /// Tells others that an hour has gone by, or that the rest is over.
    fn tell_hour(&mut self, is_sleep: bool);

    /// Keeps the player from using things until this menu has left the memory, as the key that closes it would let them
    /// stand up.
    fn block_use(&mut self);

    /// Whether nothing goes on now, as the player uses another program.
    fn is_game_halted(&self) -> bool;

    /// Where the player sits and may wait, which outlives the menu.
    fn waiting_seat(&mut self) -> &mut Option<ReferenceKey>;

    /// What is known about the furniture that the player uses, if it is some.
    fn seat(&self, furniture: ReferenceKey) -> Option<Seat>;

    /// Whether the player could wait in this furniture now. Nothing is said if not.
    fn can_wait_in(&mut self, furniture: ReferenceKey) -> bool;

    /// Whether the arm with the Pip-Boy is being raised.
    fn is_pipboy_opening(&self) -> bool;
    /// Whether the Pip-Boy is being closed, or has a reason to be.
    fn is_pipboy_closing(&self) -> bool;
}

/// A rest that the player asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rest {
    /// The bed, or what the player sits on.
    pub furniture: Option<ReferenceKey>,
    /// Whether it is for sleeping, and not for waiting.
    pub is_sleep: bool,
}

/// Opens the menu, or closes it if it is open.
///
/// The player cannot rest while they build in a workshop, or if [`Host::can_rest`] says so.
pub fn toggle(rest: Rest, is_open: impl Fn(GameMenu) -> bool, host: &mut impl Host) {
    if is_open(GameMenu::SleepWait) {
        host.send(message(GameMenu::SleepWait, MessageKind::Hide));
    } else if host.can_rest() && !is_open(GameMenu::Workshop) {
        let opening = host.rests().wrap(GameMenu::SleepWait.name(), MessageKind::Show, rest);
        host.send(opening);
    }
}

/// The game's half of `SleepWaitMenu`.
///
/// A message of the kind [`MessageKind::Custom`] with a number says which button was clicked in the bar above all menus.
#[derive(Debug, Default)]
pub struct RestMenu {
    /// The menu in the movie.
    root: Option<Object>,
    painted: Painted,
    bar: Bar,
    rest: Rest,
    /// Whether time goes by.
    is_resting: bool,
    /// How many seconds there were since the last step.
    elapsed: f32,
    /// Whether the menu is on top in this frame.
    is_on_top: bool,
}

/// How the menu is registered.
pub fn kind<E: Host>() -> MenuKind<E> {
    let features = Features::PAUSES
        | Features::NAVIGATES
        | Features::BLOCKS_PAUSE_MENU
        | Features::IS_UPDATED
        | Features::ALLOWS_SAVING
        | Features::DRAWS_CURSOR
        | Features::BLURS_WORLD
        | Features::CURSOR_WITHOUT_GAMEPAD
        | Features::HAS_BUTTONS
        | Features::WALKING_IS_DIRECTION;
    let functions = ["Accept", "Cancel"];
    let mut kind = MenuKind::new(GameMenu::SleepWait.text(), ROOT, Depth::GameMessage, features, functions, |_| {
        Box::new(RestMenu::default())
    });
    kind.behavior.surface = Surface::Model(Word::FlatScreenModel.name());
    kind
}

impl RestMenu {
    /// What is colored, for the renderer.
    pub fn painted(&self) -> &Painted {
        &self.painted
    }

    fn tell<E: Host>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) {
        if let Some(root) = self.root.clone() {
            reach.invoke(self, &root, function, arguments);
        }
    }

    fn open<E: Host>(&mut self, payload: &Payload, reach: &mut Reach<'_, E>) {
        self.root = reach.movie.variable(ROOT).object().cloned();
        if let Some(root) = self.root.clone() {
            self.painted = Painted::new(&root, "", Tint::Hud, reach);
            self.add_background(&root, reach);
            self.bar = Bar::open_without_color(GameMenu::SleepWait.text(), &root, self, reach);
        }
        self.show_time(reach);
        set_mode(reach.engine, Mode::SleepWait, true);

        self.rest = reach.engine.rests().unwrap(payload).unwrap_or_default();
        if let Some(root) = &self.root {
            reach.movie.set_member(root, "hours", reach.engine.settings().hours.into());
        }
        self.tell(reach, "SetSleeping", &[self.rest.is_sleep.into()]);
    }

    fn add_background<E: Host>(&mut self, root: &Object, reach: &mut Reach<'_, E>) {
        let colors = *self.painted.colors();
        let Some(menu) = self.painted.colored_mut() else { return };
        if let Some(clip) = Clip::new(reach.movie, root.clone()).part(reach.movie, "BGRect_mc") {
            let mut background = Colored::new(reach.movie, clip, &colors);
            background.shade(Backdrop::Hud, 1.0, &colors);
            menu.parts.push(background);
        }
    }

    fn show_time<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let now = reach.engine.now_as_text();
        self.tell(reach, "SetCurrentTime", &[now.into()]);
    }

    /// How many hours the movie shows.
    fn shown_hours<E>(&self, reach: &mut Reach<'_, E>) -> i32 {
        self.root.as_ref().map_or(0, |root| reach.movie.member(root, "hours").integer())
    }

    fn accept<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if self.is_resting {
            return;
        }
        let hours = self.shown_hours(reach);
        if self.rest.is_sleep {
            self.tell(reach, "FadeInBackgroundRect", &[]);
        }
        reach.engine.begin_rest(&self.rest, hours);
        self.tell(reach, "SetWaiting", &[true.into()]);
        self.is_resting = true;
        self.elapsed = 0.0;
    }

    /// Lets a step of time go by in the world, and counts the hours down.
    fn go_on<E: Host>(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        self.elapsed += seconds;
        if self.elapsed < STEP {
            return;
        }
        reach.engine.go_on_resting();
        let left = reach.engine.hours_left();
        if left == 0 {
            self.is_resting = false;
            reach.engine.send(message(GameMenu::SleepWait, MessageKind::Hide));
        } else if i64::from(self.shown_hours(reach)) > i64::from(left) {
            self.tell(reach, "ModifyHours", &[(-1).into()]);
            self.show_time(reach);
        } else {
            // Until the hour is over, there is a step in every frame.
            return;
        }
        self.elapsed = 0.0;
        reach.engine.tell_hour(self.rest.is_sleep);
    }

    fn close<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let host = &mut *reach.engine;
        if self.is_resting {
            host.stop_rest();
            host.play(Word::SoundMenuCancel.text());
        }
        host.send(Order::RefreshMeters.into());
        if let Some(seat) = self.rest.furniture.filter(|_| !self.rest.is_sleep) {
            host.block_use();
            sit_down(Some(seat), host);
        }
        set_mode(host, Mode::SleepWait, false);
        self.bar.close(reach);
    }
}

impl<E: Host> Menu<E> for RestMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match function {
            "Accept" => self.accept(reach),
            "Cancel" => reach.engine.send(message(GameMenu::SleepWait, MessageKind::Hide)),
            _ => self.bar.call(function, arguments, reach),
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match (message.kind, &message.payload) {
            (MessageKind::Show, payload) => self.open(payload, reach),
            (MessageKind::Hide | MessageKind::ForceHide, _) => self.close(reach),
            (MessageKind::Update, _) => self.is_on_top = true,
            (MessageKind::Custom, Payload::Unsigned(button)) => {
                Bar::click(*button, self, |menu| &mut menu.bar, reach);
            }
            _ => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        if !action.is_released() {
            return false;
        }
        match &*action.name {
            "Accept" | "Activate" => self.accept(reach),
            "Cancel" => reach.engine.send(message(GameMenu::SleepWait, MessageKind::Hide)),
            _ => return false,
        }
        true
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        self.painted.follow(reach);
        if std::mem::take(&mut self.is_on_top) && self.is_resting && !reach.engine.is_game_halted() {
            self.go_on(seconds, reach);
        }
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        self.bar.set_on_top(display.is_shown && display.has_buttons, reach);
    }
}
