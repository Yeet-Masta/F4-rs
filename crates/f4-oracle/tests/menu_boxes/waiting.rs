//! Sitting, waiting, sleeping, and flying.

use std::{cell::RefCell, ffi::c_void};

use f4_core::{name::Name, random::Random};
use f4_ui::{
    Reaction, Value,
    menu::Action,
    menus::{
        generic::vertibird,
        wait::{self, Rest, Seat},
    },
    movie::screen::Fit,
    names::{GameMenu, Named as _},
};
use f4_world::{MessageKind, Payload, ReferenceKey};
use slotmap::SlotMap;

use super::{
    boxes::NOTE,
    engine::Engine,
    pair::{FRAME, Keys, Original, Pair},
    stage::{
        Address, Replacement, any_menu, begin_anew, call, change, facts, heard, is_open, name, name_at, nothing, read,
        say, with_menus, write, zeros,
    },
};

const REST: Original = Original {
    make: 0x1_412b_0ba0,
    destroy: 0x1_412b_0df0,
    receive: Some(0x1_412b_0f40),
    advance: None,
    functions: Some(0x1_412b_1470),
    call: 0x1_412b_14b0,
};
const SIT: Original = Original {
    make: 0x1_412a_fd00,
    destroy: 0x1_412a_fee0,
    receive: Some(0x1_412a_fff0),
    advance: None,
    functions: Some(0x1_412b_0080),
    call: 0x1_412b_00a0,
};
const VERTIBIRD: Original = Original {
    make: 0x1_40be_9500,
    destroy: 0x1_40b3_25a0,
    receive: None,
    advance: None,
    functions: Some(0x1_40be_9740),
    call: 0x1_40be_9660,
};

/// Where the game keeps on what the player sits.
const SEAT: usize = 0x1_45ad_c3b4;
/// The handle for nothing.
const NO_HANDLE: usize = 0x1_438c_ce04;

/// The furniture with a handle, for the game.
#[derive(Clone, Copy, Debug, Default)]
struct Furniture {
    seat: Seat,
    is_furniture: bool,
    can_wait: bool,
    /// Whether it has the first or the second of the two keywords.
    keywords: [bool; 2],
}

thread_local! {
    static FURNITURE: RefCell<Furniture> = RefCell::default();
}

mod instead {
    use super::*;

    fn furniture() -> Furniture {
        FURNITURE.with_borrow(|furniture| *furniture)
    }
    pub extern "win64" fn step(_: Address) {
        say("step");
        change_player();
    }
    /// The player has the seconds that are left.
    pub fn change_player() {
        let seconds = facts(|facts| facts.hours_left) * 3600;
        // What is left of an hour that has begun counts as one.
        write(super::super::stage::the(super::super::stage::global::PLAYER), 0xb6c, seconds.saturating_sub(1000));
    }
    pub extern "win64" fn stop(_: Address) {
        say("stop resting");
    }
    pub extern "win64" fn sleep(_: Address, hours: i32) {
        say(format!("sleep {hours}"));
    }
    pub extern "win64" fn wait(_: Address, hours: i32) {
        say(format!("wait {hours}"));
    }
    pub extern "win64" fn is_valid(handle: Address) -> bool {
        read::<u32>(handle, 0) != read::<u32>(NO_HANDLE, 0)
    }
    pub extern "win64" fn make_layer(_: Address, place: Address, _: Address) {
        write(place, 0, zeros(0x10));
    }
    pub extern "win64" fn forbid() {
        say("block use");
    }
    pub extern "win64" fn tell_hour(_: Address, event: Address) {
        say(format!("hour {}", read::<bool>(event, 0)));
    }
    pub extern "win64" fn now(_: Address, place: Address, size: u32, _: bool) {
        let now = facts(|facts| facts.now.clone());
        assert!(now.len() < size as usize);
        for (index, letter) in now.bytes().chain([0]).enumerate() {
            write(place, index, letter);
        }
    }
    /// `BSPointerHandleManagerInterface::GetSmartPointer`
    pub extern "win64" fn find(_: Address, place: Address) {
        let (reference, form, table) = (zeros(0x200), zeros(0x400), zeros(0x10));
        write(table, 8, has_keyword as extern "win64" fn(Address, Address) -> bool);
        write(form, 0xd8, table);
        write(form, 0x1a, if furniture().is_furniture { 0x2a_u8 } else { 0x24 });
        write(reference, 0xe0, form);
        // The one who asks lets go of it.
        write(reference, 0x28, 5_u32);
        write(place, 0, reference);
    }
    extern "win64" fn has_keyword(_: Address, keyword: Address) -> bool {
        furniture().keywords[usize::from(keyword != FIRST_KEYWORD)]
    }
    const FIRST_KEYWORD: usize = 0x1234;
    /// `BGSDefaultObjectManager::QInstance`
    pub extern "win64" fn default_objects() -> Address {
        let objects = zeros(0x1000);
        write(objects, 0x708, FIRST_KEYWORD);
        objects
    }
    pub extern "win64" fn is_workbench() -> bool {
        furniture().seat.is_workbench
    }
    pub extern "win64" fn can_sit() -> bool {
        furniture().seat.can_sit
    }
    pub extern "win64" fn can_sleep() -> bool {
        furniture().seat.can_sleep
    }
    /// `PlayerCharacter::CanPassTime`, which tells the player why not only if there is no furniture.
    pub extern "win64" fn can_pass_time(_: Address, reference: Address, speaks: bool, is_sitting: bool) -> bool {
        assert_eq!((reference == 0, reference != 0), (speaks, is_sitting));
        if reference == 0 { facts(|facts| facts.can_rest) } else { furniture().can_wait }
    }
    /// `BSUIMessageData::SendUIPtrMessage`
    pub extern "win64" fn send_rest(menu: Address, kind: u32, rest: Address) {
        say(format!("{} {kind}", name_at(menu)));
        SENT.set(Some((read(rest, 0), read(rest, 4))));
    }
    /// `Actor::GetMount`
    pub extern "win64" fn mount(_: Address, place: Address) -> bool {
        let is_mounted = facts(|facts| facts.lands).is_some();
        if is_mounted {
            let mount = zeros(0x100);
            write(mount, 0x28, 5_u32);
            write(place, 0, mount);
        }
        is_mounted
    }
    pub extern "win64" fn land(_: Address) -> bool {
        facts(|facts| facts.lands).unwrap()
    }
}

