//! Pages of a terminal.
//!
//! [`TerminalMenu`] is the menu on the screen of a terminal or of the Pip-Boy, `TerminalMenu`: it goes from page to page,
//! shows texts that appear letter by letter, and lets the player hack. [`buttons`] is a second menu in front of it, which
//! says what the keys do. What is on the pages, and the game of words itself, comes from whoever implements [`Host`].

pub mod buttons;
mod hacking;
mod host;
mod words;

use std::{sync::Arc, time::Duration};

use f4_core::name::Name;
use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind, Payload};

use self::{buttons::ButtonsMessage, hacking::Hacking};
pub use self::{
    host::{Access, Content, Entry, Host, Lit, LitKind, Outcome, Pace, Place, Tape},
    words::Word,
};
use crate::{
    menu::{Action, Depth, Features, Menu, MenuKind, Reach, Reaction, Surface},
    movie::{Input, Nobody, Object, Value},
    objects,
};

/// The name of the menu, and of its movie.
const MENU: &str = "TerminalMenu";
/// The path to what the menu is in the movie.
const ROOT: &str = "root1.TerminalBase_mc";
/// The menu with a question, such as which holotape to load.
const QUESTION: &str = "MessageBoxMenu";
/// The menu with the program of a holotape.
const PROGRAM: &str = "TerminalHolotapeMenu";

/// The functions that the movie calls.
const FUNCTIONS: [&str; 13] = [
    "RegisterTerminalElements",
    "PlaySound",
    "ActivateScrollSound",
    "OnMenuItemSelect",
    "GetHackingBoardCharWidth",
    "GetHackingBoardCharHeight",
    "GetDisplayImageTextureName",
    "SelectHackingWord",
    "ValidateHackingWord",
    "GetStartingListPosition",
    "GetNumGuesses",
    "GetDisplayRate",
    "HolotapeActivate",
];

/// What others tell the menu, as a text in a message of the kind [`MessageKind::Custom`].
mod told {
    /// Scripts are ready with what an entry does.
    pub const SCRIPTS_ARE_READY: &str = "TerminalRunResults";
    /// Somebody clicked the button that goes back.
    pub const BACK: &str = "BackLevel";
    /// Somebody clicked the button for holotapes.
    pub const TAPE: &str = "HolotapeActivate";
}

/// Says to the menu that scripts are ready with what [`Host::run`] told them.
pub fn scripts_are_ready() -> Message {
    told(MENU, Payload::Text(told::SCRIPTS_ARE_READY.into()))
}

/// Says to the menu which holotape the player wants to put in. What the number means is up to the [`Host`].
pub fn tape_is_chosen(number: u32) -> Message {
    told(MENU, Payload::Unsigned(number))
}

fn told(menu: &str, payload: Payload) -> Message {
    Message { menu: Name::new(menu), kind: MessageKind::Custom, payload }
}

fn hide(menu: &str) -> Message {
    Message { menu: Name::new(menu), kind: MessageKind::Hide, payload: Payload::None }
}

/// Where to go on the board of the game of words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Direction {
    Up,
    Right,
    Down,
    Left,
}

/// What the terminal answers to a choice while it is hacked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// This is the password.
    Accepted,
    /// It is not.
    Denied {
        /// How many letters are the same as in the password, at the same place.
        likeness: u32,
    },
    /// It is not, and that was the last try.
    LockedOut,
    /// Brackets removed a word that is not the password.
    DudRemoved,
    /// Brackets gave all tries back.
    TriesReset,
    /// This can not be chosen.
    Error,
}

/// A part of the screen, in the order in which the movie names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Header,
    Welcome,
    Body,
    /// What the terminal answers. The movie shows it by itself.
    #[expect(dead_code, reason = "the movie names it")]
    Response,
    List,
    Picture,
}

/// What the menu does now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    /// It was just opened.
    #[default]
    Opening,
    /// The player hacks.
    Hacking,
    /// The terminal shows how the player logs in.
    Login,
    /// There is something to choose.
    List,
    /// An entry shows a text.
    Text,
    /// An entry shows a picture.
    Picture,
    /// A holotape is loaded.
    Tape,
    /// Scripts do what an entry says, and then this comes.
    Waiting(After),
}

