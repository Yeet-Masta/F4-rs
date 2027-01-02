//! The question before something is made, repaired or taken apart.
//!
//! A workbench opens this menu with a [`Question`]. What it costs or gives is in a list, with the components and the
//! junk that they come from.

use std::sync::Arc;

use f4_forms::{FormId, Forms};
use f4_platform::input::gamepad::Direction;
use f4_world::{Message, MessageKind, Payload};

use crate::{
    items::Object as Thing,
    menu::{Action, Depth, Features, Menu, MenuKind, Reach, Reaction, Surface},
    movie::{Object, Value},
    names::{GameMenu, Named, Word},
    objects::{
        Clip,
        color::{Colored, GameColors, Tint},
    },
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1.Menu_mc";

/// So many of something.
pub type Amount = (FormId, u32);

/// Something that the player has to agree to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// The question itself, as a text or a key for translations.
    pub text: Arc<str>,
    /// What the button says that agrees.
    pub accept: Arc<str>,
    /// What the list below shows.
    pub about: About,
}

/// What a [`Question`] is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum About {
    /// Nothing that could be listed.
    Nothing,
    /// Something is made.
    Cost {
        /// What it takes.
        needs: Vec<Amount>,
        /// What is used up for that.
        used: Vec<Amount>,
    },
    /// Something is taken apart.
    Gain {
        /// The name of the thing.
        source: Arc<str>,
        /// What the player gets for it.
        gains: Vec<Amount>,
    },
    /// There is not enough for something. The player can only go back.
    Lack {
        /// What it would take, and how much of that there is.
        needs: Vec<(Amount, u32)>,
    },
}

/// What the menu needs from the rest of the game.
pub trait Host {
    /// What the player is asked.
    fn question(&self) -> Question;

    /// Takes the answer, once, when the menu closes. Whoever asked gets it as [`MessageKind::Custom`] with
    /// [`Payload::Bool`].
    fn answer(&mut self, is_yes: bool);

    /// The forms, for the names of components and what junk has in it.
    fn forms(&self) -> &Forms;

    /// Switches the HUD to its mode `MessageMode`, or back.
    fn set_shown(&mut self, is_shown: bool);

    /// Plays a sound of menus.
    fn play(&mut self, sound: &str);

    /// Sends a message to a menu.
    fn send(&mut self, message: Message);

    /// The colors of the game.
    fn colors(&self) -> GameColors;
}

/// The game's half of `ExamineConfirmMenu`.
#[derive(Debug, Default)]
pub struct ConfirmMenu {
    /// The box with the question in the movie.
    panel: Option<Object>,
    /// All that it shows.
    colored: Option<Colored>,
    is_accepted: bool,
}

/// How the menu is registered.
pub fn kind<E: Host + 'static>() -> MenuKind<E> {
    let features = Features::PAUSES | Features::NAVIGATES | Features::IS_MODAL | Features::CURSOR_WITHOUT_GAMEPAD;
    let functions = ["onAcceptPress", "onCancelPress"];
    let name = GameMenu::ExamineConfirm.text();
    let mut kind = MenuKind::new(name, ROOT, Depth::AboveButtonBar, features, functions, |host: &mut E| {
        host.play("UIMenuPopUpGeneric");
        Box::new(ConfirmMenu::default())
    });
    kind.behavior.surface = Surface::Model(Word::FlatScreenModel.name());
    kind
}

/// A line of the list: what something comes from, and what of it counts.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    /// The junk or the thing, which is empty if only the component is shown.
    item: Arc<str>,
    count: u32,
    /// The component, which is empty for something that is used as it is.
    component: Arc<str>,
    amount: u32,
    /// How many there are, if that is not enough.
    available: Option<u32>,
}

impl Line {
    fn show(self) -> Vec<Value> {
        let Self { item, count, component, amount, available } = self;
        let usual = [item.into(), count.into(), component.into(), amount.into()];
        usual.into_iter().chain(available.map(Value::from)).collect()
    }
}

impl About {
    fn lines(&self, forms: &Forms) -> Vec<Line> {
        let title = |form| Arc::from(title_of(form, forms));
        match self {
            Self::Nothing => Vec::new(),
            Self::Cost { needs, used } => needs.iter().flat_map(|&need| sources(need, used, forms)).collect(),
            Self::Gain { source, gains } => {
                let line = |&(gain, amount): &Amount| Line {
                    item: Arc::clone(source),
                    count: 1,
                    component: title(gain),
                    amount,
                    available: None,
                };
                gains.iter().map(line).collect()
            }
            Self::Lack { needs } => {
                let line = |&((need, amount), available): &(Amount, u32)| {
                    let (item, component) = ("".into(), title(need));
                    Line { item, count: 1, component, amount, available: Some(available) }
                };
                needs.iter().map(line).collect()
            }
        }
    }
}

