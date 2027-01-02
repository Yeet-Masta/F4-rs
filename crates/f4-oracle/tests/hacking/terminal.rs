//! Terminals: every one of the owner's plugins shows the same pages, and walks through them in the same way.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
    fs,
    sync::Arc,
};

use f4_core::{formulas::locks::password_length, name::Name, random::Random};
use f4_formats::{
    archive::Archive,
    plugin::{self, Fields, Header, Item, Items, Tag},
    strings::{StringTable, TextEnds},
};
use f4_forms::{
    FormId, Forms, Link,
    activator::{MenuEntry, MenuResult, Terminal},
    load_order::{Plugin, Slot},
};
use f4_gameplay::hacking::{self, Dictionary, board, pages};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};
use f4_ui::{
    Menu, Reaction,
    buttons::Request,
    cursor::Cursor,
    menu::{Action, Reach},
    menus::lock::BarHost,
    menus::terminal::{
        self, Access, Answer, Content, Direction, Entry, Host, Lit, LitKind, Outcome, Pace, Place, Tape, TerminalMenu,
        Word, buttons::TerminalButtons,
    },
    movie::{Input, Value},
    objects::color::GameColors,
};
use f4_world::{Message, MessageKind, Payload};

use super::{
    border::{
        self, Address, MENU_OBJECT, Replacement, SHOWN, Shown, call, field, heard, name_at, nothing, play, say,
        set_field, text_at, value,
    },
    words,
};

mod global {
    pub const PLAYER: usize = 0x1_45aa_4388;
    pub const TERMINAL: usize = 0x1_45a6_8e40;
    /// The terminal that a script shows on the Pip-Boy.
    pub const ON_PIPBOY: usize = 0x1_45a6_8d48;
    pub const PIPBOY: usize = 0x1_459d_9dd0;
    pub const PIPBOY_ITEMS: usize = 0x1_458d_0af0;
    /// Has the name of the HUD's mode.
    pub const HUD_MODES: usize = 0x1_45a6_00f0;
    pub const HACKING_FLAGS: usize = 0x1_45a6_8d46;
    pub const NOW: usize = 0x1_45b5_b6d8;
    pub const PLAYS_AT_ONCE: usize = 0x1_459d_c638;
    /// Where the game finds `_strupr_s`.
    pub const TO_UPPER_CASE: usize = 0x1_42c1_7930;
    /// The entry for the holotape, which outlives the menu.
    pub const TAPE_ENTRY: usize = 0x1_45a6_8e18;
    pub const TAPE_BUTTON: usize = 0x1_45a6_8d45;
}

/// Fields of `TerminalMenu`.
mod menu {
    pub const FLAGS: usize = 0x58;
    pub const DEPTH: usize = 0x64;
    pub const KEYS: usize = 0x68;
    pub const CALLBACK: usize = 0x218;
    pub const MODE: usize = 0x240;
}

/// What is the same for both sides.
#[derive(Clone, Copy, Debug)]
struct World {
    place: Place,
    /// The terminal that is used, by its number in the plugin of the test.
    first: u32,
    /// Terminals of what is linked with it, and whether that is switched off.
    attached: [Option<(u32, bool)>; 4],
    access: Access,
    has_slot: bool,
    plays_at_once: bool,
    /// What is on the holotape, by the game's number for it.
    tape: Option<u8>,
    /// The terminal on the holotape.
    tape_page: u32,
    is_playing: bool,
    has_question: bool,
    is_pipboy_moving: bool,
    can_load_pictures: bool,
    /// How often was asked whether conditions are true.
    asked: u32,
    seed: u32,
    /// Whether conditions are always true.
    holds_all: bool,
}

/// A terminal where nothing is going on.
const QUIET: World = World {
    place: Place::World,
    first: FIRST,
    attached: [None; 4],
    access: Access::Free,
    has_slot: false,
    plays_at_once: false,
    tape: None,
    tape_page: FIRST,
    is_playing: false,
    has_question: false,
    is_pipboy_moving: false,
    can_load_pictures: true,
    asked: 0,
    seed: 1,
    holds_all: true,
};

thread_local! {
    static WORLD: Cell<Option<World>> = const { Cell::new(None) };
    /// The forms of the game, by their numbers.
    static FORMS: RefCell<HashMap<u32, Address>> = RefCell::default();
    /// Objects of the game that are made up.
    static MADE_UP: Cell<[Address; 9]> = const { Cell::new([0; 9]) };
    /// What the game sent to the menu itself.
    static SCRIPTS_ARE_READY: Cell<Option<u32>> = const { Cell::new(None) };
}

/// Places in the list of objects that are made up.
const THING: usize = 0;
const PLAYER: usize = 1;
const TAPE: usize = 2;
const LOCK: usize = 3;
const LABEL: usize = 4;
const PIPBOY: usize = 5;
const ITEMS: usize = 6;
const NAME: usize = 7;
const PICTURE: usize = 8;

fn world() -> World {
    WORLD.get().expect("a test sets it")
}

fn change_world(change: impl FnOnce(&mut World)) {
    let mut world = world();
    change(&mut world);
    WORLD.set(Some(world));
}

/// Whether the next condition is true.
fn holds() -> bool {
    let World { asked, seed, holds_all, .. } = world();
    change_world(|world| world.asked += 1);
    holds_all || Random::new((seed ^ asked << 12).wrapping_mul(0x9e37_79b9) | 1).below(4) != 0
}

fn form_of(number: u32) -> Address {
    FORMS.with_borrow(|forms| forms[&number])
}

fn made_up(index: usize) -> Address {
    MADE_UP.get()[index]
}

// Our side.

struct Ours<'a> {
    forms: &'a Forms,
    dictionary: &'a mut Dictionary,
    random: Random,
    game: Option<hacking::Hacking>,
    address: u16,
    is_longer: bool,
    is_ready: bool,
}

impl Ours<'_> {
    fn terminal(&self, number: FormId) -> &Terminal {
        &self.forms.terminals.get(number).expect("a terminal of the plugin").data
    }

    fn game(&self) -> &hacking::Hacking {
        self.game.as_ref().expect("the player hacks")
    }

    fn letters(&self, places: std::ops::Range<usize>) -> Arc<str> {
        str::from_utf8(&self.game().board().letters()[places]).expect("ASCII").into()
    }
}

