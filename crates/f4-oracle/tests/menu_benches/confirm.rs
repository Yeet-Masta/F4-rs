//! The question before something is made: the same list, the same look, and the same answer.

use std::{collections::BTreeMap, ffi::c_char};

use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, Forms};
use f4_oracle::game::Game;
use f4_platform::input::gamepad::Direction;
use f4_ui::{
    Calls, Menu, Movie, Object, Value,
    cursor::Cursor,
    menu::{Action, Behavior, Reach},
    menus::workbench::confirm::{self, About, Amount, ConfirmMenu, Host, Question},
    objects::color::GameColors,
};
use f4_world::{Message, MessageKind, Payload};

use super::{
    Address, THEIRS,
    border::{close, pick, set_colors, set_movie, some_colors},
    c_text, call, first_round,
    flash::{Raw, Running},
    functions::functions_of,
    loaded::{Loaded, write_array},
    locked,
    movies::{FRAME, compare, connect, open_pairs, shown},
    player::with_player,
    read, rounds, write, zeros,
};

const FILE: &str = r"Interface\ExamineConfirmMenu.swf";
const ROOT: &str = "root1.Menu_mc";
const FUNCTIONS: [&str; 2] = ["onAcceptPress", "onCancelPress"];
/// The size of the game's menu.
const SIZE: usize = 0x100;
/// Where the game has the last answer.
const ANSWER: usize = 0x1_45a6_7189;

/// The game's menu as the one that answers its movie.
struct Theirs<'g> {
    game: &'g Game,
    menu: Address,
}

impl Calls for Theirs<'_> {
    fn call(&mut self, _: &mut dyn Movie, function: &str, _: &[Value]) -> Value {
        let about = zeros(0x38);
        write(about, 0x30, FUNCTIONS.iter().position(|name| *name == function).unwrap());
        call!(self.game, 0x1_40b1_4f30, fn(Address, Address), self.menu, about);
        Value::Undefined
    }
}

/// The rest of the game for the port.
struct Engine<'a> {
    forms: &'a Forms,
    question: Question,
    colors: GameColors,
    log: Vec<String>,
    answer: Option<bool>,
}

impl Host for Engine<'_> {
    fn question(&self) -> Question {
        self.question.clone()
    }

    fn answer(&mut self, is_yes: bool) {
        assert_eq!(self.answer.replace(is_yes), None);
    }

    fn forms(&self) -> &Forms {
        self.forms
    }

    fn set_shown(&mut self, is_shown: bool) {
        self.log.push(format!("hud {is_shown}"));
    }

    fn play(&mut self, sound: &str) {
        self.log.push(format!("play {sound}"));
    }

    fn send(&mut self, message: Message) {
        assert_eq!((&*message.menu, message.kind), ("ExamineConfirmMenu", MessageKind::Hide));
        self.log.push("message 3 to ExamineConfirmMenu".to_owned());
    }

    fn colors(&self) -> GameColors {
        self.colors
    }
}

struct Ours<'a> {
    menu: ConfirmMenu,
    engine: Engine<'a>,
    behavior: Behavior,
    cursor: Cursor,
}

impl Ours<'_> {
    /// Does something with the menu, which can use the movie.
    fn with<R>(
        &mut self,
        movie: &mut dyn Movie,
        action: impl FnOnce(&mut ConfirmMenu, &mut Reach<'_, Engine<'_>>) -> R,
    ) -> R {
        let Self { menu, engine, behavior, cursor } = self;
        let open = [Name::new("ExamineConfirmMenu")];
        action(menu, &mut Reach { movie, engine, behavior, cursor, open: &open, functions: &[], added: &[] })
    }
}

impl Calls for Ours<'_> {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        self.with(movie, |menu, reach| menu.call(function, arguments, reach))
    }
}

/// An array of the game with forms and counts.
fn amounts(amounts: &[Amount], loaded: &Loaded) -> Address {
    let array = zeros(0x18);
    write_array(array, amounts.iter().map(|(id, count)| (loaded.address(*id), u64::from(*count))).collect());
    array
}

