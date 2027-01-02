//! Picking locks: the same angles, and picks that break at the same moment, for random movements.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    sync::Arc,
};

use f4_core::{
    formulas::locks::{LockLevel, Lockpicking},
    name::Name,
    random::Random,
};
use f4_oracle::game::{Game, game};
use f4_ui::{
    Menu,
    buttons::Request,
    cursor::Cursor,
    menu::{Action, Display, Reach},
    menus::lock::{self, Animation, BarHost, Host, Job, LockMenu, Motor, Obstacle, Turn, Turning},
    objects::color::GameColors,
};
use f4_world::{Message, MessageKind, Payload};

use super::border::{
    self, Address, MENU_OBJECT, Replacement, call, field, heard, nothing, play, say, set_field, text_at, value,
};

mod global {
    pub const PLAYER: usize = 0x1_45aa_4388;
    pub const MAIN: usize = 0x1_45aa_4278;
    pub const LOCKPICK: usize = 0x1_459d_6f60;
    /// Has the name of the HUD's mode.
    pub const HUD_MODES: usize = 0x1_45a6_00f0;
    pub const IMAGE_SPACE: usize = 0x1_4672_20e8;
    pub const LOCKED: usize = 0x1_45ad_beb8;
    pub const OPENED_AT: usize = 0x1_45ad_beb0;
    pub const LEVEL: usize = 0x1_4380_8720;
    pub const HEALTH: usize = 0x1_4380_8724;
    pub const TURNING_RUMBLE: usize = 0x1_4380_8728;
    pub const LAST_STEP: usize = 0x1_45ad_bf8c;
    pub const SECONDS: usize = 0x1_45b5_b6d4;
    /// The names of the two things that the player turns.
    pub const ROTATE_PICK: usize = 0x1_45ad_bee8;
    pub const ROTATE_LOCK: usize = 0x1_45ad_bef0;
    /// Where the game finds `GetTickCount64`.
    pub const CLOCK: usize = 0x1_42c1_7510;
}

/// Fields of `LockpickingMenu`.
mod menu {
    pub const FLAGS: usize = 0x58;
    pub const IS_DISPLAYED: [usize; 2] = [0x60, 0x61];
    pub const DEPTH: usize = 0x64;
    pub const KEYS: usize = 0x68;
    pub const LOCK_MANAGER: usize = 0x120;
    pub const PICK_MANAGER: usize = 0x138;
    /// The animations, in the order of [`super::SEQUENCES`].
    pub const SEQUENCES: [usize; 5] = [0x128, 0x130, 0x140, 0x148, 0x150];
    pub const LOCK_MODEL: usize = 0x168;
    pub const PICK_MODEL: usize = 0x170;
    pub const PICK_ANIMATION: usize = 0x158;
    pub const LOCK_ANIMATION: usize = 0x160;
    pub const PICK_ANGLE: usize = 0x188;
    pub const LOCK_ANGLE: usize = 0x18c;
    pub const SWEET_SPOT: usize = 0x1a0;
    pub const HAS_MODELS: usize = 0x1b0;
}

/// The flag of the menu that shows what its buttons do.
const IS_ON_TOP: u32 = 0x8_0000;
/// Animations of the game's models, with their first and last second.
const SEQUENCES: [(&str, [f32; 2]); 5] = [
    ("LockAppears", [0.0, 0.7]),
    ("turn", [0.0, 1.0]),
    ("PickAppears", [0.0, 0.45]),
    // The other way round, so that what is computed from it is the health.
    ("bend", [1.0, 0.0]),
    ("PickBreaks", [0.0, 0.3]),
];

/// The world around both menus. Questions have the same answers for both, and what they do goes to the log.
#[derive(Clone, Copy, Debug)]
struct World {
    job: Job,
    picks: u32,
    has_skeleton_key: bool,
    is_unbreakable: bool,
    risk: Option<f32>,
    key_chance: Option<f32>,
    milliseconds: u64,
}

thread_local! {
    static WORLD: Cell<Option<World>> = const { Cell::new(None) };
    /// How hard the lock is that somebody wants to pick, and whether it is broken.
    static PLACED_LOCK: Cell<(u32, bool)> = const { Cell::new((0, false)) };
    /// Objects of the game: the animations, and the models of lock and pick.
    static OBJECTS: RefCell<Vec<Address>> = const { RefCell::new(Vec::new()) };
}

