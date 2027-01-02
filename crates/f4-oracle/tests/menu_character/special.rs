//! S.P.E.C.I.A.L.: both menus fill the same list, change the same player and ask the same questions.

use std::{
    ffi::{CString, c_char, c_void},
    sync::{Arc, Mutex},
};

use f4_core::{name::Name, random::Random};
use f4_ui::{
    Movie as _, Value,
    menu::Features,
    menus::special::{self, About, Change, Host, Question},
    movie::screen::Fit,
};
use f4_world::{Message, MessageKind, Payload};

use super::{
    stage::{
        Basics, Ours, Theirs, action, basics, both, button_event, differences, note, nothing, part_of, read,
        set_frame_time, take_done, with_menus,
    },
    world::{Address, Given, World, call, get, lock, memory, set, text_at},
};

/// The letters that a name can have here.
const LETTERS: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ '-";
/// Names that the player writes. The last two have something that is not allowed.
const NAMES: [&str; 6] = ["", "Nora", "Nate", "O'Neill-Smith", "Player 1", "Jörg"];
const ATTRIBUTES: [&str; 7] = ["Strength", "Perception", "Endurance", "Charisma", "Intelligence", "Agility", "Luck"];
/// Where the game has the seven in its list of actor values.
const PLACES: [usize; 7] = [0x49, 0x2e, 0x18, 0x11, 0x20, 0x3, 0x28];

/// The game's player.
#[derive(Clone, Debug, Default)]
struct Player {
    name: String,
    values: [f32; 7],
}

static PLAYER: Mutex<Option<Player>> = Mutex::new(None);
/// The callbacks of questions that wait for an answer.
static CALLBACKS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

fn player<R>(read: impl FnOnce(&mut Player) -> R) -> R {
    read(lock(&PLAYER).as_mut().expect("there is a player"))
}

/// A text that stays.
fn kept(text: &str) -> *const c_char {
    CString::new(text).unwrap().into_raw()
}

/// `TESFullName::GetFullNameLength` and `TESFullName::GetFullName`
extern "win64" fn name_length(_: Address) -> u32 {
    player(|player| player.name.len() as u32)
}
extern "win64" fn name(_: Address) -> *const c_char {
    kept(&player(|player| player.name.clone()))
}
/// `TESObjectREFR::GetBaseFullName`
extern "win64" fn base_name(_: Address) -> *const c_char {
    name(std::ptr::null_mut())
}
/// `BGSLocalizedString::SetString`
extern "win64" fn rename(_: Address, text: *const c_char) {
    player(|player| player.name = text_at(text));
}

/// The place of an `ActorValueInfo` among the seven, which is all that one is here.
fn place(value: Address) -> usize {
    get::<u32>(value, 0) as usize
}

/// `ActorValueOwner::GetBaseActorValue` and `ActorValueOwner::SetBaseActorValue`
extern "win64" fn base_value(_: Address, value: Address) -> f32 {
    player(|player| player.values[place(value)])
}
extern "win64" fn set_base_value(_: Address, value: Address, amount: f32) {
    player(|player| {
        let old = std::mem::replace(&mut player.values[place(value)], amount);
        note(format!("raises {} by {}", place(value), amount - old));
    });
}

static VALUES: Mutex<[usize; 7]> = Mutex::new([0; 7]);

/// `BSTSingletonImplicit<ActorValue>::QInstance`
extern "win64" fn actor_values() -> Address {
    static LIST: Mutex<usize> = Mutex::new(0);

    let mut list = lock(&LIST);
    if *list == 0 {
        let made = memory(0x1000);
        for (number, at) in PLACES.into_iter().enumerate() {
            let value = memory(0x100);
            set(value, 0, number as u32);
            lock(&VALUES)[number] = value as usize;
            set(made, at * 8, value);
        }
        *list = made as usize;
    }
    *list as Address
}
/// `UIUtils::GetSPECIALActorValueInfo`
extern "win64" fn attribute(place: u32) -> usize {
    lock(&VALUES)[place as usize]
}
/// `ActorValueInfo::GetActorValueName`
extern "win64" fn attribute_name(value: Address) -> *const c_char {
    kept(ATTRIBUTES[place(value)])
}
/// `TESDescription::GetDescription`, whose part of the form is at 0x30.
extern "win64" fn describe(part: Address, text: Address, _: Address) {
    let words = kept(&description(place(part.wrapping_byte_sub(0x30))));
    call!(0x1_4004_4040, (Address, *const c_char, u32) -> bool, text, words, 0);
}

fn description(place: usize) -> String {
    format!("What <b>{}</b> is good for.", ATTRIBUTES[place])
}