impl Host for Ours<'_> {
    type Terminal = FormId;

    fn send(&mut self, message: Message) {
        match &message.payload {
            Payload::Text(text) if **text == *"TerminalRunResults" => self.is_ready = true,
            Payload::Text(text) => say(format!("{} {text}", message.menu)),
            Payload::Named(name, value) => {
                let Payload::Bool(value) = **value else { panic!("{value:?}") };
                say(format!("{} {name} {value}", message.menu));
            }
            _ => say(format!("{} {:?}", message.menu, message.kind)),
        }
    }
    fn play(&mut self, sound: &str) {
        say(format!("sound {sound}"));
    }
    fn set_scrolling(&mut self, is_scrolling: bool) {
        say(format!("scrolling {is_scrolling}"));
    }
    fn word(&self, word: Word) -> Arc<str> {
        word.default.into()
    }
    fn pace(&self) -> Pace {
        Pace::default()
    }
    fn open(&mut self) {}
    fn close(&mut self, takes_tape: bool) {
        if takes_tape && self.tape().is_some() && world().place == Place::World {
            say("eject tape");
        }
    }
    fn is_pipboy_moving(&self) -> bool {
        world().is_pipboy_moving
    }
    fn show_help(&mut self, event: &'static str) {
        say(format!("help {event}"));
    }
    fn first(&self) -> Option<FormId> {
        Some(FormId(world().first))
    }
    fn access(&self) -> Access {
        world().access
    }
    fn place(&self) -> Place {
        world().place
    }
    fn header(&self, terminal: FormId) -> Option<Arc<str>> {
        self.terminal(terminal).header.as_deref().map(Arc::from)
    }
    fn welcome(&self, terminal: FormId) -> Arc<str> {
        self.terminal(terminal).welcome.as_deref().unwrap_or_default().into()
    }
    fn body(&mut self, terminal: FormId) -> Option<Arc<str>> {
        pages::body(self.terminal(terminal), |_| holds()).map(Arc::from)
    }
    fn entries(&mut self, terminal: FormId) -> Vec<Entry<FormId>> {
        let is_first = world().place == Place::World && terminal == FormId(world().first);
        let attached = world().attached.into_iter().flatten().filter(|(_, is_off)| !is_off && is_first);
        let attached = attached.map(|(number, _)| Link::new(FormId(number)));
        let entries = pages::entries(self.forms, Link::new(terminal), attached, |_| holds());
        let entry = |pages::Entry { terminal, entry }: pages::Entry<'_>| Entry {
            terminal: terminal.id,
            id: entry.id,
            text: (&*entry.text).into(),
            response: entry.response.as_deref().unwrap_or_default().into(),
            outcome: match &entry.result {
                MenuResult::Open(link) => Outcome::Page(link.map(|link| link.id)),
                MenuResult::Text(text) => Outcome::Text((&**text).into()),
                MenuResult::Image(file) => Outcome::Picture((&**file).into()),
            },
            goes_to_top: entry.flags & MenuEntry::GOES_TO_TOP != 0,
            redraws: entry.flags & MenuEntry::REDRAWS != 0,
        };
        entries.into_iter().map(entry).collect()
    }
    fn run(&mut self, terminal: FormId, id: Option<u16>) {
        say(format!("run {:x} {}", terminal.0, id.unwrap_or(0xffff)));
    }
    fn load_picture(&mut self, file: &str) -> Option<Arc<str>> {
        say(format!("picture {file}"));
        world().can_load_pictures.then(|| "img".into())
    }
    fn has_slot(&self) -> bool {
        world().place == Place::World && world().has_slot
    }
    fn tape(&self) -> Option<Tape<FormId>> {
        world().tape.map(|kind| Tape {
            name: "Tape".into(),
            content: match kind {
                1 => Content::Scene,
                2 => Content::Program("Game.swf".into()),
                3 => Content::Pages(Some(FormId(world().tape_page))),
                _ => Content::Other,
            },
            is_playing: world().is_playing,
        })
    }
    fn plays_tape_at_once(&self) -> bool {
        world().plays_at_once
    }
    fn play_tape(&mut self) {
        say("play tape");
        change_world(|world| world.is_playing = true);
    }
    fn pause_tape(&mut self) -> bool {
        say("pause tape");
        world().seed.is_multiple_of(2)
    }
    fn tell_tape_loaded(&mut self) {
        say("tape loaded");
    }
    fn show_program(&mut self, file: &str) {
        say(format!("program {file}"));
    }
    fn eject_tape(&mut self) {
        say("eject tape");
        change_world(|world| world.tape = None);
    }
    fn ask_for_tape(&mut self) {
        say("You have no holotapes in your inventory.");
    }
    fn insert_tape(&mut self, _: u32) -> bool {
        change_world(|world| world.tape = Some(3));
        true
    }
    fn begin_hacking(&mut self) -> Arc<str> {
        let case = words::CASE.get();
        let rules = hacking::Rules {
            words: case.words,
            length: password_length(case.level, self.is_longer),
            tries: hacking::tries(case.allowed),
            address: self.address,
        };
        self.game = Some(hacking::Hacking::new(rules, self.dictionary, &mut self.random));
        self.board()
    }
    fn board(&self) -> Arc<str> {
        String::from_utf8(self.game().board().text()).expect("ASCII").into()
    }
    fn tries(&self) -> u32 {
        self.game().tries()
    }
    fn password_length(&self) -> usize {
        password_length(words::CASE.get().level, self.is_longer) as usize
    }
    fn step(&mut self, direction: Direction) -> bool {
        let game = self.game.as_mut().expect("the player hacks");
        let before = game.place();
        game.step(match direction {
            Direction::Up => hacking::Direction::Up,
            Direction::Right => hacking::Direction::Right,
            Direction::Down => hacking::Direction::Down,
            Direction::Left => hacking::Direction::Left,
        });
        game.place() != before
    }
    fn point_at(&mut self, letter: u32, line: u32) -> bool {
        let game = self.game.as_mut().expect("the player hacks");
        let place = board::place_at(letter as usize, line as usize).filter(|&place| place != game.place());
        place.inspect(|&place| game.point_at(place)).is_some()
    }
    fn lit(&self) -> Lit {
        let lit = self.game().lit();
        let end_of_line = (lit.start / board::LETTERS_IN_LINE + 1) * board::LETTERS_IN_LINE;
        let start_of = |place| board::place_in_text(place) as u32;
        Lit {
            kind: match self.game().pointed() {
                hacking::Pointed::Word(_) => LitKind::Word,
                hacking::Pointed::Brackets { .. } => LitKind::Brackets,
                hacking::Pointed::Letter => LitKind::Letter,
            },
            start: start_of(lit.start),
            letters: self.letters(lit.start..lit.end.min(end_of_line)),
            rest: (lit.end > end_of_line).then(|| (start_of(end_of_line), self.letters(end_of_line..lit.end))),
        }
    }
    fn choose(&mut self) -> Answer {
        let game = self.game.as_mut().expect("the player hacks");
        let answer = match game.choose(&mut self.random) {
            hacking::Answer::Accepted => Answer::Accepted,
            hacking::Answer::Denied { likeness } => Answer::Denied { likeness },
            hacking::Answer::LockedOut => Answer::LockedOut,
            hacking::Answer::DudRemoved => Answer::DudRemoved,
            hacking::Answer::TriesReset => Answer::TriesReset,
            hacking::Answer::Error => Answer::Error,
        };
        if answer == Answer::TriesReset {
            game.reset_tries(hacking::tries(words::CASE.get().allowed));
        }
        answer
    }
}

impl BarHost for Ours<'_> {
    fn colors(&self) -> GameColors {
        GameColors::default()
    }
    fn ask_bar(&mut self, request: Request) {
        panic!("the movie has no bar, and {request:?} is for one")
    }
}

// The game's side.

mod instead {
    use super::*;

