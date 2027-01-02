//! The same random wishes, events and movements for the game's `PipboyManager` and for our `Arm`.

use std::{
    cell::RefCell,
    ffi::c_void,
    mem,
    ops::{Deref, DerefMut},
    rc::Rc,
};

use f4_core::{name::Name, random::Random};
use f4_forms::FormId;
use f4_oracle::game::Game;
use f4_platform::input::controls::Context;
use f4_ui::{
    pipboy::{
        Pipboy,
        arm::{Arm, Effect, Gesture, Holotape, Item, Reason, Wearer, turn::Variables},
    },
    stack::{Change, Surroundings},
};
use f4_world::{Message, MessageKind, Payload};

use super::original::{Address, call, field, fixed, name_at, nothing, set_field, with_replaced};

/// How the game is at the moment, and what was done to it. The game and we have one each.
#[derive(Clone, Debug, Default)]
pub struct World {
    pub may_use: bool,
    pub in_power_armor: bool,
    pub light: bool,
    pub uses_gamepad: bool,
    pub has_gamepad: bool,
    pub pipboy_menu: bool,
    pub fights: bool,
    pub survival: bool,
    pub camera_is_near: bool,
    pub now: u64,
    /// The numbers of actions that are impossible.
    pub impossible: Vec<u32>,
    /// Movies and parts of a menu write into it as well.
    pub log: Rc<RefCell<Vec<String>>>,
}

impl World {
    pub fn note(&mut self, what: impl Into<String>) {
        self.log.borrow_mut().push(what.into());
    }

    fn play(&mut self, action: u32) -> bool {
        self.note(format!("action {action:#x}"));
        !self.impossible.contains(&action)
    }

    /// Notes a number of the animation by its bits. What is no number has many.
    fn variable(&mut self, name: &str, value: f32) {
        self.note(format!("{name} {value:?}"));
    }
}

/// The game's number of each action.
fn number(gesture: Gesture) -> u32 {
    match gesture {
        Gesture::Raise => 0x7b,
        Gesture::Lower => 0x7c,
        Gesture::Zoom => 0x7d,
        Gesture::Stats => 0x7e,
        Gesture::Inventory => 0x7f,
        Gesture::Data => 0x80,
        Gesture::Map => 0x81,
        Gesture::NextTab => 0x82,
        Gesture::PreviousTab => 0x83,
        Gesture::Radio => 0x85,
        Gesture::LoadHolotape => 0x87,
        Gesture::Inspect => 0x88,
        Gesture::Idle => 0x35,
        Gesture::StopIdle => 0x46,
    }
}

/// The game's number of each reason to lower the arm.
fn number_of(reason: Reason) -> u32 {
    match reason {
        Reason::Book => 1,
        Reason::Perks => 2,
        Reason::Examine(_) => 3,
    }
}

pub struct Ours {
    pub world: World,
    pub messages: Vec<Message>,
    pub pipboy: Pipboy,
    pub random: Random,
}

impl Default for Ours {
    fn default() -> Self {
        let (world, messages) = (World::default(), Vec::new());
        Self { world, messages, pipboy: Pipboy::default(), random: Random::new(1) }
    }
}

impl Deref for Ours {
    type Target = World;
    fn deref(&self) -> &World {
        &self.world
    }
}
impl DerefMut for Ours {
    fn deref_mut(&mut self) -> &mut World {
        &mut self.world
    }
}

impl Ours {
    /// Puts messages into the log, behind what came before them.
    pub fn flush(&mut self) {
        for message in mem::take(&mut self.messages) {
            let kind = match message.kind {
                MessageKind::Update => 0,
                MessageKind::Show => 1,
                MessageKind::Hide => 3,
                other => panic!("not sent by the game: {other:?}"),
            };
            if &*message.menu == "CursorMenu" {
                continue;
            }
            let payload = match message.payload {
                Payload::None => String::new(),
                Payload::Bool(truth) => truth.to_string(),
                Payload::Text(text) => text.to_string(),
                other => panic!("not sent by the game: {other:?}"),
            };
            self.note(format!("message {} {kind} {payload}", message.menu));
        }
    }
}