fn world() -> World {
    WORLD.get().expect("a test sets it")
}

fn change_world(change: impl FnOnce(&mut World)) {
    let mut world = world();
    change(&mut world);
    WORLD.set(Some(world));
}

// Our side.

struct Ours {
    random: Random,
    lockpicking: Lockpicking,
    turning: Turning,
    health: f32,
    turns: Vec<Turn>,
}

impl BarHost for Ours {
    fn colors(&self) -> GameColors {
        GameColors::default()
    }
    fn ask_bar(&mut self, request: Request) {
        panic!("the movie has no bar, and {request:?} is for one")
    }
}

impl Host for Ours {
    fn random(&mut self) -> &mut Random {
        &mut self.random
    }
    fn send(&mut self, message: Message) {
        say(format!("{} {:?}", message.menu, message.kind));
    }
    fn play(&mut self, sound: &'static str) {
        say(format!("sound {sound}"));
    }
    fn set_strained(&mut self, is_strained: bool) {
        say(format!("strained {is_strained}"));
    }
    fn rumble(&mut self, motor: Motor, strength: f32) {
        say(format!("rumble {motor:?} {strength}"));
    }
    fn job(&self) -> Job {
        world().job
    }
    fn lockpicking(&self) -> Lockpicking {
        self.lockpicking
    }
    fn turning(&self) -> Turning {
        self.turning
    }
    fn level_name(&self) -> Arc<str> {
        ["Easy", "Average", "Hard", "Very Hard"][world().job.level as usize].into()
    }
    fn picks(&self) -> u32 {
        world().picks
    }
    fn has_skeleton_key(&self) -> bool {
        world().has_skeleton_key
    }
    fn pick_health(&mut self) -> &mut f32 {
        &mut self.health
    }
    fn is_unbreakable(&mut self) -> bool {
        world().is_unbreakable
    }
    fn take_turns(&mut self) -> Vec<Turn> {
        std::mem::take(&mut self.turns)
    }
    fn show_models(&mut self, is_shown: bool) {
        say(format!("models {is_shown}"));
    }
    fn animate(&mut self, animation: Animation) -> f32 {
        let name = format!("{animation:?}");
        say(format!("animate {name}"));
        SEQUENCES.iter().find(|(other, _)| *other == name).expect("an animation of the test").1[1]
    }
    fn show_frame(&mut self, animation: Animation, seconds: f32) {
        say(format!("frame {animation:?} {seconds}"));
    }
    fn turn_lock(&mut self, angle: f32) {
        say(format!("lock at {angle}"));
    }
    fn turn_pick(&mut self, angle: f32, lock_angle: f32) {
        say(format!("pick at {angle} in {lock_angle}"));
    }
    fn bend_pick(&mut self, health: f32) {
        say(format!("bend {health}"));
    }
    fn show_help(&mut self) {
        say("help");
    }
    fn show_no_picks(&mut self) {
        say("You are out of lockpicks.");
    }
    fn lose_pick(&mut self) {
        say("lose pick");
        change_world(|world| world.picks = world.picks.saturating_sub(1));
    }
    fn risk(&mut self) -> Option<f32> {
        world().risk
    }
    fn get_caught(&mut self) {
        say("caught");
    }
    fn unlock(&mut self) {
        say("unlock");
    }
    fn key_chance(&mut self) -> Option<f32> {
        world().key_chance
    }
    fn give_key(&mut self) {
        say("key");
    }
    fn use_unlocked(&mut self) {
        say("use");
    }
}

// The game's side.

mod instead {
    use super::*;