/// The game's `InitData` for a question.
fn data_of(question: &Question, loaded: &Loaded, game: &Game) -> Address {
    let [text, accept] = [&question.text, &question.accept].map(|text| c_text(text));
    let data = zeros(0x80);
    match &question.about {
        About::Nothing => {
            call!(
                game,
                0x1_40b1_4ba0,
                fn(Address, *const c_char, *const c_char, bool) -> Address,
                data,
                text,
                accept,
                true
            );
        }
        About::Cost { needs, used } => {
            /// An array of the kind for short-lived things has its items and their count here.
            const SCRAP_ITEMS: usize = 0x8;
            const SCRAP_COUNT: usize = 0x18;
            let needs = amounts(needs, loaded);
            let used_there = zeros(0x20);
            write(used_there, SCRAP_ITEMS, read::<Address>(amounts(used, loaded), 0));
            write(used_there, SCRAP_COUNT, used.len() as u32);
            call!(
                game,
                0x1_40b1_4c00,
                fn(Address, *const c_char, *const c_char, Address, Address) -> Address,
                data,
                text,
                accept,
                needs,
                used_there
            );
        }
        About::Gain { source, gains } => {
            call!(
                game,
                0x1_40b1_4ca0,
                fn(Address, *const c_char, *const c_char, *const c_char, Address) -> Address,
                data,
                text,
                accept,
                c_text(source),
                amounts(gains, loaded)
            );
        }
        About::Lack { needs } => {
            /// The table of how many there are of each.
            const AVAILABLE: usize = 0x30;
            let listed: Vec<_> = needs.iter().map(|(need, _)| *need).collect();
            call!(game, 0x1_40b1_4d40, fn(Address, Address) -> Address, data, amounts(&listed, loaded));
            for ((id, _), available) in needs {
                let form = loaded.address(*id);
                // `BSTScatterTable::Insert`, as the menu for power armor fills it.
                call!(game, 0x1_40ba_7750, fn(Address, &Address, &u32, &u8), data + AVAILABLE, &form, available, &0);
            }
        }
    }
    data
}

/// Both halves of the test.
struct Pair<'a, 'g> {
    game: &'g Game,
    ours: Ours<'a>,
    our_movie: Running,
    /// The game's menu.
    menu: Address,
    their_movie: Running,
    /// The menus in both movies.
    roots: [Object; 2],
}

impl<'a, 'g> Pair<'a, 'g> {
    fn open(
        question: Question,
        loaded: &'a Loaded,
        game: &'g Game,
        [mut our_movie, mut their_movie]: [Running; 2],
    ) -> Self {
        /// The flags of a menu, its depth, and what this one should have.
        const FLAGS: usize = 0x58;
        const DEPTH: usize = 0x64;
        const OURS: u32 = 0x8419;
        const ABOVE_BUTTONS: u8 = 0x11;
        extern "win64" fn data_of_message(message: Address) -> Address {
            read(message, 0x20)
        }
        static TABLE: [extern "win64" fn(Address) -> Address; 3] = [data_of_message; 3];
        const SHOW: u32 = 1;

        let roots = [&mut our_movie, &mut their_movie]
            .map(|movie| movie.variable(ROOT).object().expect("the movie has the menu").clone());
        let root: Raw = their_movie.raw(&roots[1].clone().into());
        set_movie(&their_movie, &root);

        let menu = zeros(SIZE);
        call!(game, 0x1_40b1_4dc0, fn(Address) -> Address, menu);
        let names = FUNCTIONS.map(str::to_owned);
        connect(&mut their_movie, &roots[1], &names, &mut Theirs { game, menu });
        let message = zeros(0x28);
        write(message, 0, TABLE.as_ptr());
        write(message, 0x10, SHOW);
        let data = zeros(0x30);
        write(data, 0x28, data_of(&question, loaded, game));
        write(message, 0x20, data);

        let colors = some_colors();
        let mut engine = Engine { forms: &loaded.forms, question, colors, log: Vec::new(), answer: None };
        let kind = confirm::kind::<Engine<'static>>();
        assert_eq!(kind.functions, FUNCTIONS);
        // The factory plays the sound, which only needs the host.
        Host::play(&mut engine, "UIMenuPopUpGeneric");
        let ours = Ours { menu: ConfirmMenu::default(), engine, behavior: kind.behavior, cursor: Cursor::default() };
        let mut pair = Self { game, ours, our_movie, menu, their_movie, roots };
        connect(&mut pair.our_movie, &pair.roots[0], &names, &mut pair.ours);
        pair.there(|game, menu| call!(game, 0x1_40b1_4fd0, fn(Address, Address) -> u32, menu, message));
        pair.tell_ours(MessageKind::Show);
        assert_eq!(read::<u32>(menu, FLAGS), OURS, "{:#x}", read::<u32>(menu, FLAGS));
        assert_eq!(read::<u8>(menu, DEPTH), ABOVE_BUTTONS);
        pair
    }