/// Where the things come from that are used for a part of a recipe.
fn sources((need, count): Amount, used: &[Amount], forms: &Forms) -> Vec<Line> {
    let mut missing = count.cast_signed();
    let mut lines = Vec::new();
    for &(object, count) in used {
        if missing == 0 {
            break;
        }
        let item = title_of(object, forms).into();
        if object == need {
            lines.push(Line { item, count, component: "".into(), amount: 0, available: None });
            continue;
        }
        let amount = content(object, need, forms).wrapping_mul(count).cast_signed().min(missing);
        if amount != 0 {
            let component = title_of(need, forms).into();
            lines.push(Line { item, count, component, amount: amount.cast_unsigned(), available: None });
            missing -= amount;
        }
    }
    lines
}

/// How much of a component is in one thing. Only junk has any.
fn content(object: FormId, component: FormId, forms: &Forms) -> u32 {
    let components = forms.misc_items.get(object).map_or(&[][..], |form| &form.data.components);
    components.iter().find(|(other, _)| other.id == component).map_or(0, |(_, count)| *count)
}

/// The name that players see of a thing or a component. It is empty if it has none.
pub(in crate::menus) fn title_of(id: FormId, forms: &Forms) -> &str {
    let component = || forms.components.get(id)?.data.title.as_deref();
    Thing::find(forms, id).map(Thing::title).or_else(component).unwrap_or_default()
}

/// The number that movies know a direction of a stick by.
pub(in crate::menus) fn number_of(direction: Direction) -> u32 {
    match direction {
        Direction::Up => 1,
        Direction::Right => 2,
        Direction::Down => 3,
        Direction::Left => 4,
    }
}

impl ConfirmMenu {
    /// What the movie shows in colors of the game, for whoever draws it.
    pub fn colored(&self) -> Option<&Colored> {
        self.colored.as_ref()
    }

    fn open<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let Some(root) = reach.movie.variable(ROOT).object().cloned() else { return };
        let colors = reach.engine.colors();
        let clip = Clip::new(reach.movie, root.clone());
        let mut colored = Colored::new(reach.movie, clip, &colors);
        colored.paint(reach.movie, Tint::Hud, 1.0, &colors);
        self.colored = Some(colored);
        reach.engine.set_shown(true);

        let Some(panel) = reach.movie.member(&root, "Confirm_mc").object().cloned() else { return };
        self.panel = Some(panel.clone());
        let Question { text, accept, about } = reach.engine.question();
        reach.movie.set_member(&panel, "confirmQuestion", text.into());
        reach.movie.set_member(&panel, "acceptButtonText", accept.into());
        for line in about.lines(reach.engine.forms()) {
            reach.invoke(self, &panel, "AddComponentSource", &line.show());
        }
        reach.invoke(self, &panel, "Build", &[]);
        if matches!(about, About::Lack { .. }) {
            reach.movie.set_member(&panel, "hasCancelButton", false.into());
        }
    }

    /// Lets the player go through the list with the left stick, which was in its middle before.
    pub fn push_stick<E: Host>(&mut self, direction: Direction, reach: &mut Reach<'_, E>) {
        if let Some(panel) = self.panel.clone() {
            reach.invoke(self, &panel, "onLeftThumbstickInput", &[number_of(direction).into()]);
        }
    }

    /// Closes the menu with an answer.
    fn decide<E: Host>(&mut self, is_yes: bool, host: &mut E) {
        if !is_yes {
            host.play("UIMenuCancel");
        }
        self.is_accepted = is_yes;
        let menu = GameMenu::ExamineConfirm.name();
        host.send(Message { menu, kind: MessageKind::Hide, payload: Payload::None });
    }
}

impl<E: Host> Menu<E> for ConfirmMenu {
    fn call(&mut self, function: &str, _: &[Value], reach: &mut Reach<'_, E>) -> Value {
        self.decide(function != "onCancelPress", reach.engine);
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show => self.open(reach),
            MessageKind::Hide | MessageKind::ForceHide => {
                reach.engine.set_shown(false);
                reach.engine.answer(self.is_accepted);
            }
            MessageKind::Update
            | MessageKind::ShowAgain
            | MessageKind::InventoryUpdate
            | MessageKind::InputDeviceChanged
            | MessageKind::Custom => {}
        }
        Reaction::Handled
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        let is = |name: &str| action.name.eq_ignore_ascii_case(name);
        let is_yes = match () {
            () if is("Accept") || is("Activate") => true,
            () if is("Cancel") => false,
            () => return false,
        };
        if action.is_released() {
            self.decide(is_yes, reach.engine);
        }
        true
    }
}