impl Surroundings for Ours {
    fn messages(&mut self) -> &mut Vec<Message> {
        &mut self.messages
    }
    fn add_keys(&mut self, context: Context) {
        self.world.note(format!("keys {}", context as u32));
    }
    fn remove_keys(&mut self, context: Context) -> bool {
        self.world.note(format!("no keys {}", context as u32));
        false
    }
    fn has_button_for(&self, _: Name) -> bool {
        false
    }
    fn uses_gamepad(&self) -> bool {
        self.uses_gamepad
    }
    fn tell(&mut self, _: Change) {}
}

impl Wearer for Ours {
    fn play(&mut self, gesture: Gesture) -> bool {
        self.flush();
        self.world.play(number(gesture))
    }

    fn apply(&mut self, effect: Effect) {
        self.flush();
        match effect {
            Effect::Turn(Variables { distance, place, turn, direction }) => {
                self.variable("fPipboyInputMagnitude", distance);
                self.variable("fPipboyInputX", place[0]);
                self.variable("fPipboyInputY", place[1]);
                self.variable("fPipboyInputXScaled", turn[0]);
                self.variable("fPipboyInputYScaled", turn[1]);
                self.variable("fZeroToOneAngle", direction);
            }
            Effect::Light(is_on) => {
                self.light = is_on;
                self.note(format!("light {is_on}"));
            }
            Effect::Look(true) => self.note("look true"),
            Effect::Look(false) => {
                self.variable("fPipboyInputMagnitude", 0.0);
                self.note("look false");
            }
            Effect::Camera(is_on) => self.note(format!("camera {is_on}")),
            Effect::Active(is_on) => self.note(format!("active {is_on}")),
            Effect::Screen(is_on) => self.note(format!("screen {is_on}")),
            Effect::Bounds(bounds) => self.note(format!("bounds {bounds:?}")),
            Effect::Animate(name) => self.note(format!("animate {name}")),
            Effect::MoveWhilePaused => self.note("moves"),
            Effect::Save => self.note("save"),
            Effect::Travel(_) => self.note("travel"),
            Effect::Use(form) => self.note(format!("use {}", form.0)),
            Effect::Listen(form) => self.note(format!("listen {}", form.0)),
            Effect::Start(_) => self.note("start"),
            Effect::ShowTerminal(form) => self.note(format!("terminal {}", form.0)),
            Effect::ShowPerks => self.note("perks"),
            Effect::Examine(Item { number, stack }) => self.note(format!("examine {number} {stack}")),
        }
    }

    fn may_use_pipboy(&self) -> bool {
        self.may_use
    }
    fn is_in_power_armor(&self) -> bool {
        self.in_power_armor
    }
    fn is_light_on(&self) -> bool {
        self.light
    }
    fn has_gamepad(&self) -> bool {
        self.has_gamepad
    }
    fn is_open(&self, menu: Name) -> bool {
        &*menu == "PipboyMenu" && self.pipboy_menu
    }
    fn may_save(&self) -> bool {
        !self.fights && !self.survival
    }
    fn is_camera_near(&self) -> bool {
        self.camera_is_near
    }
    fn now(&self) -> u64 {
        self.now
    }
}

// The game's side.

/// Everything that the game's code finds here while it runs.
#[derive(Default)]
pub struct Outside {
    pub world: World,
    /// Actions that the game has to try later, or `None` for closing.
    tasks: Vec<Option<u32>>,
    gamepad: usize,
    /// What `BGSNote::GetNoteProgram` answers, and whether the note has a terminal.
    program: usize,
    has_terminal: bool,
    /// What the menu needs.
    pub menu: super::menu::Outside,
}

thread_local! {
    static OUTSIDE: RefCell<Outside> = RefCell::default();
}

pub fn outside<R>(action: impl FnOnce(&mut Outside) -> R) -> R {
    OUTSIDE.with_borrow_mut(action)
}

pub fn note(what: impl Into<String>) {
    outside(|outside| outside.world.note(what));
}

/// What the game calls instead of its own functions, as what these need is not there.
mod instead {
    use super::*;

