//! With whom the player talks: the same menus, the same people who begin, wait and stop, and the same scenes.

use std::{
    collections::BTreeMap,
    ffi::{CStr, c_char, c_void},
    sync::{
        Mutex,
        atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed},
    },
};

use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, Link, scene};
use f4_oracle::game::{Game, game};
use f4_ui::menus::dialogue::{Choice, Conversation, Cue, Patience, Person, Scene, Surroundings, Talk, WORKBENCHES};
use f4_world::ReferenceKey;
use slotmap::SlotMap;

use super::{Address, THEIRS, call, locked, log, read, rounds, shop::c_text, stand_ins::with_stand_ins, write, zeros};

const PEOPLE: usize = 5;
const SCENES: usize = 3;
/// The number of the first scene.
const FIRST_SCENE: u32 = 0x100;

/// What the tests keep in the game's objects, after all that the game knows.
mod own {
    /// Who or which it is. In a process, it is whose.
    pub const NUMBER: usize = 0x1000;
    pub const SCENE: usize = 0x1008;
    pub const IS_TALKING: usize = 0x1010;
    pub const HAS_MODEL: usize = 0x1011;
    pub const GREETING: usize = 0x1018;
    pub const CHOOSES_GESTURE: usize = 0x1020;
    pub const GESTURE_GOES_ON: usize = 0x1021;
    pub const CANNOT_BE_INTERRUPTED: usize = 0x1022;
    pub const IS_SEEN: usize = 0x1023;
    pub const LAST_SPEAKER: usize = 0x1028;
    pub const HAS_CHOICE: usize = 0x102c;
    pub const SIZE: usize = 0x1040;
}
/// The number of the player.
const PLAYER: u32 = 99;

/// Objects of the game.
mod at {
    pub const FORM_FLAGS: usize = 0x10;
    pub const KIND: usize = 0x1a;
    pub const COUNTED: usize = 0x20;
    pub const USERS: usize = 0x28;
    pub const WEAPON: usize = 0x134;
    pub const ACTOR_FLAGS: usize = 0x2d0;
    pub const PROCESS: usize = 0x300;
    pub const ON_SCREEN: usize = 0x484;
    pub const SCENE_STATE: usize = 0x28;
    pub const SCENE_TEMPLATE: usize = 0xb0;
    pub const SCENE_FLAGS: usize = 0xb8;
}
/// Bits of the game.
const IS_GREETING: u32 = 1 << 12;
const IS_HELD_BACK: u32 = 1 << 20;
const IS_DELETED: u32 = 1 << 5;
const IS_WITH_PLAYER: u32 = 1 << 5;
const HOLDS_PLAYER: u32 = 1 << 6;
const CAN_BE_SKIPPED: u32 = 1 << 10;
const WAITS: u32 = 1 << 2;
const HAS_ENDED: u32 = 1 << 6;
const HAS_LOST_PLAYER: u32 = 1 << 9;

/// The people by handle, whose first is 1. Nobody has 0.
static HANDLES: [AtomicUsize; PEOPLE + 1] = [const { AtomicUsize::new(0) }; PEOPLE + 1];
/// What the player aims at, and with whom they could talk.
static AIMS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
/// Bits of [`World::bits`].
static BITS: AtomicU32 = AtomicU32::new(0);
static COMMANDED: AtomicUsize = AtomicUsize::new(0);
static DIE: AtomicU32 = AtomicU32::new(0);
static OPEN: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

mod bit {
    pub const IN_CAMERA: u32 = 1;
    pub const FROM_OWN_EYES: u32 = 2;
    pub const SEEN_FROM_OUTSIDE: u32 = 4;
    pub const PIPBOY: u32 = 8;
}
fn has(bit: u32) -> bool {
    BITS.load(Relaxed) & bit != 0
}

/// How the log calls somebody.
fn who(person: Address) -> String {
    if person == 0 { "nobody".into() } else { number_name(read(person, own::NUMBER)) }
}
fn number_name(number: u32) -> String {
    if number == PLAYER { "the player".into() } else { format!("person {number}") }
}
fn scene_name(scene: Option<u32>) -> String {
    scene.map_or("no scene".into(), |number| format!("scene {number}"))
}
fn scene_at(scene: Address) -> Option<u32> {
    (scene != 0).then(|| read(scene, own::NUMBER))
}

/// Finds somebody by a handle, as `GetSmartPointer` does.
extern "win64" fn find(handle: &u32, found: &mut Address) -> bool {
    *found = HANDLES.get(*handle as usize).map_or(0, |person| person.load(Relaxed));
    if *found != 0 {
        write(*found, at::USERS, read::<u32>(*found, at::USERS) + 1);
    }
    *found != 0
}
fn handle_of(person: Address) -> u32 {
    if person == 0 { 0 } else { read::<u32>(person, own::NUMBER) + 1 }
}
extern "win64" fn make_handle(handle: &mut u32, person: Address) -> Address {
    *handle = handle_of(person);
    std::ptr::from_mut(handle).expose_provenance()
}
extern "win64" fn handle(person: Address, handle: &mut u32) -> Address {
    make_handle(handle, person)
}
extern "win64" fn nothing() -> usize {
    0
}
extern "win64" fn yes() -> bool {
    true
}

