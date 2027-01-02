//! Darkening the picture, and letting it come back.
//!
//! [`Fade`] says what is to happen, and [`Fade::send`] brings it to [`Fader`], the menu `FaderMenu`. Its movie knows how
//! dark it is now, and the renderer draws that ([`Host::show_veil`]).

use f4_core::settings::settings;
use f4_world::{Message, MessageKind, Payload};

use super::message_parts::{Basics, Painted, Parcels, message};
use crate::{
    menu::{Depth, Features, Menu, MenuKind, Reach, Reaction},
    movie::{Object, Value},
    names::{GameMenu, Named, Word},
    objects::color::Tint,
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1.Menu_mc";
/// What the movie calls when a fade is over.
const DONE: &str = "onFadeDone";

settings! {
    /// How the menu behaves.
    pub struct Settings {
        /// Whether it can close. Without this, it stays.
        closes: bool = Ini("bCloseMenu:Interface", true),
    }
}

/// What the menu needs from the rest of the game.
pub trait Host: Basics {
    /// Who wants to know when a fade is over, such as a script.
    type Listener: 'static;

    /// The settings.
    fn settings(&self) -> Settings;

    /// The fades that were sent and did not arrive yet.
    fn fades(&mut self) -> &mut Parcels<Request<Self::Listener>>;

    /// A fade is over.
    fn fade_is_over(&mut self, listener: Self::Listener);

    /// Keeps the player from doing anything, or lets them again.
    fn block_player(&mut self, is_blocked: bool);

    /// Draws a color over the whole picture, from 0 for not at all to 1, until this is called again. Nothing is for no
    /// color.
    fn show_veil(&mut self, veil: Option<(Veil, f32)>);
}

/// The color that covers the picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Veil {
    /// Black.
    #[default]
    Black,
    /// White.
    White,
}

/// Whether the picture goes or comes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// The color covers the picture.
    Cover,
    /// The picture comes back.
    Reveal,
}

/// A change from the picture to a color, or back.
#[derive(Clone, Debug, PartialEq)]
pub struct Fade<L> {
    /// Whether the picture goes or comes.
    pub direction: Direction,
    /// The color.
    pub veil: Veil,
    /// How long it takes, in seconds.
    pub seconds: f32,
    /// How many seconds the color is there at least before the picture comes back.
    pub least_seconds: f32,
    /// Whether the color stays when it has covered the picture.
    pub stays: bool,
    /// Whether the game stands still meanwhile.
    pub pauses: bool,
    /// Whether the player can do nothing meanwhile.
    pub blocks_player: bool,
    /// Whether an icon says that the game works.
    pub has_icon: bool,
    /// Which menus it covers.
    pub depth: Depth,
    /// Who wants to know when it is over.
    pub listener: Option<L>,
}

/// What the menu is to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Request<L> {
    /// Fades.
    Fade(Fade<L>),
    /// Covers everything with white at once, as at the end of a video. It stays so.
    White,
}

impl<L> Fade<L> {
    /// A fade with black above the HUD and below other messages, where the player can do nothing.
    pub fn new(direction: Direction, seconds: f32) -> Self {
        Self {
            direction,
            veil: Veil::Black,
            seconds,
            least_seconds: 0.0,
            stays: false,
            pauses: false,
            blocks_player: true,
            has_icon: false,
            depth: Depth::Standard,
            listener: None,
        }
    }

    /// A fade in front of a loading screen, above all that stops the game. With a time for it to last at least, the game
    /// stands still meanwhile.
    pub fn of_loading_screen(direction: Direction, seconds: f32, least_seconds: f32, listener: Option<L>) -> Self {
        let pauses = least_seconds != 0.0;
        let stays = true;
        Self { least_seconds, stays, pauses, depth: Depth::Fader, listener, ..Self::new(direction, seconds) }
    }

    /// Lets the menu do it.
    pub fn send(self, host: &mut impl Host<Listener = L>) {
        Request::Fade(self).send(host);
    }
}

impl<L> Request<L> {
    /// Lets the menu do it.
    pub fn send(self, host: &mut impl Host<Listener = L>) {
        let message = host.fades().wrap(GameMenu::Fader.name(), MessageKind::Show, self);
        host.send(message);
    }
}

/// The game's half of `FaderMenu`.
#[derive(Debug)]
pub struct Fader<L> {
    /// The menu in the movie.
    root: Option<Object>,
    icon: Painted,
    veil: Veil,
    /// Whether the color is there, at least a little.
    is_visible: bool,
    /// Whether it changes now.
    is_active: bool,
    stays: bool,
    blocks_player: bool,
    listener: Option<L>,
    /// What the renderer knows.
    shown: Option<(Veil, f32)>,
}

impl<L> Default for Fader<L> {
    fn default() -> Self {
        Self {
            root: None,
            icon: Painted::default(),
            veil: Veil::Black,
            is_visible: false,
            is_active: false,
            stays: false,
            blocks_player: true,
            listener: None,
            shown: None,
        }
    }
}

/// How the menu is registered, for a screen with so many pixels. There is a movie of its own for the shape of 16:10.
pub fn kind<E: Host>(screen: [u32; 2]) -> MenuKind<E> {
    const SHAPE: f32 = 1.6;
    const TOLERANCE: f32 = 0.0001;

    let [width, height] = screen.map(|pixels| pixels as f32);
    let movie = if (SHAPE - width / height).abs() > TOLERANCE { "FaderMenu" } else { "FaderMenu16x10" };
    let features = Features::STAYS | Features::ALLOWS_SAVING;
    MenuKind::new(movie, ROOT, Depth::Standard, features, [DONE], |_| Box::new(Fader::<E::Listener>::default()))
}