    pub unsafe extern "win64" fn start_camera() {
        note("camera true");
    }
    pub unsafe extern "win64" fn stop_camera() {
        note("camera false");
    }
    pub unsafe extern "win64" fn queue_show(_: Address, action: u32) {
        outside(|outside| outside.tasks.push(Some(action)));
    }
    pub unsafe extern "win64" fn queue_close(_: Address) {
        outside(|outside| outside.tasks.push(None));
    }
    pub unsafe extern "win64" fn send(_: Address, menu: usize, kind: u32) {
        // SAFETY: the game gives a name.
        let menu = unsafe { name_at(menu) };
        // A holotape with a strange program leaves the name empty, and there is no such menu.
        if !menu.is_empty() {
            note(format!("message {menu} {kind} "));
        }
    }
    pub unsafe extern "win64" fn send_text(menu: usize, kind: u32, text: usize) {
        // SAFETY: the game gives names.
        note(unsafe { format!("message {} {kind} {}", name_at(menu), name_at(text)) });
    }
    pub unsafe extern "win64" fn send_bool(menu: usize, kind: u32, truth: bool) {
        // SAFETY: the game gives a name.
        note(format!("message {} {kind} {truth}", unsafe { name_at(menu) }));
    }
    pub unsafe extern "win64" fn send_parameters(_: usize, _: u32, parameters: usize) {
        // SAFETY: the fields of `WorkbenchMenuBase::InitParams`.
        let (number, stack) = unsafe { (field::<u32>(parameters, 8), field::<u32>(parameters, 0x18)) };
        note(format!("examine {number} {stack}"));
    }
    pub unsafe extern "win64" fn same(parameters: usize) -> usize {
        parameters
    }
    /// The game asks this also when a new game has taken the holotape away, and would crash.
    pub unsafe extern "win64" fn program(note_form: usize) -> usize {
        if note_form == 0 { 0 } else { outside(|outside| &raw const outside.program as usize) }
    }
    pub unsafe extern "win64" fn terminal_of_note(_: usize) -> usize {
        outside(|outside| usize::from(outside.has_terminal))
    }
    pub unsafe extern "win64" fn is_open(_: Address, menu: usize) -> bool {
        // SAFETY: the game gives a name.
        unsafe { name_at(menu) == "PipboyMenu" && outside(|outside| outside.world.pipboy_menu) }
    }
    pub unsafe extern "win64" fn listen(_: Address, note_form: usize) {
        if note_form != 0 {
            note(format!("listen {note_form}"));
        }
    }
    pub unsafe extern "win64" fn start_program(program: usize) {
        if program != 0 {
            note("start");
        }
    }
    pub unsafe extern "win64" fn show_terminal(terminal: usize, _: usize) {
        note(format!("terminal {terminal}"));
    }
    pub unsafe extern "win64" fn gamepad(_: Address) -> usize {
        outside(|outside| if outside.world.has_gamepad { outside.gamepad } else { 0 })
    }
    pub unsafe extern "win64" fn uses_gamepad(_: Address) -> bool {
        outside(|outside| outside.world.uses_gamepad)
    }
    pub unsafe extern "win64" fn play(_: Address, action: u32, _: u32) -> bool {
        outside(|outside| outside.world.play(action))
    }
    pub unsafe extern "win64" fn in_power_armor(_: Address) -> bool {
        outside(|outside| outside.world.in_power_armor)
    }
    pub unsafe extern "win64" fn clear_bounds(_: Address) {
        note("bounds None");
    }
    pub unsafe extern "win64" fn set_bounds(_: Address, left: u32, top: u32, width: u32, height: u32) {
        note(format!("bounds {:?}", Some([[left, top], [width, height]])));
    }
    pub unsafe extern "win64" fn one() -> usize {
        1
    }
    pub unsafe extern "win64" fn screen_on(_: usize, _: u32) {
        note("screen true");
    }
    pub unsafe extern "win64" fn screen_off(_: usize) {
        note("screen false");
    }
    pub unsafe extern "win64" fn perks(_: bool) {
        note("perks");
    }
    pub unsafe extern "win64" fn variable(_: Address, name: usize, value: f32) {
        // SAFETY: the game gives a name.
        let name = unsafe { name_at(name) };
        outside(|outside| outside.world.variable(&name, value));
    }
    pub unsafe extern "win64" fn look() {
        note("look true");
    }
    pub unsafe extern "win64" fn look_away() {
        note("look false");
    }
    pub unsafe extern "win64" fn light(_: Address, is_on: bool, _: bool) {
        outside(|outside| {
            outside.world.light = is_on;
            outside.world.note(format!("light {is_on}"));
        });
    }
    pub unsafe extern "win64" fn is_light_on(_: Address) -> bool {
        outside(|outside| outside.world.light)
    }
    /// `BSTValueEventSource<IsPipboyActiveEvent>::SetValueIfDifferent`.
    pub unsafe extern "win64" fn set_active(source: usize, value: *const bool) {
        // SAFETY: the source has its value there, and the game gives a new one.
        unsafe {
            if field::<bool>(source, 8) != *value {
                set_field(source, 8, *value);
                note(format!("active {}", *value));
            }
        }
    }
    pub unsafe extern "win64" fn save(_: Address, _: u32) {
        note("save");
    }
    /// Assigns an `InventoryInterface::Handle` without counting who has one.
    pub unsafe extern "win64" fn set_handle(handle: *mut u32, other: *const u32) -> *mut u32 {
        // SAFETY: both are numbers in objects of the game.
        unsafe { *handle = *other };
        handle
    }
    /// `PipboyManager::PlayItemAnimOnClose`.
    pub unsafe extern "win64" fn use_item(manager: usize) {
        // SAFETY: the game gives its manager.
        unsafe {
            let form = field::<usize>(manager, TO_USE);
            if form != 0 {
                note(format!("use {form}"));
                set_field(manager, TO_USE, 0_usize);
            }
        }
    }
    pub unsafe extern "win64" fn travel(_: Address, _: usize, _: bool) {
        note("travel");
    }
    pub unsafe extern "win64" fn difficulty(_: Address) -> u32 {
        outside(|outside| if outside.world.survival { 6 } else { 2 })
    }
    pub unsafe extern "win64" fn fights(_: Address) -> bool {
        outside(|outside| outside.world.fights)
    }
    pub unsafe extern "win64" fn moves(_: Address, _: f32) {
        note("moves");
    }
    pub unsafe extern "win64" fn animate(_: Address, name: usize) -> bool {
        // SAFETY: the game gives a name.
        note(format!("animate {}", unsafe { name_at(name) }));
        true
    }
}