/// `SPECIALMenuEvent::NameChangedEvent`, which has the name and whether it is the last one.
extern "win64" fn name_changed(_: Address, event: Address) {
    let (name, is_last): (*const c_char, bool) = (get(event, 0), get(event, 8));
    note(format!("{} {:?}", if is_last { "keeps" } else { "is called" }, text_at(name)));
}

/// `ControlMap::SetTextEntryMode`
extern "win64" fn take_letters(_: Address, is_on: bool) {
    note(format!("letters {is_on}"));
}
/// `BSVirtualKeyboardDevice::Start`
extern "win64" fn start_keyboard(_: Address, info: Address) {
    note(format!("keyboard {:?}", text_at(get(info, 0))));
}
static KEYBOARD: Mutex<usize> = Mutex::new(0);
extern "win64" fn keyboard(_: Address) -> Address {
    *lock(&KEYBOARD) as Address
}

/// `MessageMenuManager::Create`
extern "win64" fn ask(
    _: Address,
    _: *const c_char,
    body: *const c_char,
    callback: usize,
    kind: u32,
    first: *const c_char,
    second: *const c_char,
    third: *const c_char,
    fourth: *const c_char,
) {
    assert_eq!(kind, 0x1a, "the number for what is no warning");
    let buttons: Vec<_> =
        [first, second, third, fourth].into_iter().map(text_at).filter(|text| !text.is_empty()).collect();
    note(format!("asks {} {buttons:?}", text_at(body)));
    if callback != 0 {
        lock(&CALLBACKS).push(callback);
    }
}

/// `BGSAudio::GetSoundDescriptor`, which finds every sound here.
extern "win64" fn find_sound(name: *const c_char) -> Address {
    *lock(&FOUND) = text_at(name);
    memory(0x40)
}
static FOUND: Mutex<String> = Mutex::new(String::new());
/// `BSAudioManager::GetSoundHandle`
extern "win64" fn play_found() {
    note(format!("plays the perk {}", lock(&FOUND)));
}

/// `PlayerCamera::QCameraEquals`
extern "win64" fn camera_is(_: Address, state: u32) -> bool {
    assert_eq!(state, 12, "the number for dialogue");
    note("looks at the speaker");
    false
}

/// The C library's function, which nothing else here needs.
unsafe extern "win64" fn strspn(text: *const c_char, allowed: *const c_char) -> usize {
    // SAFETY: the game gives two texts that end with a zero.
    unsafe { libc::strspn(text, allowed) }
}

/// Our game.
#[derive(Default)]
struct Engine {
    basics: Basics,
    player: Player,
    questions: Vec<Question>,
}

basics!(Engine);

impl Host for Engine {
    fn name(&self) -> Arc<str> {
        self.player.name.as_str().into()
    }

    fn allows_name(&self, name: &str) -> bool {
        name.chars().all(|letter| LETTERS.contains(letter))
    }

    fn points(&self) -> u32 {
        35
    }

    fn attributes(&self) -> [About; 7] {
        std::array::from_fn(|place| About { name: ATTRIBUTES[place].into(), description: description(place).into() })
    }

    fn values(&self) -> [f32; 7] {
        self.player.values
    }

    fn ask(&mut self, question: Question) {
        self.basics.note(format!("asks {} {:?}", question.text(), question.buttons()));
        self.questions.push(question);
    }

    fn play(&mut self, sound: &str) {
        self.basics.note(format!("plays {sound}"));
    }

    fn change(&mut self, change: Change) {
        let deed = match change {
            Change::Raise { attribute, by } => {
                self.player.values[attribute] += by as f32;
                format!("raises {attribute} by {by}")
            }
            Change::Rename(name) => {
                self.player.name = name.to_string();
                format!("is called {name:?}")
            }
            Change::Accept(name) => format!("keeps {name:?}"),
            Change::TakeLetters(is_on) => format!("letters {is_on}"),
            Change::ShowKeyboard { text } => format!("keyboard {text:?}"),
            Change::PlayPerk(sound) => {
                self.basics.note("stops the sound");
                format!("plays the perk {sound}")
            }
            Change::StopPerk => "stops the sound".into(),
            Change::LookAtSpeaker => "looks at the speaker".into(),
        };
        self.basics.note(deed);
    }
}

extern "win64" fn stop_sound(_: Address) {
    note("stops the sound");
}

