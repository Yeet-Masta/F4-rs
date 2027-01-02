//! What one can do while sitting.

use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind, Payload, ReferenceKey};

use super::{Host, Rest, toggle};
use crate::{
    hud::modes::Mode,
    menu::{Depth, Display, Features, Menu, MenuKind, Reach, Reaction, Surface},
    menus::{
        lock::Bar,
        message_parts::{Painted, is_any_open, message, set_mode},
    },
    movie::{Object, Value},
    names::{GameMenu, Named, Word},
    objects::color::Tint,
    stack::Surroundings,
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1";
/// What the movie calls when the player wants to wait.
const START: &str = "StartWaiting";
/// The menus that hide this one.
const HIDING: [GameMenu; 8] = [
    GameMenu::Workshop,
    GameMenu::Barter,
    GameMenu::Pipboy,
    GameMenu::PipboyHolotape,
    GameMenu::Dialogue,
    GameMenu::MultiActivate,
    GameMenu::Favorites,
    GameMenu::Container,
];

/// What is known about a piece of furniture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seat {
    /// Whether it is a workbench of any kind.
    pub is_workbench: bool,
    /// Whether one can sit on it.
    pub can_sit: bool,
    /// Whether one can sleep in it.
    pub can_sleep: bool,
    /// Whether it has one of the two keywords with which nobody can wait: the default object
    /// `FurnitureCantWaitKeyword_DO`, or the one of the default objects that the original finds by its place.
    pub forbids_waiting: bool,
}

impl Seat {
    /// Whether the menu is for it at all.
    fn is_for_waiting(self) -> bool {
        !self.is_workbench && self.can_sit && !self.can_sleep && !self.forbids_waiting
    }
}

/// The player uses some furniture now: offers to wait there, or takes the offer back if this is not the place for it.
///
/// Sitting down again where the menu is open closes it, as in the original.
pub fn sit_down(furniture: Option<ReferenceKey>, host: &mut impl Host) {
    let waiting = *host.waiting_seat();
    let seat = furniture.filter(|_| furniture != waiting);
    let is_fit = seat.is_some_and(|seat| host.seat(seat).is_some_and(Seat::is_for_waiting) && host.can_wait_in(seat));
    if is_fit {
        *host.waiting_seat() = seat;
        host.send(message(GameMenu::SitWait, MessageKind::Show));
    } else if waiting.is_some() {
        host.send(message(GameMenu::SitWait, MessageKind::Hide));
    }
}

/// The player stands up.
pub fn stand_up(host: &mut impl Host) {
    if host.waiting_seat().take().is_some() {
        host.send(message(GameMenu::SitWait, MessageKind::Hide));
    }
}

/// The game's half of `SitWaitMenu`.
///
/// A message of the kind [`MessageKind::Custom`] with a number says which button was clicked in the bar above all menus.
#[derive(Debug, Default)]
pub struct SitMenu {
    painted: Painted,
    bar: Bar,
}

/// How the menu is registered.
pub fn kind<E: Host + Surroundings>() -> MenuKind<E> {
    let features = Features::ALLOWS_SAVING | Features::LEAVES_CURSOR | Features::HAS_BUTTONS;
    let menu = GameMenu::SitWait.text();
    let mut kind = MenuKind::new(menu, ROOT, Depth::Standard, features, [START], |_| Box::new(SitMenu::default()));
    kind.behavior.keys = Some(Context::Sitting);
    kind.behavior.surface = Surface::Model(Word::FlatScreenModel.name());
    kind
}

impl SitMenu {
    /// What is colored, for the renderer.
    pub fn painted(&self) -> &Painted {
        &self.painted
    }

    /// Hides the menu and takes its keys away while another one is open, or opens, that needs the place.
    fn give_way<E: Host + Surroundings>(reach: &mut Reach<'_, E>) {
        let opens = |message: &Message| {
            message.kind == MessageKind::Show && HIDING.iter().any(|menu| menu.name() == message.menu)
        };
        let is_hidden = is_any_open(&HIDING, reach)
            || reach.engine.messages().iter().any(opens)
            || reach.engine.is_pipboy_opening();
        if is_hidden == reach.behavior.is_hidden {
            return;
        }
        reach.behavior.is_hidden = is_hidden;
        if is_hidden {
            reach.engine.remove_keys(Context::Sitting);
            reach.behavior.keys = None;
        } else {
            reach.engine.add_keys(Context::Sitting);
            reach.behavior.keys = Some(Context::Sitting);
        }
    }

    fn start_waiting<E: Host + Surroundings>(reach: &mut Reach<'_, E>) {
        let furniture = *reach.engine.waiting_seat();
        if furniture.is_none() || reach.engine.is_pipboy_opening() || reach.engine.is_pipboy_closing() {
            return;
        }
        Self::give_way(reach);
        if !reach.behavior.is_hidden {
            reach.engine.send(message(GameMenu::SitWait, MessageKind::Hide));
            let open = reach.open;
            toggle(Rest { furniture, is_sleep: false }, |menu| open.contains(&menu.name()), reach.engine);
        }
    }
}

impl<E: Host + Surroundings> Menu<E> for SitMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        if function == START {
            Self::start_waiting(reach);
        } else {
            self.bar.call(function, arguments, reach);
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match (message.kind, &message.payload) {
            (MessageKind::Show, _) => {
                let root: Option<Object> = reach.movie.variable(ROOT).object().cloned();
                if let Some(root) = root {
                    self.painted = Painted::new(&root, "", Tint::Hud, reach);
                    self.bar = Bar::open(GameMenu::SitWait.text(), &root, self, reach);
                }
                set_mode(reach.engine, Mode::SitWait, true);
            }
            (MessageKind::Hide | MessageKind::ForceHide, _) => {
                *reach.engine.waiting_seat() = None;
                set_mode(reach.engine, Mode::SitWait, false);
                self.bar.close(reach);
            }
            (MessageKind::Custom, Payload::Unsigned(button)) => {
                Bar::click(*button, self, |menu| &mut menu.bar, reach);
            }
            _ => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn update(&mut self, _: f32, reach: &mut Reach<'_, E>) {
        self.painted.follow(reach);
        Self::give_way(reach);
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        self.bar.set_on_top(display.is_shown && display.has_buttons, reach);
    }
}
