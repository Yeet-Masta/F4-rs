//! The bar above all menus, `ButtonBarMenu`.

use std::sync::Arc;

use f4_core::name::Name;
use f4_world::{Message, MessageKind, Payload};

use super::{Request, State};
use crate::{
    menu::{Depth, Features, Menu, MenuKind, Reach, Reaction},
    movie::{Movie, Nobody, Object, Value},
    objects::{
        self, Clip,
        color::{Colored, GameColors, Tint},
    },
};

/// What the bar needs from the game.
pub trait Host {
    /// What menus want from the bar since this was last asked, in the order in which they asked.
    fn take_requests(&mut self) -> Vec<Request>;

    /// Somebody clicked a button, which [`MenuBar::click`](super::MenuBar::click) tells its menu.
    fn click(&mut self, menu: Name, index: usize);

    /// What is said about saving and loading, if that is different since this was last asked: a message, or that there is
    /// none any more.
    fn take_save_message(&mut self) -> Option<Option<SaveMessage>>;

    /// Whether the workshop is open, or about to open. It has the place of the message.
    fn is_workshop_open(&self) -> bool;

    /// Plays a sound of menus.
    fn play_sound(&mut self, sound: Name);

    /// The colors of the game.
    fn colors(&self) -> &GameColors;
}

/// What is said while the game saves or loads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveMessage {
    /// The text.
    pub text: Arc<str>,
    /// What is heard with it.
    pub sound: Option<Name>,
}

/// The name of the menu, and of its movie.
const MENU: &str = "ButtonBarMenu";
/// The functions by which the movie says that a button was clicked. The number of the button follows.
const CLICKED: &str = "ButtonBar.clicked.";

/// The game's half of `ButtonBarMenu`. It is opened when the game starts, and stays open.
#[derive(Debug, Default)]
pub struct ButtonBar {
    parts: Option<Parts>,
    /// The menu whose buttons are shown, and the buttons in this movie.
    shown: Option<(Name, Vec<Option<Object>>)>,
    has_save_message: bool,
    /// The colors of the game that it has now.
    colors: GameColors,
}

/// How the bar is registered among the menus.
pub fn kind<E: Host>() -> MenuKind<E> {
    const FUNCTIONS: [&str; 0] = [];
    MenuKind::new(MENU, "root1", Depth::ButtonBar, Features::ALLOWS_SAVING, FUNCTIONS, |_| {
        Box::new(ButtonBar::default())
    })
}

/// What opens the bar. The game sends this once, when it starts.
pub fn opening() -> Message {
    Message { menu: Name::new(MENU), kind: MessageKind::Show, payload: Payload::None }
}

/// What the bar works with in its movie.
#[derive(Debug)]
struct Parts {
    /// The list of buttons, which stays the same one.
    list: Object,
    bar: Colored,
    save_message: Option<(Colored, Clip)>,
}

impl Parts {
    fn find(movie: &mut dyn Movie, colors: &GameColors) -> Option<Self> {
        let root = Clip::at(movie, "root1")?;
        let list = movie.create_object(Some("Vector.<Shared.AS3.BSButtonHintData>")).object()?.clone();
        let bar = root.part(movie, "ButtonBarHolder_mc.ButtonHintBar_mc")?;
        let mut bar = Colored::new(movie, bar, colors);
        bar.paint(movie, Tint::Hud, 1.0, colors);

        let panel = root.part(movie, "PromptMenuPanel_mc.MessageHolder_mc");
        let save_message = panel.and_then(|panel| {
            let mut panel = Colored::new(movie, panel, colors);
            panel.paint(movie, Tint::Hud, 1.0, colors);
            panel.clip.place(movie, |placement| placement.is_visible = false);
            let text = panel.clip.part(movie, "textField")?;
            text.show_text(movie, "");
            Some((panel, text))
        });
        Some(Self { list, bar, save_message })
    }

    /// Tells the movie that the list is different.
    fn announce(&self, movie: &mut dyn Movie) {
        movie.invoke(self.bar.clip.object(), "SetButtonHintData", &[self.list.clone().into()], &mut Nobody);
    }
}

impl ButtonBar {
    /// Whether any menu has its buttons here. Only then the mouse is shown for the bar, and it looks at what the player
    /// does.
    pub fn is_used(&self) -> bool {
        self.shown.is_some()
    }

    /// The parts that the game colors: the bar, and the message about saving.
    pub fn colored(&self) -> impl Iterator<Item = &Colored> {
        self.parts
            .iter()
            .flat_map(|parts| [Some(&parts.bar), parts.save_message.as_ref().map(|(panel, _)| panel)])
            .flatten()
    }