    pub extern "win64" fn skill(_: Address, _: Address) -> f32 {
        world().job.skill
    }
    /// `BGSObjectInstance::BGSObjectInstance`, which counts who has the object.
    pub extern "win64" fn instance(instance: Address, _: Address, _: Address) -> Address {
        set_field(instance, 0, [0_u64; 2]);
        instance
    }
    /// `BGSEntryPoint::HandleEntryPoint`. The value comes last, after what the perk is asked about.
    pub extern "win64" fn perk(entry: u32, _: Address, third: Address, fourth: Address) {
        let world = world();
        let (value, usual, new) = match entry {
            0x3b => (fourth, 1.0, world.job.sweet_spot_factor),
            0x3f => (third, 0.0, world.job.first_distance),
            0x41 => (third, 0.0, f32::from(u8::from(world.is_unbreakable))),
            0x56 => (fourth, 1.0, world.risk.expect("only then it is asked")),
            0x5a => (fourth, 0.0, world.key_chance.expect("only then it is asked")),
            _ => return say(format!("perk {entry:x}")),
        };
        if field::<f32>(value, 0) != usual {
            say(format!("perk {entry:x} gets {}", field::<f32>(value, 0)));
        }
        set_field(value, 0, new);
    }
    pub extern "win64" fn count(_: Address, item: Address) -> u32 {
        if item == field::<Address>(global::LOCKPICK, 0) { world().picks } else { world().has_skeleton_key.into() }
    }
    pub extern "win64" fn default_objects() -> Address {
        OBJECTS.with_borrow(|objects| objects[DEFAULT_OBJECTS])
    }
    pub extern "win64" fn message(text: Address, _: Address, _: bool, _: bool) {
        let text = text_at(text);
        // Our host says it in one with the alarm.
        if !text.contains("caught") {
            say(text);
        }
    }
    pub extern "win64" fn send(_: Address, menu: Address, kind: u32) {
        let menu = border::name_at(menu);
        say(format!("{menu} {:?}", if kind == 1 { MessageKind::Show } else { MessageKind::Hide }));
    }
    pub extern "win64" fn rumble(id: u32, strength: f32) {
        let motor = if id == field::<u32>(global::TURNING_RUMBLE, 0) { Motor::Turning } else { Motor::Strain };
        say(format!("rumble {motor:?} {strength}"));
    }
    pub extern "win64" fn add_rumble(motor: u32, _: f32) -> u32 {
        10 + motor
    }
    pub extern "win64" fn strain(_: Address) -> bool {
        say("strained true");
        true
    }
    pub extern "win64" fn relax(_: Address) -> bool {
        say("strained false");
        true
    }
    fn name_of(sequence: Address) -> &'static str {
        let index = OBJECTS.with_borrow(|objects| objects.iter().position(|object| *object == sequence));
        index.and_then(|index| SEQUENCES.get(index)).map_or("unknown", |(name, _)| name)
    }
    pub extern "win64" fn activate(sequence: Address) {
        // Two others stand still from now on, and only their time is set.
        let name = name_of(sequence);
        if !["turn", "bend"].contains(&name) {
            say(format!("animate {name}"));
        }
    }
    pub extern "win64" fn phase(sequence: Address, phase: f32, _: bool) {
        say(format!("{} {phase}", name_of(sequence)));
    }
    /// `NiAVObject::Update` of a model, with the time in front.
    pub extern "win64" fn update(model: Address, time: &f32) {
        let menu = MENU.get();
        let (pick, lock) = (field(menu, menu::PICK_ANIMATION), field(menu, menu::LOCK_ANIMATION));
        let is_pick = OBJECTS.with_borrow(|objects| objects[PICK_MODEL]) == model;
        say(format!("frame {} {time}", name_of(if is_pick { pick } else { lock })));
    }
    pub extern "win64" fn turn_pick(menu: Address, angle: f32) {
        say(format!("pick at {angle} in {}", field::<f32>(menu, menu::LOCK_ANGLE)));
    }
    pub extern "win64" fn turn_lock(_: Address, angle: f32) {
        say(format!("lock at {angle}"));
    }
    pub extern "win64" fn help(_: u32) {
        say("help");
    }
    pub extern "win64" fn lose_pick(_: Address, handle: Address, _: Address) -> Address {
        say("lose pick");
        change_world(|world| world.picks = world.picks.saturating_sub(1));
        handle
    }
    pub extern "win64" fn owner(_: Address) -> Address {
        world().risk.map_or(0, |_| default_objects())
    }
    pub extern "win64" fn detection(_: Address, _: Address, _: Address) -> i32 {
        1
    }
    pub extern "win64" fn alarm(_: Address, _: Address, _: Address, _: i32) {
        say("caught");
    }
    pub extern "win64" fn unlock(_: Address) {
        say("unlock");
    }
    /// The lock, which has a key if a perk is asked for it.
    pub extern "win64" fn lock(_: Address) -> Address {
        let lock = OBJECTS.with_borrow(|objects| objects[LOCK]);
        set_field(lock, 8, world().key_chance.map_or(0, |_| lock));
        lock
    }
    pub extern "win64" fn placed_lock(_: Address) -> Address {
        default_objects()
    }
    pub extern "win64" fn level(_: Address, _: Address) -> u32 {
        PLACED_LOCK.get().0
    }
    pub extern "win64" fn is_broken(_: Address) -> bool {
        PLACED_LOCK.get().1
    }
    pub extern "win64" fn give(_: Address, _: Address) {
        say("key");
    }
    pub extern "win64" fn activate_thing(_: Address, _: Address) {
        say("use");
    }
    /// `LockpickingMenu::Init3DElements`.
    pub extern "win64" fn models(menu: Address) {
        say("models true");
        set_field(menu, menu::HAS_MODELS, true);
        OBJECTS.with_borrow(|objects| {
            for (place, object) in menu::SEQUENCES.into_iter().zip(objects) {
                set_field(menu, place, *object);
            }
            set_field(menu, menu::LOCK_MANAGER, 1_usize);
            set_field(menu, menu::PICK_MANAGER, 2_usize);
            set_field(menu, menu::LOCK_MODEL, objects[LOCK_MODEL_HOLDER]);
            set_field(menu, menu::PICK_MODEL, objects[PICK_MODEL_HOLDER]);
        });
    }
    /// What the HUD shows again when the menu is over.
    pub extern "win64" fn hide_models(_: Address) {
        say("models false");
    }
    pub extern "win64" fn load_movie(_: Address, menu: Address, _: Address, file: Address, root: Address) -> bool {
        assert_eq!((text_at(file).as_str(), text_at(root).as_str()), ("LockpickingMenu", "root1.LockpickingMenu_mc"));
        value::set_object(menu + 0x20, MENU_OBJECT);
        true
    }
    pub extern "win64" fn clock() -> u64 {
        world().milliseconds
    }
    /// The name of an event is right behind its fields.
    pub extern "win64" fn user_event(event: Address) -> Address {
        field(event, EVENT_NAME)
    }

    thread_local! {
        pub static MENU: Cell<Address> = const { Cell::new(0) };
    }
}