// The functions that people have in their table.
extern "win64" fn scene_of(person: Address) -> Address {
    read(person, own::SCENE)
}
extern "win64" fn join_scene(person: Address, scene: Address) {
    log(format!("{} in {}", who(person), scene_name(scene_at(scene))));
    write(person, own::SCENE, scene);
}
extern "win64" fn is_talking(person: Address) -> bool {
    read(person, own::IS_TALKING)
}
extern "win64" fn model_of(person: Address) -> Address {
    read::<u8>(person, own::HAS_MODEL).into()
}
extern "win64" fn is_seen_from_outside(_: Address) -> bool {
    has(bit::SEEN_FROM_OUTSIDE)
}
extern "win64" fn end_talk(person: Address, talks: bool) {
    assert!(!talks);
    log(format!("{} ends", who(person)));
}
extern "win64" fn go_on(person: Address) {
    log(format!("{} goes on", who(person)));
}
extern "win64" fn silence(person: Address) {
    log(format!("{} is silent", who(person)));
}
extern "win64" fn fade(person: Address) {
    log(format!("{} fades", who(person)));
}
extern "win64" fn pause(person: Address) {
    log(format!("{} waits true", who(person)));
}
extern "win64" fn resume(person: Address) {
    log(format!("{} waits false", who(person)));
}

// What people do, and with them their processes.
fn owner(process: Address) -> String {
    number_name(read(process, own::NUMBER))
}
extern "win64" fn heed(process: Address, heeds: bool) {
    log(format!("{} heeds {heeds}", owner(process)));
}
extern "win64" fn look_away(_: Address, person: Address, _: bool) {
    log(format!("{} looks away", who(person)));
}
extern "win64" fn choose_gesture(process: Address, chooses: bool) {
    assert!(chooses);
    log(format!("{} chooses a gesture", owner(process)));
}
extern "win64" fn make_gesture(_: Address, person: Address, kind: u32) -> bool {
    assert_eq!(kind, 0x59);
    log(format!("{} begins", who(person)));
    true
}
extern "win64" fn chooses_gesture(process: Address) -> bool {
    read(process, own::CHOOSES_GESTURE)
}
extern "win64" fn gesture_goes_on(process: Address) -> bool {
    read(process, own::GESTURE_GOES_ON)
}
extern "win64" fn cannot_be_interrupted(process: Address) -> bool {
    read(process, own::CANNOT_BE_INTERRUPTED)
}
extern "win64" fn interrupt_gesture(process: Address, is_later: bool) {
    log(format!("{} interrupts a gesture {is_later}", owner(process)));
}
extern "win64" fn greeting_of(process: Address) -> Address {
    read(process, own::GREETING)
}
extern "win64" fn line_of(greeting: Address) -> Address {
    read(greeting, 0)
}
extern "win64" fn greet_anew(person: Address) {
    log(format!("{} greets anew", who(person)));
}
extern "win64" fn notice(person: Address, _: Address) {
    log(format!("{} notices the player", who(person)));
}
extern "win64" fn clear_plans(_: Address, person: Address) {
    log(format!("{} clears plans", who(person)));
}
extern "win64" fn plan_in(process: Address, seconds: f32) {
    log(format!("{} plans in {seconds}", owner(process)));
}
extern "win64" fn free(person: Address, commands: bool, _: bool) {
    assert!(!commands);
    log(format!("{} is free", who(person)));
}
unsafe extern "win64" fn say(_: Address, person: Address, kind: u32, subtype: u32, to: Address) -> bool {
    assert_eq!((kind, read::<u32>(person, own::NUMBER)), (7, PLAYER));
    log(format!("say {} to {}", subtype - 0x71, who(to)));
    true
}
extern "win64" fn forget_greetings(process: Address) {
    log(format!("{} forgets greetings", owner(process)));
}
extern "win64" fn commanded(_: Address) -> Address {
    COMMANDED.load(Relaxed)
}
extern "win64" fn choose(_: Address, number: u32) {
    log(format!("chosen {number}"));
}
extern "win64" fn turn(_: Address, to: Address, is_start: bool) {
    log(format!("turn to {} {is_start}", who(to)));
}
extern "win64" fn lower_weapon(_: Address, state: u32) -> bool {
    assert_eq!(state, 1);
    log("lower the weapon");
    true
}
extern "win64" fn sees(_: Address, person: Address, _: u32) -> bool {
    read(person, own::IS_SEEN)
}

// Scenes.
extern "win64" fn lose_player(scene: Address, is_lost: bool) {
    log(format!("{} without the player {is_lost}", scene_name(scene_at(scene))));
    let state = read::<u32>(scene, at::SCENE_STATE) & !HAS_LOST_PLAYER;
    write(scene, at::SCENE_STATE, if is_lost { state | HAS_LOST_PLAYER } else { state });
}
extern "win64" fn walk_away(scene: Address) {
    log(format!("{} ends without the player", scene_name(scene_at(scene))));
}
fn center_of(scene: u32) -> [f32; 3] {
    [1.5, 2.0, 3.0].map(|part| part * scene as f32)
}
extern "win64" fn center(scene: Address, center: &mut [f32; 3]) -> Address {
    *center = center_of(read(scene, own::NUMBER));
    std::ptr::from_mut(center).expose_provenance()
}
extern "win64" fn people_of(scene: Address) -> u32 {
    read::<u32>(scene, own::NUMBER) - FIRST_SCENE + 2
}
extern "win64" fn has_choice(scene: Address) -> bool {
    read(scene, own::HAS_CHOICE)
}
extern "win64" fn last_speaker(scene: Address, handle: &mut u32) -> Address {
    *handle = read(scene, own::LAST_SPEAKER);
    std::ptr::from_mut(handle).expose_provenance()
}