    fn there<R>(&mut self, action: impl FnOnce(&Game, Address) -> R) -> R {
        let (game, menu) = (self.game, self.menu);
        self.their_movie.answering(&mut Theirs { game, menu }, |_| action(game, menu))
    }

    fn tell_ours(&mut self, kind: MessageKind) {
        let message = Message { menu: Name::new("ExamineConfirmMenu"), kind, payload: Payload::None };
        self.ours.with(&mut self.our_movie, |menu, reach| menu.receive(&message, reach));
    }

    fn act(&mut self, name: &str, value: f32, held: f32) {
        extern "win64" fn action_of(event: Address) -> Address {
            event + 0x28
        }
        static TABLE: [extern "win64" fn(Address) -> Address; 4] = [action_of; 4];
        let event = zeros(0x40);
        write(event, 0, TABLE.as_ptr());
        call!(self.game, 0x1_41b4_1d40, fn(Address, *const c_char) -> Address, event + 0x28, c_text(name));
        write(event, 0x38, [value, held]);
        // The functions for input belong to the second part of a menu.
        let is_taken = self.there(|game, menu| {
            let takes = call!(game, 0x1_40b1_5120, fn(Address, Address) -> bool, menu + 0x10, event);
            if takes {
                call!(game, 0x1_40b1_52b0, fn(Address, Address), menu + 0x10, event);
            }
            takes
        });
        let action = Action { name: Name::new(name), value, held, is_forbidden: false };
        let ours = self.ours.with(&mut self.our_movie, |menu, reach| menu.act(&action, reach));
        assert_eq!(ours, is_taken, "{name}");
    }

    /// Pushes the left stick out of its middle.
    fn push(&mut self, direction: Direction) {
        const LEFT_STICK: u32 = 0xb;
        let event = zeros(0x48);
        write(event, 0x30, LEFT_STICK);
        let number: u32 = match direction {
            Direction::Up => 1,
            Direction::Right => 2,
            Direction::Down => 3,
            Direction::Left => 4,
        };
        write(event, 0x44, number);
        self.there(|game, menu| call!(game, 0x1_40b1_5210, fn(Address, Address), menu + 0x10, event));
        self.ours.with(&mut self.our_movie, |menu, reach| menu.push_stick(direction, reach));
    }

    /// Lets time go on in both movies.
    fn advance(&mut self, frames: u32) {
        for _ in 0..frames {
            self.our_movie.advance(FRAME, &mut self.ours);
            self.their_movie.advance(FRAME, &mut Theirs { game: self.game, menu: self.menu });
        }
    }

    /// Whether nothing differs: what happened, and all that one sees.
    fn compare(&mut self, about: &str) {
        let theirs = std::mem::take(&mut *locked(&THEIRS));
        assert_eq!(std::mem::take(&mut self.ours.engine.log), theirs, "{about}");
        let ours = shown(&mut self.our_movie, &self.roots[0]);
        let theirs = shown(&mut self.their_movie, &self.roots[1]);
        compare(&ours, &theirs, about);
    }
}

/// Components, and the things that have some.
struct Kinds {
    components: Vec<FormId>,
    junk: Vec<FormId>,
    others: Vec<FormId>,
}

impl Kinds {
    fn of(forms: &Forms) -> Self {
        let junk = forms.misc_items.iter().filter(|form| !form.data.components.is_empty());
        Self {
            components: forms.components.iter().map(|form| form.id).collect(),
            junk: junk.map(|form| form.id).collect(),
            others: forms.ingestibles.iter().map(|form| form.id).collect(),
        }
    }

    /// Up to five different ones, and junk for some of them.
    fn cost(&self, forms: &Forms, random: &mut Random) -> [Vec<Amount>; 2] {
        let (mut needs, mut used): (Vec<Amount>, Vec<Amount>) = (Vec::new(), Vec::new());
        for _ in 0..1 + random.below(5) {
            let need = pick(if random.below(4) == 0 { &self.others } else { &self.components }, random);
            if needs.iter().any(|(other, _)| *other == need) {
                continue;
            }
            needs.push((need, 1 + random.below(20)));
            if random.below(6) == 0 {
                continue;
            }
            let has = |object: &&FormId| {
                let components = &forms.misc_items.get(**object).unwrap().data.components;
                components.iter().any(|(component, _)| component.id == need)
            };
            let sources: Vec<_> = self.junk.iter().filter(has).copied().collect();
            for _ in 0..1 + random.below(3) {
                let source = if sources.is_empty() { need } else { pick(&sources, random) };
                if used.iter().all(|(other, _)| *other != source) {
                    used.push((source, 1 + random.below(9)));
                }
            }
        }
        [needs, used]
    }
}

