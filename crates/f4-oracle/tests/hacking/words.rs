//! The game of words: the same board for the same dice, and the same answer to each choice.

use std::{cell::Cell, ffi::c_void, fs, path::PathBuf};

use f4_core::{formulas::locks::password_length, random::Random};
use f4_formats::archive::Archive;
use f4_gameplay::hacking::{self, Answer, Dictionary, Direction, Hacking, Pointed, Rules, board};
use f4_oracle::{
    data,
    game::{Game, game},
};

use super::border::{
    self, Address, Replacement, call, field, heard, nothing, play, reset_clock, say, set_field, text_at, value,
};

/// Global variables of the game.
mod global {
    pub const PLAYER: usize = 0x1_45aa_4388;
    pub const TERMINAL: usize = 0x1_45a6_8e40;
    pub const MENU_IN_MOVIE: usize = 0x1_45a6_8e60;
    pub const DICTIONARY: usize = 0x1_45a6_8e80;
    pub const WORDS: usize = 0x1_45a6_8e98;
    pub const USED_BRACKETS: usize = 0x1_45a6_8ec8;
    pub const BOARD: usize = 0x1_45a6_8ee0;
    pub const PASSWORD: usize = 0x1_4378_290c;
    pub const WORD: usize = 0x1_4378_2938;
    pub const BRACKETS_END: usize = 0x1_4378_293c;
    pub const TRIES: usize = 0x1_4378_2940;
    pub const FLAGS: usize = 0x1_45a6_8d46;
    pub const PLACE: usize = 0x1_45a6_8d50;
    /// Where the game finds `GetTickCount64`.
    pub const CLOCK: usize = 0x1_42c1_7510;
}

/// Bits of the flags of the game.
const HAS_BEGUN: u8 = 1;
const IS_LOCKED_OUT: u8 = 4;
/// Stands for no word, and for no brackets.
const NONE: u32 = u32::MAX;
/// Stands for the menu in the movie.
const MENU: u64 = 7;

/// What the game is told about the terminal and the player.
#[derive(Clone, Copy, Debug, Default)]
pub struct Case {
    pub level: u32,
    pub words: u32,
    pub allowed: f32,
}

thread_local! {
    pub static CASE: Cell<Case> = const { Cell::new(Case { level: 0, words: 0, allowed: 0.0 }) };
}

pub mod instead {
    use super::*;

    pub extern "win64" fn level(_: Address, _: Address) -> u32 {
        CASE.get().level
    }
    pub extern "win64" fn count(_: f32) -> u32 {
        CASE.get().words
    }
    pub extern "win64" fn intelligence(_: Address, _: Address) -> f32 {
        1.0
    }
    /// `BGSEntryPoint::HandleEntryPoint` for the number of tries.
    pub extern "win64" fn perk(entry: u32, _: Address, tries: &mut f32) {
        say(format!("perk {entry} {tries}"));
        *tries = CASE.get().allowed;
    }
    pub extern "win64" fn response(_: Address, text: Address, time: u32) {
        say(format!("response {:?} {time}", text_at(text)));
    }
    pub extern "win64" fn log(_: Address, text: Address, is_first: bool) {
        say(format!("log {:?} {is_first}", text_at(text)));
    }
    pub extern "win64" fn display(_: Address, text: Address) {
        say(format!("display {:?}", text_at(text)));
    }
    pub extern "win64" fn mode(_: Address, mode: u32) {
        say(format!("mode {mode}"));
    }
    pub extern "win64" fn unlock(_: Address) {
        say("unlock");
    }
    pub extern "win64" fn lock_out(_: Address, _: u32) {
        say("lock out");
    }
    pub extern "win64" fn file(_: Address, stream: &mut Address, _: bool, _: Address) -> u32 {
        *stream = FILE.get();
        0
    }
    pub extern "win64" fn open(_: Address) -> u32 {
        0
    }
    pub extern "win64" fn read(stream: Address, to: *mut u8, count: u64, read: &mut u64) -> u32 {
        // SAFETY: the game has room for the whole file, whose address the test put there.
        unsafe { to.copy_from_nonoverlapping(field::<*const u8>(stream, 0x10), count as usize) };
        *read = count;
        0
    }

    thread_local! {
        /// The stream that the game gets.
        pub static FILE: Cell<Address> = const { Cell::new(0) };
    }
}