fn with_world(action: impl FnOnce(&mut World)) {
    with_menus(
        [
            (0x1_4040_bc60, base_name as *const c_void),
            (0x1_401b_2e60, rename as *const c_void),
            (0x1_4006_b1f0, actor_values as *const c_void),
            (0x1_412c_14a0, attribute as *const c_void),
            (0x1_4069_f620, attribute_name as *const c_void),
            (0x1_4014_faf0, describe as *const c_void),
            (0x1_40bb_b240, name_changed as *const c_void),
            (0x1_41b2_8970, take_letters as *const c_void),
            (0x1_41b2_c000, keyboard as *const c_void),
            (0x1_412a_d190, ask as *const c_void),
            (0x1_41ac_8110, stop_sound as *const c_void),
            (0x1_41ac_8040, nothing as *const c_void),
            (0x1_41ac_9a70, nothing as *const c_void),
            (0x1_4082_f700, find_sound as *const c_void),
            (0x1_41ac_a5d0, play_found as *const c_void),
            (0x1_4083_b340, nothing as *const c_void),
            (0x1_4124_e7f0, camera_is as *const c_void),
            // `LoadValidChars`, which reads a file, and `GameMenuBase::SetViewportRect`.
            (0x1_40bb_a600, nothing as *const c_void),
            (0x1_40b3_2970, nothing as *const c_void),
            // `Actor::GetNPC`, from a place of ours.
            (0x1_40da_4320, part_of::<0xe0> as *const c_void),
        ],
        || {
            /// The letters that a name can have.
            const VALID: usize = 0x1_45a6_8840;

            /// Where the game has the address of `strspn`.
            const STRSPN: usize = 0x1_42c1_7aa0;

            let mut world = World::new(Given::default());
            let (person, table, names) = (memory(0x400), memory(0x200), memory(0x80));
            set(table, 0x68, nothing as *const c_void);
            set(person, 0, table);
            set(names, 0x38, name_length as *const c_void);
            set(names, 0x40, name as *const c_void);
            set(person, 0x120, names);
            set(world.player, 0xe0, person);
            let values = memory(0x40);
            set(values, 0x18, base_value as *const c_void);
            set(values, 0x20, set_base_value as *const c_void);
            set(world.player, 0x58, values);
            let (device, devices) = (memory(0x40), memory(0x80));
            set(devices, 0x30, start_keyboard as *const c_void);
            set(device, 0, devices);
            *lock(&KEYBOARD) = device as usize;
            // SAFETY: an array of letters in the image, which ends with a zero, and the place of an imported function.
            unsafe {
                (STRSPN as *mut usize).write(strspn as *const () as usize);
                let letters = CString::new(LETTERS).unwrap();
                (VALID as *mut u8).copy_from(letters.as_ptr().cast(), LETTERS.len() + 1);
            }
            action(&mut world);
            // SAFETY: as above. It was empty before.
            unsafe { (VALID as *mut u8).write_bytes(0, LETTERS.len() + 1) };
        },
    );
}

const CONSTRUCTOR: usize = 0x1_40bb_8780;

fn open(given: Player) -> (Ours<Engine>, Theirs) {
    *lock(&PLAYER) = Some(given.clone());
    lock(&CALLBACKS).clear();
    take_done();
    let dice = super::stage::Dice::now();
    let engine = Engine { player: given, ..Engine::default() };
    let mut ours = Ours::open(special::kind::<Engine>(), Fit::Fill, engine);
    ours.receive(&special::opening());
    dice.put_back();
    (ours, Theirs::open(CONSTRUCTOR, 0x200, "root1.Menu_mc"))
}

/// Does one random thing in both menus, and says what.
fn step(ours: &mut Ours<Engine>, theirs: &mut Theirs, random: &mut Random) -> String {
    const KEYS: [&str; 7] = ["YButton", "XButton", "Accept", "Cancel", "Up", "Down", "Start"];

    match random.below(13) {
        0..3 => {
            set_frame_time(0.03);
            both(
                ours,
                theirs,
                |ours| ours.advance(0.03),
                |theirs| call!(0x1_40bb_8a70, (Address, f32, u64), theirs.menu, 0.03, 0),
            );
            "a frame".into()
        }
        3..6 => {
            let value = [0.0, 1.0][random.below(2) as usize];
            let pressed = action(KEYS[random.below(7) as usize], value, [0.0, 0.4][random.below(2) as usize]);
            let event = button_event(&pressed);
            let give = |theirs: &mut Theirs| {
                let input = theirs.menu.wrapping_byte_add(0x10);
                // `IMenu::ShouldHandleEvent` and `IMenu::HandleEvent`
                if call!(0x1_4210_f6f0, (Address, Address) -> bool, input, event) {
                    call!(0x1_4210_f730, (Address, Address), input, event);
                }
                get::<u32>(event, 0x24) == 2
            };
            let (ours, theirs) = both(ours, theirs, |ours| ours.act(&pressed), give);
            assert_eq!(ours, theirs, "{pressed:?}");
            format!("{pressed:?}")
        }
        6 => {
            let written = (random.below(3) != 0).then(|| NAMES[random.below(6) as usize]);
            let give = |theirs: &mut Theirs| match written {
                // `SPECIALMenu::VirtualKeyboardDone` and `SPECIALMenu::VirtualKeyboardUserCancelled`
                Some(name) => call!(0x1_40bb_9220, (Address, *const c_char), theirs.menu, kept(name)),
                None => call!(0x1_40bb_9240, (Address), theirs.menu),
            };
            let message = special::keyboard_closed(written);
            both(ours, theirs, |ours| ours.receive(&message), give);
            format!("the keyboard: {written:?}")
        }
        7 => {
            let button = random.below(2);
            let waiting = std::mem::take(&mut *lock(&CALLBACKS));
            let asked = std::mem::take(&mut ours.engine.questions);
            assert_eq!(asked.iter().filter(|question| **question == Question::Reset).count(), waiting.len());
            for callback in waiting {
                let give = |_: &mut Theirs| call!(0x1_40bb_afc0, (Address, u8), callback as Address, button as u8);
                both(ours, theirs, |ours| ours.receive(&special::reset_answered(button)), give);
            }
            format!("the answer {button}")
        }
        8 => {
            let place = random.below(8);
            both(
                ours,
                theirs,
                |ours| {
                    let list = ours.movie.member(&ours.root, "List_mc").object().unwrap().clone();
                    ours.with(|_, reach| reach.movie.set_member(&list, "selectedIndex", place.into()));
                },
                |theirs| {
                    let list = theirs.movie.member(&theirs.root, "List_mc").object().unwrap().clone();
                    theirs.movie.set_member(&list, "selectedIndex", place.into());
                },
            );
            format!("selects {place}")
        }
        _ => {
            let (function, arguments) = any_call(random);
            let (ours, theirs) =
                both(ours, theirs, |ours| ours.call(function, &arguments), |theirs| theirs.call(function, &arguments));
            assert_eq!(ours, theirs, "{function}{arguments:?}");
            format!("{function}{arguments:?}")
        }
    }
}