// Everything else.
extern "win64" fn aim(_: Address, handle: &mut u32) -> Address {
    *handle = AIMS[0].load(Relaxed);
    std::ptr::from_mut(handle).expose_provenance()
}
extern "win64" fn aims(_: Address, data: &mut [u32; 9]) -> Address {
    *data = [0; 9];
    data[0] = AIMS[0].load(Relaxed);
    data[3] = AIMS[1].load(Relaxed);
    std::ptr::from_mut(data).expose_provenance()
}
extern "win64" fn has_pipboy(_: Address) -> bool {
    has(bit::PIPBOY)
}
extern "win64" fn is_camera(_: Address, kind: u32) -> bool {
    assert_eq!(kind, 0xc);
    has(bit::IN_CAMERA)
}
extern "win64" fn came_from_own_eyes(_: Address) -> bool {
    has(bit::FROM_OWN_EYES)
}
extern "win64" fn is_open(_: Address, name: &Address) -> bool {
    /// Where a shared text begins.
    const TEXT: usize = 0x18;
    // SAFETY: the text of the game's name.
    let name = unsafe { CStr::from_ptr(std::ptr::with_exposed_provenance(name + TEXT)) };
    locked(&OPEN).iter().any(|open| open.as_bytes() == name.to_bytes())
}
extern "win64" fn open_menu() {
    log("open");
}
extern "win64" fn close_menu() {
    log("close");
}
extern "win64" fn look_at_speaker(looks: bool) {
    log(format!("looks {looks}"));
}
extern "win64" fn show_answers() {
    log("answers true");
}
extern "win64" fn hide_answers() {
    log("answers false");
}
extern "win64" fn any_number(from: f32, to: f32) -> f32 {
    assert_eq!([from, to], [0.0, 100.0]);
    f32::from_bits(DIE.load(Relaxed))
}
extern "win64" fn forbid(_: Address, _: u32, actions: u32, allows: bool) {
    log(format!("hold {actions} {}", !allows));
}
extern "win64" fn make_layer(_: Address, layer: Address) -> Address {
    write(layer, 0, zeros(0x10));
    layer
}
extern "win64" fn drop_layer(_: Address) -> u32 {
    log("hold 3 false");
    1
}

const FUNCTIONS: [(usize, *const c_void); 53] = [
    (0x1_4000_ab60, find as *const c_void),
    (0x1_4000_ac90, find as *const c_void),
    (0x1_4000_a8a0, make_handle as *const c_void),
    (0x1_4041_1410, handle as *const c_void),
    // `BSTEventSource<MenuOpenCloseEvent>::RegisterSink`
    (0x1_405d_12a0, nothing as *const c_void),
    (0x1_40e3_b290, heed as *const c_void),
    (0x1_40e4_55d0, look_away as *const c_void),
    (0x1_40e3_5d50, choose_gesture as *const c_void),
    (0x1_40e3_5510, make_gesture as *const c_void),
    (0x1_40e3_5d80, chooses_gesture as *const c_void),
    (0x1_40e3_5e50, gesture_goes_on as *const c_void),
    (0x1_40e3_5dd0, cannot_be_interrupted as *const c_void),
    (0x1_40e3_5e10, interrupt_gesture as *const c_void),
    (0x1_40e3_ab30, greeting_of as *const c_void),
    (0x1_40ca_0c20, line_of as *const c_void),
    (0x1_40d7_e5d0, greet_anew as *const c_void),
    (0x1_40da_a730, notice as *const c_void),
    // `AIProcess::CheckforNewPackage`
    (0x1_40e2_8f80, yes as *const c_void),
    (0x1_40e7_7520, clear_plans as *const c_void),
    // `Actor::IsInSittingSleepingState` and `AIProcess::GetSandboxLocation`
    (0x1_40d7_9b00, nothing as *const c_void),
    (0x1_40e3_7850, nothing as *const c_void),
    (0x1_40e3_bfe0, plan_in as *const c_void),
    (0x1_40d8_a3b0, free as *const c_void),
    (0x1_40e3_a4d0, say as *const c_void),
    (0x1_40e3_aaf0, forget_greetings as *const c_void),
    (0x1_40eb_5ce0, commanded as *const c_void),
    (0x1_40eb_8c50, choose as *const c_void),
    (0x1_40ea_2360, turn as *const c_void),
    (0x1_40e0_5100, lower_weapon as *const c_void),
    (0x1_40da_a4c0, sees as *const c_void),
    (0x1_4058_ed90, lose_player as *const c_void),
    (0x1_4058_ee80, walk_away as *const c_void),
    (0x1_4058_f2f0, center as *const c_void),
    (0x1_4058_cb60, people_of as *const c_void),
    (0x1_4058_f6f0, has_choice as *const c_void),
    (0x1_4058_e560, last_speaker as *const c_void),
    (0x1_409d_ddf0, aim as *const c_void),
    (0x1_409d_dfa0, aims as *const c_void),
    (0x1_40c1_ffd0, has_pipboy as *const c_void),
    (0x1_4124_e7f0, is_camera as *const c_void),
    (0x1_4124_bff0, came_from_own_eyes as *const c_void),
    (0x1_4204_2160, is_open as *const c_void),
    (0x1_412b_9ca0, open_menu as *const c_void),
    (0x1_412b_9d30, close_menu as *const c_void),
    (0x1_412b_9da0, look_at_speaker as *const c_void),
    (0x1_412b_a0f0, show_answers as *const c_void),
    (0x1_412b_a200, hide_answers as *const c_void),
    (0x1_41b1_2e50, any_number as *const c_void),
    (0x1_41b2_1ea0, forbid as *const c_void),
    (0x1_41b2_2180, make_layer as *const c_void),
    (0x1_41b2_2460, drop_layer as *const c_void),
    (0x1_41b0_f2e0, nothing as *const c_void),
    (0x1_41b0_f450, nothing as *const c_void),
];

/// Somebody, with what only the game's functions see.
#[derive(Clone, Copy, Debug, Default)]
struct Somebody {
    person: Person,
    is_there: bool,
    is_seen: bool,
    gesture_goes_on: bool,
}