/// What comes after scripts did what an entry says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum After {
    Page,
    Text,
    Picture,
    Tape,
}

/// How long answers are shown.
const ANSWER_TIME: Duration = Duration::from_secs(5);

/// The game's half of `TerminalMenu`.
#[derive(Debug)]
pub struct TerminalMenu<T> {
    /// The menu in the movie.
    root: Option<Object>,
    /// The parts of the screen: see [`Part`].
    parts: Vec<Object>,
    mode: Mode,
    /// The page that is shown.
    page: Option<T>,
    /// The pages before it.
    history: Vec<T>,
    /// What can be chosen.
    entries: Vec<Entry<T>>,
    /// What was chosen last on each page.
    last_choices: Vec<(T, u32)>,
    hacking: Hacking,
    /// The picture that is shown, by its name for the movie.
    picture: Arc<str>,
    /// Whether the menu offers to stop the holotape, and not to play it.
    offers_stop: bool,
    /// Whether the holotape is played right away, without anything else.
    plays_tape_at_once: bool,
    /// Whether the player put the holotape in.
    has_inserted_tape: bool,
    /// Whether the button for holotapes does something.
    is_tape_button_on: bool,
    /// Whether the key that goes back was pressed since the menu is open. Before that, it may still be down from opening it.
    has_pressed_back: bool,
    /// How long the menu is open.
    now: Duration,
    /// When the sound of the hard drive comes again.
    drive_sound_at: Option<Duration>,
    /// Until when an answer is shown.
    answer_until: Option<Duration>,
    /// When the next step of the login comes.
    login_at: Option<Duration>,
    /// Until when scripts have time.
    scripts_until: Option<Duration>,
}

impl<T> Default for TerminalMenu<T> {
    fn default() -> Self {
        Self {
            root: None,
            parts: Vec::new(),
            mode: Mode::Opening,
            page: None,
            history: Vec::new(),
            entries: Vec::new(),
            last_choices: Vec::new(),
            hacking: Hacking::default(),
            picture: Arc::default(),
            offers_stop: false,
            plays_tape_at_once: false,
            has_inserted_tape: false,
            is_tape_button_on: false,
            has_pressed_back: false,
            now: Duration::ZERO,
            drive_sound_at: None,
            answer_until: None,
            login_at: None,
            scripts_until: None,
        }
    }
}

/// How the menu is registered. The terminal in the world has to show it, as it is drawn on its screen.
pub fn kind<E: Host<Terminal: 'static> + 'static>() -> MenuKind<E> {
    let features =
        Features::PAUSES | Features::NAVIGATES | Features::CURSOR_WITHOUT_GAMEPAD | Features::WALKING_IS_DIRECTION;
    let mut kind = MenuKind::new(MENU, ROOT, Depth::Terminal, features, FUNCTIONS, |_| {
        Box::new(TerminalMenu::<E::Terminal>::default())
    });
    kind.behavior.keys = Some(Context::VirtualController);
    kind.behavior.surface = Surface::Model(Name::new(MENU));
    kind
}

