//! What others tell the HUD, and how it opens and closes.

use std::{
    ffi::{c_char, c_void},
    sync::Mutex,
};

use f4_core::name::Name;
use f4_forms::FormId;
use f4_oracle::game::{Game, game};
use f4_platform::input::layers::{Actions, Change, Sender};
use f4_ui::{
    Calls, Features, Reaction, Value,
    hud::{
        self, Place,
        message::{MeterKind, Order, for_beginning, for_change, set_mode},
        modes::Mode,
        power_armor,
    },
    menu::{Behavior, Depth, Surface},
    names::{GameMenu, Named},
};
use f4_world::{Message, MessageKind, Payload};

use super::{
    movie::{Empty, Engine, Ours},
    player::Replaced,
    world::{Address, Given, World, call, get, lock, memory, name, set, stand_ins, text, text_at},
};

/// A message to the HUD as the game makes it: its name, its flag, its text and its number.
type Sent = (String, bool, String, u32);

static SENT: Mutex<Vec<Sent>> = Mutex::new(Vec::new());

/// `GenerateHUDMessage` with a number.
///
/// # Safety
///
/// Only for the game, as for the next one.
unsafe extern "win64" fn send_number(kind: *const usize, flag: bool, text_of: *const c_char, number: u32) {
    // SAFETY: the game gives a name.
    let kind = text(unsafe { *kind });
    lock(&SENT).push((kind, flag, text_at(text_of), number));
}

/// `GenerateHUDMessage` with a name.
///
/// # Safety
///
/// As above.
unsafe extern "win64" fn send_name(kind: *const usize, flag: bool, name: *const usize) {
    // SAFETY: as above.
    let (kind, name) = unsafe { (text(*kind), text(*name)) };
    lock(&SENT).push((kind, flag, name, 0));
}

/// An order of ours in the form of the game.
fn sent(order: &Order) -> Sent {
    let message = Message::from(order.clone());
    assert_eq!((&*message.menu, message.kind), ("HUDMenu", MessageKind::Update));
    assert_eq!(message.payload, Payload::Hud(order.clone()));
    let (kind, flag, text, number) = match order {
        Order::SetMode { mode, is_on } => ("HDT_SET_MODE", *is_on, mode.to_string(), 0),
        Order::KeepMeter { meter, is_kept } => {
            let number = MeterKind::ALL.iter().position(|other| other == meter).unwrap();
            ("HDT_SET_FORCE_SHOW_METER", *is_kept, String::new(), number as u32)
        }
        Order::FlashMeter(value) => ("HDT_FLASH_METER", true, String::new(), value.0),
        Order::RefreshMeters => ("HDT_REFRESH_METERS", false, String::new(), 0),
        Order::ShowHit => ("HDT_SHOW_HIT_MARKER", false, String::new(), 0),
        Order::ShowLocation(text) => ("HDT_SHOW_LOCATION", true, text.to_string(), 0),
    };
    (kind.to_owned(), flag, text, number)
}

/// Runs something that sends messages, and compares them with these orders.
fn compare(send: impl FnOnce(), orders: &[Order]) {
    send();
    assert_eq!(std::mem::take(&mut *lock(&SENT)), orders.iter().map(sent).collect::<Vec<_>>());
}

