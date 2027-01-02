//! What terminals need from the rest of the game.

use std::sync::Arc;

use f4_core::settings::settings;
use f4_world::Message;

use super::{Answer, Direction, Word};

settings! {
    /// How terminals feel.
    pub struct Pace {
        /// Letters that appear in a second. The movie asks for it.
        letters_per_second: i32 = Game("iTerminalDisplayRate", 60),
        /// Seconds after which a key that goes back closes the terminal, if it is still down.
        hold_to_close: f32 = Game("fTerminalHoldButtonClose", 0.5),
    }
}

/// What the menu of a terminal needs from the rest of the game.
///
/// Texts come as they are in the records, with what stands for names and values filled in.
pub trait Host {
    /// Which terminal something is about. A page that an entry opens is a terminal of its own.
    type Terminal: Copy + PartialEq;

    /// Sends a message to a menu.
    fn send(&mut self, message: Message);

    /// Plays a sound of menus.
    fn play(&mut self, sound: &str);

    /// Begins or ends the sound of letters that appear, `UITerminalCharScrollLP`.
    fn set_scrolling(&mut self, is_scrolling: bool);

    /// The text of a game setting.
    fn word(&self, word: Word) -> Arc<str>;

    /// The settings of the menu.
    fn pace(&self) -> Pace;

    /// The terminal opens: shows the menu on its screen or that of the Pip-Boy, switches the HUD to its mode
    /// `TerminalMode`, and ends effects on the picture.
    fn open(&mut self);

    /// The terminal closes: the player gets up, or puts the Pip-Boy away, and everything is as it was before
    /// [`Self::open`]. A holotape stops. The player gets it back if `takes_tape`, which is if they put it in themselves, or
    /// if it belongs to a quest.
    fn close(&mut self, takes_tape: bool);

    /// Whether the Pip-Boy is just being raised or put away, so that keys are not for the terminal.
    fn is_pipboy_moving(&self) -> bool;

    /// Somebody did something for which there may be help, such as `HackingEntered`.
    fn show_help(&mut self, event: &'static str);

    /// The terminal that is used, which [`Self::place`] has.
    fn first(&self) -> Option<Self::Terminal>;

    /// How one gets in.
    fn access(&self) -> Access;

    /// Where the terminal is.
    fn place(&self) -> Place;

    /// Its text at the top, if it has one of its own.
    fn header(&self, terminal: Self::Terminal) -> Option<Arc<str>>;

    /// What it says at first.
    fn welcome(&self, terminal: Self::Terminal) -> Arc<str>;

    /// Its text, if it shows one now.
    fn body(&mut self, terminal: Self::Terminal) -> Option<Arc<str>>;

    /// What can be chosen now. The [first](Self::first) one also has the entries of terminals that belong to what it is
    /// linked with.
    fn entries(&mut self, terminal: Self::Terminal) -> Vec<Entry<Self::Terminal>>;

    /// Tells scripts that an entry was chosen. When they are ready, the menu has to get [`super::scripts_are_ready`].
    fn run(&mut self, terminal: Self::Terminal, id: Option<u16>);

    /// Loads a picture, and gives the name by which the movie can show it.
    fn load_picture(&mut self, file: &str) -> Option<Arc<str>>;

    /// Whether the terminal has a place for a holotape.
    fn has_slot(&self) -> bool;

    /// The holotape in the terminal, or the one that the player plays if the terminal is on the Pip-Boy.
    fn tape(&self) -> Option<Tape<Self::Terminal>>;

    /// Whether the terminal plays its holotape right after it was opened, by the label for that.
    fn plays_tape_at_once(&self) -> bool;

    /// Begins to play the scene on the holotape.
    fn play_tape(&mut self);

    /// Lets the scene on the holotape stop or go on, and says whether it goes on now.
    fn pause_tape(&mut self) -> bool;

    /// Tells scripts that the holotape is loaded.
    fn tell_tape_loaded(&mut self);

    /// Opens the program of a holotape in front of this menu, and counts it for the statistics.
    fn show_program(&mut self, file: &str);

    /// Stops the holotape, and gives it back to the player.
    fn eject_tape(&mut self);

    /// Asks the player which holotape to put in, or says that there is none. The answer comes as [`super::tape_is_chosen`].
    fn ask_for_tape(&mut self);

    /// Puts a holotape of the player in, by the number that [`super::tape_is_chosen`] had. Says whether it is there.
    fn insert_tape(&mut self, number: u32) -> bool;

    /// Begins the game of words, and gives its board.
    fn begin_hacking(&mut self) -> Arc<str>;

    /// The board of the game of words.
    fn board(&self) -> Arc<str>;

    /// How many more words the player may choose.
    fn tries(&self) -> u32;

    /// How many letters the password has.
    fn password_length(&self) -> usize;

    /// Points at what is next on the board, and says whether there was something.
    fn step(&mut self, direction: Direction) -> bool;

    /// Points at a letter of the board's text, by its number and its line. Says whether that is another one than before.
    fn point_at(&mut self, letter: u32, line: u32) -> bool;

    /// What the player points at.
    fn lit(&self) -> Lit;

    /// Chooses what the player points at.
    ///
    /// With [`Answer::Accepted`], the terminal is open from now on: it gives experience, and quests, scripts and statistics
    /// hear of it. With [`Answer::LockedOut`], the player cannot try this terminal again for a while. Quests hear of each
    /// wrong word too.
    fn choose(&mut self) -> Answer;
}

/// Where a terminal is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// It stands in the world.
    World,
    /// A script shows it on the Pip-Boy.
    Pipboy,
    /// It is on a holotape that the player plays on the Pip-Boy.
    Tape,
}