thread_local! {
    /// The rest that the game asked for: the handle, and whether it is for sleeping.
    static SENT: std::cell::Cell<Option<(u32, bool)>> = const { std::cell::Cell::new(None) };
}

const WORLD: [Replacement; 22] = [
    NOTE,
    (0x1_40ea_1240, instead::step as *const c_void),
    (0x1_40e9_96d0, instead::stop as *const c_void),
    (0x1_40e9_9540, instead::sleep as *const c_void),
    (0x1_40e9_9650, instead::wait as *const c_void),
    // `AIProcess::SetPlayerBed`
    (0x1_40e7_6090, nothing as *const c_void),
    (0x1_4000_aef0, instead::is_valid as *const c_void),
    (0x1_41b2_0a70, instead::make_layer as *const c_void),
    (0x1_41b2_1ea0, instead::forbid as *const c_void),
    // `BSInputEnableLayer::DecRef`
    (0x1_41b2_2460, nothing as *const c_void),
    (0x1_412b_2400, instead::tell_hour as *const c_void),
    (0x1_40d1_dca0, instead::now as *const c_void),
    (0x1_4000_ab60, instead::find as *const c_void),
    (0x1_4006_b2a0, instead::default_objects as *const c_void),
    (0x1_4031_51f0, instead::is_workbench as *const c_void),
    (0x1_4031_50f0, instead::can_sit as *const c_void),
    (0x1_4031_5110, instead::can_sleep as *const c_void),
    (0x1_40e9_c1e0, instead::can_pass_time as *const c_void),
    (0x1_4204_fc80, instead::send_rest as *const c_void),
    (0x1_40e0_f2c0, instead::mount as *const c_void),
    (0x1_40e4_9f10, instead::land as *const c_void),
    // `atexit`
    (0x1_4293_6bcc, nothing as *const c_void),
];

fn any_furniture(random: &mut Random) -> Furniture {
    // Most can be used for waiting.
    let mut rarely = || random.below(8) == 0;
    Furniture {
        seat: Seat { is_workbench: rarely(), can_sit: !rarely(), can_sleep: rarely(), forbids_waiting: false },
        is_furniture: !rarely(),
        can_wait: !rarely(),
        keywords: [rarely(), rarely()],
    }
}

fn place(furniture: Furniture, engine: &mut Engine) {
    FURNITURE.set(furniture);
    let seat = Seat { forbids_waiting: furniture.keywords.contains(&true), ..furniture.seat };
    engine.furniture = (furniture.is_furniture.then_some(seat), furniture.can_wait);
}

/// Lets the game find the things by their handles.
fn give_handles() {
    /// The game's list of all references with handles, whose items are 16 bytes long.
    const HANDLES: usize = 0x1_438c_d030;
    const IS_USED: u32 = 1 << 26;
    for (handle, _) in things() {
        let reference = zeros(0x100);
        write(reference, 0x28, handle << 11);
        write(HANDLES, handle as usize * 16, IS_USED);
        write(HANDLES, handle as usize * 16 + 8, reference + 0x20);
    }
}