fn some_question(kinds: &Kinds, forms: &Forms, random: &mut Random) -> Question {
    const TEXTS: [&str; 4] = ["Exit Workbench?", "$$Make Soup?", "", "Scrap item? <b>Really</b>"];
    const BUTTONS: [&str; 4] = ["$EXIT", "$BUILD", "$SCRAP", "OK"];
    let [needs, used] = kinds.cost(forms, random);
    let about = match random.below(5) {
        0 => About::Nothing,
        1 => About::Gain { source: pick(&["Axe", "", "Zweih\u{e4}nder"], random).into(), gains: needs },
        2 => About::Lack { needs: needs.into_iter().map(|need| (need, random.below(30))).collect() },
        _ => About::Cost { needs, used },
    };
    let (text, accept) = match about {
        // The game has only these for that.
        About::Lack { .. } => ("You lack the requirements to repair this item.", "$OK"),
        _ => (pick(&TEXTS, random), pick(&BUTTONS, random)),
    };
    Question { text: text.into(), accept: accept.into(), about }
}

/// Does something with both, and says what.
fn one_step(pair: &mut Pair<'_, '_>, random: &mut Random) -> String {
    const ACTIONS: [&str; 6] = ["Accept", "Activate", "Cancel", "Jump", "XButton", "Up"];
    match random.below(8) {
        0..=3 => {
            let direction = pick(&[Direction::Up, Direction::Down, Direction::Down, Direction::Left], random);
            pair.push(direction);
            format!("stick {direction:?}")
        }
        4..=6 => {
            let name = pick(&ACTIONS, random);
            let (value, held) = pick(&[(0.0, 0.1), (0.0, 0.0), (1.0, 0.0), (1.0, 0.3)], random);
            pair.act(name, value, held);
            format!("action {name} {value}")
        }
        _ => {
            let name = pick(&FUNCTIONS, random);
            pair.there(|game, menu| {
                let about = zeros(0x38);
                write(about, 0x30, FUNCTIONS.iter().position(|other| *other == name).unwrap());
                call!(game, 0x1_40b1_4f30, fn(Address, Address), menu, about);
            });
            Calls::call(&mut pair.ours, &mut pair.our_movie, name, &[]);
            name.to_owned()
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn questions_look_the_same() {
    /// Scaleform has no room for many more movies at a time.
    const AT_ONCE: u32 = 8;

    let numbered = FUNCTIONS.iter().enumerate().map(|(number, name)| ((*name).to_owned(), number));
    assert_eq!(functions_of(&mut f4_oracle::game::game(), 0x1_40b1_4f90), numbered.collect::<Vec<_>>());
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    for together in rounds(96, AT_ONCE) {
        let mut movies = open_pairs(FILE, AT_ONCE);
        with_player(|loaded, game, _| {
            set_colors(game, &some_colors());
            let kinds = Kinds::of(&loaded.forms);
            for round in together {
                let random = &mut Random::new(round + 1);
                locked(&THEIRS).clear();
                let question = some_question(&kinds, &loaded.forms, random);
                let about = match &question.about {
                    About::Nothing => "nothing",
                    About::Cost { .. } => "cost",
                    About::Gain { .. } => "gain",
                    About::Lack { .. } => "lack",
                };
                *seen.entry(about.to_owned()).or_default() += 1;
                let context = format!("{round}: {question:?}");
                let mut pair = Pair::open(question, loaded, game, movies.pop().unwrap());
                pair.compare(&context);
                for step in 0..8 {
                    let what = one_step(&mut pair, random);
                    pair.advance(random.below(4));
                    pair.compare(&format!("{context}, {step}: {what}"));
                    *seen.entry(what).or_default() += 1;
                }
                pair.tell_ours(MessageKind::Hide);
                let message = zeros(0x28);
                write(message, 0x10, 3_u32);
                pair.there(|game, menu| call!(game, 0x1_40b1_4fd0, fn(Address, Address) -> u32, menu, message));
                pair.compare(&context);
                close(game, pair.menu);
                // SAFETY: the game has the answer there.
                let answer = unsafe { *game.global::<bool>(ANSWER) };
                assert_eq!(pair.ours.engine.answer, Some(answer), "{context}");
                *seen.entry(format!("answer {answer}")).or_default() += 1;
            }
        });
    }
    println!("{seen:?}");
    if first_round() > 0 {
        return;
    }
    for kind in ["nothing", "cost", "gain", "lack", "answer true", "answer false"] {
        assert!(seen.contains_key(kind), "no {kind}");
    }
}