    /// `TESCondition::IsTrue`. The entry for the holotape has none, which is true.
    pub extern "win64" fn holds(conditions: Address, _: Address, _: Address) -> bool {
        conditions == global::TAPE_ENTRY + 0x18 || super::holds()
    }
    pub extern "win64" fn run(form: u32, id: u16, _: Address, _: Address) {
        say(format!("run {form:x} {id}"));
    }
    /// The name of the menu, the kind, and what is told.
    pub extern "win64" fn send_text(menu: Address, _: u32, text: Address) {
        let text = name_at(text);
        if text == "ToggleHolotapeButtonState" {
            // What the other menu does when it gets this.
            let is_on: bool = field(global::TAPE_BUTTON, 0);
            set_field(global::TAPE_BUTTON - 1, 0, [true, !is_on]);
        }
        say(format!("{} {text}", name_at(menu)));
    }
    pub extern "win64" fn send_bool(menu: Address, _: u32, text: Address, value: bool) {
        // Where the menu is drawn on the Pip-Boy.
        if name_at(menu) != "PipboyMenu" {
            say(format!("{} {} {value}", name_at(menu), name_at(text)));
        }
    }
    pub extern "win64" fn send_number(_: Address, _: u32, text: Address, mode: u32) {
        assert_eq!(name_at(text), "TerminalRunResults");
        SCRIPTS_ARE_READY.set(Some(mode));
    }
    pub extern "win64" fn send(_: Address, menu: Address, kind: u32) {
        say(format!("{} {:?}", name_at(menu), if kind == 1 { MessageKind::Show } else { MessageKind::Hide }));
    }
    pub extern "win64" fn lock(_: Address) -> Address {
        let (is_locked, key) = match world().access {
            Access::Free => return 0,
            Access::Password => (0_u8, made_up(LOCK)),
            Access::Locked => (1, 0),
        };
        set_field(made_up(LOCK), 8, key);
        set_field(made_up(LOCK), 0x10, is_locked);
        made_up(LOCK)
    }
    pub extern "win64" fn container(_: Address) -> Address {
        made_up(LOCK)
    }
    /// `TESContainer::ForEachContainerObject` with the search for the key, whose first field is the address of the answer.
    pub extern "win64" fn find_key(_: Address, visitor: Address) {
        let search = field::<Address>(visitor, 8);
        set_field(field::<Address>(search, 0), 0, true);
    }
    pub extern "win64" fn slot(_: Address) -> Address {
        if world().has_slot { made_up(LOCK) } else { 0 }
    }
    pub extern "win64" fn tape(_: Address, _: Address, _: Address) -> Address {
        let World { tape, tape_page, .. } = world();
        let Some(kind) = tape else { return 0 };
        set_field(made_up(TAPE), 0x100, kind);
        set_field(made_up(TAPE), 0x14, tape_page);
        made_up(TAPE)
    }
    /// `SWFToCodeFunctionHandler::MapCodeMethodToASFunction`.
    pub extern "win64" fn map_function(_: Address, name: Address, number: u32) {
        say(format!("{number} {}", text_at(name)));
    }
    pub extern "win64" fn tape_name(_: Address) -> *const u8 {
        c"Tape".as_ptr().cast()
    }
    pub extern "win64" fn tape_page(_: Address) -> Address {
        form_of(world().tape_page)
    }
    pub extern "win64" fn is_playing(_: Address, _: Address) -> bool {
        world().is_playing
    }
    pub extern "win64" fn play_tape(_: Address, _: Address) {
        say("play tape");
        change_world(|world| world.is_playing = true);
    }
    pub extern "win64" fn pause_tape(_: Address, _: Address) -> bool {
        say("pause tape");
        world().seed.is_multiple_of(2)
    }
    pub extern "win64" fn tape_loaded(_: Address, _: Address, _: u32, _: u16) {
        say("tape loaded");
    }
    pub extern "win64" fn show_program(file: Address) {
        say(format!("program {}", name_at(file)));
    }
    /// The name of the program on the holotape.
    pub extern "win64" fn program(_: Address) -> Address {
        made_up(NAME)
    }
    /// `TESObjectREFR::RemoveItem` of the terminal and of the player.
    pub extern "win64" fn remove_item(from: Address, handle: Address, _: Address) -> Address {
        if from == made_up(THING) {
            say("eject tape");
            change_world(|world| world.tape = None);
        } else {
            change_world(|world| world.tape = Some(3));
        }
        handle
    }
    /// Finds the holotape that the player chose, and writes down what to take from them.
    pub extern "win64" fn find_tape(search: Address, _: Address) -> i32 {
        let data = field::<Address>(field(search, 0), 0);
        if field::<u32>(data, 0x28) == TAPE_NUMBER {
            set_field(field::<Address>(search, 8), 0x20, made_up(TAPE));
        }
        0
    }
    /// Whether the player has a gamepad. Otherwise the game looks where on the screen of the terminal the mouse is.
    pub extern "win64" fn has_gamepad(_: Address) -> bool {
        true
    }
    pub extern "win64" fn no_tape(_: Address, _: Address) -> i32 {
        1
    }
    pub extern "win64" fn message(text: Address, _: Address, _: bool, _: bool) {
        say(text_at(text));
    }
    pub extern "win64" fn help(_: Address, event: Address) {
        say(format!("help {}", name_at(event)));
    }
    pub extern "win64" fn scroll(_: Address) -> bool {
        say("scrolling true");
        true
    }
    pub extern "win64" fn stop_scrolling(_: Address) -> bool {
        say("scrolling false");
        true
    }
    pub extern "win64" fn is_open(_: Address, menu: Address) -> bool {
        name_at(menu) == "MessageBoxMenu" && world().has_question
    }
    pub extern "win64" fn load_movie(_: Address, menu: Address, _: Address, file: Address, root: Address) -> bool {
        let known = [("TerminalMenu", "root1.TerminalBase_mc"), ("TerminalButtons", "root1.TerminalMenuButtons_mc")];
        assert!(known.contains(&(text_at(file).as_str(), text_at(root).as_str())));
        value::set_object(menu + 0x20, MENU_OBJECT);
        true
    }
    /// What is linked with the terminal: half of it by links from it, and the others by links to it.
    pub extern "win64" fn links(_: Address, kind: u8) -> Address {
        const LINKS: u8 = 0x50;
        if kind == LINKS { made_up(LOCK) } else { 0 }
    }
    fn visit(places: std::ops::Range<usize>, visitor: Address) {
        for (number, is_off) in world().attached[places].iter().flatten().copied() {
            let linked = made_up(LABEL);
            set_field(linked, 0x10, if is_off { 0x800_u32 } else { 0 });
            set_field(linked, 0xe0, form_of(number));
            // SAFETY: the function that looks at what is linked, with the object of the game that it belongs to.
            unsafe {
                let look: extern "win64" fn(Address, Address, Address) -> i32 =
                    std::mem::transmute(0x1_40bc_e770_usize);
                look(visitor, 0, linked);
            }
        }
    }
    pub extern "win64" fn each_link(_: Address, visitor: Address) {
        visit(0..2, field(visitor, 0));
    }
    pub extern "win64" fn each_link_back(_: Address, visitor: Address) {
        visit(2..4, field(visitor, 8));
    }
    /// The component of a form that has the terminal, which is the same one each time.
    pub extern "win64" fn component(form: Address, _: u32) -> Address {
        set_field(made_up(LOCK), 8, form);
        made_up(LOCK)
    }
    pub extern "win64" fn load_picture(file: Address, picture: &mut Address) -> i32 {
        say(format!("picture {}", text_at(file)));
        *picture = if world().can_load_pictures { made_up(PICTURE) } else { 0 };
        0
    }
    pub extern "win64" fn picture_name(_: Address) -> *const u8 {
        c"img".as_ptr().cast()
    }
    /// `IMenu::HandleEvent`: what goes up is for the menu.
    pub extern "win64" fn handle(events: Address, event: Address) {
        if field::<f32>(event, 0x38) == 0.0 && field::<f32>(event, 0x3c) >= 0.0 {
            // SAFETY: `TerminalMenu::OnButtonEventRelease`, for the menu that the events are for.
            unsafe {
                let release: extern "win64" fn(Address, Address) -> bool = std::mem::transmute(0x1_40bc_a870_usize);
                IS_HANDLED.set(release(events - 0x10, event + 0x28));
            }
        }
    }
    /// `IMenu::ShouldHandleEvent`.
    pub extern "win64" fn wants(_: Address, event: Address) -> bool {
        let (value, held) = (field::<f32>(event, 0x38), field::<f32>(event, 0x3c));
        value == 0.0 || held == 0.0
    }
    /// The data of a message.
    pub extern "win64" fn data_of(message: Address) -> Address {
        field(message, 0x18)
    }
    /// `dynamic_cast`, as messages here only have data of the kind that the menu looks for.
    pub extern "win64" fn cast(object: Address) -> Address {
        object
    }
    /// Calls a function of the movie. The movie answers one of them with its parts.
    pub extern "win64" fn invoke(
        player: Address,
        object: u64,
        result: Address,
        name: Address,
        arguments: Address,
        number: u64,
        is_shown: bool,
    ) -> bool {
        border::invoke(player, object, result, name, arguments, number, is_shown);
        if text_at(name) == border::REGISTER {
            let values = [[0_u64; 4]; 6];
            for (value, part) in values.iter().zip(border::PARTS) {
                value::set_object(value.as_ptr() as usize, part as u64);
            }
            let parameters = [0, 0, 0, 0, values.as_ptr() as usize, values.len(), 0];
            // SAFETY: `TerminalMenu::Call` with what it needs to know which parts the screen has.
            unsafe {
                let call: extern "win64" fn(Address, *const usize) = std::mem::transmute(0x1_40bc_7460_usize);
                call(MENU.get(), parameters.as_ptr());
            }
        }
        true
    }
    pub extern "win64" fn user_event(event: Address) -> Address {
        event + 0x28
    }
    /// `_strupr_s`, which nothing else in these tests needs.
    pub extern "win64" fn to_upper_case(text: *mut u8, _: usize) -> i32 {
        // SAFETY: the game gives text that ends with a zero byte.
        let length = unsafe { std::ffi::CStr::from_ptr(text.cast()) }.count_bytes();
        // SAFETY: as above.
        unsafe { std::slice::from_raw_parts_mut(text, length) }.make_ascii_uppercase();
        0
    }
    pub extern "win64" fn has_label(_: Address, label: Address) -> bool {
        label == made_up(LABEL) && world().plays_at_once
    }

    thread_local! {
        pub static IS_HANDLED: Cell<bool> = const { Cell::new(false) };
        pub static MENU: Cell<Address> = const { Cell::new(0) };
    }
}