/// What both sides see, which changes at random. Ours also changes it itself.
struct World {
    keys: Vec<ReferenceKey>,
    people: [Somebody; PEOPLE],
    scenes: [Scene; SCENES],
    /// Whether the line of a scene can be skipped.
    can_be_skipped: [bool; SCENES],
    /// The one whose flags count for a scene, if it has a template.
    has_template: [bool; SCENES],
    player_scene: Option<Link<scene::Scene>>,
    is_player_talking: bool,
    is_loading: bool,
    commanded: Option<usize>,
    bits: u32,
    /// From 0 to 5: put away, and then what follows when it is drawn and put away.
    weapon: u32,
    around: Surroundings,
    patience: Patience,
    /// Whether the player cannot do what would end a talk.
    holds_controls: bool,
    log: Vec<String>,
}

fn link(place: usize) -> Link<scene::Scene> {
    Link::new(FormId(FIRST_SCENE + place as u32))
}
fn place(scene: Link<scene::Scene>) -> usize {
    (scene.id.0 - FIRST_SCENE) as usize
}

impl World {
    fn number(&self, who: ReferenceKey) -> usize {
        self.keys.iter().position(|key| *key == who).unwrap()
    }

    fn name(&self, who: ReferenceKey) -> String {
        number_name(self.number(who) as u32)
    }

    fn say(&mut self, text: impl Into<String>) {
        self.log.push(text.into());
    }
}

impl Talk for World {
    fn person(&self, who: ReferenceKey) -> Option<Person> {
        let Somebody { person, is_there, .. } = self.people[self.number(who)];
        is_there.then_some(person)
    }

    fn scene(&self, scene: Link<scene::Scene>) -> Scene {
        self.scenes[place(scene)]
    }

    fn player_scene(&self) -> Option<Link<scene::Scene>> {
        self.player_scene
    }

    fn is_player_talking(&self) -> bool {
        self.is_player_talking
    }

    fn sees(&self, who: ReferenceKey) -> bool {
        self.people[self.number(who)].is_seen
    }

    fn shows_player(&self) -> bool {
        self.bits & bit::SEEN_FROM_OUTSIDE != 0 && self.bits & bit::FROM_OWN_EYES == 0
    }

    fn is_loading(&self) -> bool {
        self.is_loading
    }

    fn center(&self, scene: Link<scene::Scene>) -> ([f32; 3], u32) {
        (center_of(scene.id.0), scene.id.0 - FIRST_SCENE + 2)
    }

    fn patience(&self) -> Patience {
        self.patience
    }

    fn tell(&mut self, cue: Cue) {
        let name = |scene: Link<scene::Scene>| scene_name(Some(scene.id.0));
        match cue {
            Cue::OpenMenu => self.say("open"),
            Cue::CloseMenu => self.say("close"),
            Cue::ShowAnswers(shows) => self.say(format!("answers {shows}")),
            Cue::LookAtSpeaker(looks) => self.say(format!("looks {looks}")),
            Cue::JoinScene(scene) => {
                self.say(format!("the player in {}", scene_name(scene.map(|scene| scene.id.0))));
                self.player_scene = scene;
            }
            Cue::ComeBack(scene) => {
                self.say(format!("the player in {}", name(scene)));
                self.say(format!("{} without the player false", name(scene)));
                self.player_scene = Some(scene);
                let scene = &mut self.scenes[place(scene)];
                (scene.waits_for_player, scene.has_lost_player) = (false, false);
            }
            Cue::LeaveScene(scene) => {
                self.say(format!("{} without the player true", name(scene)));
                self.scenes[place(scene)].has_lost_player = true;
            }
            Cue::BeginWalkAway(scene) => self.say(format!("{} ends without the player", name(scene))),
            Cue::AllowSkipping(allows) => {
                if let Some(scene) = self.player_scene {
                    self.can_be_skipped[place(scene)] = allows;
                }
            }
            Cue::Choose(choice) => self.say(format!("chosen {}", choice.map_or(4, |choice| choice as u32))),
            Cue::Heed(who, heeds) => {
                self.say(format!("{} heeds {heeds}", self.name(who)));
                if !heeds {
                    self.say(format!("{} looks away", self.name(who)));
                }
            }
            Cue::BeginTalk(who, chooses) => {
                if chooses || !self.people[self.number(who)].gesture_goes_on {
                    self.say(format!("{} chooses a gesture", self.name(who)));
                }
                self.say(format!("{} begins", self.name(who)));
            }
            Cue::GoOn(who) => self.say(format!("{} goes on", self.name(who))),
            Cue::EndTalk(who) => self.say(format!("{} ends", self.name(who))),
            Cue::LookAway => self.say("the player looks away"),
            Cue::Release(who) => {
                let number = self.number(who);
                self.people[number].person.is_greeting = false;
                for what in ["greets anew", "notices the player", "clears plans", "plans in 0"] {
                    self.say(format!("{} {what}", self.name(who)));
                }
            }
            Cue::EndCommand(except) => {
                let except = except.map(|who| self.number(who));
                if let Some(commanded) = self.commanded.filter(|commanded| Some(*commanded) != except) {
                    self.say(format!("{} is free", number_name(commanded as u32)));
                }
            }
            Cue::Greet(who, is_forced) => {
                let number = self.number(who);
                self.people[number].person.is_greeting = is_forced;
            }
            Cue::LowerWeapon => self.say("lower the weapon"),
            Cue::ForgetGreetings => self.say("the player forgets greetings"),
            Cue::TurnTo(to, is_start) => {
                let name = to.map_or("nobody".into(), |to| self.name(to));
                self.say(format!("turn to {name} {is_start}"));
            }
            Cue::HoldControls(holds) => {
                // The game does not say it again if they are free already.
                if holds || self.holds_controls {
                    self.say(format!("hold 3 {holds}"));
                }
                self.holds_controls = holds;
            }
            Cue::Say(choice, to) => self.say(format!("say {} to {}", choice as u32, self.name(to))),
            Cue::Fade(who) => {
                let name = who.map_or("the player".into(), |who| self.name(who));
                self.say(format!("{name} fades"));
            }
            Cue::Silence(who) => self.say(format!("{} is silent", self.name(who))),
            Cue::Pause(who, waits) => self.say(format!("{} waits {waits}", self.name(who))),
            Cue::InterruptGesture(who, is_later) => {
                self.say(format!("{} interrupts a gesture {is_later}", self.name(who)));
            }
        }
    }
}