/// Something that the movie calls.
fn any_call(random: &mut Random) -> (&'static str, Vec<Value>) {
    match random.below(9) {
        0..3 => {
            let by = [1, -1, 3][random.below(3) as usize];
            ("modValue", vec![Value::Integer(1 + random.below(7) as i32), Value::Integer(by)])
        }
        3 => ("startEditText", vec![]),
        4 => ("endEditText", vec![NAMES[random.below(6) as usize].into()]),
        5 => ("tryCloseMenu", vec![]),
        6 => ("playSound", vec!["UIMenuOK".into()]),
        7 => ("PlayPerkSound", vec!["UIPerkStrength".into()]),
        _ => ("StopPerkSound", vec![]),
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn both_menus_lead_to_the_same_player() {
    with_world(|_| {
        let mut all = Vec::new();
        for round in 0..30 {
            let random = &mut Random::new(round);
            let given = Player {
                name: NAMES[random.below(6) as usize].to_owned(),
                values: std::array::from_fn(|_| random.below(10) as f32 + 0.75),
            };
            let (mut ours, mut theirs) = open(given);
            let without_keys = || {
                let mut done = take_done();
                // Ours never adds keys itself: `Behavior::keys` does.
                done.deeds.retain(|deed| !deed.starts_with("keys 3"));
                done
            };
            assert_eq!(ours.engine.basics.take_done(), without_keys());
            for number in 0..50 {
                let what = step(&mut ours, &mut theirs, random);
                let where_it_is = format!("round {round}, step {number}: {what}");
                let (done, expected) = (ours.engine.basics.take_done(), take_done());
                assert_eq!(done, expected, "{where_it_is}");
                let theirs_now = player(|player| player.clone());
                assert_eq!(ours.engine.player.name, theirs_now.name, "{where_it_is}");
                assert_eq!(ours.engine.player.values, theirs_now.values, "{where_it_is}");
                all.extend(done.deeds);
                if number % 10 == 9 {
                    let different = differences(&read(&mut ours.movie), &read(&mut theirs.movie));
                    assert!(different.is_empty(), "{where_it_is}: {different:#?}");
                }
            }
            let message = Message { menu: Name::new("SPECIALMenu"), kind: MessageKind::Hide, payload: Payload::None };
            ours.receive(&message);
            // `SPECIALMenu::~SPECIALMenu`
            call!(0x1_40bb_89a0, (Address), theirs.menu);
            assert_eq!(ours.engine.basics.take_done(), without_keys());
        }
        let asked = |question: Question| all.iter().any(|deed| deed.contains(question.text()));
        assert!([Question::NoName, Question::BadName, Question::PointsLeft, Question::Reset].into_iter().all(asked));
        assert!(all.iter().any(|deed| deed.starts_with("keeps")), "somebody got through");
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn special_is_the_same_kind_of_menu() {
    with_world(|_| {
        let (ours, theirs) = open(Player::default());
        assert_eq!(ours.behavior.features - Features::HAS_BUTTONS, theirs.features());
        assert_eq!(ours.behavior.depth, theirs.depth());
    });
}