fn replacements() -> [Replacement; 23] {
    [
        (0x1_4030_80b0, instead::level as *const c_void),
        (0x1_4066_4840, instead::count as *const c_void),
        (0x1_4056_0d00, instead::perk as *const c_void),
        (0x1_412b_e320, play as *const c_void),
        (0x1_40bc_a1e0, instead::response as *const c_void),
        (0x1_40bc_a2c0, instead::log as *const c_void),
        (0x1_40bc_9f40, instead::display as *const c_void),
        (0x1_40bc_87c0, instead::mode as *const c_void),
        // `TerminalMenu::IsTextAnimating`: it never does.
        (0x1_40bc_a390, nothing as *const c_void),
        (0x1_420b_1d20, border::invoke as *const c_void),
        // `GFx::Value::ObjectInterface::ObjectRelease`, as these objects need no care.
        (0x1_420b_9c80, nothing as *const c_void),
        (0x1_4047_ffe0, instead::unlock as *const c_void),
        (0x1_40eb_a430, instead::lock_out as *const c_void),
        // Experience, the event for quests with the list of them, and those for scripts and help.
        (0x1_40db_90f0, nothing as *const c_void),
        (0x1_407e_7f80, nothing as *const c_void),
        (0x1_4038_ad70, nothing as *const c_void),
        (0x1_407e_d840, nothing as *const c_void),
        (0x1_4041_1410, nothing as *const c_void),
        (0x1_40e9_6d00, nothing as *const c_void),
        (0x1_40b1_4510, nothing as *const c_void),
        // `UIMessageQueue::AddMessage`.
        (0x1_4204_c570, nothing as *const c_void),
        (0x1_41b7_d440, instead::file as *const c_void),
        // `StreamPtr::~StreamPtr` is not replaced, as the stream counts who has it.
        (0x1_4066_4b80, nothing as *const c_void),
    ]
}

/// The game's `HackingGame`, which is one for the whole program.
pub struct Theirs<'a> {
    game: &'a Game,
    pub terminal: Box<[u64; 0x40]>,
    _player: Box<[usize; 0x40]>,
}

impl<'a> Theirs<'a> {
    pub fn new(game: &'a Game) -> Self {
        let values: &'static [usize; 2] =
            Box::leak(Box::new([nothing as *const () as usize, instead::intelligence as *const () as usize]));
        let mut player = Box::new([0; 0x40]);
        player[0x58 / 8] = values.as_ptr() as usize;
        let terminal = Box::new([0; 0x40]);
        set_field(global::PLAYER, 0, player.as_ptr() as usize);
        set_field(global::TERMINAL, 0, terminal.as_ptr() as usize);
        set_field(global::CLOCK, 0, border::clock as *const () as usize);
        value::set_object(global::MENU_IN_MOVIE, MENU);
        Self { game, terminal, _player: player }
    }

    /// Lets the game read a file with words, and gives them in the order that the game has them in.
    pub fn read(&self, file: &[u8]) -> Vec<Box<[u8]>> {
        // Functions of a stream. Only two are called.
        let functions: &'static mut [usize; 12] = Box::leak(Box::new([nothing as *const () as usize; 12]));
        functions[1] = instead::open as *const () as usize;
        functions[6] = instead::read as *const () as usize;
        // Nobody else lets go of it, so that the game never frees it.
        const OWNERS: u32 = 1 << 20;
        let stream: &'static mut [usize; 4] = Box::leak(Box::new([functions.as_ptr() as usize, 0, 0, 0]));
        let stream = stream.as_mut_ptr() as usize;
        set_field(stream, 8, file.len() as u32);
        set_field(stream, 0xc, OWNERS);
        set_field(stream, 0x10, file.as_ptr());
        instead::FILE.set(stream);
        call!(self.game, 0x1_40bc_c830, (),);

        let (buckets, count) = (field::<Address>(global::DICTIONARY, 0), field::<u32>(global::DICTIONARY, 0x10));
        (0..count as usize)
            .flat_map(|index| {
                let bucket = buckets + index * 0x20;
                let (words, count) = (field::<Address>(bucket, 8), field::<u32>(bucket, 0x18));
                (0..count as usize).map(move |index| self.word(words + index * 8))
            })
            .map(|word| word.into_bytes().into())
            .collect()
    }

    /// The text of a `BSFixedStringCS`.
    fn word(&self, address: Address) -> String {
        text_at(call!(self.game, 0x1_41b4_2900, (Address) -> Address, address))
    }

