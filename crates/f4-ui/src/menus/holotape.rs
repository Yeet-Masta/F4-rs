//! Programs on holotapes, such as games. Each is a movie of its own, on the Pip-Boy or on the screen of a terminal.
//!
//! What a program saves is in [`Saved`]. Other holotapes have a voice, which is only heard, or pages of a
//! [terminal](super::terminal).

use std::sync::Arc;

use f4_core::name::Name;
use f4_forms::FormId;
use f4_world::{Message, MessageKind, Payload};

use crate::{
    hud::{message::set_mode, modes::Mode},
    menu::{Action, Depth, Features, Menu, MenuKind, Menus, Reach, Reaction, Surface},
    movie::{Object, Value},
    names::{GameMenu, Named, Word},
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1";

/// The functions that programs call.
const FUNCTIONS: [&str; 17] = [
    "executeCommand",
    "notifyScripts",
    "closeHolotape",
    "playSound",
    "registerSound",
    "playRegisteredSound",
    "pauseRegisteredSound",
    "stopRegisteredSound",
    "getTextReplaceID",
    "getTextReplaceValue",
    "getHighscore",
    "setHighscore",
    "getSaveData",
    "setSaveData",
    "playActionAnim",
    "playLeftAnim",
    "playRightAnim",
];

/// What plays the holotape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    /// The Pip-Boy.
    Pipboy,
    /// A terminal in the world.
    Terminal,
}

impl Device {
    fn menu(self) -> GameMenu {
        match self {
            Self::Pipboy => GameMenu::PipboyHolotape,
            Self::Terminal => GameMenu::TerminalHolotape,
        }
    }
}

/// What the menu needs from the rest of the game.
pub trait Host {
    /// A sound that a program uses again and again.
    type Sound;

    /// Sends a message to a menu.
    fn send(&mut self, message: Message);

    /// Plays a sound of menus.
    fn play(&mut self, sound: &str);

    /// Loads the sound of a record, by the name that the editor has for it. Nothing is heard yet.
    fn load_sound(&mut self, name: &str) -> Option<Self::Sound>;

    /// Does something with a sound that is [loaded](Self::load_sound).
    fn control(&mut self, sound: &Self::Sound, control: Control);

    /// Makes other sounds quieter while a program runs, or not any more: the setting for `HolotapeProgram` among those
    /// for groups of sounds.
    fn set_quiet(&mut self, is_quiet: bool);

    /// Shows the movie on what plays the holotape, in the place of what was there.
    fn show_program(&mut self, device: Device);

    /// Shows the pages of the terminal again.
    fn hide_program(&mut self);

    /// Runs a line of the console.
    fn run_command(&mut self, line: &str);

    /// Tells scripts what the program says: `HolotapeSpoke`. Who listens knows what the number is for.
    fn tell_scripts(&mut self, text: &str, number: f32);

    /// The form that stands for a name in the texts of the terminal. There is none without a terminal.
    fn named_form(&self, name: &str) -> Option<FormId>;

    /// What the same form is in a text: the number of a global, and otherwise its name.
    fn named_value(&self, name: &str) -> Value;

    /// A number of the statistics, or 0.
    fn statistic(&self, name: &str) -> i32;

    /// Changes a number of the statistics, as one of a game on a holotape, and tells who listens.
    fn set_statistic(&mut self, name: &str, value: i32);

    /// What programs saved.
    fn saved(&mut self) -> &mut Saved;

    /// Lets the player press a button of the Pip-Boy.
    fn press(&mut self, button: Button);

    /// Where the sticks of the gamepad were moved to since this was last asked.
    fn take_sticks(&mut self) -> Vec<Stick>;
}

/// What becomes of a sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// It can be heard, or goes on.
    Play,
    /// It waits.
    Pause,
    /// It ends. It can be played again.
    Stop,
    /// It is not needed any more.
    Release,
}

/// A button of the Pip-Boy, with the animation that goes with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// `ActionPipboySelect`
    Select,
    /// `ActionPipboyTabPrevious`
    Left,
    /// `ActionPipboyTab`
    Right,
}