pub fn replacements() -> Vec<(usize, *const c_void)> {
    let nothing = nothing as *const c_void;
    let mut all = vec![
        (0x1_4124_a8a0, instead::start_camera as *const c_void),
        (0x1_4124_a980, instead::stop_camera as *const c_void),
        (0x1_40d5_e550, instead::queue_show as *const c_void),
        (0x1_40d5_e610, instead::queue_close as *const c_void),
        (0x1_4204_cb90, instead::send as *const c_void),
        (0x1_4204_f6a0, instead::send_text as *const c_void),
        (0x1_4204_fb60, instead::send_bool as *const c_void),
        (0x1_4204_fc80, instead::send_parameters as *const c_void),
        (0x1_40be_a090, instead::same as *const c_void),
        (0x1_4056_ea90, instead::program as *const c_void),
        (0x1_4056_eb10, instead::terminal_of_note as *const c_void),
        (0x1_4204_2160, instead::is_open as *const c_void),
        (0x1_40eb_9a30, instead::listen as *const c_void),
        (0x1_40b8_31d0, instead::start_program as *const c_void),
        (0x1_4030_8050, instead::show_terminal as *const c_void),
        (0x1_41b2_bfd0, instead::gamepad as *const c_void),
        (0x1_41b2_bf40, instead::uses_gamepad as *const c_void),
        (0x1_40f4_2fe0, instead::play as *const c_void),
        (0x1_409c_c980, instead::in_power_armor as *const c_void),
        (0x1_4211_3e30, instead::clear_bounds as *const c_void),
        (0x1_4211_3d70, instead::set_bounds as *const c_void),
        (0x1_40ae_5ca0, instead::one as *const c_void),
        (0x1_40ae_5bc0, instead::screen_on as *const c_void),
        (0x1_40ae_5c10, instead::screen_off as *const c_void),
        (0x1_40b3_a610, instead::perks as *const c_void),
        (0x1_4081_d410, instead::variable as *const c_void),
        (0x1_4039_69c0, instead::look as *const c_void),
        (0x1_4039_6df0, instead::look_away as *const c_void),
        (0x1_40eb_9410, instead::light as *const c_void),
        (0x1_40eb_93f0, instead::is_light_on as *const c_void),
        (0x1_40c2_3040, instead::set_active as *const c_void),
        (0x1_401a_34e0, instead::set_handle as *const c_void),
        (0x1_40cf_1220, instead::save as *const c_void),
        (0x1_40c2_0040, instead::use_item as *const c_void),
        (0x1_40e9_d2c0, instead::travel as *const c_void),
        (0x1_40eb_06b0, instead::difficulty as *const c_void),
    ];
    // How the picture is drawn, models of things, sounds, the player's weapon and commands, and the radio.
    let left_out = [
        0x1_40c2_1240,
        0x1_40c2_1420,
        0x1_41d3_1e20,
        0x1_4128_a440,
        0x1_4128_a6a0,
        0x1_4128_b630,
        0x1_4128_b660,
        0x1_4082_f700,
        0x1_41ac_9a70,
        0x1_41ac_a5d0,
        0x1_41ae_dee0,
        0x1_41ac_89f0,
        0x1_41ac_8a60,
        0x1_412b_e2b0,
        0x1_40e7_a7d0,
        0x1_40d7_e080,
        0x1_40e3_b0b0,
        0x1_40c3_f4b0,
    ];
    all.extend(left_out.map(|function| (function, nothing)));
    all
}

