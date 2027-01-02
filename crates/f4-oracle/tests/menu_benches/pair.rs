//! A menu of the game and ours, each with its movie.

use std::{collections::BTreeMap, sync::atomic::Ordering::Relaxed};

use f4_core::name::Name;
use f4_oracle::game::Game;
use f4_platform::input::{
    event::Signal,
    gamepad::{Direction, Side},
};
use f4_ui::{
    Calls, Menu, Movie, Object, Value,
    cursor::Cursor,
    menu::{Behavior, MenuKind, Reach},
    menus::workbench::Grip,
};
use f4_world::{Message, MessageKind, Payload};

use super::{
    Address, THEIRS,
    border::{close, set_movie},
    call,
    engine::Engine,
    flash::{Raw, Running},
    locked,
    movies::{FRAME, compare, connect, shown},
    read,
    room::{HAS_MODEL, IS_ASKED, IS_SEATED, QUESTION, Room},
    write, zeros,
};

pub const FILE: &str = r"Interface\ExamineMenu.swf";
pub const ROOT: &str = "root1.BaseInstance";
/// Where the game has what the last answer was, and how long it runs, in milliseconds.
const ANSWER: usize = 0x1_45a6_7189;
const TIME: usize = 0x1_45b5_b6d8;

/// The functions of the movie, with the numbers by which the game's menus know them.
pub type Functions = [(String, usize)];

/// The game's menu as the one that answers its movie.
struct Theirs<'g> {
    game: &'g Game,
    menu: Address,
    functions: &'g Functions,
    movie: *mut Running,
}

impl Calls for Theirs<'_> {
    fn call(&mut self, _: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        let number = self.functions.iter().find(|(name, _)| name == function).unwrap().1;
        // SAFETY: this is the movie that calls, which waits for the answer.
        let movie = unsafe { &mut *self.movie };
        let arguments: Vec<Raw> = arguments.iter().map(|argument| movie.raw(argument)).collect();
        let mut result = Raw::NOTHING;
        let about = zeros(0x38);
        write(about, 0, &raw mut result);
        write(about, 0x20, arguments.as_ptr());
        write(about, 0x28, arguments.len() as u32);
        write(about, 0x30, number);
        call!(self.game, 0x1_40b1_81b0, fn(Address, Address), self.menu, about);
        movie.own(result)
    }
}

/// Our menu with all that it uses.
pub struct Ours<M> {
    menu: M,
    pub engine: Engine,
    pub behavior: Behavior,
    cursor: Cursor,
}

impl<M: Menu<Engine>> Ours<M> {
    /// Does something with the menu, which can use the movie.
    pub fn with<R>(&mut self, movie: &mut dyn Movie, action: impl FnOnce(&mut M, &mut Reach<'_, Engine>) -> R) -> R {
        let Self { menu, engine, behavior, cursor } = self;
        action(menu, &mut Reach { movie, engine, behavior, cursor, open: &[], functions: &[], added: &[] })
    }
}

impl<M: Menu<Engine>> Calls for Ours<M> {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        self.with(movie, |menu, reach| menu.call(function, arguments, reach))
    }
}

/// What a movie called while nobody could answer.
struct Later(Vec<(String, Vec<Value>)>);

impl Calls for Later {
    fn call(&mut self, _: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        self.0.push((function.to_owned(), arguments.to_vec()));
        Value::Undefined
    }
}