fn one_in(chance: u32, random: &mut Random) -> bool {
    random.below(chance) == 0
}

impl World {
    fn new(game: &Game, round: u32, random: &mut Random) -> Self {
        let mut map: SlotMap<ReferenceKey, ()> = SlotMap::with_key();
        let keys: Vec<_> = (0..PEOPLE).map(|_| map.insert(())).collect();
        let mut world = Self {
            keys,
            people: [Somebody::default(); PEOPLE],
            scenes: [Scene::default(); SCENES],
            can_be_skipped: [false; SCENES],
            has_template: std::array::from_fn(|_| one_in(3, random)),
            player_scene: None,
            is_player_talking: false,
            is_loading: false,
            commanded: None,
            bits: 0,
            weapon: 0,
            around: Surroundings::default(),
            patience: game.settings(if round % 3 == 2 { round } else { 0 }),
            holds_controls: false,
            log: Vec::new(),
        };
        for number in 0..PEOPLE {
            world.people[number].person.is_actor = number != 0;
            world.change_person(number, random);
        }
        for number in 0..SCENES {
            world.change_scene(number, random);
        }
        world.player_scene = Some(link(0));
        world
    }

    fn change_person(&mut self, number: usize, random: &mut Random) {
        let somebody = &mut self.people[number];
        let is_actor = somebody.person.is_actor;
        *somebody = Somebody {
            person: Person {
                is_actor,
                has_process: is_actor && !one_in(12, random),
                is_gone: one_in(8, random),
                has_model: !one_in(8, random),
                is_on_screen: is_actor && one_in(2, random),
                scene: (!one_in(8, random)).then(|| link(random.below(SCENES as u32) as usize)),
                is_talking: one_in(3, random),
                has_gesture: is_actor && one_in(3, random),
                is_greeting: is_actor && one_in(4, random),
                cannot_be_interrupted: is_actor && one_in(4, random),
                is_held_back: is_actor && one_in(4, random),
            },
            is_there: !one_in(12, random),
            is_seen: !one_in(4, random),
            gesture_goes_on: one_in(3, random),
        };
    }

    fn change_scene(&mut self, number: usize, random: &mut Random) {
        let last = random.below(PEOPLE as u32 + 2) as usize;
        self.scenes[number] = Scene {
            is_with_player: !one_in(6, random),
            holds_player: one_in(2, random),
            has_lost_player: one_in(5, random),
            waits_for_player: one_in(2, random),
            has_choice: one_in(2, random),
            last_speaker: self.keys.get(last).copied(),
        };
    }

    /// Changes something.
    fn change(&mut self, random: &mut Random) {
        match random.below(12) {
            0..=2 => self.change_person(random.below(PEOPLE as u32) as usize, random),
            3..=5 => self.change_scene(random.below(SCENES as u32) as usize, random),
            6 | 7 => {
                let number = random.below(PEOPLE as u32 + 1) as usize;
                self.around.aim = self.keys.get(number).copied();
                self.around.aims_to_talk = self.around.aim.is_some() && !one_in(3, random);
            }
            8 => {
                self.bits = random.below(8);
                if one_in(2, random) {
                    self.bits &= !bit::IN_CAMERA;
                }
                if one_in(6, random) {
                    self.bits |= bit::PIPBOY;
                }
                self.around.is_in_camera = self.bits & bit::IN_CAMERA != 0;
                self.around.is_at_pipboy = self.bits & bit::PIPBOY != 0;
            }
            9 => {
                self.weapon = random.below(6);
                self.around.has_weapon_ready = self.weapon == 3;
                self.around.puts_weapon_away = self.weapon > 3;
                self.is_player_talking = one_in(3, random);
                self.is_loading = one_in(6, random);
                self.commanded = one_in(3, random).then(|| 1 + random.below(PEOPLE as u32 - 1) as usize);
            }
            10 => {
                let number = random.below(SCENES as u32 + 1) as usize;
                self.player_scene = (number < SCENES).then(|| link(number));
            }
            _ => {
                let mut open = vec!["PauseMenu"];
                self.around.is_menu_open = one_in(2, random);
                self.around.is_at_workbench = one_in(5, random);
                if self.around.is_menu_open {
                    open.push("DialogueMenu");
                }
                if self.around.is_at_workbench {
                    open.push(WORKBENCHES[random.below(6) as usize]);
                }
                *locked(&OPEN) = open;
            }
        }
    }
}

/// What lets somebody act, with the line that they say in greeting.
#[derive(Clone, Copy)]
struct Process {
    process: Address,
    greeting: Address,
    line: Address,
}

/// The objects of the game.
struct Theirs<'g> {
    game: &'g Game,
    topics: Address,
    people: [Address; PEOPLE],
    processes: [Process; PEOPLE],
    scenes: [Address; SCENES],
    templates: [Address; SCENES],
    player: Address,
    saves: Address,
}

/// Where the game has the address of the player.
const PLAYER_AT: usize = 0x1_45aa_4388;
/// The same for what loads saves, and for the Pip-Boy.
const SAVES_AT: usize = 0x1_45a7_3360;
const PIPBOY_AT: usize = 0x1_459d_9dd0;
const TOPICS_AT: usize = 0x1_458c_eb30;
/// Seconds since the last frame.
const SECONDS: usize = 0x1_45b5_b6d0;
/// How long the player still has to look at somebody, in what knows of a talk.
const HEEDING: usize = 0x30;
/// Whether the scene had nothing to choose when the player turned to somebody.
const WAITS_FOR_CHOICE: usize = 0x1_45a6_bb81;