/// Places in the list of objects, after the animations.
const LOCK_MODEL_HOLDER: usize = 5;
const PICK_MODEL_HOLDER: usize = 6;
const PICK_MODEL: usize = 7;
const DEFAULT_OBJECTS: usize = 8;
const LOCK: usize = 9;
const PLAYER: usize = 10;
const THING: usize = 11;
const MAIN: usize = 12;
/// Has nothing in it.
const NAMES: usize = 13;
/// Where the stand-in for an event has the address of its name.
const EVENT_NAME: usize = 0x60;

fn replacements() -> Vec<Replacement> {
    let nothing = nothing as *const c_void;
    vec![
        (0x1_406a_1f70, instead::skill as *const c_void),
        (0x1_402f_7b50, instead::instance as *const c_void),
        (0x1_4056_0d00, instead::perk as *const c_void),
        (0x1_403f_b480, instead::count as *const c_void),
        (0x1_4006_b2a0, instead::default_objects as *const c_void),
        (0x1_40ae_1e90, instead::message as *const c_void),
        (0x1_4204_cb90, instead::send as *const c_void),
        (0x1_41b2_6390, instead::rumble as *const c_void),
        (0x1_41b2_5f50, instead::add_rumble as *const c_void),
        (0x1_41ac_8040, instead::strain as *const c_void),
        (0x1_41ac_8110, instead::relax as *const c_void),
        (0x1_41ac_88c0, instead::relax as *const c_void),
        (0x1_412b_e320, play as *const c_void),
        (0x1_41c1_5670, instead::activate as *const c_void),
        (0x1_41c1_36f0, instead::phase as *const c_void),
        (0x1_41ba_3be0, instead::update as *const c_void),
        (0x1_4129_e490, instead::turn_pick as *const c_void),
        (0x1_4129_ea50, instead::turn_lock as *const c_void),
        (0x1_412b_5640, instead::help as *const c_void),
        (0x1_41b2_bf40, nothing),
        (0x1_4047_ed20, instead::owner as *const c_void),
        (0x1_40f0_f190, instead::detection as *const c_void),
        (0x1_40d8_4a60, instead::alarm as *const c_void),
        (0x1_4047_ffe0, instead::unlock as *const c_void),
        (0x1_4047_fee0, instead::lock as *const c_void),
        (0x1_403f_bb00, instead::give as *const c_void),
        (0x1_4040_c750, instead::activate_thing as *const c_void),
        (0x1_4129_ccc0, instead::models as *const c_void),
        (0x1_40ae_2030, instead::hide_models as *const c_void),
        (0x1_4211_0ad0, instead::load_movie as *const c_void),
        (0x1_420b_1d20, border::invoke as *const c_void),
        (0x1_420b_9c80, nothing),
        // `IMenu::AdvanceMovie`, experience, and events for scripts, quests and statistics.
        (0x1_4210_eed0, nothing),
        (0x1_40db_90f0, nothing),
        (0x1_403e_dba0, nothing),
        (0x1_4129_f6e0, nothing),
        (0x1_4041_0140, nothing),
        (0x1_407e_7630, nothing),
        (0x1_4038_ad70, nothing),
        (0x1_407e_d840, nothing),
        // Colors and buttons of the movie, memory for pictures, sounds, the HUD, and the models.
        (0x1_40b0_6da0, nothing),
        (0x1_420f_1d90, nothing),
        (0x1_40b3_26d0, border::set_up_buttons as *const c_void),
        (0x1_40b3_2970, nothing),
        (0x1_40d0_cdc0, nothing),
        (0x1_4082_f700, nothing),
        (0x1_40ae_1ff0, nothing),
        (0x1_40ae_5ca0, nothing),
        (0x1_4019_5840, nothing),
        (0x1_41b9_8920, nothing),
    ]
}