const TO_USE: usize = 0x1b0;
/// A handle that means nothing, in all places where the game compares with one.
const NO_HANDLE: usize = 0x1_438c_ce04;

/// Memory that stands for an object of the game, and is never freed.
pub fn block() -> usize {
    Box::leak(Box::new([0_u64; 0x200])).as_mut_ptr() as usize
}

pub struct Theirs<'a> {
    pub game: &'a Game,
    pub manager: usize,
    camera_state: usize,
    pub interface: usize,
}

impl<'a> Theirs<'a> {
    const NOW: usize = 0x1_45b5_b6d8;
    const SECONDS: usize = 0x1_45b5_b6d4;

    pub fn new(game: &'a Game) -> Self {
        let functions = Box::leak(vec![nothing as *const () as usize; 0x200].into_boxed_slice());
        let plain = functions.as_ptr() as usize;
        let [player, holder, camera, camera_state, interface, effects] = [(); 6].map(|()| block());
        let (list, effect, gamepad, other) = (block(), block(), block(), block());
        let mut of_player = functions.to_vec();
        of_player[0x7f0 / 8] = instead::fights as *const () as usize;
        of_player[0x4f8 / 8] = instead::moves as *const () as usize;
        let mut of_holder = functions.to_vec();
        of_holder[1] = instead::animate as *const () as usize;
        let mut of_gamepad = functions.to_vec();
        of_gamepad[0x58 / 8] = instead::one as *const () as usize;
        of_gamepad[0x18 / 8] = instead::one as *const () as usize;
        let leak = |functions: Vec<usize>| functions.leak().as_ptr() as usize;

        // SAFETY: made-up objects with the fields that these functions use, and global variables of the game that point
        // to them.
        unsafe {
            set_field(player, 0, leak(of_player));
            set_field(player, 0x48, leak(of_holder));
            set_field(player, 0x300, holder);
            set_field(camera, 0, plain);
            set_field(camera, 0x28, camera_state);
            set_field(gamepad, 0, leak(of_gamepad));
            set_field(effect, 0, plain);
            set_field(list, 0x50, effect);
            set_field(effects, 0x18, list);
            set_field(0x1_45aa_4388, 0, player);
            set_field(0x1_458c_eb28, 0, camera);
            set_field(0x1_458d_0898, 0, interface);
            set_field(0x1_4672_20e8, 0, effects);
            // The queues, the mouse, and what the player does are only handed to functions that are replaced.
            for global in [0x1_458d_0ac8, 0x1_45a6_7210, 0x1_459d_a218, 0x1_45a7_35c8, 0x1_45ac_64f0, 0x1_45a5_f668] {
                set_field(global, 0, other);
            }
            // When the game was saved last, and whether the arm is held close.
            set_field(0x1_45a6_9550, 0, 0_u64);
            set_field(0x1_45a6_9558, 0, false);
        }
        outside(|outside| *outside = Outside { gamepad, ..Outside::default() });

        // `BSTGlobalEvent`, which all sources of events belong to.
        call!(game, 0x1_41b1_b520, (),);
        let manager = block();
        call!(game, 0x1_40c1_ed60, (usize) -> usize, manager);
        // The model in front of the menu takes no keys here.
        // SAFETY: the table of functions of `Inventory3DManager` in the manager.
        unsafe { set_field(manager, 0x40, plain) };
        Self { game, manager, camera_state, interface }
    }