fn replacements() -> Vec<Replacement> {
    let nothing = nothing as *const c_void;
    vec![
        (0x1_4030_80b0, words::instead::level as *const c_void),
        (0x1_4066_4840, words::instead::count as *const c_void),
        (0x1_4056_0d00, words::instead::perk as *const c_void),
        (0x1_41b7_d440, words::instead::file as *const c_void),
        (0x1_412b_e320, play as *const c_void),
        (0x1_4072_af80, instead::holds as *const c_void),
        (0x1_4043_48a0, instead::run as *const c_void),
        (0x1_4204_f6a0, instead::send_text as *const c_void),
        (0x1_4204_f7c0, instead::send_bool as *const c_void),
        (0x1_4204_f8f0, instead::send_number as *const c_void),
        (0x1_4204_cb90, instead::send as *const c_void),
        (0x1_4047_fee0, instead::lock as *const c_void),
        (0x1_4040_11f0, instead::container as *const c_void),
        (0x1_401a_5f80, nothing),
        (0x1_40bc_fe60, instead::find_key as *const c_void),
        (0x1_4031_5260, instead::slot as *const c_void),
        (0x1_40bc_b820, instead::tape as *const c_void),
        (0x1_4056_eb10, instead::tape_page as *const c_void),
        (0x1_4056_ea90, instead::program as *const c_void),
        (0x1_40eb_99d0, instead::is_playing as *const c_void),
        (0x1_40eb_9a30, instead::play_tape as *const c_void),
        (0x1_40eb_9b50, instead::pause_tape as *const c_void),
        (0x1_40eb_9cd0, nothing),
        (0x1_4043_6420, instead::tape_loaded as *const c_void),
        (0x1_40b8_3210, instead::show_program as *const c_void),
        (0x1_40bc_e1a0, instead::find_tape as *const c_void),
        (0x1_40bc_e840, instead::no_tape as *const c_void),
        (0x1_40ae_1e90, instead::message as *const c_void),
        (0x1_40b1_4510, instead::help as *const c_void),
        (0x1_41ac_8040, instead::scroll as *const c_void),
        (0x1_41ac_8110, instead::stop_scrolling as *const c_void),
        (0x1_4204_2160, instead::is_open as *const c_void),
        (0x1_41b2_bf40, instead::has_gamepad as *const c_void),
        (0x1_4211_0ad0, instead::load_movie as *const c_void),
        (0x1_4008_0680, instead::links as *const c_void),
        (0x1_40bc_fad0, instead::each_link as *const c_void),
        (0x1_4008_e440, instead::each_link_back as *const c_void),
        (0x1_4015_4b60, instead::component as *const c_void),
        (0x1_41c9_63b0, instead::load_picture as *const c_void),
        (0x1_4211_4620, instead::picture_name as *const c_void),
        (0x1_4210_f730, instead::handle as *const c_void),
        (0x1_4210_f6f0, instead::wants as *const c_void),
        // Texts of this terminal alone, which have names and values in place of others.
        (0x1_4008_92e0, nothing),
        (0x1_420b_1d20, instead::invoke as *const c_void),
        (0x1_420a_8060, border::member as *const c_void),
        (0x1_420d_05e0, border::set_member as *const c_void),
        (0x1_420a_5240, nothing),
        (0x1_420c_eef0, border::set_display as *const c_void),
        (0x1_420f_f480, border::create_object as *const c_void),
        (0x1_420c_2970, border::push as *const c_void),
        (0x1_420c_74f0, border::clear as *const c_void),
        (0x1_412c_1230, border::managed_text as *const c_void),
        (0x1_420b_9c80, nothing),
        // The colors and the bar of the second menu.
        (0x1_40b0_6da0, nothing),
        (0x1_420f_1d90, nothing),
        (0x1_40b3_26d0, border::set_up_buttons as *const c_void),
        (0x1_4211_0390, instead::map_function as *const c_void),
        // `IMenu::AdvanceMovie` and `IMenu::ProcessMessage`, and the texture of pictures.
        (0x1_4210_eed0, nothing),
        (0x1_4210_ee50, nothing),
        (0x1_4211_4320, nothing),
        (0x1_4211_4450, nothing),
        // Experience and events of hacking.
        (0x1_4047_ffe0, nothing),
        (0x1_40eb_a430, nothing),
        (0x1_40db_90f0, nothing),
        (0x1_407e_7f80, nothing),
        (0x1_4038_ad70, nothing),
        (0x1_407e_d840, nothing),
        (0x1_4041_1410, nothing),
        (0x1_40e9_6d00, nothing),
        (0x1_4066_4b80, nothing),
        // Sounds, keys, the HUD, effects, the data of the message, and how the screen is drawn.
        (0x1_4082_f700, nothing),
        (0x1_41ac_81f0, nothing),
        (0x1_41ac_88c0, nothing),
        (0x1_4293_6c62, instead::cast as *const c_void),
        (0x1_40bc_fef0, nothing),
        (0x1_40c1_fa60, nothing),
        (0x1_4204_fb60, nothing),
        (0x1_4000_ab60, nothing),
        (0x1_41b2_85a0, nothing),
        (0x1_40ae_1ff0, nothing),
        (0x1_412c_0b80, nothing),
        (0x1_40ae_5ca0, nothing),
        (0x1_40ae_59b0, nothing),
        (0x1_409c_c980, nothing),
        (0x1_40c2_0120, instead::program as *const c_void),
    ]
}

/// The game's `TerminalMenu`.
struct Theirs<'a> {
    game: &'a Game,
    menu: Address,
}

impl<'a> Theirs<'a> {
    /// Puts everything where the game looks for it, and makes the menu.
    fn new(game: &'a Game) -> Self {
        let World { place, first, .. } = world();
        let form = form_of(first);
        set_field(made_up(THING), 0xe0, form);
        set_field(global::TERMINAL, 0, if place == Place::World { made_up(THING) } else { 0 });
        set_field(global::ON_PIPBOY, 0, if place == Place::Pipboy { form } else { 0 });
        // The holotape that the player plays.
        set_field(made_up(PLAYER), 0xa40, if place == Place::Tape { made_up(TAPE) } else { 0 });
        set_field(global::PLAYS_AT_ONCE, 0, made_up(LABEL));
        set_field(global::NOW, 0, 1_000_000_u64);
        set_field(global::TAPE_ENTRY + 0x10, 0, 0_usize);
        set_field(global::TAPE_BUTTON - 1, 0, [false; 2]);
        // What the entry was called at the last terminal would stay, if this one has no place for holotapes.
        let play = c"Play Tape".as_ptr() as usize;
        call!(game, 0x1_401b_2e60, (Address, Address), global::TAPE_ENTRY, play);

        let menu = Box::leak(Box::new([0_u64; 0x60])).as_mut_ptr() as usize;
        instead::MENU.set(menu);
        call!(game, 0x1_40bc_6dd0, (Address, Address) -> Address, menu, 0);
        Self { game, menu }
    }

    /// Gives the menu a message with data.
    fn tell(&self, kind: u32, data: Address) {
        let functions = [instead::data_of as *const () as usize; 3];
        let message = [functions.as_ptr() as usize, 0, kind as usize, data];
        call!(self.game, 0x1_40bc_7d60, (Address, *const usize) -> u32, self.menu, message.as_ptr());
    }

    /// Calls a function of the menu like the movie, and gives its answer.
    fn call(&self, function: u32, arguments: &[Value]) -> String {
        let values = vec![[0_u64; 4]; arguments.len().max(1)];
        for (argument, value) in arguments.iter().zip(&values) {
            let value = value.as_ptr() as usize;
            match argument {
                Value::Bool(truth) => value::set_bool(value, *truth),
                Value::Unsigned(number) => value::set_unsigned(value, *number),
                Value::Object(object) => value::set_object(value, object.number()),
                other => panic!("{other:?} is no argument here"),
            }
        }
        let result = [0_u64; 4];
        let result = result.as_ptr() as usize;
        let parameters = [result, 0, 0, 0, values.as_ptr() as usize, arguments.len(), function as usize];
        call!(self.game, 0x1_40bc_7460, (Address, *const usize), self.menu, parameters.as_ptr());
        value::describe(result)
    }

    fn update(&self) {
        let now = field::<u64>(global::NOW, 0);
        call!(self.game, 0x1_40bc_78e0, (Address, f32, u64), self.menu, 0.0, now);
    }