/// Which menu it is, and how the game makes it.
pub struct Make<M> {
    pub name: &'static str,
    pub kind: MenuKind<Engine>,
    /// Turns memory into the game's menu.
    pub create: fn(&Game, Address),
    /// Takes a stick of ours.
    pub stick: fn(&mut M, &Signal, &mut Reach<'_, Engine>) -> Option<Grip>,
    /// How large that is.
    pub size: usize,
    /// Whether the menu shows its things in the world, which it does right before it is drawn.
    pub is_in_world: bool,
}

/// Both halves of a test.
pub struct Pair<'a, 'g, M> {
    room: &'a Room<'g>,
    functions: &'a Functions,
    name: &'static str,
    stick: fn(&mut M, &Signal, &mut Reach<'_, Engine>) -> Option<Grip>,
    pub ours: Ours<M>,
    pub our_movie: Running,
    /// The game's menu.
    pub menu: Address,
    pub their_movie: Running,
    /// The menus in both movies.
    pub roots: [Object; 2],
    /// Whether the menu said that it goes.
    pub is_gone: bool,
    is_in_world: bool,
    hud: Vec<String>,
    /// How often each kind of thing happened.
    pub deeds: BTreeMap<String, u32>,
}

impl<'a, 'g, M: Menu<Engine> + Default> Pair<'a, 'g, M> {
    pub fn open(
        make: Make<M>,
        room: &'a Room<'g>,
        functions: &'a Functions,
        mut engine: Engine,
        [mut our_movie, mut their_movie]: [Running; 2],
    ) -> Self {
        let Make { name, kind, create, stick, size, is_in_world } = make;
        let roots = [&mut our_movie, &mut their_movie]
            .map(|movie| movie.variable(ROOT).object().expect("the movie has the menu").clone());
        let root: Raw = their_movie.raw(&roots[1].clone().into());
        set_movie(&their_movie, &root);
        let menu = zeros(size);
        create(room.game, menu);
        let names: Vec<String> = functions.iter().map(|(name, _)| name.clone()).collect();
        let their_movie_address: *mut Running = &raw mut their_movie;
        connect(
            &mut their_movie,
            &roots[1],
            &names,
            &mut Theirs { game: room.game, menu, functions, movie: their_movie_address },
        );
        let _ = (kind.open)(&mut engine);
        let ours = Ours { menu: M::default(), engine, behavior: kind.behavior, cursor: Cursor::default() };
        let mut pair = Self {
            room,
            functions,
            name,
            stick,
            ours,
            our_movie,
            menu,
            their_movie,
            roots,
            is_gone: false,
            is_in_world,
            hud: vec![],
            deeds: BTreeMap::new(),
        };
        connect(&mut pair.our_movie, &pair.roots[0], &names, &mut pair.ours);
        pair.tell(MessageKind::Show);
        pair
    }

    /// Lets the game do something with its menu, which answers its movie meanwhile.
    pub fn there<R>(&mut self, action: impl FnOnce(&Game, Address) -> R) -> R {
        let (game, menu, functions) = (self.room.game, self.menu, self.functions);
        let mut theirs = Theirs { game, menu, functions, movie: &raw mut self.their_movie };
        self.their_movie.answering(&mut theirs, |_| action(game, menu))
    }

    /// Gives both menus a message.
    pub fn tell(&mut self, kind: MessageKind) {
        extern "win64" fn data_of(message: Address) -> Address {
            read(message, 0x20)
        }
        static TABLE: [extern "win64" fn(Address) -> Address; 3] = [data_of; 3];
        let number: u32 = match kind {
            MessageKind::Update => 0,
            MessageKind::Show => 1,
            MessageKind::Hide => 3,
            other => panic!("nobody sends {other:?} here"),
        };
        let message = zeros(0x28);
        write(message, 0, TABLE.as_ptr());
        write(message, 0x10, number);
        if kind == MessageKind::Show {
            // What a menu is told: who uses it, where, and no thing.
            let about = zeros(0x28);
            write(about, 0, [self.room.bench_number(), self.room.source_number(), u32::MAX]);
            let data = zeros(0x30);
            write(data, 0x28, about);
            write(message, 0x20, data);
        }
        self.there(|game, menu| call!(game, 0x1_40b1_a7b0, fn(Address, Address) -> u32, menu, message));
        self.tell_ours(kind, Payload::None);
    }