    /// Takes over new colors of the game.
    fn recolor(&mut self, movie: &mut dyn Movie, colors: &GameColors) {
        self.colors = *colors;
        if let Some(parts) = &mut self.parts {
            parts.bar.recolor(movie, colors);
            if let Some((panel, _)) = &mut parts.save_message {
                panel.recolor(movie, colors);
            }
        }
    }

    /// Finds the parts of the bar in its movie, which has to be ready.
    pub fn open(&mut self, movie: &mut dyn Movie, colors: &GameColors) {
        self.colors = *colors;
        self.parts = Parts::find(movie, colors);
    }

    /// Does what a menu wants.
    pub fn take(&mut self, request: Request, movie: &mut dyn Movie) {
        let Some(parts) = &mut self.parts else { return };
        match request {
            Request::Show { menu, tint, buttons } => {
                if let Some(tint) = tint {
                    parts.bar.paint(movie, tint, 1.0, &self.colors);
                }
                objects::clear(movie, &parts.list);
                let mut made = Vec::with_capacity(buttons.len());
                for (index, button) in buttons.iter().enumerate() {
                    let button = button.create(movie, &mut Nobody);
                    if let Some(button) = &button {
                        let clicked = movie.create_function(&format!("{CLICKED}{index}"));
                        movie.set_member(button, "onTextClick", clicked);
                        objects::push(movie, &parts.list, button.clone().into());
                    }
                    made.push(button);
                }
                parts.announce(movie);
                self.shown = Some((menu, made));
            }
            Request::Change { menu, index, state } => self.change(menu, index, &state, movie),
            Request::Hide { menu } => {
                if self.shown.take_if(|(owner, _)| *owner == menu).is_some() {
                    objects::clear(movie, &parts.list);
                    parts.announce(movie);
                }
            }
        }
    }

    fn change(&self, menu: Name, index: usize, state: &State, movie: &mut dyn Movie) {
        if let Some((owner, buttons)) = &self.shown
            && *owner == menu
            && let Some(Some(button)) = buttons.get(index)
        {
            state.write(movie, button);
        }
    }

    /// The button that was clicked, if this is what the function means.
    pub fn clicked(&self, function: &str) -> Option<(Name, usize)> {
        let index = function.strip_prefix(CLICKED)?.parse().ok()?;
        self.shown.as_ref().filter(|(_, buttons)| index < buttons.len()).map(|(menu, _)| (*menu, index))
    }

    /// Shows what is said about saving and loading, or nothing any more.
    pub fn set_save_message(&mut self, text: Option<&str>, movie: &mut dyn Movie) {
        self.has_save_message = text.is_some();
        let Some((panel, field)) = self.parts.as_ref().and_then(|parts| parts.save_message.as_ref()) else { return };
        if text.is_none() {
            panel.clip.place(movie, |placement| placement.is_visible = false);
        }
        movie.invoke(panel.clip.object(), "SetIsDirty", &[], &mut Nobody);
        field.show_text(movie, text.unwrap_or_default());
    }

    /// Shows the message about saving, if there is one, unless the workshop has its place.
    pub fn make_room(&self, is_workshop_open: bool, movie: &mut dyn Movie) {
        if let Some((panel, _)) = self.parts.as_ref().and_then(|parts| parts.save_message.as_ref())
            && self.has_save_message
        {
            panel.clip.place(movie, |placement| placement.is_visible = !is_workshop_open);
        }
    }
}

impl<E: Host> Menu<E> for ButtonBar {
    fn call(&mut self, function: &str, _: &[Value], reach: &mut Reach<'_, E>) -> Value {
        if let Some((menu, index)) = self.clicked(function) {
            reach.engine.click(menu, index);
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show => {
                self.open(reach.movie, reach.engine.colors());
                Reaction::Handled
            }
            // Nobody closes it.
            MessageKind::Hide => Reaction::Handled,
            MessageKind::ShowAgain
            | MessageKind::ForceHide
            | MessageKind::Update
            | MessageKind::InventoryUpdate
            | MessageKind::InputDeviceChanged
            | MessageKind::Custom => Reaction::PassOn,
        }
    }

    fn update(&mut self, _: f32, reach: &mut Reach<'_, E>) {
        let Reach { movie, engine, .. } = reach;
        if *engine.colors() != self.colors {
            self.recolor(*movie, engine.colors());
        }
        for request in engine.take_requests() {
            self.take(request, *movie);
        }
        if let Some(message) = engine.take_save_message() {
            self.set_save_message(message.as_ref().map(|message| &*message.text), *movie);
            if let Some(sound) = message.and_then(|message| message.sound) {
                engine.play_sound(sound);
            }
        }
        self.make_room(engine.is_workshop_open(), *movie);
    }
}