/// What the movie shows.
impl<T: Copy + PartialEq> TerminalMenu<T> {
    /// Calls a function of the menu in the movie.
    fn tell<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) -> Value {
        match self.root.clone() {
            Some(root) => reach.invoke(self, &root, function, arguments),
            None => Value::Undefined,
        }
    }

    fn set<E>(&self, reach: &mut Reach<'_, E>, name: &str, value: impl Into<Value>) {
        if let Some(root) = &self.root {
            reach.movie.set_member(root, name, value.into());
        }
    }

    fn show<E>(&self, reach: &mut Reach<'_, E>, part: Part, is_shown: bool) {
        if let Some(part) = self.parts.get(part as usize) {
            reach.movie.set_member(part, "visible", is_shown.into());
        }
    }

    fn show_header<E: Host<Terminal = T>>(&self, reach: &mut Reach<'_, E>) {
        let own = self.page.and_then(|page| reach.engine.header(page)).filter(|text| !text.is_empty());
        let header = own.unwrap_or_else(|| reach.engine.word(Word::HEADER));
        self.set(reach, "headerText", header);
        self.show(reach, Part::Header, true);
    }

    fn show_welcome<E: Host<Terminal = T>>(&self, reach: &mut Reach<'_, E>) {
        if let Some(first) = reach.engine.first() {
            let welcome = without_returns(&reach.engine.welcome(first));
            self.set(reach, "welcomeText", &*welcome);
            self.show(reach, Part::Welcome, true);
        }
    }

    /// Shows a text, which appears letter by letter.
    fn show_text<E>(&self, reach: &mut Reach<'_, E>, text: &str) {
        self.set(reach, "displayText", text);
        self.show(reach, Part::Body, true);
    }

    fn show_body<E: Host<Terminal = T>>(&self, page: T, reach: &mut Reach<'_, E>) {
        match reach.engine.body(page) {
            Some(text) => {
                self.disable_list(reach);
                self.show_text(reach, &without_returns(&text));
            }
            None => self.show(reach, Part::Body, false),
        }
    }

    fn show_picture<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>, file: &str) {
        let picture = Some(file).filter(|file| !file.is_empty()).and_then(|file| reach.engine.load_picture(file));
        let is_loaded = picture.is_some();
        if let Some(picture) = picture {
            self.picture = Arc::clone(&picture);
            self.tell(reach, "LoadDisplayImage", &[picture.into()]);
        }
        self.show(reach, Part::Picture, is_loaded);
    }

    /// Shows what the terminal does, or nothing any more.
    fn answer<E>(&mut self, reach: &mut Reach<'_, E>, text: &str, time: Duration) {
        self.set(reach, "responseText", text);
        self.answer_until = (!text.is_empty()).then(|| self.now + time);
    }

    /// Writes a line below the others while the player hacks.
    fn log<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>, text: impl Into<Value>, is_first: bool) {
        self.tell(reach, "PushResponseLog", &[text.into(), is_first.into()]);
    }

    /// Whether letters still appear.
    fn is_writing<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) -> bool {
        self.tell(reach, "IsTextAnimating", &[]).is_true()
    }

    /// Says what the button that goes back does now.
    fn name_exit<E: Host<Terminal = T>>(&self, reach: &mut Reach<'_, E>) {
        let goes_back = matches!(self.mode, Mode::Text | Mode::Picture) || !self.history.is_empty();
        reach.engine.send(ButtonsMessage::NameExit { goes_back }.into());
    }

    fn disable_list<E>(&self, reach: &mut Reach<'_, E>) {
        if let Some(list) = self.parts.get(Part::List as usize) {
            reach.movie.set_member(list, "disableInput", true.into());
        }
    }

    fn hide_list<E>(&self, reach: &mut Reach<'_, E>) {
        self.show(reach, Part::List, false);
        self.disable_list(reach);
    }

    /// The number of the entry that is chosen in the movie.
    fn selected<E>(&self, reach: &mut Reach<'_, E>) -> u32 {
        let list = self.parts.get(Part::List as usize);
        list.map_or(0, |list| reach.movie.member(list, "selectedIndex").unsigned())
    }

    /// Shows the page with its entries.
    fn show_page<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        let Some(page) = self.page else { return };
        self.show_body(page, reach);
        self.show_picture(reach, "");

        self.entries = reach.engine.entries(page);
        if reach.engine.first() == Some(page) && reach.engine.place() == Place::World && reach.engine.tape().is_some() {
            self.entries.push(self.tape_entry(page, reach.engine));
        }
        if let Some(list) = self.parts.get(Part::List as usize).cloned() {
            reach.movie.set_member(&list, "selectedIndex", Value::Integer(-1));
            if let Value::Object(shown) = reach.movie.member(&list, "entryList") {
                objects::clear(reach.movie, &shown);
                for entry in &self.entries {
                    let Value::Object(line) = reach.movie.create_object(None) else { continue };
                    let text = format!("[{}]", without_returns(&entry.text));
                    reach.movie.set_member(&line, "fullText", (&*text).into());
                    reach.movie.set_member(&line, "text", "".into());
                    objects::push(reach.movie, &shown, line.into());
                }
            }
            reach.movie.invoke(&list, "InvalidateData", &[], &mut Nobody);
        }
        self.show(reach, Part::List, true);
        self.tell(reach, "StartTimer", &[]);
    }

    fn tape_entry<E: Host<Terminal = T>>(&self, page: T, host: &E) -> Entry<T> {
        Entry {
            terminal: page,
            id: None,
            text: host.word(if self.offers_stop { Word::STOP_TAPE } else { Word::PLAY_TAPE }),
            response: Arc::default(),
            outcome: Outcome::Tape,
            goes_to_top: false,
            redraws: false,
        }
    }
}

