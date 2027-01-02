//! Four actions around something that one looks at: what a perk adds, or what a companion can be told.
//!
//! [`Choices`] decides what there is to choose, and the menu [`ChoiceMenu`], `MultiActivateMenu`, shows it if all four
//! places have something. One or two are shown by the HUD, where it shows the name of the thing.

mod companion;

use std::sync::Arc;

use f4_core::settings::settings;
use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind};

pub use self::companion::{Commands, Companion, CompanionHost, Refusals, choose};
use crate::{
    hud::modes::Mode,
    menu::{Depth, Features, Menu, MenuKind, Reach, Reaction, Surface},
    menus::message_parts::{Basics, Painted, message, set_mode},
    movie::{Input, Object, Value},
    names::{GameMenu, Named, Word},
    objects::color::Tint,
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1.Menu_mc";

settings! {
    /// How the camera turns while the mouse is free.
    pub struct Settings {
        /// Whether the mouse is shown, and turns the camera at the edges of the screen.
        has_cursor: bool = Ini("bUseDialogueCursor:Dialogue", true),
        /// How wide the edges at the top and the sides are, as a share of the screen.
        edge: f32 = Ini("fDialogueScreenDivider:Dialogue", 0.2),
        /// The same for the one at the bottom.
        bottom_edge: f32 = Ini("fDialogueScreenBottomDivider:Dialogue", 0.1),
        /// How fast the camera turns when the mouse is at the border.
        speed: f32 = Ini("fDialogueMaxCursorLookSpeed:Dialogue", 10.0),
    }
}

impl Settings {
    /// How fast the camera turns to the right and up if the mouse is at a place of the screen, both in pixels.
    pub fn turning(&self, mouse: [i32; 2], screen: [u32; 2]) -> [f32; 2] {
        let edge_of = |length: u32, share: f32| (length as f32 * share) as i32;
        let [x, y] = mouse;
        let [width, height] = screen;

        let side = edge_of(width, self.edge);
        let right = if x <= side {
            -(side.wrapping_sub(x) as f32 / side as f32)
        } else if x >= width.cast_signed().wrapping_sub(side) {
            x.wrapping_sub(width.cast_signed()).wrapping_add(side) as f32 / side as f32
        } else {
            0.0
        };
        let [top, bottom] = [self.edge, self.bottom_edge].map(|share| edge_of(height, share));
        let up = if y <= top {
            top.wrapping_sub(y) as f32 / top as f32
        } else if y >= height.cast_signed().wrapping_sub(bottom) {
            -(y.wrapping_sub(height.cast_signed()).wrapping_add(bottom) as f32 / bottom as f32)
        } else {
            0.0
        };
        [right, up].map(|share| self.speed * share)
    }
}

/// A place for an action, by the button of an Xbox gamepad that is for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Slot {
    A,
    B,
    X,
    Y,
}

impl Slot {
    /// All of them, in the order of the movie.
    pub const ALL: [Self; 4] = [Self::A, Self::B, Self::X, Self::Y];
}

/// An action that the player can choose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice<S> {
    /// Where it is.
    pub slot: Slot,
    /// What it is called.
    pub text: Arc<str>,
    /// Whether it is possible now.
    pub is_enabled: bool,
    /// Who offers it, and carries it out.
    pub source: S,
}

/// What the HUD shows in the place of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rollover {
    /// One action.
    One,
    /// Two actions.
    Two,
}

/// What is open, as far as it matters here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Situation {
    /// Whether the menu for the choices is open.
    pub is_open: bool,
    /// Whether the player talks to somebody, uses V.A.T.S., or the game is paused.
    pub is_busy: bool,
}

impl Situation {
    /// Finds it out.
    pub fn now(is_open: impl Fn(GameMenu) -> bool, is_paused: bool) -> Self {
        Self {
            is_open: is_open(GameMenu::MultiActivate),
            is_busy: is_open(GameMenu::Dialogue) || is_open(GameMenu::Vats) || is_paused,
        }
    }
}

/// What the player can choose now.
#[derive(Clone, Debug)]
pub struct Choices<S> {
    choices: Vec<Choice<S>>,
    is_active: bool,
    /// Whether the choices are new, so that no button counts until somebody looks again.
    is_new: bool,
    rollover: Option<Rollover>,
}