    fn begin(&self, is_longer: bool) {
        set_field(self.terminal.as_ptr() as usize, 0x14, 0xff00_1234_u32 | u32::from(is_longer));
        reset_clock();
        call!(self.game, 0x1_40bc_bdd0, (),);
    }

    /// What there is now, in words that fit to [`ours`].
    fn state(&self) -> State {
        let words = field::<Address>(global::WORDS, 0);
        let words = (0..field::<u32>(global::WORDS, 0x10) as usize).map(|index| words + index * 0x10);
        State {
            board: text_at(field(global::BOARD, 0)),
            words: words.map(|word| (self.word(word), field::<u32>(word, 8), field::<bool>(word, 0xc))).collect(),
            tries: field(global::TRIES, 0),
            place: field(global::PLACE, 0),
        }
    }

    fn pointed(&self) -> Pointed {
        match (field::<u32>(global::WORD, 0), field::<u32>(global::BRACKETS_END, 0)) {
            (NONE, NONE) => Pointed::Letter,
            (NONE, end) => Pointed::Brackets { end: end as usize },
            (word, _) => Pointed::Word(word as usize),
        }
    }

    fn update(&self) {
        call!(self.game, 0x1_40bc_ce20, (u64), 1);
    }
}

/// What both sides have.
#[derive(Debug, PartialEq)]
struct State {
    board: String,
    /// With their places, and whether they were removed.
    words: Vec<(String, u32, bool)>,
    tries: u32,
    place: u32,
}

/// What is known about a game of ours without looking into it: the words are where the player can point at them.
struct Ours {
    game: Hacking,
    /// The word that was pointed at last.
    word: Option<usize>,
}

impl Ours {
    fn text(&self, places: std::ops::Range<usize>) -> String {
        String::from_utf8(self.game.board().letters()[places].to_vec()).expect("letters of ASCII")
    }

    /// Writes down what a menu does after a movement: it lights up what is pointed at, and shows it.
    fn light(&mut self) {
        let pointed = self.game.pointed();
        let word = if let Pointed::Word(word) = pointed { Some(word) } else { None };
        if word.is_some() && self.word == word {
            return;
        }
        self.word = word;
        let lit = self.game.lit();
        let end_of_line = (lit.start / 12 + 1) * 12;
        let (first, rest) = (lit.start..lit.end.min(end_of_line), end_of_line..lit.end);
        let (start, text) = (board::place_in_text(first.start), self.text(first));
        say(if pointed == Pointed::Letter { "sound UITerminalCharSingle" } else { "sound UITerminalCharMultiple" });
        let (rest_start, rest) = if rest.is_empty() {
            (-1, String::new())
        } else {
            (board::place_in_text(rest.start) as i32, self.text(rest))
        };
        say(format!("light {start} {text:?} {rest_start} {rest:?}"));
        say(format!("response {:?} 5000", self.text(lit)));
    }
}

/// What the game says after an answer.
fn say_answer(answer: Answer, game: &Hacking, allowed: f32) {
    let text = |game: &Hacking| String::from_utf8(game.board().text()).expect("letters of ASCII");
    match answer {
        Answer::Accepted => {
            say("response \"Password Accepted.\" 5000");
            say("sound UITerminalPasswordGood");
            say("unlock");
            say("light -1 null -1 null");
            say("mode 3");
        }
        Answer::Denied { .. } | Answer::LockedOut => {
            if answer == Answer::LockedOut {
                say("lock out");
            }
            say("sound UITerminalPasswordBad");
            say("log \"Entry denied\" true");
            say(match answer {
                Answer::Denied { likeness } => format!("log \"Likeness={likeness}\" false"),
                _ => "log \"Init Lockout\" false".into(),
            });
            say("#7 RemoveGuessBlock()");
        }
        Answer::TriesReset => {
            say("perk 126 4");
            say("log \"Tries Reset\" true");
            say("#7 ShowHackingGuesses(true)");
            say("sound UITerminalPasswordHelpAttempts");
            assert_eq!(game.tries(), hacking::tries(allowed));
        }
        Answer::DudRemoved => {
            say(format!("display {:?}", text(game)));
            say("#7 FinishAnimatingText()");
            say("log \"Dud Removed\" true");
            say("sound UITerminalPasswordHelpDud");
        }
        Answer::Error => say("log \"Error\" true"),
    }
}