/// Where a stick of the gamepad is now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stick {
    /// Whether it is the left one.
    pub is_left: bool,
    /// How far it is to the right, from -1 to 1.
    pub x: f32,
    /// How far it is up, from -1 to 1.
    pub y: f32,
}

/// What programs saved, such as how far the player came in a game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saved(Vec<(Name, Arc<str>)>);

impl Saved {
    /// What was saved under a name.
    pub fn get(&self, name: Name) -> Option<&Arc<str>> {
        self.0.iter().find(|(other, _)| *other == name).map(|(_, value)| value)
    }

    /// Saves something under a name, in the place of what was there.
    pub fn set(&mut self, name: Name, value: Arc<str>) {
        match self.0.iter_mut().find(|(other, _)| *other == name) {
            Some((_, old)) => *old = value,
            None => self.0.push((name, value)),
        }
    }

    /// All of it in the order in which it came, as saves have it. To load it, [set](Self::set) one after the other.
    pub fn iter(&self) -> impl Iterator<Item = (Name, &str)> {
        self.0.iter().map(|(name, value)| (*name, &**value))
    }
}

/// Runs a program: registers the menu for its movie, and gives the message that opens it.
///
/// `program` is the name of a file in `Programs`, with its ending.
pub fn open<E: Host<Sound: 'static> + 'static>(program: &str, device: Device, menus: &mut Menus<E>) -> Message {
    menus.add(device.menu().name(), kind(program, device));
    message(device.menu(), MessageKind::Show)
}

/// How the menu for a program is registered.
pub fn kind<E: Host<Sound: 'static> + 'static>(program: &str, device: Device) -> MenuKind<E> {
    let features =
        Features::PAUSES | Features::NAVIGATES | Features::SHOWN_UNDER_PAUSE | Features::WALKING_IS_DIRECTION;
    let open = move |_: &mut E| Box::new(HolotapeMenu::<E::Sound>::new(device)) as Box<dyn Menu<E>>;
    let mut kind = MenuKind::new(program.to_owned(), ROOT, Depth::Terminal, features, FUNCTIONS, open);
    // A terminal has one screen for its pages and its programs.
    kind.behavior.surface = Surface::Model(match device {
        Device::Pipboy => Word::FlatScreenModel.name(),
        Device::Terminal => GameMenu::Terminal.name(),
    });
    kind
}

/// Says to the menus for programs that the menu that stops the game opened, or closed.
pub fn pause_menu_toggled(is_open: bool) -> [Message; 2] {
    [Device::Pipboy, Device::Terminal]
        .map(|device| Message { payload: Payload::Bool(is_open), ..message(device.menu(), MessageKind::Custom) })
}

fn message(menu: GameMenu, kind: MessageKind) -> Message {
    Message { menu: menu.name(), kind, payload: Payload::None }
}

/// The game's half of `PipboyHolotapeMenu` and `TerminalHolotapeMenu`.
#[derive(Debug)]
pub struct HolotapeMenu<S> {
    device: Device,
    /// The program in the movie.
    root: Option<Object>,
    /// Whether the program asks for the mouse, by its variable `UseOwnCursor`.
    uses_cursor: bool,
    /// Whether it is a game, by its variable `IsMiniGame`. It asks before it ends, and pauses.
    is_game: bool,
    /// Whether the Pip-Boy was open before. Otherwise it opens when the program ends.
    was_pipboy_open: bool,
    /// The sounds that it has registered. It knows them by their numbers.
    sounds: Vec<S>,
}

impl<S> HolotapeMenu<S> {
    fn new(device: Device) -> Self {
        Self { device, root: None, uses_cursor: false, is_game: false, was_pipboy_open: false, sounds: Vec::new() }
    }