impl<L: 'static> Fader<L> {
    /// The icon that says that the game works, for the renderer.
    pub fn icon(&self) -> &Painted {
        &self.icon
    }

    fn tell<E: Host<Listener = L>>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) {
        if let Some(root) = self.root.clone() {
            reach.invoke(self, &root, function, arguments);
        }
    }

    fn begin<E: Host<Listener = L>>(&mut self, request: Request<L>, reach: &mut Reach<'_, E>) {
        let fade = match request {
            Request::White => {
                self.tell(reach, "SetImmediateWhiteFullFade", &[]);
                self.stays = true;
                self.is_visible = true;
                self.is_active = false;
                self.veil = Veil::White;
                self.listener = None;
                reach.behavior.depth = Depth::Standard;
                reach.behavior.features.remove(Features::PAUSES);
                return;
            }
            Request::Fade(fade) => fade,
        };
        if self.is_visible && fade.direction == Direction::Cover {
            // What covers the picture already need not do it again.
            self.draw(None, reach.engine);
            fade.listener.into_iter().for_each(|listener| reach.engine.fade_is_over(listener));
            return;
        }

        let is_black = fade.veil == Veil::Black;
        let arguments = [
            (fade.direction == Direction::Reveal).into(),
            is_black.into(),
            fade.seconds.into(),
            fade.least_seconds.into(),
            (!is_black).into(),
            fade.has_icon.into(),
        ];
        self.tell(reach, "initFade", &arguments);
        self.stays = fade.direction == Direction::Cover && fade.stays;
        self.veil = fade.veil;
        self.is_visible = true;
        self.is_active = fade.seconds > 0.0;
        // The fade that this one replaces is over as well.
        let before = std::mem::replace(&mut self.listener, fade.listener);
        before.into_iter().for_each(|listener| reach.engine.fade_is_over(listener));
        reach.behavior.depth = fade.depth;
        reach.behavior.features.set(Features::PAUSES, fade.pauses);
    }

    /// Tells the renderer if something is different.
    fn draw(&mut self, veil: Option<(Veil, f32)>, host: &mut impl Host) {
        if veil != self.shown {
            self.shown = veil;
            host.show_veil(veil);
        }
    }

    fn end<E: Host<Listener = L>>(&mut self, reach: &mut Reach<'_, E>) {
        self.draw(None, reach.engine);
        self.is_visible = false;
        self.is_active = false;
        if self.blocks_player {
            reach.engine.block_player(false);
        }
    }
}

impl<E: Host> Menu<E> for Fader<E::Listener> {
    fn call(&mut self, function: &str, _: &[Value], reach: &mut Reach<'_, E>) -> Value {
        if function == DONE {
            if !self.stays {
                reach.engine.send(message(GameMenu::Fader, MessageKind::Hide));
            }
            self.is_active = false;
            if let Some(listener) = self.listener.take() {
                reach.engine.fade_is_over(listener);
            }
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        let closes = reach.engine.settings().closes;
        match message.kind {
            MessageKind::Show => {
                if self.root.is_none() {
                    self.root = reach.movie.variable(ROOT).object().cloned();
                    if let Some(root) = self.root.clone() {
                        self.icon = Painted::new(&root, "SpinnerIcon_mc", Tint::Chosen, reach);
                    }
                }
                let request = reach.engine.fades().unwrap(&message.payload);
                if self.root.is_none() {
                    return Reaction::Refused;
                }
                let Some(request) = request else { return Reaction::PassOn };
                let blocks_player = !matches!(&request, Request::Fade(Fade { blocks_player: false, .. }));
                let begins = !self.is_active;
                if begins {
                    self.begin(request, reach);
                }
                self.blocks_player = blocks_player;
                if blocks_player {
                    reach.engine.block_player(true);
                }
                if begins { Reaction::Handled } else { Reaction::PassOn }
            }
            MessageKind::ShowAgain => {
                let Some(request) = reach.engine.fades().unwrap(&message.payload) else { return Reaction::PassOn };
                if !closes {
                    return Reaction::PassOn;
                }
                self.begin(request, reach);
                Reaction::Handled
            }
            MessageKind::Hide if !closes || is_for_all(message) => Reaction::Refused,
            MessageKind::Hide => {
                self.end(reach);
                self.listener = None;
                Reaction::Handled
            }
            MessageKind::ForceHide => {
                self.end(reach);
                self.listener.take().into_iter().for_each(|listener| reach.engine.fade_is_over(listener));
                Reaction::Handled
            }
            _ => Reaction::PassOn,
        }
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        self.icon.follow(reach);
        if self.is_active {
            self.tell(reach, "updateFade", &[seconds.into()]);
        }
        let veil = self.is_visible.then(|| {
            let share = self.root.as_ref().map_or(0.0, |root| reach.movie.member(root, "FadeValue").number());
            (self.veil, share)
        });
        self.draw(veil, reach.engine);
    }
}

/// Whether all menus close. The picture stays covered then.
fn is_for_all(message: &Message) -> bool {
    matches!(&message.payload, Payload::Text(text) if text.eq_ignore_ascii_case(Word::ClosingAllMenus.text()))
}