/// Lines of the game, where a highlight has the form of ours. The game leaves old text where nothing is lit up.
fn heard_from_game() -> Vec<String> {
    let tidy = |line: String| {
        let Some(light) = line.strip_prefix("#7 ShowHackingHighlight(") else { return line };
        let parts: Vec<_> = light.trim_end_matches(')').splitn(3, ", ").collect();
        // What is lit up may have commas and brackets itself, and the rest of a word has none.
        let (text, rest) = light[parts[0].len() + 2..light.len() - 1].rsplit_once(", ").expect("four arguments");
        let (text, rest_start) = text.rsplit_once(", ").expect("four arguments");
        let rest = if rest_start == "-1" && rest != "null" { "\"\"" } else { rest };
        format!("light {} {text} {rest_start} {rest}", parts[0])
    };
    heard().into_iter().map(tidy).collect()
}

/// Plays one game to its end on both sides.
fn play_game(theirs: &Theirs<'_>, dictionary: &mut Dictionary, seed: u32, seen: &mut Seen) {
    let mut choices = Random::new(seed.wrapping_mul(0x9e37_79b9) | 1);
    let case = Case {
        level: choices.below(5),
        words: if choices.below(20) == 0 { choices.below(21) } else { 6 + choices.below(15) },
        allowed: [4.0, 4.0, 5.0, 1.0, 3.5, 9.0, 0.0][choices.below(7) as usize],
    };
    CASE.set(case);
    let is_longer = choices.below(2) == 0;
    let mut random = theirs.game.random(seed);
    heard();
    theirs.begin(is_longer);
    assert_eq!(heard(), ["perk 126 4"]);

    let rules = Rules {
        words: case.words,
        length: password_length(case.level, is_longer),
        tries: hacking::tries(case.allowed),
        address: theirs.terminal.as_ptr() as usize as u16,
    };
    let mut ours = Ours { game: Hacking::new(rules, dictionary, &mut random), word: None };
    let state = theirs.state();
    assert_eq!(String::from_utf8(ours.game.board().text()).expect("ASCII"), state.board, "{rules:?} seed {seed}");
    seen.words += state.words.len();
    seen.fewer += usize::from(state.words.len() < rules.words as usize);

    // The first time, the game says that the text stands still. The second time, it lights up the first letter.
    theirs.update();
    theirs.update();
    let their_log = heard_from_game();
    ours.light();
    assert_eq!(heard(), their_log, "seed {seed}");

    for _ in 0..120 {
        let sees_brackets = matches!(ours.game.pointed(), Pointed::Brackets { .. });
        if choices.below(if sees_brackets { 2 } else { 4 }) == 0 {
            if field::<u32>(global::WORD, 0) == NONE && choices.below(4) != 0 && ours.game.pointed() == Pointed::Letter
            {
                continue;
            }
            call!(theirs.game, 0x1_40bc_d500, (),);
            let their_log = heard_from_game();
            let answer = ours.game.choose(&mut random);
            if answer == Answer::TriesReset {
                ours.game.reset_tries(hacking::tries(case.allowed));
            }
            say_answer(answer, &ours.game, case.allowed);
            assert_eq!(heard(), their_log, "seed {seed}");
            seen.count(answer);
            assert_eq!(field::<u32>(global::TRIES, 0), ours.game.tries());
            assert_eq!(field::<u8>(global::FLAGS, 0) & IS_LOCKED_OUT != 0, answer == Answer::LockedOut);
            if matches!(answer, Answer::Accepted | Answer::LockedOut) {
                break;
            }
        } else if choices.below(3) == 0 {
            // The movie says which letter of the text is under the mouse, and in which line that is.
            let (line, letter) = (choices.below(16), choices.below(40));
            call!(theirs.game, 0x1_40bc_dd40, (u32, u32), line * 40 + letter, line);
            if let Some(place) = board::place_at((line * 40 + letter) as usize, line as usize) {
                ours.game.point_at(place);
            }
            go_on(theirs, &mut ours, seed);
        } else {
            let directions = [Direction::Up, Direction::Right, Direction::Down, Direction::Left];
            let direction = choices.below(4);
            call!(theirs.game, 0x1_40bc_db50, (u32), direction + 1);
            ours.game.step(directions[direction as usize]);
            go_on(theirs, &mut ours, seed);
        }
        let state = theirs.state();
        assert_eq!(String::from_utf8(ours.game.board().text()).expect("ASCII"), state.board);
        assert_eq!((ours.game.tries(), ours.game.place()), (state.tries, state.place as usize));
    }
}