/// Going from page to page.
impl<T: Copy + PartialEq> TerminalMenu<T> {
    fn open<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        self.root = reach.movie.variable(ROOT).object().cloned();
        reach.engine.open();
        self.page = reach.engine.first();
        if reach.engine.place() == Place::World {
            reach.engine.send(ButtonsMessage::show());
            reach.engine.send(ButtonsMessage::NameTape.into());
        }
        self.plays_tape_at_once =
            reach.engine.place() == Place::World && reach.engine.plays_tape_at_once() && reach.engine.tape().is_some();
        // The movie answers with its parts, and then the first page is shown.
        self.tell(reach, "RegisterTerminalElements", &[self.plays_tape_at_once.into()]);
        if self.plays_tape_at_once {
            self.load_tape(reach);
        }
    }

    fn take_parts<E: Host<Terminal = T>>(&mut self, parts: &[Value], reach: &mut Reach<'_, E>) {
        const NUMBER: usize = Part::Picture as usize + 1;

        let parts: Vec<_> = parts.iter().filter_map(|part| part.object().cloned()).collect();
        if parts.len() != NUMBER {
            return;
        }
        self.parts = parts;
        self.show_header(reach);
        match reach.engine.access() {
            Access::Free => self.go_to_list(reach),
            Access::Password => self.log_in(reach),
            Access::Locked => self.hack(reach),
        }
    }

    fn enter<E: Host<Terminal = T>>(&mut self, mode: Mode, reach: &mut Reach<'_, E>) {
        self.mode = mode;
        self.name_exit(reach);
    }

    /// Shows the page, whatever was there before.
    fn go_to_list<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        match self.mode {
            Mode::List | Mode::Waiting(_) => self.open_selected(reach),
            Mode::Text | Mode::Picture => {
                reach.engine.play("UITerminalCharEnter");
                self.answer(reach, "", ANSWER_TIME);
                self.show_page(reach);
            }
            Mode::Opening | Mode::Hacking | Mode::Login | Mode::Tape => {
                match self.mode {
                    Mode::Hacking => {
                        self.tell(reach, "SetDisplayMode", &[false.into()]);
                    }
                    Mode::Login => self.answer(reach, "", ANSWER_TIME),
                    Mode::Tape => self.show_header(reach),
                    _ => {}
                }
                self.show_welcome(reach);
                self.show_page(reach);
            }
        }
        self.enter(Mode::List, reach);
    }

    /// Goes where the chosen entry leads to.
    fn open_selected<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        let Some(entry) = self.entries.get(self.selected(reach) as usize) else { return };
        if let Outcome::Page(Some(page)) = entry.outcome {
            self.history.extend(self.page.replace(page));
            self.show_page(reach);
        } else if entry.goes_to_top {
            if reach.engine.place() != Place::Pipboy {
                self.page = reach.engine.first();
                self.history.clear();
                self.show_page(reach);
            } else {
                reach.engine.send(hide(MENU));
            }
        } else if entry.redraws {
            self.show_page(reach);
        }
    }

    fn log_in<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        self.show(reach, Part::Welcome, false);
        self.hide_list(reach);
        let words = [Word::LOGIN, Word::PASSWORD_REQUIRED].map(|word| reach.engine.word(word).to_ascii_uppercase());
        let password = "*".repeat(reach.engine.password_length());
        self.show_text(reach, &format!("> {}\n\n{}\n\n> {password}", words[0], words[1]));
        self.enter(Mode::Login, reach);
    }

    /// Does what the player wants with the chosen entry.
    fn choose_entry<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        let index = self.selected(reach);
        let Some(entry) = self.entries.get(index as usize).cloned() else { return };
        let after = match entry.outcome {
            Outcome::Page(_) => After::Page,
            Outcome::Text(_) => After::Text,
            Outcome::Picture(_) => After::Picture,
            Outcome::Tape => After::Tape,
        };
        self.scripts_until = Some(self.now + ANSWER_TIME);
        reach.engine.run(entry.terminal, entry.id);
        for sound in ["UITerminalCharEnter", "UITerminalHardDriveA", "UITerminalHardDriveB"] {
            reach.engine.play(sound);
        }
        self.drive_sound_at = Some(self.now + Duration::from_millis(500));
        if !entry.response.is_empty() {
            self.answer(reach, &entry.response, ANSWER_TIME);
        }
        if let Some(page) = self.page {
            self.last_choices.retain(|(other, _)| *other != page);
            self.last_choices.push((page, index));
        }
        self.hide_list(reach);
        self.enter(Mode::Waiting(after), reach);
    }

    /// Goes on after scripts did what an entry says.
    fn go_on<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        self.scripts_until = None;
        let Mode::Waiting(after) = self.mode else { return };
        let outcome = self.entries.get(self.selected(reach) as usize).map(|entry| entry.outcome.clone());
        match after {
            After::Page => self.go_to_list(reach),
            After::Text => {
                // Without a text, what was there stays.
                if let Some(Outcome::Text(text)) = outcome
                    && !text.is_empty()
                {
                    self.show_text(reach, &without_returns(&text));
                    self.hide_list(reach);
                }
                self.enter(Mode::Text, reach);
            }
            After::Picture => {
                if let Some(Outcome::Picture(file)) = outcome {
                    self.show_picture(reach, &file);
                    self.hide_list(reach);
                }
                self.enter(Mode::Picture, reach);
            }
            After::Tape => self.load_tape(reach),
        }
    }

    /// Goes back to where the player was before, or out.
    fn go_back<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) -> bool {
        if !self.has_pressed_back {
            return false;
        }
        if self.mode == Mode::Text {
            self.tell(reach, "FinishAnimatingText", &[]);
            self.go_to_list(reach);
        } else if self.history.is_empty() {
            reach.engine.send(hide(MENU));
        } else if self.mode == Mode::List {
            self.page = self.history.pop();
            self.name_exit(reach);
            self.show_page(reach);
        } else {
            return false;
        }
        true
    }

    /// Does what the player wants with the page as a whole.
    fn accept<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) -> bool {
        let mode = self.mode;
        match mode {
            Mode::Hacking if self.is_writing(reach) => {
                self.tell(reach, "FinishAnimatingText", &[]);
            }
            Mode::Hacking => return self.choose_word(reach),
            Mode::Login | Mode::Text => {
                if self.tell(reach, "IsDisplayTextDone", &[]).is_true() {
                    self.go_to_list(reach);
                } else {
                    self.tell(reach, "DisplayTextNextPage", &[]);
                }
            }
            Mode::Picture => self.go_to_list(reach),
            Mode::Opening | Mode::List | Mode::Tape | Mode::Waiting(_) => return false,
        }
        true
    }
}