impl<S> Default for Choices<S> {
    fn default() -> Self {
        Self { choices: Vec::new(), is_active: false, is_new: false, rollover: None }
    }
}

impl<S: Clone + PartialEq> Choices<S> {
    /// Finds out what there is to choose, whenever the player looks at something, or at nothing any more.
    ///
    /// `offer` gives what is in a slot, from the first who offers something.
    pub fn look(
        &mut self,
        has_target: bool,
        situation: Situation,
        offer: impl FnMut(Slot) -> Option<Choice<S>>,
        host: &mut impl Basics,
    ) {
        const FOR_MENU: usize = Slot::ALL.len();

        if situation.is_busy || !has_target && !self.is_active {
            self.withdraw(situation, host);
            return;
        }
        let choices: Vec<_> = Slot::ALL.into_iter().filter_map(offer).collect();
        self.is_active = !choices.is_empty();
        self.is_new = !is_same(&self.choices, &choices);
        if !self.is_new {
            return;
        }
        self.choices = choices;
        let is_menu = self.choices.len() == FOR_MENU;
        if is_menu {
            host.send(message(GameMenu::MultiActivate, MessageKind::Show));
        } else if situation.is_open {
            host.send(message(GameMenu::MultiActivate, MessageKind::Hide));
        }
        self.rollover = match self.choices.len() {
            1 => Some(Rollover::One),
            2 => Some(Rollover::Two),
            _ => None,
        };
        set_mode(host, Mode::Dialogue, is_menu);
    }

    /// Learns that another menu opened or closed.
    pub fn menus_changed(&mut self, situation: Situation, host: &mut impl Basics) {
        if situation.is_busy {
            self.withdraw(situation, host);
        }
    }

    fn withdraw(&mut self, situation: Situation, host: &mut impl Basics) {
        *self = Self { is_new: true, ..Self::default() };
        if situation.is_open {
            host.send(message(GameMenu::MultiActivate, MessageKind::Hide));
        }
    }

    /// What the HUD shows, if the menu is not for it.
    pub fn rollover(&self) -> Option<Rollover> {
        self.rollover
    }

    /// What there is to choose.
    pub fn all(&self) -> &[Choice<S>] {
        &self.choices
    }

    /// Who carries out the choice with this number, if it is possible now.
    pub fn chosen(&self, number: u32) -> Option<(Slot, S)> {
        let choice = self.choices.get(usize::try_from(number).ok()?)?;
        (self.is_active && !self.is_new && choice.is_enabled).then(|| (choice.slot, choice.source.clone()))
    }
}

/// Whether nothing is different. The case of letters does not count.
fn is_same<S: PartialEq>(before: &[Choice<S>], now: &[Choice<S>]) -> bool {
    before.len() == now.len()
        && before.iter().zip(now).all(|(before, now)| {
            before.slot == now.slot
                && before.text.eq_ignore_ascii_case(&now.text)
                && before.is_enabled == now.is_enabled
                && before.source == now.source
        })
}

/// What the menu needs from the rest of the game.
pub trait Host: Basics {
    /// Who offers actions.
    type Source: Clone + PartialEq;

    /// The settings.
    fn settings(&self) -> Settings;

    /// What there is to choose.
    fn choices(&self) -> &Choices<Self::Source>;

    /// Carries out an action.
    fn choose(&mut self, source: Self::Source, slot: Slot);

    /// Width and height of the screen, in pixels.
    fn screen(&self) -> [u32; 2];

    /// Lets the camera turn on its own, to the right and up, until this is called again.
    fn turn_camera(&mut self, speed: [f32; 2]);
}

/// The game's half of `MultiActivateMenu`.
#[derive(Debug, Default)]
pub struct ChoiceMenu {
    /// The menu in the movie.
    root: Option<Object>,
    painted: Painted,
}

/// How the menu is registered.
pub fn kind<E: Host>() -> MenuKind<E> {
    let features = Features::ALLOWS_SAVING | Features::CURSOR_WITHOUT_GAMEPAD;
    let functions = ["registerObjects", "onButtonRelease"];
    let mut kind = MenuKind::new(GameMenu::MultiActivate.text(), ROOT, Depth::Standard, features, functions, |_| {
        Box::new(ChoiceMenu::default())
    });
    kind.behavior.keys = Some(Context::MultiActivate);
    kind.behavior.surface = Surface::Model(Word::FlatScreenModel.name());
    kind
}