    /// Lets our menu do something. When it sets a value, the movie can call functions of the game. Nobody can answer them
    /// while the menu is at work, so they come afterwards.
    fn here<R>(&mut self, action: impl FnOnce(&mut M, &mut Reach<'_, Engine>) -> R) -> R {
        let mut later = Later(Vec::new());
        let ours = &mut self.ours;
        let result = self.our_movie.answering(&mut later, |movie| ours.with(movie, action));
        for (function, arguments) in later.0 {
            self.ours.call(&mut self.our_movie, &function, &arguments);
        }
        result
    }

    fn tell_ours(&mut self, kind: MessageKind, payload: Payload) {
        let message = Message { menu: Name::new(self.name), kind, payload };
        self.here(|menu, reach| menu.receive(&message, reach));
    }

    /// Lets time go on, as the game does it: first a message, then the movie, then the menu.
    pub fn advance(&mut self, frames: u32) {
        for _ in 0..frames {
            // SAFETY: the game has its time there.
            unsafe { *self.room.game.global::<u64>(TIME) += (FRAME * 1000.0) as u64 };
            self.tell(MessageKind::Update);
            let (game, menu, functions) = (self.room.game, self.menu, self.functions);
            let movie = &raw mut self.their_movie;
            self.their_movie.advance(FRAME, &mut Theirs { game, menu, functions, movie });
            self.our_movie.advance(FRAME, &mut self.ours);
            self.update(FRAME);
        }
    }

    /// Lets both menus do what they do in each frame after their movies.
    fn update(&mut self, seconds: f32) {
        self.there(|game, menu| {
            let table: Address = read(menu, 0);
            // SAFETY: the function for the time of a menu is at this place, with this signature.
            unsafe {
                game.function::<unsafe extern "win64" fn(Address, f32, u64)>(read(table, 0x20))(menu, seconds, 0);
            }
        });
        self.here(|menu, reach| menu.update(seconds, reach));
        if self.is_in_world {
            self.there(|game, menu| {
                let table: Address = read(menu, 0);
                // SAFETY: the function that prepares a menu for being drawn is at this place, with this signature.
                unsafe { game.function::<unsafe extern "win64" fn(Address)>(read(table, 0x28))(menu) };
            });
            self.ours.engine.draw();
        }
    }

    /// Answers the question of both. Whether there was one.
    pub fn answer(&mut self, is_yes: bool) -> bool {
        if !IS_ASKED.load(Relaxed) {
            return false;
        }
        // SAFETY: the game has the answer there.
        unsafe { *self.room.game.global::<bool>(ANSWER) = is_yes };
        // The game looks for the answer in every frame but the first one after it asked.
        self.advance(1);
        IS_ASKED.store(false, Relaxed);
        self.update(0.0);
        self.tell_ours(MessageKind::Custom, Payload::Bool(is_yes));
        if !is_yes {
            // The original still takes it for a repair then, and says so when a part cannot be made afterwards.
            const IS_REPAIRING: usize = 0x2f0;
            write(self.menu, IS_REPAIRING, false);
        }
        true
    }

    /// Lets both movies do something.
    pub fn invoke(&mut self, place: &str, function: &str, arguments: &[Value]) {
        let [ours, theirs] = [(&mut self.our_movie, 0), (&mut self.their_movie, 1)].map(|(movie, side)| {
            let path = if place.is_empty() { ROOT.to_owned() } else { format!("{ROOT}.{place}") };
            let _ = side;
            movie.variable(&path).object().cloned().unwrap_or_else(|| panic!("no {path}"))
        });
        self.our_movie.invoke(&ours, function, arguments, &mut self.ours);
        let (game, menu, functions) = (self.room.game, self.menu, self.functions);
        let movie = &raw mut self.their_movie;
        self.their_movie.invoke(&theirs, function, arguments, &mut Theirs { game, menu, functions, movie });
    }

    /// Lets both movies call a function of the game.
    pub fn call(&mut self, function: &str, arguments: &[Value]) {
        let ours = Calls::call(&mut self.ours, &mut self.our_movie, function, arguments);
        let (game, menu, functions) = (self.room.game, self.menu, self.functions);
        let movie: *mut Running = &raw mut self.their_movie;
        let mut theirs = Theirs { game, menu, functions, movie };
        let mut result = Value::Undefined;
        self.their_movie.answering(&mut Theirs { game, menu, functions, movie }, |running| {
            result = theirs.call(running, function, arguments);
        });
        assert_eq!(ours, result, "{function} {arguments:?}");
    }

    /// Moves a stick.
    pub fn push(&mut self, side: Side, position: [f32; 2], before: Option<Direction>, now: Option<Direction>) {
        let number = |direction| match direction {
            None => 0_u32,
            Some(Direction::Up) => 1,
            Some(Direction::Right) => 2,
            Some(Direction::Down) => 3,
            Some(Direction::Left) => 4,
        };
        let event = zeros(0x50);
        write(event, 0x30, if side == Side::Left { 0xb_u32 } else { 0xc });
        write(event, 0x38, position);
        write(event, 0x40, [before, now].map(number));
        // The functions for input belong to the second part of a menu. The game does not get there while the player leaves.
        const IS_LEAVING: usize = 0x2f1;
        if read::<u16>(self.menu, IS_LEAVING) == 0 {
            self.there(|game, menu| call!(game, 0x1_40b1_aa50, fn(Address, Address), menu + 0x10, event));
        }
        let stick = self.stick;
        let signal = Signal::Stick { side, position, before, now };
        match self.here(|menu, reach| stick(menu, &signal, reach)) {
            None => {}
            Some(Grip::Turn) => self.ours.engine.log("turn"),
            Some(Grip::Pan(by)) => self.ours.engine.log(format!("pan {by}")),
        }
    }

    /// What happened in the game. The HUD changes its mode before the menu gets its first message, and after the last one.
    /// Ours does that together with the rest.
    fn take_theirs(&mut self) -> Vec<String> {
        let (hud, rest) = std::mem::take(&mut *locked(&THEIRS)).into_iter().partition(|deed| deed.starts_with("hud "));
        self.hud.extend::<Vec<_>>(hud);
        let mut rest: Vec<String> = rest;
        // Two mistakes of the game that we do not make. It tells twice why something cannot be made, which the HUD then
        // shows once. And it plays a sound that no plugin has, where the movies play the one that is meant.
        rest.dedup_by(|this, before| this == before && this.starts_with("tell "));
        for deed in &mut rest {
            if deed == "play SoundMenuCancel" {
                *deed = "play UIMenuCancel".to_owned();
            }
        }
        rest
    }

    /// Puts last what can be in another order: what the host does in one go with making something, and the game between
    /// sounds and tutorials. And what can be done twice without a difference, which our menu learns of a bit later if the
    /// movie says it while it is changed.
    fn sorted(deeds: Vec<String>) -> Vec<String> {
        const BEGINNINGS: [&str; 5] = ["learn ", "made ", "modded ", "keep place", "no glow"];
        let is_last =
            |deed: &String| BEGINNINGS.iter().any(|beginning| deed.starts_with(beginning)) || deed.ends_with("Success");
        let (mut last, mut deeds): (Vec<_>, Vec<_>) = deeds.into_iter().partition(is_last);
        last.sort();
        last.dedup_by(|this, before| this == before && ["keep place", "no glow"].contains(&&**this));
        deeds.extend(last);
        deeds
    }

    /// Fills the card of both if only the game's is blank.
    ///
    /// The movie empties it in some of its frames. The game can have filled it right before that, and then it stays so until
    /// the player looks at something else.
    fn fill_blank_card(&mut self) {
        let [ours, theirs] = [&mut self.our_movie, &mut self.their_movie]
            .map(|movie| movie.variable(&format!("{ROOT}.ItemCardList_mc.InfoObj.length")).unsigned());
        if ours > 0 && theirs == 0 {
            *self.deeds.entry("blank card".to_owned()).or_default() += 1;
            self.call("ShowItem", &[]);
            for log in [&mut *locked(&THEIRS), &mut self.ours.engine.log] {
                log.clear();
            }
            // It is drawn in the next frame.
            self.advance(1);
        }
    }

    /// Hides the perks of the game's movie if they are those of a part that the player looked at before. The original gives
    /// loose parts no list of perks, and the movie takes that for a reason to change nothing.
    fn hide_old_perks(&mut self) {
        let movie = &mut self.their_movie;
        if let Some(entry) = chosen_line(movie)
            && movie.member(&entry, "hasLooseMod").is_true()
            && movie.member(&entry, "perkData") == Value::Undefined
        {
            for panel in ["PerkPanel0_mc", "PerkPanel1_mc"] {
                let Value::Object(panel) = movie.variable(&format!("{ROOT}.{panel}")) else { continue };
                if movie.member(&panel, "visible").is_true() {
                    *self.deeds.entry("old perks".to_owned()).or_default() += 1;
                    movie.set_member(&panel, "visible", false.into());
                }
            }
        }
    }

    /// Whether nothing differs: what happened, and all that one sees.
    #[track_caller]
    pub fn compare(&mut self, about: &str) {
        let theirs = Self::sorted(self.take_theirs());
        let ours = Self::sorted(std::mem::take(&mut self.ours.engine.log));
        if ours != theirs && std::env::var_os("LISTS").is_some() {
            for list in ["InventoryBase_mc.InventoryList_mc", "ModSlotBase_mc.ModSlotList_mc"] {
                println!("{:#?}", self.lists(list));
            }
            println!("theirs: {}", self.room.describe(self.menu));
        }
        assert_eq!(ours, theirs, "{about}");
        if std::env::var_os("LISTS").is_some() {
            println!("{about} {theirs:?}");
        }
        for deed in &theirs {
            let kind = deed.split(' ').next().unwrap_or_default();
            *self.deeds.entry(kind.to_owned()).or_default() += 1;
        }
        self.is_gone |= theirs.iter().any(|deed| *deed == format!("message 3 to {}", self.name));
        // Texts of the game that only differ in capitals can be the same one, which is that of the first.
        let small = |question: Option<String>| question.map(|question| question.to_lowercase());
        assert_eq!(small(self.ours.engine.take_question()), small(locked(&QUESTION).take()), "{about}");
        // The original chooses what was built last again whenever its list of things changes, also much later.
        const BUILT_LAST: usize = 0x3f0;
        write(self.menu, BUILT_LAST, u32::MAX);
        self.fill_blank_card();
        self.hide_old_perks();
        let ours = shown(&mut self.our_movie, &self.roots[0]);
        let theirs = shown(&mut self.their_movie, &self.roots[1]);
        if std::env::var_os("LISTS").is_some() {
            let [ours, theirs] = [(&mut self.our_movie, &self.roots[0]), (&mut self.their_movie, &self.roots[1])]
                .map(|(movie, root)| named(movie, root));
            for (ours, theirs) in ours.iter().zip(&theirs).filter(|(ours, theirs)| ours != theirs) {
                println!("{about}: {ours} | {theirs}");
            }
            println!("theirs: {}", self.room.describe(self.menu));
            let ours = &self.ours.engine.stocks.player.ours;
            let armor = ours.held().iter().filter(|held| held.stacks().len() > 1);
            println!("ours: {:#?}", armor.collect::<Vec<_>>());
            for list in ["InventoryBase_mc.InventoryList_mc", "ModSlotBase_mc.ModSlotList_mc"] {
                let [ours, theirs] = self.lists(list);
                if ours != theirs {
                    println!("{about}: {list}\n{ours:#?}\n{theirs:#?}");
                }
            }
        }
        compare(&ours, &theirs, about);
    }

    /// What is in a list of both, for who looks for a mistake.
    pub fn lists(&mut self, place: &str) -> [Vec<String>; 2] {
        [&mut self.our_movie, &mut self.their_movie].map(|movie| {
            let Value::Object(list) = movie.variable(&format!("{ROOT}.{place}")) else { return Vec::new() };
            let names = ["selectedIndex", "scrollPosition", "maxScrollPosition", "numListItems", "listHeight"];
            let mut lines: Vec<_> =
                names.iter().map(|name| format!("{name} {:?}", movie.member(&list, name))).collect();
            let Value::Object(entries) = movie.member(&list, "entryList") else { return lines };
            for entry in f4_ui::objects::items(movie, &entries) {
                let Value::Object(entry) = entry else { continue };
                let names = [
                    "text",
                    "filterFlag",
                    "hasRequired",
                    "hasLooseMod",
                    "looseModRank",
                    "rank",
                    "equipState",
                    "requiredCount",
                ];
                lines.push(format!("{:?}", names.map(|name| movie.member(&entry, name))));
            }
            lines
        })
    }

    /// Closes both.
    pub fn close(mut self, about: &str) -> Engine {
        self.tell(MessageKind::Hide);
        let (game, menu) = (self.room.game, self.menu);
        self.there(|_, _| close(game, menu));
        let theirs = self.take_theirs();
        assert_eq!(std::mem::take(&mut self.ours.engine.log), theirs, "{about}");
        assert_eq!(self.hud, ["hud true", "hud false"], "{about}");
        self.ours.engine
    }
}

/// The line that is chosen in the list on the left.
pub fn chosen_line(movie: &mut Running) -> Option<Object> {
    let list = format!("{ROOT}.InventoryBase_mc.InventoryList_mc");
    let place = movie.variable(&format!("{list}.selectedIndex")).integer();
    let Value::Object(entries) = movie.variable(&format!("{list}.entryList")) else { return None };
    f4_ui::objects::items(movie, &entries).get(usize::try_from(place).ok()?)?.object().cloned()
}

/// Lets models be there, or the player sit, or not.
pub fn set_world(has_model: bool, is_seated: bool) {
    HAS_MODEL.store(has_model, Relaxed);
    IS_SEATED.store(is_seated, Relaxed);
}

/// The texts of a movie with the paths to them.
fn named(movie: &mut Running, root: &Object) -> Vec<String> {
    let mut found = vec![(root.clone(), String::new())];
    let mut seen = Vec::new();
    let mut next = 0;
    while let Some((object, path)) = found.get(next).cloned() {
        next += 1;
        if !movie.member(&object, "visible").is_true() {
            continue;
        }
        let what = ["x", "y", "text", "currentFrame"].map(|name| movie.member(&object, name));
        seen.push(format!("{path} {what:?}"));
        for index in 0..movie.member(&object, "numChildren").unsigned() {
            let child = movie.invoke(&object, "getChildAt", &[index.into()], &mut f4_ui::movie::Nobody);
            if let Value::Object(child) = child {
                let name = movie.member(&child, "name");
                let name = name.text();
                found.push((child, format!("{path}.{name}")));
            }
        }
    }
    seen
}