impl<'g> Theirs<'g> {
    fn new(game: &'g Game) -> Self {
        let functions: [(usize, *const c_void); 14] = [
            (0x2e0, scene_of as *const c_void),
            (0x2e8, join_scene as *const c_void),
            (0x270, is_talking as *const c_void),
            (0x290, end_talk as *const c_void),
            (0x2f0, go_on as *const c_void),
            (0x308, silence as *const c_void),
            (0x310, fade as *const c_void),
            (0x318, pause as *const c_void),
            (0x320, resume as *const c_void),
            (0x460, model_of as *const c_void),
            (0x470, is_seen_from_outside as *const c_void),
            // `Actor::IsInCombat`
            (0x7f0, nothing as *const c_void),
            // What frees somebody, who is always used here.
            (0x0, nothing as *const c_void),
            (0x8, nothing as *const c_void),
        ];
        let table = zeros(0x1000);
        for (place, function) in functions {
            write(table, place, function);
        }
        let make = |number: u32| {
            let object = zeros(own::SIZE);
            write(object, 0, table);
            write(object, at::COUNTED, table);
            write(object, at::USERS, 0x100_u32);
            write(object, own::NUMBER, number);
            object
        };
        let people = std::array::from_fn(|number| make(number as u32));
        let scenes = std::array::from_fn(|number| make(FIRST_SCENE + number as u32));
        let player = make(PLAYER);
        write(player, at::KIND, 0x41_u8);
        write(player, at::PROCESS, make(PLAYER));
        let theirs = Self {
            game,
            topics: 0,
            people,
            processes: std::array::from_fn(|number| Process {
                process: make(number as u32),
                greeting: zeros(8),
                line: zeros(0x30),
            }),
            scenes,
            templates: scenes.map(|_| zeros(own::SIZE)),
            player,
            saves: zeros(0x400),
        };
        // SAFETY: the game has addresses there.
        unsafe {
            *game.global::<Address>(PLAYER_AT) = player;
            *game.global::<Address>(SAVES_AT) = theirs.saves;
            *game.global::<Address>(PIPBOY_AT) = zeros(0x200);
        }
        theirs
    }

    /// Makes what knows of a talk.
    fn start(&self) -> Address {
        let topics = zeros(0x60);
        call!(self.game, 0x1_40ca_2560, fn(Address) -> Address, topics);
        // The game forgets to set this, which is set when a talk begins.
        write(topics, HEEDING, f32::MAX);
        // SAFETY: the game has a byte there.
        unsafe { *self.game.global::<bool>(WAITS_FOR_CHOICE) = false };
        topics
    }

    /// Gives the game's objects what ours have.
    fn write(&self, world: &World) {
        for (number, object) in self.people.iter().copied().enumerate() {
            let Somebody { person, is_there, is_seen, gesture_goes_on } = world.people[number];
            HANDLES[number + 1].store(if is_there { object } else { 0 }, Relaxed);
            write(object, at::KIND, if person.is_actor { 0x41_u8 } else { 0x40 });
            write(object, at::FORM_FLAGS, if person.is_gone { IS_DELETED } else { 0 });
            let flags = [(person.is_greeting, IS_GREETING), (person.is_held_back, IS_HELD_BACK)];
            write(object, at::ACTOR_FLAGS, bits_of(&flags));
            write(object, at::ON_SCREEN, person.is_on_screen);
            write(object, own::SCENE, person.scene.map_or(0, |scene| self.scenes[place(scene)]));
            write(object, own::IS_TALKING, person.is_talking);
            write(object, own::HAS_MODEL, person.has_model);
            write(object, own::IS_SEEN, is_seen);
            let Process { process, greeting, line } = self.processes[number];
            write(process, own::CANNOT_BE_INTERRUPTED, person.cannot_be_interrupted);
            write(process, own::GESTURE_GOES_ON, gesture_goes_on);
            write(process, own::CHOOSES_GESTURE, false);
            // A line with a gesture. Somebody without one can lack each part of that.
            write(process, own::GREETING, greeting);
            write(greeting, 0, line);
            write(line, 0x20, 1_usize);
            if !person.has_gesture {
                match number % 4 {
                    0 => write(process, own::GREETING, 0_usize),
                    1 => write(greeting, 0, 0_usize),
                    2 => write(line, 0x20, 0_usize),
                    _ => write(process, own::CHOOSES_GESTURE, true),
                }
            }
            write(object, at::PROCESS, if person.has_process { process } else { 0 });
        }
        for (number, object) in self.scenes.iter().copied().enumerate() {
            let scene = world.scenes[number];
            let own = [(world.can_be_skipped[number], CAN_BE_SKIPPED)];
            let flags = bits_of(&[(scene.is_with_player, IS_WITH_PLAYER), (scene.holds_player, HOLDS_PLAYER)]);
            if world.has_template[number] {
                write(object, at::SCENE_TEMPLATE, self.templates[number]);
                write(self.templates[number], at::SCENE_FLAGS, flags);
                // The scene's own flags do not count then.
                write(object, at::SCENE_FLAGS, bits_of(&own) | (flags ^ IS_WITH_PLAYER ^ HOLDS_PLAYER));
            } else {
                write(object, at::SCENE_TEMPLATE, 0_usize);
                write(object, at::SCENE_FLAGS, bits_of(&own) | flags);
            }
            // One that has ended does not wait any more.
            let waits = scene.waits_for_player;
            let state = [(scene.has_lost_player, HAS_LOST_PLAYER), (waits || number == 1, WAITS), (!waits, HAS_ENDED)];
            write(object, at::SCENE_STATE, bits_of(&state));
            write(object, own::HAS_CHOICE, scene.has_choice);
            write(object, own::LAST_SPEAKER, scene.last_speaker.map_or(0, |last| world.number(last) as u32 + 1));
        }
        write(self.player, own::SCENE, world.player_scene.map_or(0, |scene| self.scenes[place(scene)]));
        write(self.player, own::IS_TALKING, world.is_player_talking);
        write(self.player, at::WEAPON, world.weapon << 1);
        write(self.saves, 0x360, u32::from(world.is_loading) << 1);
        COMMANDED.store(world.commanded.map_or(0, |number| self.people[number]), Relaxed);
        BITS.store(world.bits, Relaxed);
        let aim = world.around.aim.map_or(0, |aim| world.number(aim) as u32 + 1);
        AIMS[0].store(aim, Relaxed);
        // Who is gone cannot be talked with.
        AIMS[1].store(if world.around.aims_to_talk { aim } else { 0 }, Relaxed);
    }