    /// Gives the menu a key, and says whether it took it.
    fn act(&self, name: &str, value: f32, held: f32) -> bool {
        let event = [0_u64; 16];
        let event = event.as_ptr() as usize;
        let functions = [instead::user_event as *const () as usize; 3];
        set_field(event, 0, functions.as_ptr());
        set_field(event, 0x28, border::fixed(self.game, name));
        set_field(event, 0x38, value);
        set_field(event, 0x3c, held);
        instead::IS_HANDLED.set(false);
        let events = self.menu + 0x10;
        if call!(self.game, 0x1_40bc_a6a0, (Address, Address) -> bool, events, event) {
            call!(self.game, 0x1_40bc_a740, (Address, Address), events, event);
        }
        instead::IS_HANDLED.get()
    }
}

/// Makes the objects that stand for things of the world.
fn make_objects(game: &Game) {
    let make = || Box::leak(Box::new([0_u64; 0x200])).as_mut_ptr() as usize;
    let functions = Box::leak(Box::new([nothing as *const () as usize; 0x140])).as_mut_ptr();
    let functions = functions as usize;
    set_field(functions, 0x368, instead::remove_item as *const ());
    let labels = Box::leak(Box::new([nothing as *const () as usize, instead::has_label as *const () as usize]));
    let objects: [Address; 9] = std::array::from_fn(|_| make());
    for object in [THING, PLAYER, TAPE, LABEL, PICTURE] {
        set_field(objects[object], 0, functions);
    }
    // The part of a thing with its labels.
    for place in (0x20..0xc0).step_by(8) {
        set_field(objects[THING], place, labels.as_ptr());
    }
    set_field(objects[THING], 0x100, objects[LOCK]);
    set_field(objects[PLAYER], 0x58, functions);
    // A list of one thing, in which the chosen holotape is looked for.
    set_field(objects[ITEMS], 0x4a8, objects[LOCK]);
    set_field(objects[ITEMS], 0x4b8, 1_u32);
    set_field(objects[NAME], 0, border::fixed(game, "Game.swf"));
    let tape_functions = Box::leak(Box::new([instead::tape_name as *const () as usize; 9]));
    set_field(objects[TAPE], 0xb8, tape_functions.as_ptr());
    MADE_UP.set(objects);
    set_field(global::PLAYER, 0, objects[PLAYER]);
    set_field(global::TO_UPPER_CASE, 0, instead::to_upper_case as *const ());
    set_field(global::PIPBOY, 0, objects[PIPBOY]);
    set_field(global::PIPBOY_ITEMS, 0, objects[ITEMS]);
    set_field(global::HUD_MODES, 0, objects[ITEMS]);
}

// The terminals of the owner.

/// A record of a terminal, with its texts in it.
struct Found {
    version: u16,
    data: Vec<u8>,
    /// The terminals that its entries lead to, by plugin and number, and where in the data their numbers belong.
    links: Vec<(usize, (String, u32))>,
}

const VERSION: u16 = 131;
/// The number of the first terminal in the plugin of the test. Forms with lower numbers belong to the game itself.
const FIRST: u32 = 0x1000;

fn as_field(tag: &[u8; 4], value: &[u8]) -> Vec<u8> {
    [&tag[..], &(value.len() as u16).to_le_bytes(), value].concat()
}

/// All terminals of all plugins, by plugin and number. Later plugins replace those of earlier ones.
fn all_terminals() -> Vec<((String, u32), Found)> {
    let archive = Archive::open(data::folder().join("Fallout4 - Interface.ba2")).ok();
    let mut found: Vec<((String, u32), Found)> = Vec::new();
    for path in data::files("esm") {
        let contents = fs::read(&path).expect("a plugin");
        let name = path.file_name().expect("a file").to_string_lossy().into_owned();
        let (header, items) = plugin::read(&contents).expect("a plugin");
        let table = archive.as_ref().and_then(|archive| {
            let file = format!("Strings/{}_en.strings", name.trim_end_matches(".esm"));
            StringTable::read(&archive.read(archive.find(&file)?).ok()?, TextEnds::Zero).ok()
        });
        let text_of = |value: &[u8]| {
            if !header.localized {
                return value.strip_suffix(&[0]).unwrap_or(value).to_vec();
            }
            let number = value.first_chunk().map_or(0, |number| u32::from_le_bytes(*number));
            match table.as_ref().and_then(|table| table.get(number)) {
                _ if number == 0 => Vec::new(),
                // Both sides have tests of their own for other letters.
                Some(text) => text.chars().map(|letter| if letter.is_ascii() { letter as u8 } else { b'?' }).collect(),
                // The texts of add-ons are in other archives.
                None => format!("Text {number:x}\r\nand more").into_bytes(),
            }
        };
        let owner_of = |id: u32| {
            let master = header.masters.get((id >> 24) as usize);
            (master.map_or_else(|| name.clone(), ToString::to_string).to_lowercase(), id & 0xff_ffff)
        };
        let mut visit = |record: &plugin::Record<'_>| {
            let bytes = record.data().expect("a record");
            let (mut data, mut links) = (Vec::new(), Vec::new());
            for field in Fields::new(&bytes) {
                let field = field.expect("a field");
                match &field.tag.0 {
                    b"NAM0" | b"WNAM" | b"DESC" | b"BTXT" | b"ITXT" | b"RNAM" | b"UNAM" | b"FULL" => {
                        data.extend(as_field(&field.tag.0, &[text_of(field.data), vec![0]].concat()));
                    }
                    b"TNAM" => {
                        // The number in the plugin of the test comes later.
                        let id = field.data.first_chunk().map_or(0, |id| u32::from_le_bytes(*id));
                        data.extend(as_field(b"TNAM", &[0; 4]));
                        links.push((data.len() - 4, owner_of(id)));
                    }
                    // Scripts, models and the like of furniture make no difference here, but have links to other forms.
                    b"EDID" | b"BSIZ" | b"ISIZ" | b"CTDA" | b"CIS1" | b"CIS2" | b"ANAM" | b"ITID" | b"VNAM" => {
                        data.extend(as_field(&field.tag.0, field.data));
                    }
                    _ => {}
                }
            }
            let key = owner_of(record.id);
            let new = Found { version: VERSION, data, links };
            match found.iter_mut().find(|(other, _)| *other == key) {
                Some((_, old)) => *old = new,
                None => found.push((key, new)),
            }
        };
        visit_terminals(items, &mut visit);
    }
    found
}

fn visit_terminals(items: Items<'_>, visit: &mut impl FnMut(&plugin::Record<'_>)) {
    for item in items {
        match item.expect("a record or a group") {
            Item::Record(record) => {
                if record.tag == Tag(*b"TERM") {
                    visit(&record);
                }
            }
            Item::Group(group) => {
                if !matches!(group.kind, plugin::GroupKind::Type(tag) if tag != Tag(*b"TERM")) {
                    visit_terminals(group.items, visit);
                }
            }
        }
    }
}

/// A terminal with an entry of each kind, as no terminal of the owner has a picture.
fn made_up_terminal() -> Found {
    let text = |tag, text: &str| as_field(tag, &[text.as_bytes(), &[0]].concat());
    let mut data = [text(b"NAM0", "Made up"), text(b"WNAM", "Line\r\nand line")].concat();
    for (number, (flags, tag, result)) in [
        (0x10, b"VNAM", "Picture.dds"),
        (8, b"UNAM", "A text\r\nwith lines"),
        (0x10, b"VNAM", "Other.dds"),
        (8 | 2, b"UNAM", "Another text"),
        (1, b"TNAM", ""),
        (2, b"TNAM", ""),
        (1 | 2, b"TNAM", ""),
    ]
    .into_iter()
    .enumerate()
    {
        data.extend([text(b"ITXT", &format!("Entry {number}")), text(b"RNAM", "Working")].concat());
        data.extend([as_field(b"ANAM", &[flags]), as_field(b"ITID", &[number as u8, 0])].concat());
        data.extend(if tag == b"TNAM" { as_field(tag, &[0; 4]) } else { text(tag, result) });
    }
    Found { version: VERSION, data, links: Vec::new() }
}