    pub fn set_world(&self, world: &World, seconds: f32) {
        outside(|outside| {
            let log = Rc::clone(&outside.world.log);
            outside.world = World { log, ..world.clone() };
        });
        // SAFETY: global variables of the game, and the state of a made-up camera.
        unsafe {
            set_field(Self::NOW, 0, world.now);
            set_field(Self::SECONDS, 0, seconds);
            set_field(self.camera_state, 0x20, if world.camera_is_near { 0_u32 } else { 8 });
        }
    }

    fn call(&self, function: usize) {
        call!(self.game, function, (usize), self.manager);
    }

    /// What `TaskQueueInterface::TaskUnpackFunc` does with the tasks of the arm.
    fn move_on(&self) {
        for task in outside(|outside| mem::take(&mut outside.tasks)) {
            let play = |action| outside(|outside| outside.world.play(action));
            match task {
                Some(action) if outside(|outside| outside.world.may_use) && play(action) => self.call(0x1_40c1_f390),
                Some(_) => self.call(0x1_40c1_f420),
                None if play(0x7c) => self.call(0x1_40c1_fb30),
                None => self.call(0x1_40c1_fed0),
            }
        }
    }

    fn compare(&self, ours: &Arm, what: &str) {
        // SAFETY: fields of `PipboyManager`.
        unsafe {
            let flag = |offset| field::<bool>(self.manager, offset);
            let lowered = field::<u32>(self.manager, 0x1a8);
            assert_eq!(ours.is_active(), flag(0x1d0), "active after {what}");
            assert_eq!(ours.is_busy(), flag(0x1c6) || flag(0x1c7) || lowered != 0, "busy after {what}");
            assert_eq!(ours.is_turning(), flag(0x1c4), "turning after {what}");
            assert_eq!(ours.lowered().map_or(0, number_of), lowered, "lowered after {what}");
            let holotape = ours.holotape().map_or(0, |form| form.0 as usize);
            assert_eq!(holotape, field::<usize>(self.manager, 0x180), "holotape after {what}");
            assert_eq!(ours.to_use.map_or(0, |form| form.0 as usize), field::<usize>(self.manager, TO_USE));
            let handle = field::<u32>(self.manager, 0x1b8);
            assert_eq!(ours.destination.is_some(), handle != field::<u32>(NO_HANDLE, 0), "destination after {what}");
        }
    }
}

const EVENTS: [&str; 6] =
    ["pipboyOpened", "pipboyClosed", "pipboyLowered", "pipboyExamineStop", "holotapeLoaded", "FootLeft"];

/// Turns both arms with the right stick or the mouse, and says how.
fn turn_both(
    random: &mut Random,
    with_stick: bool,
    arm: &mut Arm,
    ours: &mut Ours,
    theirs: &Theirs<'_>,
    seconds: f32,
) -> String {
    let (game, manager) = (theirs.game, theirs.manager);
    if with_stick {
        let stick = [0; 2].map(|_| if random.below(4) == 0 { 0.0 } else { random.between(-1.2, 1.2) });
        arm.follow_stick(stick, seconds, ours);
        let mut event = [0_u32; 0x20];
        (event[0x30 / 4], event[0x38 / 4], event[0x3c / 4]) = (12, stick[0].to_bits(), stick[1].to_bits());
        call!(game, 0x1_40c2_0170, (usize, *mut u32), manager + 8, event.as_mut_ptr());
        format!("moving the stick {stick:?}")
    } else {
        let movement = [0; 2].map(|_| random.integer_between(-300, 300));
        arm.follow_mouse(movement, seconds, ours);
        let mut event = [0_i32; 0x20];
        (event[0x38 / 4], event[0x3c / 4]) = (movement[0], movement[1]);
        call!(game, 0x1_40c2_0210, (usize, *mut i32), manager + 8, event.as_mut_ptr());
        format!("moving the mouse {movement:?}")
    }
}