/// The game's `LockpickingMenu`.
struct Theirs<'a> {
    game: &'a Game,
    menu: Address,
    _functions: Box<[usize; 0x120]>,
}

impl<'a> Theirs<'a> {
    fn new(game: &'a Game) -> Self {
        // Each object is this large, and never freed.
        let make = || Box::leak(Box::new([0_u64; 0x200])).as_mut_ptr() as usize;
        let mut functions = Box::new([nothing as *const () as usize; 0x120]);
        functions[2] = instead::user_event as *const () as usize;
        functions[0x368 / 8] = instead::lose_pick as *const () as usize;
        let objects: Vec<_> = (0..=NAMES).map(|_| make()).collect();
        for object in &objects[..NAMES] {
            set_field(*object, 0, functions.as_ptr() as usize);
        }
        for ((_, [first, last]), object) in SEQUENCES.into_iter().zip(&objects) {
            set_field(*object, 0x48, first);
            set_field(*object, 0x4c, last);
        }
        set_field(objects[LOCK_MODEL_HOLDER], 0x20, objects[LOCK]);
        set_field(objects[PICK_MODEL_HOLDER], 0x20, objects[PICK_MODEL]);
        set_field(objects[DEFAULT_OBJECTS], 0x48, objects[LOCK]);
        // What was locked is a thing of some kind that is no door.
        set_field(objects[THING], 0xe0, objects[NAMES]);
        // The number of the thread that the game begins in.
        set_field(objects[MAIN], 0x40, 1_u32);
        for (place, object) in [
            (global::PLAYER, objects[PLAYER]),
            (global::MAIN, objects[MAIN]),
            (global::LOCKPICK, objects[THING] + 8),
            (global::IMAGE_SPACE, objects[MAIN]),
            (global::HUD_MODES, objects[NAMES]),
            (global::LOCKED, objects[THING]),
            (global::CLOCK, instead::clock as *const () as usize),
            (global::OPENED_AT, 0),
        ] {
            set_field(place, 0, object);
        }
        OBJECTS.set(objects);
        set_field(global::LEVEL, 0, world().job.level as u32);
        set_field(global::HEALTH, 0, 100.0_f32);
        set_field(global::LAST_STEP, 0, 0.0_f32);

        let menu = make();
        instead::MENU.set(menu);
        call!(game, 0x1_4129_c0b0, (Address, Address) -> Address, menu, 0);
        Self { game, menu, _functions: functions }
    }