    /// What the game has of a talk, by the names that ours have for it.
    fn state(&self, world: &World) -> Vec<(&'static str, String)> {
        let key = |offset: usize| {
            let handle = read::<u32>(self.topics, offset) as usize;
            format!("{:?}", handle.checked_sub(1).map(|number| world.keys[number]))
        };
        let number = |offset: usize| format!("{:?}", read::<f32>(self.topics, offset));
        let flag = |offset: usize| read::<bool>(self.topics, offset).to_string();
        let heeding = read::<f32>(self.topics, HEEDING);
        // SAFETY: the game has a byte there.
        let waits = unsafe { *self.game.global::<bool>(WAITS_FOR_CHOICE) };
        vec![
            ("last_speaker", key(0x18)),
            ("speaker", key(0x14)),
            ("look_timer", number(0x28)),
            ("until_shown", number(0x2c)),
            ("center", format!("{:?}", read::<[f32; 3]>(self.topics, 0x3c))),
            ("people", read::<u32>(self.topics, 0x48).to_string()),
            ("is_open", flag(0x4c)),
            ("has_left", flag(0x4d)),
            ("can_skip", flag(0x4e)),
            ("is_closing", flag(0x4f)),
            ("is_slow", flag(0x50)),
            ("stays_open", flag(0x52)),
            ("is_camera_ready", flag(0x56)),
            ("turns_at_start", flag(0x5a)),
            ("offers_choice", flag(0x53)),
            ("has_to_begin", flag(0x54)),
            ("can_choose", flag(0x55)),
            ("looks_at_speaker", flag(0x59)),
            ("heeding", format!("{:?}", (heeding != f32::MAX).then_some(heeding))),
            ("since_shown", number(0x34)),
            ("waits_for_choice", waits.to_string()),
        ]
    }
}

fn bits_of(bits: &[(bool, u32)]) -> u32 {
    bits.iter().filter(|(is_set, _)| *is_set).map(|(_, bit)| bit).sum()
}