#[test]
#[ignore = "needs the game's executable"]
fn others_send_the_same_orders() {
    let mut game = game();
    let _stand_ins = stand_ins(&mut game);
    let world = World::new(Given::default());
    // SAFETY: the signatures of the functions.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [(0x1_40ae_2da0, send_number as *const c_void), (0x1_40ae_2ed0, send_name as *const _)],
        )
    };
    lock(&SENT).clear();
    for mode in Mode::ALL.iter().copied() {
        let theirs = name(mode.text());
        // No message comes for the mode that is none.
        let set = |is_on| [set_mode(mode, is_on)];
        let expected = |is_on| if mode == Mode::Invalid { Vec::new() } else { set(is_on).to_vec() };
        compare(|| call!(0x1_40ae_1ff0, (*const usize), &theirs), &expected(true));
        compare(|| call!(0x1_40ae_2030, (*const usize), &theirs), &expected(false));
        for is_on in [true, false] {
            compare(|| call!(0x1_40ae_2070, (*const usize, bool), &theirs, is_on), &expected(is_on));
        }
    }
    for is_on in [true, false] {
        let set = |mode| [set_mode(mode, is_on)];
        compare(|| call!(0x1_40ae_2180, (bool), is_on), &set(Mode::AutoVanity));
        compare(|| call!(0x1_40ae_2690, (bool), is_on), &set(Mode::PowerArmor));
        compare(|| call!(0x1_40ae_2570, (bool), is_on), &set(Mode::InsideMemory));
        assert_eq!(get::<u8>(world.player, 0xdfc) & 1 != 0, is_on);
        for (number, meter) in MeterKind::ALL.iter().enumerate() {
            let order = Order::KeepMeter { meter: *meter, is_kept: is_on };
            compare(|| call!(0x1_40ae_2a60, (u32, bool), number as u32, is_on), &[order]);
        }
    }
    for number in 0..5 {
        compare(|| call!(0x1_40ae_25d0, (u32), number), &for_beginning(number));
        assert_eq!(get::<u32>(world.player, 0xdf8), number);
    }
    let value = memory(0x20);
    set(value, 0x14, 0x2d5_u32);
    compare(|| call!(0x1_40ae_21d0, (Address), value), &[Order::FlashMeter(FormId(0x2d5))]);
    compare(|| call!(0x1_40ae_2a20, (),), &[Order::RefreshMeters]);
    compare(|| call!(0x1_40ae_2a40, (),), &[Order::ShowHit]);
    let place = c"Diamond City";
    compare(|| call!(0x1_40ae_2ac0, (*const c_char), place.as_ptr()), &[Order::ShowLocation("Diamond City".into())]);
}

/// The sneaking player's meter: the kind of the message, its flag, its text and its number.
static STEALTH: Mutex<Option<(String, bool, String, f32)>> = Mutex::new(None);

/// `GenerateHUDMessage` with a number that need not be whole.
///
/// # Safety
///
/// As for the others.
unsafe extern "win64" fn send_stealth(kind: *const usize, flag: bool, text_of: *const c_char, number: f32) {
    // SAFETY: as above.
    let kind = text(unsafe { *kind });
    *lock(&STEALTH) = Some((kind, flag, text_at(text_of), number));
}

/// `UIMessageQueue::AddMessage`
///
/// # Safety
///
/// As above.
unsafe extern "win64" fn add_message(_: Address, menu: *const usize, kind: u32) {
    // SAFETY: as above.
    lock(&SENT).push((text(unsafe { *menu }), false, String::new(), kind));
}

#[test]
#[ignore = "needs the game's executable"]
fn stealth_and_the_hud_itself_are_told_the_same() {
    let mut game = game();
    // SAFETY: the signatures of the functions.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                (0x1_40ae_2da0, send_number as *const c_void),
                (0x1_40ae_2fe0, send_stealth as *const _),
                (0x1_4204_cb90, add_message as *const _),
            ],
        )
    };
    lock(&SENT).clear();
    call!(0x1_40ae_2a80, (*const c_char, f32, bool), c"HIDDEN".as_ptr(), 37.5, true);
    let stealth = ("HDT_SHOW_STEALTH_METER".to_owned(), true, "HIDDEN".to_owned(), 37.5);
    assert_eq!(lock(&STEALTH).take(), Some(stealth));
    call!(0x1_40ae_2aa0, (),);
    assert_eq!(lock(&SENT).drain(..).next(), Some(("HDT_HIDE_STEALTH_METER".to_owned(), false, String::new(), 0)));

    // `ShowHUD` and `CloseHUD`, with the game's numbers for these kinds.
    call!(0x1_40ae_1f10, (),);
    call!(0x1_40ae_1f80, (),);
    let sent = [1, 3].map(|kind| (GameMenu::Hud.text().to_owned(), false, String::new(), kind));
    assert_eq!(*lock(&SENT), sent);
    lock(&SENT).clear();
}