/// Does one thing with both arms, and says what it was.
pub fn step(random: &mut Random, arm: &mut Arm, ours: &mut Ours, theirs: &Theirs<'_>, seconds: f32) -> String {
    let (game, manager) = (theirs.game, theirs.manager);
    let flag = random.below(2) == 1;
    let form = random.below(5) + 1;
    match random.below(25) {
        0..3 => {
            let menu = ["PipboyMenu", "PipboyMenu", "BookMenu"][random.below(3) as usize];
            arm.open(Name::new(menu), ours);
            call!(game, 0x1_40c1_f010, (usize, *const usize), manager, &fixed(game, menu));
            format!("opening {menu}")
        }
        3 => {
            arm.open_terminal(FormId(form), ours);
            call!(game, 0x1_40c1_f0c0, (usize, usize), manager, form as usize);
            "opening a terminal".into()
        }
        4 | 5 => {
            let program = ["", "", "RedMenace.swf", "Broken.SWF", "strange"][random.below(5) as usize];
            outside(|outside| (outside.program, outside.has_terminal) = (fixed(game, program), flag));
            let tape = Holotape { form: FormId(form), program, has_terminal: flag };
            let is_animated = random.below(2) == 1;
            arm.load(tape, is_animated, ours);
            call!(game, 0x1_40c1_f0f0, (usize, usize, bool), manager, form as usize, !is_animated);
            format!("loading {tape:?}, animated {is_animated}")
        }
        6 => {
            arm.open_with(Name::new("GenericMenu"), Name::new("arrive"), flag, ours);
            let (menu, animation) = (fixed(game, "GenericMenu"), fixed(game, "arrive"));
            call!(game, 0x1_40c1_f290, (usize, *const usize, *const usize, bool), manager, &menu, &animation, !flag);
            "opening another menu".into()
        }
        7 | 8 => {
            let is_forced = random.below(4) == 0;
            arm.close(is_forced, ours);
            call!(game, 0x1_40c1_fa60, (usize, bool), manager, is_forced);
            format!("closing, forced {is_forced}")
        }
        9..14 => {
            let event = EVENTS[random.below(6) as usize];
            arm.hear(Name::new(event), ours);
            let event_of_theirs = [0, fixed(game, event), 0];
            call!(game, 0x1_40c2_1820, (usize, *const usize) -> u32, manager, event_of_theirs.as_ptr());
            format!("hearing {event}")
        }
        14 => {
            let item = Item { number: form, stack: form + 1 };
            let reason = [Reason::Book, Reason::Perks, Reason::Examine(item)][random.below(3) as usize];
            arm.lower(reason, ours);
            // SAFETY: fields of `PipboyManager`, which who asks for this fills before.
            unsafe {
                set_field(manager, 0x1bc, item.number);
                set_field(manager, 0x1c0, item.stack);
            }
            call!(game, 0x1_40c1_f810, (usize, u32), manager, number_of(reason));
            format!("lowering for {reason:?}")
        }
        15 => {
            arm.raise(ours);
            theirs.call(0x1_40c1_f950);
            "raising".into()
        }
        16 if flag => {
            arm.start_turning();
            theirs.call(0x1_40c1_f700);
            "starting to turn".into()
        }
        16 => {
            arm.stop_turning(ours);
            theirs.call(0x1_40c1_f720);
            "stopping to turn".into()
        }
        choice @ 17..21 => turn_both(random, choice < 19, arm, ours, theirs, seconds),
        21 => {
            arm.to_use = Some(FormId(form));
            arm.destination = flag.then(f4_world::ReferenceKey::default);
            // SAFETY: fields of `PipboyManager`.
            unsafe {
                set_field(manager, TO_USE, form as usize);
                set_field(manager, 0x1b8, if flag { 77 } else { field::<u32>(NO_HANDLE, 0) });
            }
            "choosing".into()
        }
        22 if random.below(4) == 0 => {
            arm.reset(ours);
            call!(game, 0x1_40c2_0660, (usize, usize), manager, 0);
            "a new game".into()
        }
        23 => {
            arm.rest(flag, ours);
            // `PipboyMenu` hears of this, and uses nothing of its own.
            call!(game, 0x1_40b9_55f0, (usize, *const bool) -> u32, 0, &flag);
            format!("waiting {flag}")
        }
        _ => {
            arm.update(seconds, flag, ours);
            // SAFETY: how many menus stop the time.
            unsafe { set_field(theirs.interface, 0x1e0, u32::from(flag)) };
            theirs.call(0x1_40c2_0420);
            arm.move_on(ours);
            theirs.move_on();
            "a frame".into()
        }
    }
}