/// Holotapes.
impl<T: Copy + PartialEq> TerminalMenu<T> {
    /// Loads the holotape, which takes a moment.
    fn load_tape<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        const LOADING_TIME: Duration = Duration::from_secs(2);

        if let Some(tape) = reach.engine.tape() {
            if tape.content == Content::Scene && tape.is_playing {
                self.offers_stop = reach.engine.pause_tape();
                self.show_page(reach);
                self.enter(Mode::List, reach);
                return;
            }
            if let Content::Pages(_) = tape.content {
                self.history.extend(self.page);
            }
            reach.engine.play("UITerminalHolotapeProgramLoad");
            for part in [Part::Header, Part::Welcome, Part::Body] {
                self.show(reach, part, false);
            }
            self.hide_list(reach);
            let text = reach.engine.word(Word::WAIT_FOR_HOLOTAPE);
            self.answer(reach, &text, if self.plays_tape_at_once { Duration::ZERO } else { LOADING_TIME });
            reach.engine.tell_tape_loaded();
        }
        self.enter(Mode::Tape, reach);
    }

    /// Plays the holotape, after it was loaded.
    fn play_tape<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        let Some(tape) = reach.engine.tape() else { return };
        match tape.content {
            Content::Scene => {
                reach.engine.play_tape();
                self.offers_stop = true;
                self.go_to_list(reach);
            }
            Content::Program(file) if file.to_ascii_lowercase().contains(".swf") => {
                reach.engine.show_program(&file);
                self.page = reach.engine.first();
            }
            Content::Pages(page) => {
                self.page = page.or_else(|| reach.engine.first());
                self.go_to_list(reach);
            }
            Content::Program(_) | Content::Other => {}
        }
    }

    /// Gives the holotape back to the player, or asks for one. Terminals on the Pip-Boy have no place for one.
    fn use_slot<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        if reach.engine.place() != Place::World {
            return;
        }
        if reach.engine.tape().is_some() {
            reach.engine.play("UITerminalHolotapeOut");
            reach.engine.eject_tape();
            reach.engine.send(ButtonsMessage::NameTape.into());
            self.show_page(reach);
        } else {
            reach.engine.ask_for_tape();
        }
    }

    fn insert_tape<E: Host<Terminal = T>>(&mut self, number: u32, reach: &mut Reach<'_, E>) {
        if reach.engine.insert_tape(number) {
            reach.engine.play("UITerminalHolotapeIn");
            reach.engine.send(ButtonsMessage::NameTape.into());
            self.has_inserted_tape = true;
            self.load_tape(reach);
        }
    }

    /// Notices that a holotape came to its end, or that the button for it is of use now.
    fn watch_tape<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        let is_at_first_page = self.mode == Mode::List && self.page == reach.engine.first();
        if is_at_first_page && self.offers_stop && reach.engine.tape().is_some_and(|tape| !tape.is_playing) {
            self.offers_stop = false;
            self.show_page(reach);
        }
        let is_of_use = reach.engine.has_slot() && is_at_first_page && !self.is_writing(reach);
        if is_of_use != self.is_tape_button_on {
            self.is_tape_button_on = is_of_use;
            reach.engine.send(ButtonsMessage::SwitchTape.into());
        }
    }
}