#[test]
#[ignore = "needs the game's executable"]
fn whoever_cannot_walk_sees_less() {
    /// The bit for walking, and one for something else.
    const ACTIONS: [(i32, Actions); 2] = [(1, Actions::MOVEMENT), (2, Actions::LOOKING)];

    let mut game = game();
    let _stand_ins = stand_ins(&mut game);
    let _world = World::new(Given::default());
    // SAFETY: the signature of the function.
    let _replaced = unsafe { Replaced::new(&mut game, [(0x1_40ae_2ed0, send_name as *const c_void)]) };
    lock(&SENT).clear();
    let allowed =
        |bits: i32| ACTIONS.iter().filter(|(bit, _)| bits & bit != 0).map(|(_, action)| *action).collect::<Actions>();
    for (number, sender) in [Sender::Nobody, Sender::Gameplay, Sender::Menu, Sender::Script].into_iter().enumerate() {
        for (now, before) in (0..4).flat_map(|now| (0..4).map(move |before| (now, before))) {
            let event = [now, before, number as i32];
            let ours = for_change(&Change::Actions { before: allowed(before), now: allowed(now), sender });
            let menu = empty_menu().wrapping_byte_add(0xe0);
            let tell = || _ = call!(0x1_4127_9980, (Address, *const [i32; 3]) -> u32, menu, &event);
            compare(tell, ours.as_slice());
        }
    }
}

/// How often the modes of the game's HUD changed, as what it does then is another test.
static CHANGES: Mutex<u32> = Mutex::new(0);

extern "win64" fn count_change(_: Address) {
    *lock(&CHANGES) += 1;
}

/// A `HUDMenu` without parts.
pub fn empty_menu() -> Address {
    let menu = memory(0x220);
    set(menu, 0xf0, 0x8000_0000_u32);
    menu
}

/// The modes of a `HUDMenu`.
pub fn modes(menu: Address) -> Vec<Mode> {
    let (names, count) = (get::<Address>(menu, 0x200), get::<u32>(menu, 0x210));
    let name = |index| Name::new(&text(get(names, index as usize * 8)));
    (0..count).map(|index| Mode::find(name(index)).expect("a mode that we know")).collect()
}

/// Gives a message to a `HUDMenu`, with data if there is any. The number of its answer is that of ours.
pub fn give(menu: Address, kind: u32, data: Option<Address>) -> Reaction {
    extern "win64" fn data_of(message: Address) -> Address {
        get(message, 0x18)
    }

    let (message, table) = (memory(0x20), memory(0x20));
    set(table, 0x10, data_of as *const c_void);
    set(message, 0, table);
    set(message, 0x8, name("HUDMenu"));
    set(message, 0x10, kind);
    set(message, 0x18, data.unwrap_or(std::ptr::null_mut()));
    match call!(0x1_4127_8e40, (Address, Address) -> u32, menu, message) {
        0 => Reaction::Handled,
        1 => Reaction::Refused,
        2 => Reaction::PassOn,
        other => panic!("the unknown answer {other}"),
    }
}

/// The `HUDData` for an order.
pub fn data_of(order: &Order) -> Address {
    /// `HUD_DATA`
    const CLASS: u32 = 1;
    let (kind, flag, text, number) = sent(order);
    let data = memory(0x50);
    set(data, 0x18, name(&kind));
    set(data, 0x20, CLASS);
    set(data, 0x28, super::world::exact_name(&text));
    set(data, 0x30, name(&text));
    set(data, 0x3c, flag);
    set(data, 0x40, number);
    data
}