/// How one gets into a terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// It is open.
    Free,
    /// It is open, as the player has the key that belongs to it: the terminal shows how they log in.
    Password,
    /// It has to be hacked.
    Locked,
}

/// Something that can be chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry<T> {
    /// The terminal that has it.
    pub terminal: T,
    /// The number by which scripts know it.
    pub id: Option<u16>,
    /// What it is called.
    pub text: Arc<str>,
    /// What the terminal says while it does it, or nothing.
    pub response: Arc<str>,
    /// What comes then.
    pub outcome: Outcome<T>,
    /// Whether it leads back to the first page.
    pub goes_to_top: bool,
    /// Whether the page is shown anew after it, as it may be different.
    pub redraws: bool,
}

/// What comes when an entry was chosen.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome<T> {
    /// Another page, or none, if only scripts do something.
    Page(Option<T>),
    /// A text.
    Text(Arc<str>),
    /// A picture, which is a file.
    Picture(Arc<str>),
    /// The holotape in the terminal.
    Tape,
}

/// A holotape.
#[derive(Clone, Debug, PartialEq)]
pub struct Tape<T> {
    /// Its name.
    pub name: Arc<str>,
    /// What is on it.
    pub content: Content<T>,
    /// Whether it plays now.
    pub is_playing: bool,
}

/// What is on a holotape.
#[derive(Clone, Debug, PartialEq)]
pub enum Content<T> {
    /// A scene, in which people speak.
    Scene,
    /// A program, which is a movie.
    Program(Arc<str>),
    /// Pages of a terminal.
    Pages(Option<T>),
    /// Something that terminals do not play, such as a sound.
    Other,
}

/// What the player points at while hacking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lit {
    /// What kind of thing it is.
    pub kind: LitKind,
    /// The number of its first letter in the text of the board.
    pub start: u32,
    /// Its letters, up to the end of the line.
    pub letters: Arc<str>,
    /// The same for the next line, if a word goes on there.
    pub rest: Option<(u32, Arc<str>)>,
}

/// What kind of thing is pointed at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LitKind {
    /// A word.
    Word,
    /// Brackets with all between them.
    Brackets,
    /// A single letter.
    Letter,
}