/// What goes on by itself.
impl<T: Copy + PartialEq> TerminalMenu<T> {
    /// Waits for letters and answers before the player gets in with a password.
    fn go_on_with_login<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        const BEFORE: Duration = Duration::from_millis(100);
        const MEANWHILE: Duration = Duration::from_secs(2);

        let is_due = self.login_at.is_some_and(|at| self.now > at);
        if self.answer_until.is_none() && !self.is_writing(reach) {
            if is_due {
                let text = reach.engine.word(Word::WAIT_FOR_LOGIN);
                self.answer(reach, &text, ANSWER_TIME);
                self.login_at = Some(self.now + MEANWHILE);
            } else if self.login_at.is_none() {
                self.login_at = Some(self.now + BEFORE);
            }
        } else if is_due {
            self.go_to_list(reach);
        }
    }
}

impl<E: Host> Menu<E> for TerminalMenu<E::Terminal> {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        /// How large a letter of the board is in the movie, in pixels.
        const LETTER: [u32; 2] = [39, 16];

        let argument = |index: usize| arguments.get(index).cloned().unwrap_or_default();
        match function {
            "RegisterTerminalElements" => self.take_parts(arguments, reach),
            "PlaySound" => reach.engine.play(&argument(0).text()),
            "ActivateScrollSound" if !self.plays_tape_at_once => reach.engine.set_scrolling(argument(0).is_true()),
            "OnMenuItemSelect" => self.choose_entry(reach),
            "GetHackingBoardCharWidth" => return LETTER[0].into(),
            "GetHackingBoardCharHeight" => return LETTER[1].into(),
            "GetDisplayImageTextureName" => return Arc::clone(&self.picture).into(),
            "SelectHackingWord" => self.point_at(argument(0).unsigned(), argument(1).unsigned(), reach),
            "ValidateHackingWord" => {
                if self.mode == Mode::Hacking {
                    self.choose_word(reach);
                }
            }
            "GetStartingListPosition" => {
                let last = self.last_choices.iter().find(|(page, _)| Some(*page) == self.page);
                return last.map_or(0, |(_, index)| *index).into();
            }
            "GetNumGuesses" => return reach.engine.tries().into(),
            "GetDisplayRate" => return reach.engine.pace().letters_per_second.cast_unsigned().into(),
            "HolotapeActivate" => self.use_slot(reach),
            _ => {}
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show => self.open(reach),
            MessageKind::Hide | MessageKind::ForceHide => {
                reach.engine.set_scrolling(false);
                reach.engine.close(self.has_inserted_tape);
                if self.mode == Mode::Hacking {
                    reach.engine.show_help("HackingExited");
                }
                if reach.engine.place() == Place::World {
                    reach.engine.send(hide(buttons::MENU));
                }
            }
            MessageKind::Custom => match &message.payload {
                Payload::Text(text) if **text == *told::SCRIPTS_ARE_READY => self.go_on(reach),
                Payload::Text(text) if **text == *told::BACK => {
                    self.has_pressed_back = true;
                    self.release("Cancel", reach);
                }
                Payload::Text(text) if **text == *told::TAPE => self.use_slot(reach),
                Payload::Unsigned(number) => self.insert_tape(*number, reach),
                _ => {}
            },
            _ => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn point(&mut self, input: Input, reach: &mut Reach<'_, E>) -> Reaction {
        if let Input::Key { code, is_down: true } = input
            && self.mode == Mode::Hacking
        {
            self.step(code, reach);
        }
        Reaction::Handled
    }

    fn wants(&self, action: &Action) -> bool {
        // Who may not use things in the world can still use the terminal.
        let is_allowed = !action.is_forbidden || *action.name == *"Activate";
        is_allowed && (action.is_new() || action.is_released() || *action.name == *"Cancel")
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        if reach.engine.is_pipboy_moving() || reach.is_open(Name::new(PROGRAM)) {
            return false;
        }
        let is_back = *action.name == *"Cancel";
        let is_handled = action.is_released() && self.release(&action.name, reach);
        self.has_pressed_back |= is_back && action.is_new();
        if !self.has_pressed_back {
            return is_handled;
        }
        let is_held = is_back && action.value != 0.0 && action.held >= reach.engine.pace().hold_to_close;
        if is_held || *action.name == *"Pipboy" && action.is_released() {
            reach.engine.send(hide(MENU));
        }
        is_handled
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        self.now = self.now.saturating_add(Duration::try_from_secs_f32(seconds).unwrap_or_default());
        let is_past = |time: Option<Duration>| time.is_some_and(|time| self.now >= time);
        if self.drive_sound_at.is_some_and(|at| self.now > at) {
            self.drive_sound_at = None;
            reach.engine.play("UITerminalHardDriveA");
            reach.engine.play("UITerminalHardDriveB");
        }
        let (is_answer_over, are_scripts_late) = (is_past(self.answer_until), is_past(self.scripts_until));
        let mode = self.mode;
        match mode {
            Mode::Hacking => self.go_on_hacking(reach),
            Mode::Login => self.go_on_with_login(reach),
            _ if is_answer_over && (self.plays_tape_at_once || !self.is_writing(reach)) => {
                self.answer(reach, "", ANSWER_TIME);
                if mode == Mode::Tape {
                    self.play_tape(reach);
                }
            }
            _ => {}
        }
        if are_scripts_late {
            self.scripts_until = None;
            reach.engine.send(scripts_are_ready());
        }
        self.watch_tape(reach);
    }
}

impl<T: Copy + PartialEq> TerminalMenu<T> {
    /// Does what a key is for, when it goes up. Says whether it was for the terminal.
    fn release<E: Host<Terminal = T>>(&mut self, key: &str, reach: &mut Reach<'_, E>) -> bool {
        match key {
            "Cancel" if reach.is_open(Name::new(QUESTION)) => {
                reach.engine.send(hide(QUESTION));
                true
            }
            _ if reach.is_open(Name::new(QUESTION)) => false,
            "Cancel" => self.go_back(reach),
            "Accept" | "Activate" => self.accept(reach),
            "XButton" if self.is_tape_button_on && !matches!(self.mode, Mode::Waiting(_)) => {
                self.use_slot(reach);
                true
            }
            _ => false,
        }
    }
}

/// Plugins have texts with both signs for the end of a line, of which movies need one.
fn without_returns(text: &str) -> String {
    text.replace('\r', "")
}