    fn open(&self) {
        const SHOW: u32 = 1;
        let message = [0_u32, 0, 0, 0, SHOW, 0, 0, 0];
        call!(self.game, 0x1_4129_c700, (Address, *const u32) -> u32, self.menu, message.as_ptr());
    }

    fn set_on_top(&self, is_on_top: bool) {
        let flags = field::<u32>(self.menu, menu::FLAGS) & !IS_ON_TOP;
        set_field(self.menu, menu::FLAGS, if is_on_top { flags | IS_ON_TOP } else { flags });
        for place in menu::IS_DISPLAYED {
            set_field(self.menu, place, true);
        }
    }

    /// Gives the menu an event, as the game does.
    fn turn(&self, turn: Turn) {
        let (name, value, function) = match turn {
            Turn::PickByStick(x) => (global::ROTATE_PICK, x.to_bits(), 0x1_4129_c940),
            Turn::PickByMouse(x) => (global::ROTATE_PICK, x.cast_unsigned(), 0x1_4129_c9f0),
            Turn::Lock(strength) => (global::ROTATE_LOCK, strength.to_bits(), 0x1_4129_ca70),
        };
        let event = OBJECTS.with_borrow(|objects| objects[THING]);
        set_field(event, 0x38, value);
        set_field(event, EVENT_NAME, name);
        let events = self.menu + 0x10;
        if call!(self.game, 0x1_4129_c8f0, (Address, Address) -> bool, events, event) {
            call!(self.game, function, (Address, Address), events, event);
        }
    }

    /// Somebody lets go of the key that closes menus.
    fn cancel(&self) {
        let (name, event) = (border::fixed(self.game, "Cancel"), OBJECTS.with_borrow(|objects| objects[THING]));
        if call!(self.game, 0x1_4129_c8f0, (Address, Address) -> bool, self.menu + 0x10, event) {
            call!(self.game, 0x1_4129_cae0, (Address, *const Address) -> bool, self.menu, &name);
        }
    }
}

fn level(number: u32) -> LockLevel {
    [LockLevel::Easy, LockLevel::Average, LockLevel::Hard, LockLevel::VeryHard][number as usize]
}