#[test]
#[ignore = "needs the game's executable"]
fn the_modes_are_in_the_same_order() {
    let mut game = game();
    let _stand_ins = stand_ins(&mut game);
    let _world = World::new(Given::default());
    // SAFETY: the signature of `HUDMenu::OnHUDModeChanged`.
    let _replaced = unsafe { Replaced::new(&mut game, [(0x1_4127_9770, count_change as *const c_void)]) };
    let mut random = f4_core::random::Random::new(7);
    for _ in 0..200 {
        let (menu, mut movie) = (empty_menu(), Empty);
        let mut ours = Ours::new(Vec::new(), Engine::default());
        ours.receive(&mut movie, MessageKind::Show);
        for _ in 0..30 {
            // A few modes, so that one comes again.
            let mode = Mode::ALL[random.below(6) as usize];
            let order = set_mode(mode, random.below(3) > 0);
            let (told, counted) = (ours.engine.modes_told(), *lock(&CHANGES));
            let theirs = give(menu, 0, Some(data_of(&order)));
            assert_eq!(ours.take(&mut movie, &order.clone().into()), theirs);
            assert_eq!(ours.engine.modes(), modes(menu), "{order:?}");
            assert_eq!(ours.engine.modes_told() - told, u64::from(*lock(&CHANGES) - counted));
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_hud_opens_and_closes_the_same() {
    const SHOW: (u32, MessageKind) = (1, MessageKind::Show);
    const AGAIN: (u32, MessageKind) = (2, MessageKind::ShowAgain);
    const HIDE: (u32, MessageKind) = (3, MessageKind::Hide);

    let mut game = game();
    let _stand_ins = stand_ins(&mut game);
    let _world = World::new(Given::default());
    // After the last one of each row, the game lets the menu go.
    for messages in [vec![SHOW, AGAIN, SHOW, HIDE, HIDE], vec![SHOW, HIDE, SHOW], vec![AGAIN, HIDE, AGAIN], vec![HIDE]]
    {
        let (menu, mut movie) = (empty_menu(), Empty);
        let mut ours = Ours::new(Vec::new(), Engine::default());
        for (number, kind) in &messages {
            let theirs = give(menu, *number, None);
            assert_eq!(ours.receive(&mut movie, *kind), theirs, "{kind:?} of {messages:?}");
        }
        // The destructor of the game opens a new one in this case.
        let opens_again = get::<u32>(menu, 0x218) == 3;
        let again = Message { menu: Name::new("HUDMenu"), kind: MessageKind::Show, payload: Payload::None };
        assert_eq!(ours.engine.messages, if opens_again { vec![again] } else { Vec::new() });
    }
}

/// Where the game puts its parts, in the order in which it makes them.
static PLACES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Any `HUDMenu::AddHUDObject`.
///
/// # Safety
///
/// Only for the game.
unsafe extern "win64" fn add_part(_: Address, place: *const c_char) {
    lock(&PLACES).push(text_at(place));
}

/// `BSScaleformManager::LoadMovie`, which says that there is a movie.
///
/// # Safety
///
/// Only for the game.
unsafe extern "win64" fn load_movie(
    _: Address,
    _: Address,
    _: Address,
    file: *const c_char,
    root: *const c_char,
) -> bool {
    lock(&PLACES).extend([file, root].map(text_at));
    true
}

extern "win64" fn nothing() {}

/// All `HUDMenu::AddHUDObject`, which the linker put one after the other.
const ADDERS: [usize; 30] = [
    0x1_4127_e120,
    0x1_4127_e2a0,
    0x1_4127_e420,
    0x1_4127_e580,
    0x1_4127_e6e0,
    0x1_4127_e840,
    0x1_4127_e9a0,
    0x1_4127_eb00,
    0x1_4127_ec60,
    0x1_4127_edc0,
    0x1_4127_ef20,
    0x1_4127_f080,
    0x1_4127_f1e0,
    0x1_4127_f340,
    0x1_4127_f4a0,
    0x1_4127_f620,
    0x1_4127_f780,
    0x1_4127_f910,
    0x1_4127_fa70,
    0x1_4127_fbd0,
    0x1_4127_fd30,
    0x1_4127_fe90,
    0x1_4127_fff0,
    0x1_4128_0150,
    0x1_4128_02b0,
    0x1_4128_0410,
    0x1_4128_0570,
    0x1_4128_06d0,
    0x1_4128_0850,
    0x1_4128_09b0,
];

/// Gives a menu something to hold the root of its movie, `make_unique_ptr`.
///
/// # Safety
///
/// Only for the game.
unsafe extern "win64" fn hold(place: *mut Address, _: Address) {
    // SAFETY: the game gives the place.
    unsafe { place.write(memory(0xb0)) };
}

/// `PowerArmorHUDCompass::PowerArmorHUDCompass`
///
/// # Safety
///
/// Only for the game.
unsafe extern "win64" fn make_compass(compass: Address, _: Address, place: *const c_char) -> Address {
    lock(&PLACES).push(text_at(place));
    compass
}

/// Compares how a menu behaves. The game has bits for saving, for leaving the mouse to others, and for being drawn on a
/// model. What the last one is for was not looked at.
fn compare_behavior(ours: &Behavior, menu: Address) {
    const FLAGS: u32 = 0x800 | 0x4000 | 0x8000 | 0x80_0000;
    assert_eq!(get::<u32>(menu, 0x58) & FLAGS, FLAGS);
    assert_eq!(ours.features, Features::ALLOWS_SAVING | Features::LEAVES_CURSOR);
    assert_eq!((get::<u8>(menu, 0x64), ours.depth), (5, Depth::Hud));
    assert_eq!(ours.surface, Surface::Model(Name::new(&text(get(menu, 0x48)))));
}

#[test]
#[ignore = "needs the game's executable"]
fn the_menus_have_the_same_parts() {
    let mut game: std::sync::MutexGuard<'_, Game> = game();
    let _stand_ins = stand_ins(&mut game);
    let mut world = World::new(Given::default());
    // The `HUDScreenModel`, which has the name of the model, and a `PowerArmorGeometry` that is there already.
    let model = memory(0x40);
    set(model, 0x10, name("HUDScreenModel"));
    world.set_global(0x1_45a6_0168, model as u64);
    world.set_global(0x1_45a6_01b0, memory(0x180) as u64);
    // All menus take their first model from the `FlatScreenModel`.
    world.set_global(0x1_45a6_00f0, memory(0x1000) as u64);
    // SAFETY: the signatures, as far as arguments are looked at. `IOManager::Pause` and `Resume`,
    // `RegisterForUserEventEnabled` and `InitializeHUD` do nothing, and nobody listens to events for these two menus.
    let _replaced = unsafe {
        (
            Replaced::new(&mut game, ADDERS.map(|address| (address, add_part as *const c_void))),
            Replaced::new(
                &mut game,
                [
                    (0x1_4211_0ad0, load_movie as *const c_void),
                    (0x1_40b0_6da0, hold as *const _),
                    (0x1_40a1_cc50, make_compass as *const _),
                    (0x1_41ca_40a0, nothing as *const _),
                    (0x1_41ca_4100, nothing as *const _),
                    (0x1_41b2_0890, nothing as *const _),
                    (0x1_4127_9470, nothing as *const _),
                    (0x1_40a2_ac40, nothing as *const _),
                    (0x1_4128_7f90, nothing as *const _),
                ],
            ),
        )
    };
    lock(&PLACES).clear();
    let menu = memory(0x220);
    call!(0x1_4127_8970, (Address, Address) -> Address, menu, memory(0x20));
    let ours = hud::kind::<Engine>([]);
    let expected = [&*ours.movie, &*ours.root].into_iter().chain(Place::ALL.iter().map(|place| place.text()));
    assert_eq!(std::mem::take(&mut *lock(&PLACES)), expected.collect::<Vec<_>>());
    compare_behavior(&ours.behavior, menu);

    let menu = memory(0xf0);
    call!(0x1_4127_99d0, (Address, Address) -> Address, menu, memory(0x20));
    let ours = power_armor::kind::<Engine>(|_, _| panic!("nobody opens it"));
    assert_eq!(std::mem::take(&mut *lock(&PLACES)), [&*ours.movie, &*ours.root, "CompassWidget_mc"]);
    compare_behavior(&ours.behavior, menu);
}

#[test]
fn the_movie_asks_for_buttons_and_sounds() {
    let (mut ours, mut movie) = (Ours::new(Vec::new(), Engine::default()), Empty);
    let mut call = |function: &str, arguments: &[Value]| ours.call(&mut movie, function, arguments);
    assert_eq!(call("GetButtonFromUserEvent", &["Activate".into()]), Value::from("[Activate]"));
    assert_eq!(call("GetButtonFromUserEvent", &[]), Value::Undefined);
    assert_eq!(call("PlaySound", &["UIMenuOK".into()]), Value::Undefined);
    // Only a text names a sound.
    assert_eq!(call("PlaySound", &[7.into()]), Value::Undefined);
    assert_eq!(ours.engine.take_sounds(), ["UIMenuOK"]);
}