/// Lets both sides read all terminals, and gives ours. Their numbers go from [`FIRST`].
fn read_terminals(game: &Game) -> (Forms, u32) {
    const TES4: u32 = 0;
    let mut found = all_terminals();
    // It is the last one.
    found.push(((String::new(), 0), made_up_terminal()));
    let numbers: HashMap<_, _> = (FIRST..).zip(&found).map(|(number, (key, _))| (key.clone(), number)).collect();
    let count = found.len() as u32;

    let header = |tag: &[u8; 4], size: usize, id: u32, version: u16| {
        let numbers = [size as u32, TES4, id, 0, u32::from(version)].map(u32::to_le_bytes);
        [&tag[..], numbers.as_flattened()].concat()
    };
    let mut contents = header(b"TES4", 0, 0, VERSION);
    let mut addresses = HashMap::new();
    for (number, (_, terminal)) in (FIRST..).zip(&mut found) {
        for (place, link) in &terminal.links {
            let link: u32 = numbers.get(link).copied().unwrap_or_default();
            terminal.data[*place..place + 4].copy_from_slice(&link.to_le_bytes());
        }
        contents.extend(header(b"TERM", terminal.data.len(), number, terminal.version));
        contents.extend(&terminal.data);

        let form: GameForm = game.load_form(Tag(*b"TERM"), terminal.version, &terminal.data);
        set_field(form.address, 0x14, number);
        addresses.insert(number, form.address);
    }
    // Links are numbers until all forms are there.
    for form in addresses.values() {
        let entries = field::<Address>(*form, 0x1b8);
        for entry in (0..field::<u32>(*form, 0x1c8) as usize).map(|index| entries + index * 0x28) {
            const OPENS: u8 = 4;
            if field::<u8>(entry, 0x22) & OPENS != 0 {
                let link = field::<usize>(entry, 0x10) as u32;
                set_field(entry, 0x10, addresses.get(&link).copied().unwrap_or(0));
            }
        }
    }
    FORMS.set(addresses);

    let mut forms = Forms::default();
    let made_up =
        Plugin { name: "made up.esm".to_owned(), header: Header::default(), slot: Slot::Normal(0), masters: vec![] };
    forms.load(&made_up, &contents, None).expect("the plugin of the test");
    let missing: Vec<_> =
        (FIRST..FIRST + count).filter(|number| forms.terminals.get(FormId(*number)).is_none()).collect();
    assert!(missing.is_empty(), "{missing:?} {:?}", forms.problems);
    (forms, count)
}

// The comparison.

#[derive(Debug, Default)]
struct Seen {
    pages: usize,
    texts: usize,
    pictures: usize,
    words: usize,
    tapes: usize,
    hacked: usize,
    locked_out: usize,
    logins: usize,
    runs: usize,
    programs: usize,
    actions: usize,
    closed: usize,
}

/// A terminal on both sides.
struct Pair<'a> {
    theirs: Theirs<'a>,
    menu: TerminalMenu<FormId>,
    ours: Ours<'a>,
    seen: &'a mut Seen,
    is_over: bool,
    /// What the game said comes next, when scripts took too long.
    late: Option<u32>,
}

/// The number of a holotape of the player.
const TAPE_NUMBER: u32 = 77;
/// The number of the mode in which the player hacks.
const HACKING: u32 = 1;

/// What both sides do next.
#[derive(Clone, Debug)]
enum Step {
    Wait(u16),
    Call(u32, &'static str, Vec<Value>),
    Key(&'static str, f32, f32),
    Arrow(u32),
    /// The kind of what comes next, if the game said so because its scripts took too long.
    ScriptsAreReady(Option<u32>),
    Back,
    UseSlot,
    InsertTape,
}

/// Lets a menu of ours work.
fn with_reach<'a, R>(ours: &mut Ours<'a>, action: impl FnOnce(&mut Reach<'_, Ours<'a>>) -> R) -> R {
    let mut behavior = terminal::kind::<Ours<'static>>().behavior;
    let (mut cursor, mut movie) = (Cursor::default(), border::Movie);
    let open = [Name::new("MessageBoxMenu")];
    let mut reach = Reach {
        movie: &mut movie,
        engine: ours,
        behavior: &mut behavior,
        cursor: &mut cursor,
        open: if world().has_question { &open } else { &[] },
        functions: &[],
        added: &[],
    };
    action(&mut reach)
}

impl<'a> Pair<'a> {
    /// Lets both sides do something from the same moment on, and compares what they say. Gives the lines.
    fn both<A: PartialEq + std::fmt::Debug>(
        &mut self,
        what: &dyn std::fmt::Debug,
        theirs: impl FnOnce(&Theirs<'_>) -> A,
        ours: impl FnOnce(&mut TerminalMenu<FormId>, &mut Reach<'_, Ours<'a>>) -> A,
    ) -> Vec<String> {
        let before = (world(), SHOWN.get());
        heard();
        SCRIPTS_ARE_READY.set(None);
        let their_answer = theirs(&self.theirs);
        let their_lines = tidy(heard());
        let after = (world().asked, SHOWN.get());
        self.late = SCRIPTS_ARE_READY.get();

        WORLD.set(Some(before.0));
        SHOWN.set(before.1);
        self.ours.is_ready = false;
        let menu = &mut self.menu;
        let our_answer = with_reach(&mut self.ours, |reach| ours(menu, reach));
        let our_lines = tidy(heard());
        assert_eq!(our_lines, their_lines, "{what:?} in {:?}", world());
        assert_eq!(our_answer, their_answer, "{what:?} in {:?}", world());
        assert_eq!((world().asked, SHOWN.get()), after, "{what:?}");
        assert_eq!(self.ours.is_ready, SCRIPTS_ARE_READY.get().is_some(), "{what:?}");
        our_lines
    }

    fn take(&mut self, step: &Step) {
        let lines = match step.clone() {
            Step::Wait(milliseconds) => {
                let now = field::<u64>(global::NOW, 0);
                set_field(global::NOW, 0, now + u64::from(milliseconds));
                self.both(
                    step,
                    |theirs| theirs.update(),
                    |menu, reach| {
                        menu.update(f32::from(milliseconds) / 1000.0, reach);
                    },
                )
            }
            Step::Call(number, function, arguments) => self.both(
                step,
                |theirs| theirs.call(number, &arguments),
                |menu, reach| border::describe(&menu.call(function, &arguments, reach)),
            ),
            Step::Key(name, value, held) => self.both(
                step,
                |theirs| theirs.act(name, value, held),
                |menu, reach| {
                    let action = Action { name: Name::new(name), value, held, is_forbidden: false };
                    Menu::<Ours<'_>>::wants(menu, &action) && menu.act(&action, reach)
                },
            ),
            Step::Arrow(code) => {
                // The kind of an event for a movie, and the number of the key.
                const KEY_DOWN: u32 = 5;
                let event = [KEY_DOWN, 0, code, 0];
                let data = [0_usize, 0, 0, event.as_ptr() as usize];
                self.both(
                    step,
                    |theirs| theirs.tell(5, data.as_ptr() as usize),
                    |menu, reach| {
                        let _ = menu.point(Input::Key { code, is_down: true }, reach);
                    },
                )
            }
            Step::ScriptsAreReady(late) => {
                // What comes next depends on the kind of the entry, which the game keeps in the message.
                let callback = field::<Address>(self.theirs.menu, menu::CALLBACK);
                self.both(
                    step,
                    |theirs| {
                        if late.is_none() {
                            call!(theirs.game, 0x1_40bd_17e0, (Address), callback);
                        }
                        let mode = late.or_else(|| SCRIPTS_ARE_READY.take());
                        mode.into_iter().for_each(|mode| deliver(theirs, "TerminalRunResults", mode));
                    },
                    |menu, reach| {
                        let _ = menu.receive(&terminal::scripts_are_ready(), reach);
                    },
                )
            }
            Step::Back | Step::UseSlot | Step::InsertTape => {
                let (name, payload) = match step {
                    Step::Back => ("BackLevel", Payload::Text("BackLevel".into())),
                    Step::UseSlot => ("HolotapeActivate", Payload::Text("HolotapeActivate".into())),
                    _ => ("", Payload::Unsigned(TAPE_NUMBER)),
                };
                let message = Message { menu: Name::new("TerminalMenu"), kind: MessageKind::Custom, payload };
                self.both(
                    step,
                    |theirs| deliver(theirs, name, TAPE_NUMBER),
                    |menu, reach| {
                        let _ = menu.receive(&message, reach);
                    },
                )
            }
        };
        self.seen.look(&lines);
        self.is_over |= lines.iter().any(|line| line == "TerminalMenu Hide");
        if self.ours.is_ready {
            // The time of the scripts is over, and the menu told itself so.
            let mode = self.late;
            self.take(&Step::ScriptsAreReady(mode));
        }
    }

    /// Lets a frame pass if the player just moved on the board. The game notices only then what they point at, and we do at
    /// once.
    fn settle(&mut self) {
        const HAS_MOVED: u8 = 2;
        const IS_LOCKED_OUT: u8 = 4;
        // The first frame after the letters have appeared only notices that they did.
        for _ in 0..2 {
            let flags = field::<u8>(global::HACKING_FLAGS, 0) & (HAS_MOVED | IS_LOCKED_OUT);
            if field::<u32>(self.theirs.menu, menu::MODE) == HACKING && flags == HAS_MOVED {
                self.take(&Step::Wait(125));
            }
        }
    }

    /// What somebody at the terminal could do now.
    fn next(&self, choices: &mut Random) -> Step {
        let mode = field::<u32>(self.theirs.menu, menu::MODE);
        let keys = ["Accept", "Activate", "Cancel", "Cancel", "XButton", "Pipboy", "Jump"];
        match choices.below(if mode == HACKING { 40 } else { 20 }) {
            0..8 => Step::Wait([125, 250, 500, 1000, 2500][choices.below(5) as usize]),
            8..10 => Step::Call(3, "OnMenuItemSelect", vec![]),
            10 if mode != HACKING || choices.below(4) == 0 => Step::Key(keys[choices.below(7) as usize], 0.0, 0.25),
            11 => Step::Key(keys[choices.below(3) as usize], 1.0, [0.0, 0.25, 0.5][choices.below(3) as usize]),
            10 | 12..15 => Step::ScriptsAreReady(None),
            15 => match choices.below(6) {
                // The game crashes without a terminal in the world.
                0 if world().place == Place::World => Step::UseSlot,
                1 if world().place == Place::World && world().has_slot => Step::InsertTape,
                2 | 3 => Step::Back,
                _ => Step::Wait(125),
            },
            16 => Step::Call(9, "GetStartingListPosition", vec![]),
            17 => match choices.below(4) {
                0 => Step::Call(12, "GetDisplayRate", vec![]),
                1 => Step::Call(4, "GetHackingBoardCharWidth", vec![]),
                2 => Step::Call(5, "GetHackingBoardCharHeight", vec![]),
                _ => Step::Call(2, "ActivateScrollSound", vec![(choices.below(2) == 0).into()]),
            },
            18 if mode == HACKING => Step::Call(11, "GetNumGuesses", vec![]),
            18 | 19 => Step::Key("Accept", 0.0, 0.1),
            20..24 => Step::Arrow(0x24 + choices.below(6)),
            24..27 => {
                let (line, letter) = (choices.below(16), choices.below(40));
                Step::Call(7, "SelectHackingWord", vec![(line * 40 + letter).into(), line.into()])
            }
            _ => Step::Call(8, "ValidateHackingWord", vec![]),
        }
    }

    /// Closes the terminal.
    fn close(&mut self) {
        const HIDE: u32 = 3;
        let message = Message { menu: Name::new("TerminalMenu"), kind: MessageKind::Hide, payload: Payload::None };
        self.both(
            &"closing",
            |theirs| {
                theirs.tell(HIDE, 0);
                // The game does this when it deletes the menu.
                say("TerminalMenuButtons Hide");
            },
            |menu, reach| {
                let _ = menu.receive(&message, reach);
            },
        );
    }
}

/// Gives the game's menu a message with a name and a number.
fn deliver(theirs: &Theirs<'_>, name: &str, number: u32) {
    const CUSTOM: u32 = 6;
    let name = border::fixed(theirs.game, name);
    let data = [0_usize, 0, 0, 0, name, number as usize];
    theirs.tell(CUSTOM, data.as_ptr() as usize);
}

/// Lines that both sides have to have. The second menu is only there in the world, and the game sends it messages
/// elsewhere too.
fn tidy(lines: Vec<String>) -> Vec<String> {
    let is_in_world = world().place == Place::World;
    let is_told =
        |line: &String| !line.starts_with("perk") && (is_in_world || !line.starts_with("TerminalMenuButtons"));
    // Where nothing is lit up in a second line, the game leaves the letters from before.
    let without_old = |line: String| match line.rfind(", -1, \"") {
        Some(place) if line.contains("ShowHackingHighlight") => format!("{}, -1, \"\")", &line[..place]),
        _ => line,
    };
    lines.into_iter().filter(is_told).map(without_old).collect()
}

impl Seen {
    fn look(&mut self, lines: &[String]) {
        let count = |text: &str| lines.iter().filter(|line| line.contains(text)).count();
        self.actions += 1;
        self.pages += count("InvalidateData");
        self.texts += count("displayText");
        self.pictures += count("LoadDisplayImage");
        self.words += count("ShowHackingHighlight");
        self.hacked += count("Password Accepted");
        self.locked_out += count("TerminalLockout");
        self.logins += count("Accessing system");
        self.tapes += count("tape loaded");
        self.runs += count("run ");
        self.programs += count("program ");
        self.closed += count("TerminalMenu Hide");
    }