/// Lets something happen in both, and says what.
fn one_step(ours: &mut Conversation, world: &mut World, theirs: &mut Theirs<'_>, random: &mut Random) -> &'static str {
    let Theirs { game, topics, people, scenes, .. } = *theirs;
    let number = random.below(PEOPLE as u32 + 1) as usize;
    let key = world.keys.get(number).copied().filter(|_| world.people[number].is_there);
    let object = key.map_or(0, |_| people[number]);
    let mut around = world.around;
    around.aims_to_talk &= around.aim.is_some_and(|aim| world.person(aim).is_some());
    match random.below(32) {
        0..=17 => {
            let seconds = [1.0 / 30.0, 0.25, 0.6][random.below(3) as usize];
            // SAFETY: the game has a number there.
            unsafe { *game.global::<f32>(SECONDS) = seconds };
            call!(game, 0x1_40ca_32e0, fn(Address), topics);
            ours.update(seconds, &around, world);
            "frame"
        }
        18 | 19 => {
            // The game needs an actor who does something.
            if key.is_some() && world.people[number].person.is_actor && !world.people[number].person.has_process {
                return "nobody begins";
            }
            let is_forced = one_in(3, random);
            call!(game, 0x1_40ca_29a0, fn(Address, Address, bool, Address) -> bool, topics, object, is_forced, 0);
            ours.begin(key, is_forced, &around, world);
            "begin"
        }
        20 => {
            let scene = random.below(SCENES as u32 + 1) as usize;
            let closes = one_in(2, random);
            let address = scenes.get(scene).copied().unwrap_or(0);
            call!(game, 0x1_40ca_3f50, fn(Address, Address, Address, bool), topics, object, address, closes);
            ours.end(key, (scene < SCENES).then(|| link(scene)), closes, world);
            "end"
        }
        21 | 22 => {
            call!(game, 0x1_40ca_3c30, fn(Address, Address), topics, object);
            ours.turn_to(key, &around, world);
            "turn to"
        }
        23 => {
            let can_skip = !one_in(3, random);
            call!(game, 0x1_40ca_2d00, fn(Address, bool), topics, can_skip);
            ours.allow_skipping(can_skip, world);
            "allow skipping"
        }
        24..=26 => {
            let number = random.below(4);
            let choice = Choice::of_number(number).unwrap();
            let mut dice = Random::new(random.below(1000) + 1);
            let die = Random::clone(&dice).between(0.0, 100.0);
            DIE.store(die.to_bits(), Relaxed);
            if one_in(3, random) {
                call!(game, 0x1_40ca_2e30, fn(Address, u32), topics, 0x71 + number);
                ours.interrupt(choice, &mut dice, world);
                "interrupt"
            } else {
                call!(game, 0x1_40ca_3160, fn(Address, u32), topics, number);
                ours.choose(choice, &mut dice, world);
                "choose"
            }
        }
        27 | 28 => {
            let menu = ["BarterMenu", "PauseMenu", "PipboyMenu", "LockpickingMenu"][random.below(4) as usize];
            let is_open = one_in(2, random);
            let event = zeros(0x10);
            call!(game, 0x1_41b4_1d40, fn(Address, *const c_char) -> Address, event, c_text(menu));
            write(event, 8, is_open);
            call!(game, 0x1_40ca_2720, fn(Address, Address) -> u32, topics, event);
            ours.menu_changed(Name::new(menu), is_open, world);
            "menu"
        }
        29 => {
            let has_left = one_in(3, random);
            write(topics, 0x4d, has_left);
            ours.has_left = has_left;
            call!(game, 0x1_40ca_2830, fn(Address, &u32) -> u32, topics + 8, &0);
            ours.player_was_moved(world);
            "the player was moved"
        }
        30 => {
            let kept = ours.kept();
            let new = theirs.start();
            write(new, 0x14, read::<u32>(topics, 0x14));
            for flag in [0x4c, 0x4e, 0x4f] {
                write(new, flag, read::<u8>(topics, flag));
            }
            theirs.topics = new;
            call!(game, 0x1_40ca_46e0, fn(Address, Address), new, 0);
            *ours = Conversation::loaded(kept);
            ours.finish_loading(world);
            // A new game has no layer that holds controls.
            world.holds_controls = false;
            "load"
        }
        _ => {
            others_act(ours, theirs, key, object, random);
            "others"
        }
    }
}

/// What scenes and the camera set.
fn others_act(
    ours: &mut Conversation,
    &Theirs { game, topics, .. }: &Theirs<'_>,
    key: Option<ReferenceKey>,
    object: Address,
    random: &mut Random,
) {
    match random.below(6) {
        0 => {
            call!(game, 0x1_40ca_3080, fn(Address), topics);
            ours.look_now();
        }
        1 | 2 => {
            let may = call!(game, 0x1_40ca_3090, fn(Address) -> bool, topics);
            assert_eq!(ours.take_look_timer(), may);
        }
        3 => {
            let seconds = [-1.0, 0.0, 0.5][random.below(3) as usize];
            call!(game, 0x1_40ca_30c0, fn(Address, f32), topics, seconds);
            ours.until_shown = seconds;
            if one_in(2, random) {
                call!(game, 0x1_40ca_30d0, fn(Address), topics);
                // SAFETY: the game has a number there.
                ours.until_shown -= unsafe { *game.global::<f32>(SECONDS) };
            }
        }
        4 => {
            call!(game, 0x1_40ca_3e90, fn(Address, Address), topics, object);
            ours.last_speaker = key;
        }
        _ => {
            write(topics, 0x5a, true);
            ours.turns_at_start = true;
        }
    }
}

/// Whether nothing differs.
fn compare(ours: &Conversation, world: &mut World, theirs: &Theirs<'_>, about: &str) {
    assert_eq!(std::mem::take(&mut world.log), std::mem::take(&mut *locked(&THEIRS)), "{about}");
    let all = format!("{ours:?}").replace("{ ", ", ").replace(" }", ",");
    for (name, value) in theirs.state(world) {
        assert!(all.contains(&format!(", {name}: {value},")), "{about}: {name} is {value} in the game\n{all}");
    }
    assert_eq!(scene_at(read(theirs.player, own::SCENE)), world.player_scene.map(|scene| scene.id.0), "{about}");
    for (number, object) in theirs.scenes.iter().copied().enumerate() {
        let (flags, state) = (read::<u32>(object, at::SCENE_FLAGS), read::<u32>(object, at::SCENE_STATE));
        let scene = world.scenes[number];
        assert_eq!(flags & CAN_BE_SKIPPED != 0, world.can_be_skipped[number], "{about}: {number}");
        assert_eq!(state & HAS_LOST_PLAYER != 0, scene.has_lost_player, "{about}: {number}");
        assert_eq!(state & WAITS != 0 && state & HAS_ENDED == 0, scene.waits_for_player, "{about}: {number}");
    }
    for (number, object) in theirs.people.iter().copied().enumerate() {
        let is_greeting = read::<u32>(object, at::ACTOR_FLAGS) & IS_GREETING != 0;
        assert_eq!(is_greeting, world.people[number].person.is_greeting, "{about}: {number}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn talks_go_the_same() {
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    let first = std::env::var("F4_FROM").map_or(0, |from| from.parse().unwrap());
    with_stand_ins(&mut game(), &FUNCTIONS, |game| {
        let mut theirs = Theirs::new(game);
        for round in first..first + rounds(800) {
            let mut random = Random::new(round + 1);
            locked(&THEIRS).clear();
            locked(&OPEN).clear();
            theirs.topics = theirs.start();
            let mut world = World::new(game, round, &mut random);
            theirs.write(&world);
            let mut ours = Conversation::default();
            compare(&ours, &mut world, &theirs, &format!("{round}: start"));
            for step in 0..100 {
                for _ in 0..random.below(3) {
                    world.change(&mut random);
                }
                theirs.write(&world);
                if std::env::var_os("F4_SHOW").is_some() {
                    println!(
                        "{round}, {step}: {ours:?}\n{:?}\n{:?} {:?} {:?}",
                        world.around, world.people, world.scenes, world.player_scene
                    );
                }
                let what = one_step(&mut ours, &mut world, &mut theirs, &mut random);
                for line in &world.log {
                    let words = line.split(' ').filter(|word| word.parse::<f32>().is_err());
                    *seen.entry(words.collect::<Vec<_>>().join(" ")).or_default() += 1;
                }
                compare(&ours, &mut world, &theirs, &format!("{round}, {step}: {what}"));
            }
        }
        // SAFETY: the game has addresses there.
        unsafe {
            for address in [PLAYER_AT, SAVES_AT, PIPBOY_AT, TOPICS_AT] {
                *game.global::<Address>(address) = 0;
            }
        }
    });
    println!("{seen:?}");
    for rare in ["scene without the player false", "say to person", "turn to person true", "person is silent"] {
        assert!(seen.contains_key(rare), "there was no {rare}");
    }
}