/// Two things, each with the game's handle for it.
fn things() -> [(u32, ReferenceKey); 2] {
    let mut keys = SlotMap::<ReferenceKey, ()>::with_key();
    [(0x100, keys.insert(())), (0x200, keys.insert(()))]
}

fn handle_of(key: Option<ReferenceKey>) -> u32 {
    key.map_or(read(NO_HANDLE, 0), |key| things().into_iter().find(|(_, other)| *other == key).unwrap().0)
}

const WHEN: [&str; 3] = ["Friday, 12.10.2287, 9:07 PM", "", "Montag"];

#[test]
#[ignore = "needs the game's executable and files"]
fn nights_and_waits_go_by_the_same() {
    let mut counts = std::collections::BTreeMap::<&str, u32>::new();
    with_menus(&WORLD, || {
        give_handles();
        for round in 0..60 {
            begin_anew();
            let random = &mut Random::new(round + 1);
            change(|facts| {
                facts.now = WHEN[random.below(3) as usize].to_owned();
                facts.uses_gamepad = random.below(2) == 0;
            });
            write(SEAT, 0, read::<u32>(NO_HANDLE, 0));
            let thing = things()[random.below(2) as usize];
            let rest = Rest { furniture: (random.below(4) > 0).then_some(thing.1), is_sleep: random.below(2) == 0 };
            // The message has the address of the rest.
            let (data, about) = (zeros(0x30), zeros(8));
            write(about, 0, handle_of(rest.furniture));
            write(about, 4, rest.is_sleep);
            write(data, 0x28, about);
            let mut engine = Engine::default();
            place(any_furniture(random), &mut engine);
            let mut pair = Pair::new(("SleepWaitMenu", Fit::ShowAll), REST, wait::kind(), engine, data);
            let message = pair.engine.rests.wrap(GameMenu::SleepWait.name(), MessageKind::Show, rest);
            assert_eq!(pair.open(data, message.payload), Reaction::Handled);
            let mut is_over = false;
            for _ in 0..50 {
                let name = match random.below(10) {
                    0 => {
                        pair.call("Accept", &[]);
                        "accept"
                    }
                    1 if random.below(3) == 0 => {
                        pair.call("Cancel", &[]);
                        "cancel"
                    }
                    2 => {
                        pair.set("hours", Value::Integer(random.below(24) as i32 + 1));
                        "hours"
                    }
                    3 => {
                        let keys = ["Accept", "Activate", "Cancel", "XButton"];
                        let action = Action {
                            name: Name::new(keys[random.below(4) as usize]),
                            value: 0.0,
                            held: 0.1,
                            is_forbidden: false,
                        };
                        pair.press(Keys::Released(0x1_412b_1380), &action);
                        "key"
                    }
                    4 => {
                        let is_halted = random.below(3) == 0;
                        write(pair.theirs.menu, 0x106, is_halted);
                        pair.engine.is_halted = is_halted;
                        "halt"
                    }
                    5 => {
                        change(|facts| facts.now = WHEN[random.below(3) as usize].to_owned());
                        "later"
                    }
                    6 if random.below(3) == 0 => {
                        pair.advance(FRAME);
                        "below others"
                    }
                    _ => "time",
                };
                *counts.entry(name).or_default() += 1;
                let hours = pair.value("hours").integer();
                change(|facts| facts.hours_left = (hours - random.below(2) as i32).max(0) as u32);
                pair.frame([FRAME, 0.5, 1.0][random.below(3) as usize]);
                is_over |= facts(|facts| facts.hours_left) == 0;
            }
            *counts.entry("nights that end").or_default() += u32::from(is_over);
            pair.close(0, Payload::None);
        }
    });
    println!("{counts:?}");
    assert!(counts.len() == 9 && counts.values().all(|count| *count >= 20));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn sitting_offers_to_wait_at_the_same_places() {
    let offers = std::cell::Cell::new([0_u32; 3]);
    with_menus(&WORLD, || {
        begin_anew();
        write(SEAT, 0, read::<u32>(NO_HANDLE, 0));
        let mut engine = Engine::default();
        for round in 0..5000 {
            let random = &mut Random::new(round + 1);
            place(any_furniture(random), &mut engine);
            let furniture = match random.below(5) {
                0 => None,
                other => Some(things()[other as usize % 2].1),
            };
            if random.below(4) == 0 {
                call!(0x1_412b_02c0, fn() -> u32,);
                let theirs = heard();
                wait::stand_up(&mut engine);
                assert_eq!(heard(), theirs, "{round}: standing up");
            } else {
                let handle = Box::leak(Box::new(handle_of(furniture)));
                call!(0x1_412b_0130, fn(&u32), handle);
                let theirs = heard();
                wait::sit_down(furniture, &mut engine);
                assert_eq!(heard(), theirs, "{round}: sitting down");
                let mut now = offers.get();
                now[theirs.first().map_or(0, |sent| if sent.ends_with('1') { 1 } else { 2 })] += 1;
                offers.set(now);
            }
            assert_eq!(handle_of(engine.seat), read::<u32>(SEAT, 0), "{round}");

            // The menu for a rest opens and closes.
            let rest = Rest { furniture, is_sleep: random.below(2) == 0 };
            change(|facts| {
                facts.can_rest = random.below(3) > 0;
                facts.open = ["SleepWaitMenu", "WorkshopMenu"]
                    .iter()
                    .filter(|_| random.below(3) == 0)
                    .map(|menu| (*menu).to_owned())
                    .collect();
            });
            let handle = Box::leak(Box::new(handle_of(furniture)));
            SENT.set(None);
            call!(0x1_412b_1510, fn(&u32, bool), handle, rest.is_sleep);
            let theirs = heard();
            wait::toggle(rest, |menu| is_open(menu.text()), &mut engine);
            assert_eq!(heard(), theirs, "{round}: opening");
            let sent = engine.messages.pop().and_then(|message| engine.rests.take(&message.payload));
            let sent = sent.map(|rest| (handle_of(rest.furniture), rest.is_sleep));
            assert_eq!(sent, SENT.get(), "{round}");
        }
    });
    assert!(offers.get().iter().all(|count| *count > 200), "{offers:?}");
}

/// Tells the game's `SitWaitMenu` that other menus are open now, and that it is on top or below others as before.
fn tell_change(menu: Address) {
    const IS_ON_TOP: usize = 0x60;
    call!(0x1_412a_ff90, fn(Address, Address, bool), menu, name("SitWaitMenu"), read(menu, IS_ON_TOP));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_offer_to_wait_gives_way_to_the_same_menus() {
    const OPENS: usize = 0x1c6;
    const CLOSES: usize = 0x1c7;
    let waits = std::cell::Cell::new(0);
    with_menus(&WORLD, || {
        for round in 0..60 {
            begin_anew();
            let random = &mut Random::new(round + 1);
            let thing = things()[0];
            let engine = Engine { seat: Some(thing.1), ..Engine::default() };
            write(SEAT, 0, thing.0);
            let pipboy = super::stage::the(super::stage::global::PIPBOY);
            let mut pair = Pair::new(("SitWaitMenu", Fit::Stretch), SIT, wait::sit_kind(), engine, 0);
            assert_eq!(pair.open(0, Payload::None), Reaction::Handled);
            for _ in 0..25 {
                match random.below(4) {
                    0 | 1 => {
                        let menu = any_menu(random).to_owned();
                        change(|facts| match random.below(4) {
                            0 => facts.opening.push(menu),
                            1 => facts.open.push(menu),
                            _ => (facts.open, facts.opening) = Default::default(),
                        });
                        pair.theirs.run(tell_change);
                    }
                    2 => {
                        let is_busy = random.below(3) == 0;
                        write(pipboy, [OPENS, CLOSES][random.below(2) as usize], is_busy);
                        pair.engine.is_pipboy_opening = read(pipboy, OPENS);
                        pair.engine.is_pipboy_closing = read(pipboy, CLOSES);
                        // The game looks when the menus change, and ours in each frame.
                        pair.theirs.run(tell_change);
                    }
                    _ => {
                        change(|facts| facts.can_rest = random.below(3) > 0);
                        pair.call("StartWaiting", &[]);
                        waits.set(waits.get() + 1);
                    }
                }
                // Theirs has changed its keys already.
                pair.advance(FRAME);
            }
            write(pipboy, OPENS, [false; 2]);
            pair.close(0, Payload::None);
        }
    });
    assert!(waits.get() > 50);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn vertibirds_land_when_they_can() {
    with_menus(&WORLD, || {
        for lands in [None, Some(true), Some(false), Some(true)] {
            begin_anew();
            let mut engine = Engine::default();
            for is_open_already in [false, true] {
                change(|facts| {
                    facts.open = if is_open_already { vec!["VertibirdMenu".to_owned()] } else { Vec::new() };
                });
                call!(0x1_40be_9760, fn(),);
                call!(0x1_40be_97b0, fn(),);
                let theirs = heard();
                vertibird::take_off(|menu| is_open(menu.text()), &mut engine);
                vertibird::arrive(&mut engine);
                assert_eq!(heard(), theirs);
            }
            let mut pair = Pair::new(("VertibirdMenu", Fit::Stretch), VERTIBIRD, vertibird::kind(), engine, 0);
            pair.open(0, Payload::None);
            change(|facts| facts.lands = lands);
            for _ in 0..3 {
                pair.advance(FRAME);
                pair.call("Land", &[]);
            }
            pair.close(0, Payload::None);
        }
    });
}