    fn open<E: Host<Sound = S>>(&mut self, reach: &mut Reach<'_, E>) {
        self.root = reach.movie.variable(ROOT).object().cloned();
        self.tell(reach, "InitProgram", &[]);
        if let Some(root) = &self.root {
            self.uses_cursor = reach.movie.member(root, "UseOwnCursor").is_true();
            self.is_game = reach.movie.member(root, "IsMiniGame").is_true();
        }
        if self.uses_cursor {
            reach.cursor.show();
        }
        if self.device == Device::Pipboy {
            self.was_pipboy_open = reach.is_open(GameMenu::Pipboy.name());
            reach.engine.send(set_mode(Mode::Holotape, true).into());
        }
        reach.engine.set_quiet(true);
        reach.engine.show_program(self.device);
    }

    fn close<E: Host<Sound = S>>(&mut self, reach: &mut Reach<'_, E>) {
        reach.engine.set_quiet(false);
        if self.device == Device::Pipboy {
            reach.engine.send(set_mode(Mode::Holotape, false).into());
        }
        for sound in self.sounds.drain(..) {
            reach.engine.control(&sound, Control::Release);
        }
        if std::mem::take(&mut self.uses_cursor) {
            reach.cursor.hide();
        }
    }

    /// Ends the program, as the player wants it.
    fn quit<E: Host<Sound = S>>(&mut self, reach: &mut Reach<'_, E>) {
        match self.device {
            Device::Pipboy => {
                if !self.was_pipboy_open {
                    let show = message(GameMenu::Pipboy, MessageKind::Show);
                    reach.engine.send(Message { payload: Payload::Bool(true), ..show });
                }
                reach.engine.send(message(self.device.menu(), MessageKind::Hide));
            }
            Device::Terminal => {
                reach.engine.send(message(self.device.menu(), MessageKind::Hide));
                reach.engine.play("UITerminalHolotapeProgramQuit");
                reach.engine.hide_program();
            }
        }
    }

    /// Calls a function of the program.
    fn tell<E: Host<Sound = S>>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) -> Value {
        let Some(root) = self.root.clone() else { return Value::Undefined };
        reach.invoke(self, &root, function, arguments)
    }

    fn control<E: Host<Sound = S>>(&self, number: &Value, control: Control, reach: &mut Reach<'_, E>) {
        let sound = usize::try_from(number.integer()).ok().and_then(|number| self.sounds.get(number));
        if let Some(sound) = sound {
            reach.engine.control(sound, control);
        }
    }

    /// Hands on what the program says to scripts, and to the terminal that plays it.
    fn speak<E: Host<Sound = S>>(&self, text: &Arc<str>, number: Option<f32>, reach: &mut Reach<'_, E>) {
        reach.engine.tell_scripts(text, number.unwrap_or_default());
        if self.device == Device::Terminal {
            let payload = match number {
                None => Payload::Text(Arc::clone(text)),
                Some(number) => Payload::Named(Name::new(text), Box::new(Payload::Number(number))),
            };
            reach.engine.send(Message { payload, ..message(GameMenu::Terminal, MessageKind::Custom) });
        }
    }
}

fn is_number(value: &Value) -> bool {
    matches!(value, Value::Integer(_) | Value::Unsigned(_) | Value::Number(_))
}

/// The number of a form without that of its plugin, as scripts of programs know it.
fn number_in_plugin(form: FormId) -> u32 {
    /// The first byte of the numbers of all light plugins.
    const LIGHT: u32 = 0xfe;
    form.0 & if form.0 >> 24 == LIGHT { 0xfff } else { 0xff_ffff }
}