/// Lets our menu work.
fn with_reach<R>(ours: &mut Ours, log: &mut border::Movie, action: impl FnOnce(&mut Reach<'_, Ours>) -> R) -> R {
    let mut behavior = lock::kind::<Ours>().behavior;
    let mut cursor = Cursor::default();
    let mut reach = Reach {
        movie: log,
        engine: ours,
        behavior: &mut behavior,
        cursor: &mut cursor,
        open: &[],
        functions: &[],
        added: &[],
    };
    action(&mut reach)
}

#[derive(Debug, Default)]
struct Seen {
    opened: u32,
    broke: u32,
    caught: u32,
    ran_out: u32,
    keys: u32,
}

/// A lock, and somebody who picks it.
fn any_world(choices: &mut Random) -> World {
    let mut is = |one_in: u32| choices.below(one_in) == 0;
    let (risky, has_key, is_unbreakable, starts_near) = (is(3), is(2), is(8), is(2));
    World {
        job: Job {
            level: level(choices.below(4)),
            skill: choices.between(0.0, 100.0),
            sweet_spot_factor: [1.0, 1.0, 1.2, 1.5][choices.below(4) as usize],
            first_distance: if starts_near { choices.between(1.0, 120.0) } else { 0.0 },
        },
        picks: choices.below(6),
        has_skeleton_key: choices.below(5) == 0,
        is_unbreakable,
        risk: risky.then(|| choices.between(0.0, 0.5)),
        key_chance: has_key.then(|| choices.between(0.0, 130.0)),
        milliseconds: 1_000_000,
    }
}

/// What a player does next, who looks for the sweet spot.
#[derive(Debug, Default)]
struct Plan {
    /// Where they want the pick to be.
    aim: f32,
    /// For how many frames they still turn the lock.
    holds: u32,
}

impl Plan {
    fn next(&mut self, pick_angle: f32, sweet_spot: f32, choices: &mut Random) -> Vec<Turn> {
        let mut turns = Vec::new();
        if self.holds > 0 {
            self.holds -= 1;
            turns.push(Turn::Lock(if self.holds == 0 { 0.0 } else { choices.between(0.3, 1.0) }));
            if choices.below(4) == 0 {
                turns.push(Turn::PickByMouse(3));
            }
        } else if (pick_angle - self.aim).abs() > 4.0 {
            let way = if pick_angle > self.aim { 1.0 } else { -1.0 };
            turns.push(if choices.below(2) == 0 {
                Turn::PickByStick(way * choices.between(0.3, 1.0))
            } else {
                Turn::PickByMouse((way * choices.between(1.0, 20.0)) as i32)
            });
        } else {
            self.holds = 1 + choices.below(90);
            self.aim = if choices.below(4) == 0 { sweet_spot } else { choices.between(-90.0, 90.0) };
        }
        turns
    }
}

impl Seen {
    fn look(&mut self, lines: &[String]) {
        let count = |line: &str| lines.iter().filter(|other| *other == line).count() as u32;
        self.opened += count("unlock");
        self.broke += count("lose pick");
        self.caught += count("caught");
        self.keys += count("key");
        self.ran_out += count("You are out of lockpicks.");
    }
}

/// Picks one lock on both sides, by looking for the sweet spot like a player, but clumsily.
fn pick(game: &Game, seed: u32, seen: &mut Seen) {
    let mut choices = Random::new(seed.wrapping_mul(0x9e37_79b9) | 1);
    let first = any_world(&mut choices);
    let settings_seed = if seed.is_multiple_of(4) { seed } else { 0 };
    let mut ours = Ours {
        random: Random::new(1),
        lockpicking: game.settings(settings_seed),
        turning: game.settings(0),
        health: 100.0,
        turns: Vec::new(),
    };

    // Both sides see the same world: the game first, and then ours again from the same moment.
    WORLD.set(Some(first));
    let theirs = Theirs::new(game);
    ours.random = game.random(seed);
    theirs.open();
    theirs.set_on_top(true);
    let mut menu = LockMenu::default();
    let mut movie = border::Movie;
    let mut their_log = heard();
    let message = |kind| Message { menu: Name::new("LockpickingMenu"), kind, payload: Payload::None };
    with_reach(&mut ours, &mut movie, |reach| {
        let _ = menu.receive(&message(MessageKind::Show), reach);
        menu.redisplay(Display { is_shown: true, has_buttons: true }, reach);
    });
    assert_eq!(heard(), their_log, "seed {seed}");

    let mut plan = Plan::default();
    for frame in 0..1200 {
        let milliseconds = [8, 16, 16, 33][choices.below(4) as usize];
        let seconds = milliseconds as f32 / 1000.0;
        let turns = plan.next(field(theirs.menu, menu::PICK_ANGLE), field(theirs.menu, menu::SWEET_SPOT), &mut choices);
        let is_on_top = choices.below(300) != 0;

        let before = world();
        theirs.set_on_top(is_on_top);
        set_field(global::SECONDS, 0, seconds);
        change_world(|world| world.milliseconds += milliseconds);
        let cancels = choices.below(1500) == 0;
        if cancels {
            theirs.cancel();
        }
        for turn in &turns {
            theirs.turn(*turn);
        }
        call!(game, 0x1_4129_c770, (Address, f32, u64), theirs.menu, seconds, 0);
        their_log = heard();

        WORLD.set(Some(before));
        with_reach(&mut ours, &mut movie, |reach| {
            menu.redisplay(Display { is_shown: true, has_buttons: is_on_top }, reach);
            if cancels {
                let action = Action { name: Name::new("Cancel"), value: 0.0, held: 0.1, is_forbidden: false };
                menu.act(&action, reach);
            }
            for turn in &turns {
                match turn {
                    // A button, which comes to the menu by its name. The turn of a stick would do the same.
                    Turn::Lock(strength) if frame % 2 == 0 => {
                        let name = Name::new("RotateLock");
                        let action = Action { name, value: *strength, held: 1.0, is_forbidden: false };
                        assert!(Menu::<Ours>::wants(&menu, &action) && menu.act(&action, reach));
                    }
                    _ => reach.engine.turns.push(*turn),
                }
            }
            menu.update(seconds, reach);
        });
        change_world(|world| world.milliseconds += milliseconds);
        let our_log = heard();
        assert_eq!(our_log, their_log, "seed {seed}, frame {frame}, {turns:?}, {first:?}");
        assert_eq!(ours.health.to_bits(), field::<u32>(global::HEALTH, 0));

        seen.look(&our_log);
        if our_log.iter().any(|line| line == "sound UILockpickingUnlock") && world().key_chance.is_some() {
            // Right at the border of whether the key is found, which chance alone would hardly reach.
            let mut next = ours.random.clone();
            if world().risk.is_some() {
                next.unit();
            }
            let border = (next.below(u32::MAX) % 100) as f32 + choices.below(2) as f32;
            change_world(|world| world.key_chance = Some(border));
        }
        if our_log.iter().any(|line| line == "LockpickingMenu Hide") {
            break;
        }
    }

    call!(game, 0x1_4129_d2b0, (Address), theirs.menu);
    let their_log = heard();
    with_reach(&mut ours, &mut movie, |reach| menu.receive(&message(MessageKind::Hide), reach));
    let mut our_log = heard();
    // The game does this in its destructor.
    assert_eq!(our_log.pop().as_deref(), Some("VignetteMenu Hide"));
    assert_eq!(our_log, their_log, "seed {seed}");
}

#[test]
#[ignore = "needs the game's executable"]
fn locks_turn_and_picks_break_the_same() {
    let mut seen = Seen::default();
    border::with_replaced(&mut game(), &replacements(), &mut |game| {
        for seed in 1..400 {
            pick(game, seed, &mut seen);
        }
    });
    let all = [seen.opened, seen.broke, seen.caught, seen.ran_out, seen.keys];
    assert!(all.iter().all(|count| *count > 10), "{seen:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn the_menu_is_like_the_game_s() {
    border::with_replaced(&mut game(), &replacements(), &mut |game| {
        WORLD.set(Some(quiet()));
        let theirs = Theirs::new(game);
        heard();
        let ours = lock::kind::<Ours>().behavior;
        assert_eq!(border::behavior(theirs.menu, menu::FLAGS, menu::DEPTH, menu::KEYS), ours);
    });
}

/// Who can begin at all.
#[test]
#[ignore = "needs the game's executable"]
fn the_same_locks_can_be_picked() {
    const NEEDS_KEY: u32 = 4;
    let more: [Replacement; 3] = [
        (0x1_4048_0060, instead::placed_lock as *const c_void),
        (0x1_400b_7d40, instead::level as *const c_void),
        (0x1_400b_7e30, instead::is_broken as *const c_void),
    ];
    let replacements: Vec<_> = replacements().into_iter().chain(more).collect();
    border::with_replaced(&mut game(), &replacements, &mut |game| {
        WORLD.set(Some(quiet()));
        let _theirs = Theirs::new(game);
        for case in 0..16_u32 {
            let [needs_key, is_broken, has_picks, has_skeleton_key] = [1, 2, 4, 8].map(|bit| case & bit != 0);
            WORLD.set(Some(World { picks: has_picks.into(), has_skeleton_key, ..quiet() }));
            PLACED_LOCK.set((if needs_key { NEEDS_KEY } else { 1 }, is_broken));
            heard();
            let thing = OBJECTS.with_borrow(|objects| objects[THING]);
            call!(game, 0x1_4129_cb70, (Address), thing);
            let their_lines = heard();
            let ours = Ours {
                random: Random::new(1),
                lockpicking: Lockpicking::default(),
                turning: Turning::default(),
                health: 100.0,
                turns: Vec::new(),
            };
            let expected = match lock::opening(needs_key || is_broken, &ours) {
                Ok(message) => format!("{} {:?}", message.menu, message.kind),
                Err(Obstacle::Impossible) => "This lock cannot be picked. It requires a key to open.".into(),
                Err(Obstacle::NoPicks) => "You are out of lockpicks.".into(),
            };
            assert_eq!(their_lines, [expected]);
        }
    });
}

/// An easy lock, and a player with one pick.
fn quiet() -> World {
    let job = Job { level: LockLevel::Easy, skill: 0.0, sweet_spot_factor: 1.0, first_distance: 0.0 };
    World {
        job,
        picks: 1,
        has_skeleton_key: false,
        is_unbreakable: false,
        risk: None,
        key_chance: None,
        milliseconds: 1,
    }
}