/// Lets something else in the game become different.
pub fn change_world(world: &mut World, random: &mut Random) {
    for flag in [
        &mut world.pipboy_menu,
        &mut world.light,
        &mut world.uses_gamepad,
        &mut world.has_gamepad,
        &mut world.fights,
        &mut world.survival,
        &mut world.camera_is_near,
    ] {
        *flag ^= random.below(8) == 0;
    }
    world.in_power_armor ^= random.below(15) == 0;
    world.may_use = random.below(10) != 0;
    world.impossible = (0x7b..0x89).filter(|_| random.below(10) == 0).collect();
    world.now += u64::from(random.below(300_000));
}

#[test]
#[ignore = "needs the game"]
fn the_arm_does_the_same() {
    /// What has to happen at least once, or else this would prove less than it says.
    const ALL: [&str; 25] = [
        "camera true",
        "camera false",
        "active true",
        "active false",
        "look true",
        "look false",
        "screen true",
        "screen false",
        "light true",
        "light false",
        "bounds None",
        "bounds Some",
        "animate",
        "moves",
        "save",
        "travel",
        "use",
        "listen",
        "start",
        "terminal",
        "perks",
        "examine",
        "message SitWaitMenu",
        "message BookMenu",
        "message PipboyMenu 3",
    ];
    let mut missing = ALL.to_vec();
    with_replaced(&replacements(), |game| {
        for seed in 1..=400 {
            let random = &mut Random::new(seed);
            let (mut arm, mut ours, theirs) = (Arm::default(), Ours::default(), Theirs::new(game));
            arm.saving = game.settings(0);
            arm.area = game.settings(0);
            arm.turn.speeds = game.settings(0);
            for count in 0..60 {
                change_world(&mut ours.world, random);
                let seconds = if random.below(20) == 0 { 0.0 } else { random.between(0.001, 0.1) };
                theirs.set_world(&ours.world, seconds);

                let what = step(random, &mut arm, &mut ours, &theirs, seconds);
                ours.flush();
                let (ours, theirs_log) = (&mut ours, outside(|outside| outside.world.log.take()));
                let what = format!("{what}, series {seed}, step {count}");
                missing.retain(|event| !theirs_log.iter().any(|line| line.starts_with(event)));
                assert_eq!(ours.log.take(), theirs_log, "{what}");
                theirs.compare(&arm, &what);
            }
        }
    });
    assert!(missing.is_empty(), "never seen: {missing:?}");
}

#[test]
#[ignore = "needs the game"]
fn other_settings_mean_the_same() {
    with_replaced(&replacements(), |game| {
        for seed in 1..=200 {
            let random = &mut Random::new(seed);
            let (mut arm, mut ours, theirs) = (Arm::default(), Ours::default(), Theirs::new(game));
            arm.turn.speeds = game.settings(seed);
            arm.area = game.settings(seed);
            ours.now = u64::from(random.below(10_000_000));
            for _ in 0..30 {
                let seconds = random.between(0.001, 0.1);
                theirs.set_world(&ours.world, seconds);
                let movement = [0; 2].map(|_| random.integer_between(-300, 300));
                arm.follow_mouse(movement, seconds, &mut ours);
                let mut event = [0_i32; 0x20];
                (event[0x38 / 4], event[0x3c / 4]) = (movement[0], movement[1]);
                call!(game, 0x1_40c2_0210, (usize, *mut i32), theirs.manager + 8, event.as_mut_ptr());
                let log = outside(|outside| outside.world.log.take());
                assert_eq!(ours.log.take(), log, "series {seed}, {movement:?}");
            }
        }
        // Other tests in this process need the values of the game.
        game.settings::<f4_ui::pipboy::arm::turn::Speeds>(0);
        game.settings::<f4_ui::pipboy::arm::Area>(0);
    });
}