impl<E: Host> Menu<E> for HolotapeMenu<E::Sound> {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match (function, arguments) {
            ("executeCommand", [Value::Text(line)]) => reach.engine.run_command(line),
            ("notifyScripts", [Value::Text(text)]) => self.speak(text, None, reach),
            ("notifyScripts", [Value::Text(text), number]) if is_number(number) => {
                self.speak(text, Some(number.number()), reach);
            }
            ("closeHolotape", _) => self.quit(reach),
            ("playSound", [Value::Text(sound)]) => reach.engine.play(sound),
            ("registerSound", [Value::Text(name)]) => self.sounds.extend(reach.engine.load_sound(name)),
            ("playRegisteredSound", [number]) => self.control(number, Control::Play, reach),
            ("pauseRegisteredSound", [number]) => self.control(number, Control::Pause, reach),
            ("stopRegisteredSound", [number]) => self.control(number, Control::Stop, reach),
            ("getTextReplaceID", [Value::Text(name)]) => {
                return reach.engine.named_form(name).map_or(Value::Undefined, |form| number_in_plugin(form).into());
            }
            ("getTextReplaceValue", [Value::Text(name)]) => return reach.engine.named_value(name),
            ("getHighscore", [Value::Text(name)]) => {
                let score = reach.engine.statistic(name).cast_unsigned();
                self.tell(reach, "SetHighscore", &[score.into()]);
            }
            ("setHighscore", [Value::Text(name), score]) if is_number(score) => {
                let score = score.integer();
                if score > reach.engine.statistic(name) {
                    reach.engine.set_statistic(name, score);
                }
            }
            ("getSaveData", [Value::Text(name)]) => {
                let saved = reach.engine.saved().get(Name::new(name)).cloned();
                self.tell(reach, "SetSaveData", &[saved.unwrap_or_default().into()]);
            }
            ("setSaveData", [Value::Text(name), Value::Text(value)]) => {
                reach.engine.saved().set(Name::new(name), Arc::clone(value));
            }
            ("playActionAnim", _) => reach.engine.press(Button::Select),
            ("playLeftAnim", _) => reach.engine.press(Button::Left),
            ("playRightAnim", _) => reach.engine.press(Button::Right),
            _ => {}
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match (message.kind, &message.payload) {
            (MessageKind::Show, _) => self.open(reach),
            (MessageKind::Hide | MessageKind::ForceHide, _) => self.close(reach),
            // The menu that stops the game opened, or closed.
            (MessageKind::Custom, Payload::Bool(is_paused)) => {
                if self.is_game {
                    self.tell(reach, "Pause", &[(*is_paused).into()]);
                }
            }
            _ => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn wants(&self, action: &Action) -> bool {
        // Games need the key for jumping also where the player may not jump.
        let is_allowed = !action.is_forbidden || action.name.eq_ignore_ascii_case("Jump");
        is_allowed && (action.is_new() || action.is_released())
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        if !action.is_released() || !action.name.eq_ignore_ascii_case("Cancel") {
            return false;
        }
        if self.is_game {
            self.tell(reach, "ConfirmQuit", &[]);
            return false;
        }
        // A program can use the key itself.
        if self.tell(reach, "HandleCancelPress", &[]) == Value::Bool(true) {
            return false;
        }
        self.quit(reach);
        true
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        for Stick { is_left, x, y } in reach.engine.take_sticks() {
            // Others get the sticks as keys.
            if self.is_game && self.uses_cursor {
                let function = if is_left { "OnLeftStickInput" } else { "OnRightStickInput" };
                self.tell(reach, function, &[x, -y, seconds].map(|number| Value::Number(number.into())));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use f4_forms::FormId;

    use super::{Saved, number_in_plugin};

    #[test]
    fn programs_find_what_they_saved_by_its_name() {
        let mut saved = Saved::default();
        for (name, value) in [("Grognak", "1"), ("Pipfall", "2"), ("GROGNAK", "Three")] {
            saved.set(Name::new(name), value.into());
        }
        let all: Vec<_> = saved.iter().map(|(name, value)| (name, value.to_owned())).collect();
        assert_eq!(all, [(Name::new("grognak"), "Three".to_owned()), (Name::new("Pipfall"), "2".to_owned())]);
        assert_eq!(saved.get(Name::new("other")), None);
    }

    #[test]
    fn numbers_of_forms_lose_their_plugin() {
        assert_eq!([0x0201_2345, 0xfe01_2345].map(|id| number_in_plugin(FormId(id))), [0x1_2345, 0x345]);
    }
}