/// Lets the menu look at what is pointed at now.
fn go_on(theirs: &Theirs<'_>, ours: &mut Ours, seed: u32) {
    const HAS_MOVED: u8 = 2;
    assert!(field::<u8>(global::FLAGS, 0) & HAS_BEGUN != 0);
    let has_moved = field::<u8>(global::FLAGS, 0) & HAS_MOVED != 0;
    theirs.update();
    let their_log = heard_from_game();
    if has_moved {
        ours.light();
    }
    assert_eq!(heard(), their_log, "seed {seed}");
    if has_moved {
        assert_eq!(ours.game.pointed(), theirs.pointed(), "seed {seed}");
    }
}

/// What came up in all games.
#[derive(Debug, Default)]
struct Seen {
    words: usize,
    fewer: usize,
    accepted: usize,
    denied: usize,
    locked_out: usize,
    duds: usize,
    resets: usize,
    errors: usize,
}

impl Seen {
    fn count(&mut self, answer: Answer) {
        *match answer {
            Answer::Accepted => &mut self.accepted,
            Answer::Denied { .. } => &mut self.denied,
            Answer::LockedOut => &mut self.locked_out,
            Answer::DudRemoved => &mut self.duds,
            Answer::TriesReset => &mut self.resets,
            Answer::Error => &mut self.errors,
        } += 1;
    }

    fn check(&self) {
        let all = [self.accepted, self.denied, self.locked_out, self.duds, self.resets, self.errors, self.fewer];
        assert!(all.iter().all(|count| *count > 10) && self.words > 1000, "{self:?}");
    }
}

/// Plays games with the words of a file.
fn play_games(file: &[u8], seeds: std::ops::Range<u32>) -> Seen {
    let mut seen = Seen::default();
    border::with_replaced(&mut game(), &replacements(), &mut |game| {
        let theirs = Theirs::new(game);
        let words = theirs.read(file);
        assert!(!words.is_empty());

        // The game sorts words by their length, and those of a length lie in no order that means anything.
        let mut dictionary: Dictionary = words.iter().cloned().collect();
        let ours = Dictionary::read(file);
        for length in 0..40 {
            let sorted = |dictionary: &Dictionary| {
                let mut words = dictionary.words(length).to_vec();
                words.sort();
                words
            };
            assert_eq!(sorted(&ours), sorted(&dictionary), "words of {length} letters");
        }
        for seed in seeds.clone() {
            play_game(&theirs, &mut dictionary, seed, &mut seen);
        }
        for list in [global::PLAYER, global::TERMINAL] {
            set_field(list, 0, 0_usize);
        }
        assert!(field::<u32>(global::USED_BRACKETS, 0x10) < 384 && field::<u32>(global::PASSWORD, 0) < 20);
    });
    seen
}

/// Words that have little in common, and so few of some lengths that demands have to get lower.
pub fn made_up_words() -> Vec<u8> {
    let mut random = Random::new(77);
    let mut file = Vec::new();
    for length in 4..=12 {
        for _ in 0..[60, 25, 21, 15, 30][random.below(5) as usize] {
            let letters = 3 + random.below(20);
            file.extend((0..length).map(|_| b'A' + random.below(letters) as u8));
            file.extend([&b"\r\n"[..], b" ", b"\n\n"][random.below(3) as usize]);
        }
    }
    file
}

#[test]
#[ignore = "needs the game's executable"]
fn made_up_words_make_the_same_games() {
    play_games(&made_up_words(), 1..800).check();
}

/// The words of the game, and those that mods put into their place.
#[test]
#[ignore = "needs the game's files"]
fn the_words_of_the_game_make_the_same_games() {
    let archive: PathBuf = data::folder().join("Fallout4 - Interface.ba2");
    let loose = data::folder().join(Dictionary::FILE);
    let file = fs::read(loose).unwrap_or_else(|_| {
        let archive = Archive::open(archive).expect("the archive with the interface");
        let entry = archive.find(Dictionary::FILE).expect("the words of the game");
        archive.read(entry).expect("a file that can be read")
    });
    play_games(&file, 1..800).check();
}