    fn check(&self) {
        let all = [
            self.pages,
            self.texts,
            self.pictures,
            self.words,
            self.hacked,
            self.locked_out,
            self.logins,
            self.tapes,
            self.runs,
            self.programs,
            self.closed,
        ];
        assert!(all.iter().all(|count| *count > 10), "{self:?}");
    }
}

/// Opens a terminal on both sides, and does `steps` things at it.
fn use_terminal(
    game: &Game,
    forms: &Forms,
    dictionary: &mut Dictionary,
    first: World,
    seed: u32,
    steps: usize,
    seen: &mut Seen,
) {
    let mut choices = Random::new(seed.wrapping_mul(0x9e37_79b9) | 1);
    words::CASE.set(words::Case { level: choices.below(4), words: 3 + choices.below(15), allowed: 4.0 });
    let is_longer = choices.below(2) == 0;
    WORLD.set(Some(first));
    set_field(made_up(THING), 0x14, u32::from(is_longer));
    SHOWN.set(Shown::default());
    border::reset_clock();
    heard();
    let theirs = Theirs::new(game);
    let opened = heard();
    let ours = Ours {
        forms,
        dictionary,
        random: game.random(seed),
        game: None,
        address: made_up(THING) as u16,
        is_longer,
        is_ready: false,
    };
    let menu = TerminalMenu::default();
    let mut pair = Pair { theirs, menu, ours, seen, is_over: false, late: None };
    let message = Message { menu: Name::new("TerminalMenu"), kind: MessageKind::Show, payload: Payload::None };
    let lines = pair.both(
        &"opening",
        |theirs| {
            opened.into_iter().for_each(say);
            theirs.tell(1, 0);
        },
        |menu, reach| {
            let _ = menu.receive(&message, reach);
        },
    );
    pair.seen.look(&lines);
    for _ in 0..steps {
        let shown = Shown {
            selected: choices.below(8) as i32 - 1,
            is_writing: choices.below(4) == 0,
            is_done: choices.below(2) == 0,
        };
        SHOWN.set(shown);
        let (tape_ends, asks, moves) = (choices.below(10) == 0, choices.below(20) == 0, choices.below(30) == 0);
        change_world(|world| {
            world.is_playing &= !tape_ends;
            world.has_question = asks;
            world.is_pipboy_moving = moves;
        });
        // Fields of the Pip-Boy that say that it moves.
        set_field(made_up(PIPBOY), 0x1c6, moves);
        let step = pair.next(&mut choices);
        pair.take(&step);
        pair.settle();
        if pair.is_over {
            break;
        }
    }
    pair.close();
}

/// Gets both sides ready, with all terminals of the owner.
fn with_terminals(action: &mut dyn FnMut(&Game, &Forms, u32, &mut Dictionary)) {
    border::with_replaced(&mut game(), &replacements(), &mut |game| {
        let (forms, count) = read_terminals(game);
        assert!(count > 1000, "{count} terminals");
        let words: Vec<_> = words::Theirs::new(game).read(&words::made_up_words());
        make_objects(game);
        action(game, &forms, count, &mut words.into_iter().collect());
        for place in [global::PLAYER, global::TERMINAL, global::PIPBOY, global::PIPBOY_ITEMS, global::HUD_MODES] {
            set_field(place, 0, 0_usize);
        }
    });
}

/// Every terminal of the owner, with conditions that are all true, and with others.
#[test]
#[ignore = "needs the game's files"]
fn every_terminal_has_the_same_pages() {
    with_terminals(&mut |game, forms, count, dictionary| {
        let mut seen = Seen::default();
        for first in FIRST..FIRST + count {
            for holds_all in [true, false] {
                let world = World { first, tape_page: first, seed: first, holds_all, ..QUIET };
                use_terminal(game, forms, dictionary, world, first, 0, &mut seen);
            }
        }
        assert_eq!(seen.pages, 2 * count as usize, "one page each time");
        assert!(seen.texts > 1000, "{seen:?}");
    });
}

/// Walks through the terminals, with holotapes, scripts, passwords and hacking.
#[test]
#[ignore = "needs the game's files"]
fn terminals_answer_the_same() {
    with_terminals(&mut |game, forms, count, dictionary| {
        let mut seen = Seen::default();
        for seed in 1..2000 {
            let mut choices = Random::new(seed * 77);
            let any = |choices: &mut Random| FIRST + choices.below(count);
            let mut attached: [_; 4] =
                std::array::from_fn(|_| (choices.below(3) == 0).then(|| (any(&mut choices), choices.below(4) == 0)));
            let world = World {
                place: [Place::World, Place::World, Place::World, Place::Pipboy, Place::Tape]
                    [choices.below(5) as usize],
                first: any(&mut choices),
                attached,
                access: [Access::Free, Access::Free, Access::Password, Access::Locked][choices.below(4) as usize],
                has_slot: choices.below(3) != 0,
                plays_at_once: choices.below(8) == 0,
                tape: (choices.below(3) != 0).then(|| [0, 1, 1, 2, 2, 2, 2, 3][choices.below(8) as usize]),
                tape_page: any(&mut choices),
                is_playing: choices.below(3) == 0,
                has_question: false,
                is_pipboy_moving: false,
                can_load_pictures: choices.below(4) != 0,
                asked: 0,
                seed,
                holds_all: false,
            };
            if choices.below(3) == 0 {
                // Two turrets with one terminal, of which only one shows.
                attached = [attached[0].map(|(number, _)| (number, false)); 4];
            }
            let world = World { attached, ..world };
            let has_all_kinds = choices.below(4) == 0;
            let first = if has_all_kinds { FIRST + count - 1 } else { world.first };
            let world = fit(World { first, ..world });
            use_terminal(game, forms, dictionary, world, seed, 80, &mut seen);
        }
        seen.check();
    });
}

/// Takes back what cannot be at once.
fn fit(mut world: World) -> World {
    if world.place != Place::World {
        // Only what stands in the world has a lock, a slot and links.
        world.access = Access::Free;
        world.has_slot = false;
        world.attached = [None; 4];
    }
    if world.place == Place::Tape {
        world.tape = Some(3);
        world.tape_page = world.first;
    }
    if !world.has_slot && world.place == Place::World {
        world.tape = None;
    }
    world
}

#[test]
#[ignore = "needs the game's files"]
fn the_menu_is_like_the_game_s() {
    with_terminals(&mut |game, _, _, _| {
        WORLD.set(Some(QUIET));
        let theirs = Theirs::new(game);
        heard();
        let mut ours = terminal::kind::<Ours<'static>>().behavior;
        // The test does not look at where it is drawn.
        ours.surface = f4_ui::menu::Surface::Screen;
        // The game adds the keys by itself, and not as those of the menu.
        ours.keys = None;
        assert_eq!(border::behavior(theirs.menu, menu::FLAGS, menu::DEPTH, menu::KEYS), ours);

        call!(game, 0x1_40bc_7340, (Address), theirs.menu);
        let names = without_numbers(heard());
        assert_eq!(terminal::kind::<Ours<'static>>().functions, names);
        call!(game, 0x1_40bc_b190, (Address), theirs.menu);
        let names = without_numbers(heard());
        assert_eq!(terminal::buttons::kind::<Ours<'static>>().functions, names);

        // Which keys are for the menu although the player may not use them now.
        for name in ["Activate", "Accept", "Cancel", "Jump"] {
            let event = [0, 0, 0, 0, 0, border::fixed(game, name)];
            let theirs = call!(game, 0x1_40bc_ac00, (Address, *const usize) -> bool, theirs.menu, event.as_ptr());
            let action = Action { name: Name::new(name), value: 0.0, held: 0.1, is_forbidden: true };
            assert_eq!(Menu::<Ours<'_>>::wants(&TerminalMenu::<FormId>::default(), &action), theirs, "{name}");
        }
    });
}

/// The names of functions, without the numbers that the game has for them.
fn without_numbers(lines: Vec<String>) -> Vec<String> {
    lines.into_iter().filter_map(|line| Some(line.split_once(' ')?.1.to_owned())).collect()
}

/// The second menu, which says what the keys do.
#[test]
#[ignore = "needs the game's files"]
fn the_buttons_say_the_same() {
    with_terminals(&mut |game, forms, _, dictionary| {
        let mut ours = Ours {
            forms,
            dictionary,
            random: Random::new(1),
            game: None,
            address: 0,
            is_longer: false,
            is_ready: false,
        };
        for tape in [None, Some(1)] {
            WORLD.set(Some(World { tape, has_slot: true, ..QUIET }));
            set_field(global::TERMINAL, 0, made_up(THING));
            let menu = Box::leak(Box::new([0_u64; 0x40])).as_mut_ptr() as usize;
            call!(game, 0x1_40bc_b060, (Address, Address) -> Address, menu, 0);
            let functions = [instead::data_of as *const () as usize; 3];
            let mut buttons = TerminalButtons::default();
            let kind = terminal::buttons::kind::<Ours<'static>>();
            assert_eq!(border::behavior(menu, menu::FLAGS, menu::DEPTH, menu::KEYS), kind.behavior);

            let message = |kind, payload| Message { menu: Name::new("TerminalMenuButtons"), kind, payload };
            with_reach(&mut ours, |reach| {
                let _ = buttons.receive(&message(MessageKind::Show, Payload::None), reach);
            });
            heard();
            let text = |text: &str| Payload::Text(text.into());
            let exit = |goes_back| Payload::Named(Name::new("SetExitButtonText"), Box::new(Payload::Bool(goes_back)));
            for (name, number, payload) in [
                ("SetExitButtonText", 0, exit(false)),
                ("SetExitButtonText", 1, exit(true)),
                ("SetHolotapeButtonText", 0, text("SetHolotapeButtonText")),
                ("ToggleHolotapeButtonState", 0, text("ToggleHolotapeButtonState")),
                ("Something", 0, text("Something")),
            ] {
                const CUSTOM: usize = 6;
                let data = [0_usize, 0, 0, 0, border::fixed(game, name), number];
                let their_message = [functions.as_ptr() as usize, 0, CUSTOM, data.as_ptr() as usize];
                let reaction = call!(game, 0x1_40bc_b230, (Address, *const usize) -> u32, menu, their_message.as_ptr());
                let their_lines = heard();
                let our_reaction =
                    with_reach(&mut ours, |reach| buttons.receive(&message(MessageKind::Custom, payload), reach));
                assert_eq!(heard(), their_lines, "{name}");
                let reactions = [Reaction::Handled, Reaction::Refused, Reaction::PassOn];
                assert_eq!(our_reaction, reactions[reaction as usize], "{name}");
            }
            for (number, function) in [(10_usize, "BackLevel"), (13, "HolotapeActivate")] {
                let parameters = [0, 0, 0, 0, 0, 0, number];
                call!(game, 0x1_40bc_b1d0, (Address, *const usize), menu, parameters.as_ptr());
                let their_lines = heard();
                with_reach(&mut ours, |reach| buttons.call(function, &[], reach));
                assert_eq!(heard(), their_lines, "{function}");
                assert_eq!(their_lines, [format!("TerminalMenu {function}")]);
            }
        }
    });
}

/// The texts of the menu, and the settings that have them.
#[test]
#[ignore = "needs the game's executable"]
fn words_are_those_of_the_game() {
    const GAME_SETTINGS: usize = 0x1_42c4_a918;
    let game = game();
    let mut texts = HashMap::new();
    for address in (0x1_436c_b000_usize..0x1_4373_8000).step_by(8) {
        if field::<usize>(address, 0) == GAME_SETTINGS {
            let name = text_at(field(address, 0x10));
            if name.starts_with('s') {
                texts.insert(name, text_at(field(address, 8)));
            }
        }
    }
    for word in Word::ALL {
        assert_eq!(texts.get(word.setting).map(String::as_str), Some(word.default), "{}", word.setting);
    }
    let _: Pace = game.settings(0);
}