impl ChoiceMenu {
    /// What is colored, for the renderer.
    pub fn painted(&self) -> &Painted {
        &self.painted
    }

    fn open<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.root = reach.movie.variable(ROOT).object().cloned();
        if let Some(root) = self.root.clone() {
            self.painted = Painted::new(&root, "", Tint::Hud, reach);
        }
        if reach.engine.settings().has_cursor {
            reach.cursor.center_on_screen();
        } else {
            reach.behavior.features.remove(Features::CURSOR_WITHOUT_GAMEPAD | Features::SHOWS_CURSOR);
        }
    }

    fn show_choices<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let Some(root) = self.root.clone() else { return };
        for choice in reach.engine.choices().all().to_vec() {
            let arguments = [(choice.slot as u32).into(), choice.text.into(), choice.is_enabled.into()];
            reach.invoke(self, &root, "SetButtonData", &arguments);
        }
    }
}

impl<E: Host> Menu<E> for ChoiceMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        if let ("onButtonRelease", [Value::Unsigned(number)]) = (function, arguments)
            && let Some((slot, source)) = reach.engine.choices().chosen(*number)
        {
            reach.engine.choose(source, slot);
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show => {
                self.open(reach);
                self.show_choices(reach);
            }
            MessageKind::ShowAgain => self.show_choices(reach),
            MessageKind::Hide | MessageKind::ForceHide => {
                set_mode(reach.engine, Mode::Dialogue, false);
                reach.engine.turn_camera([0.0; 2]);
            }
            _ => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn point(&mut self, input: Input, reach: &mut Reach<'_, E>) -> Reaction {
        if let Input::MouseMoved(place) = input {
            let settings = reach.engine.settings();
            let screen = reach.engine.screen();
            let speed =
                if settings.has_cursor { settings.turning(place.map(|place| place as i32), screen) } else { [0.0; 2] };
            reach.engine.turn_camera(speed);
        }
        Reaction::Handled
    }

    fn update(&mut self, _: f32, reach: &mut Reach<'_, E>) {
        self.painted.follow(reach);
    }
}

#[cfg(test)]
mod tests {
    use super::{Choice, Commands, Companion, Refusals, Settings, Slot, is_same};

    #[test]
    fn the_mouse_turns_the_camera_at_the_edges() {
        // The edges of a screen of 1000 pixels are 200 wide, and the one at the bottom is half of that.
        let turning = |mouse| Settings::default().turning(mouse, [1000, 1000]);
        assert_eq!(turning([500, 500]), [0.0, 0.0]);
        assert_eq!(turning([0, 0]), [-10.0, 10.0]);
        assert_eq!(turning([900, 950]), [5.0, -5.0]);
        assert_eq!(turning([100, 850]), [-5.0, 0.0]);
    }

    #[test]
    fn companions_refuse_what_their_keywords_say() {
        let companion = Companion {
            takes_orders: true,
            is_near: true,
            is_down: false,
            is_looked_at: true,
            refuses: Refusals { trade: true, ..Refusals::default() },
        };
        let mut commands = Commands::default();
        commands.look(Some(companion), || "Wait".into());
        let offers = Slot::ALL.map(|slot| commands.offer(slot, ()).map(|choice| (choice.text, choice.is_enabled)));
        let wanted = [("Wait", true), ("$CANCEL", true), ("$TRADE", false), ("$TALK", true)];
        assert_eq!(offers, wanted.map(|(text, is_enabled)| Some((text.into(), is_enabled))));
        commands.look(Some(Companion { is_down: true, ..companion }), || unreachable!("nobody can be told"));
        assert_eq!(commands.offer(Slot::A, ()), None);
    }

    #[test]
    fn the_case_of_letters_makes_no_new_choice() {
        let choice = |text: &str, is_enabled| [Choice { slot: Slot::A, text: text.into(), is_enabled, source: 1 }];
        assert!(is_same(&choice("Rob", true), &choice("ROB", true)));
        assert!(!is_same(&choice("Rob", true), &choice("Rob", false)));
    }
}
