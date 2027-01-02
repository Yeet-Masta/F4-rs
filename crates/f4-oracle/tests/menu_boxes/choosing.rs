//! Four actions around something that one looks at.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_core::random::Random;
use f4_ui::{
    Reaction, Value,
    menus::prompt::choices::{
        self, Choice, Commands, Companion, CompanionHost, Refusals, Rollover, Situation, Slot, choose,
    },
    movie::{Input, screen::Fit},
};
use f4_world::{MessageKind, Payload};

use super::{
    boxes::NOTE,
    engine::Engine,
    pair::{FRAME, Original, Pair},
    stage::{
        self, Address, Replacement, begin_anew, call, change, global, heard, is_open, name, nothing, read, same, say,
        text, text_at, the, with_menus, write, zeros,
    },
    videos::{pop_keys, push_keys},
};

const CHOICES: Original = Original {
    make: 0x1_40b7_b820,
    destroy: 0x1_40b7_b950,
    receive: Some(0x1_40b7_b9c0),
    advance: None,
    functions: Some(0x1_40b7_ba10),
    call: 0x1_40b7_ba50,
};

/// `MultiActivateManager`, and what belongs to it.
const MANAGER: usize = 0x1_45a6_5b00;
const USERS: usize = 0x20;
const BUTTONS: usize = 0x38;
const ROLLOVER: usize = 0xd0;
const HAS_ROLLOVER: usize = 0xd4;

/// Settings with `Dialogue` in their name, and the size of the screen.
const HAS_CURSOR: usize = 0x1_4380_5f68;
const EDGE: usize = 0x1_4380_5f20;
const BOTTOM_EDGE: usize = 0x1_4380_5f38;
const SPEED: usize = 0x1_4380_5f50;
const SCREEN: usize = 0x1_4654_1f70;

/// What is in a slot for each of the two who offer something.
type Offers = [[Option<(&'static str, bool)>; 4]; 2];

thread_local! {
    static OFFERS: Cell<Offers> = const { Cell::new([[None; 4]; 2]) };
    static COMPANION: RefCell<(Companion, &'static str, Talk)> = RefCell::default();
}

/// What matters when the player has chosen.
#[derive(Clone, Copy, Debug, Default)]
struct Talk {
    has_order: bool,
    is_talking: bool,
    greets: bool,
}

mod instead {
    use super::*;

    pub extern "win64" fn turn(_: Address, right: f32, up: f32) {
        say(format!("camera {right} {up}"));
    }

    // An `IMultiActivateUser`, with its number.
    pub extern "win64" fn look(_: Address, _: Address) {}
    pub extern "win64" fn offer(user: Address, slot: u32, info: Address) {
        let number: u32 = read(user, 0x10);
        if let Some((content, is_enabled)) = OFFERS.get()[number as usize][slot as usize] {
            call!(0x1_4004_4040, fn(Address, Address, usize) -> bool, info, text(content), 0);
            write(info, 0x10, user);
            write(info, 0x1c, is_enabled);
            write(user, 8, read::<u32>(user, 8) + 1);
        }
    }
    pub extern "win64" fn chosen(user: Address, slot: u32) {
        say(format!("choose {} {slot}", read::<u32>(user, 0x10)));
    }

    fn companion() -> Companion {
        COMPANION.with_borrow(|(companion, ..)| *companion)
    }
    fn talk() -> Talk {
        COMPANION.with_borrow(|(_, _, talk)| *talk)
    }
    /// `BSPointerHandleManagerInterface::GetSmartPointer`, and who the player gives orders.
    pub extern "win64" fn find(handle: Address, place: Address) {
        let actor = if read::<u32>(handle, 0) == 0 { 0 } else { the_actor() };
        write(place, 0, actor);
    }
    pub extern "win64" fn commanded(_: Address) -> Address {
        the_actor()
    }
    fn the_actor() -> Address {
        let actor = zeros(0x400);
        write(actor, 0, zeros(0x300));
        write(read(actor, 0), 0x270, is_talking as extern "win64" fn(Address) -> bool);
        write(actor, 0x1a, 0x41_u8);
        write(actor, 0x28, 0x100_u32);
        write(actor, 0x50, zeros(0x10));
        write(read(actor, 0x50), 8, has_keyword as extern "win64" fn(Address, Address) -> bool);
        let life: u32 = if companion().is_down { 7 } else { 1 };
        write(actor, 0x130, life << 17);
        write(actor, 0x2d0, u32::from(companion().takes_orders) << 26);
        write(actor, 0x300, zeros(0x10));
        // The game compares who takes orders with the companion, so there is only one.
        ACTOR.with(|place| {
            let same = place.get();
            if same == 0 {
                place.set(actor);
                return actor;
            }
            for offset in [0x28, 0x130, 0x2d0] {
                write(same, offset, read::<u32>(actor, offset));
            }
            same
        })
    }
    thread_local! {
        static ACTOR: Cell<Address> = const { Cell::new(0) };
    }
    extern "win64" fn is_talking(_: Address) -> bool {
        talk().is_talking
    }
    extern "win64" fn has_keyword(_: Address, keyword: Address) -> bool {
        let refuses = companion().refuses;
        [refuses.all, refuses.orders, refuses.trade, refuses.talk][keyword - 1]
    }
    pub extern "win64" fn is_near(_: Address, _: Address) -> bool {
        companion().is_near
    }
    /// `ViewCaster::QActivatePickRef`, which gives a handle.
    pub extern "win64" fn target(_: Address, place: Address) -> Address {
        write(place, 0, if companion().is_looked_at { HANDLE } else { HANDLE + 1 });
        place
    }
    pub extern "win64" fn remember(place: Address, is_offered: Address) {
        write(place, 8, read::<bool>(is_offered, 0));
    }
    pub extern "win64" fn order(_: u32, _: Address) -> Address {
        text(COMPANION.with_borrow(|(_, order, _)| *order))
    }
    pub extern "win64" fn command(_: Address, actor: Address) {
        assert_eq!(actor, 0);
        say("nobody is commanded");
    }
    pub extern "win64" fn end_state(_: Address, is_on: bool, other: bool) {
        assert!(!is_on && !other);
        say("command ends");
    }
    pub extern "win64" fn use_target(_: Address) {
        say("use");
    }
    pub extern "win64" fn greet(_: Address, _: Address, kind: u32, subtype: u32) -> bool {
        say(format!("greet {kind} {subtype}"));
        talk().greets
    }
    pub extern "win64" fn say_it(_: Address, _: Address, kind: u32, subtype: u32) {
        say(format!("say {kind} {subtype}"));
    }
    pub extern "win64" fn has_order(_: Address) -> usize {
        talk().has_order.into()
    }
    pub extern "win64" fn trade(_: Address, mode: u32, _: bool) {
        assert_eq!(mode, 3);
        say("trade");
    }
}

const CHOOSING: [Replacement; 21] = [
    NOTE,
    (0x1_41b2_85a0, push_keys as *const c_void),
    (0x1_41b2_8690, pop_keys as *const c_void),
    (0x1_40f4_37d0, instead::turn as *const c_void),
    // `BSTValueEventSource<MultiActivateUseRolloverEvent>::BroadcastEvent`
    (0x1_40b7_d3e0, nothing as *const c_void),
    (0x1_4000_ab60, instead::find as *const c_void),
    // `GetAsActor`
    (0x1_4015_4ea0, same as *const c_void),
    (0x1_40eb_5ce0, instead::commanded as *const c_void),
    (0x1_40eb_7140, instead::is_near as *const c_void),
    (0x1_409d_ddf0, instead::target as *const c_void),
    // `ExtraDataList::GetInstanceData`
    (0x1_4008_a430, nothing as *const c_void),
    (0x1_40a0_1280, instead::remember as *const c_void),
    // `PlayerCharacter::EvaluateForCommandType`, and the text for it
    (0x1_40eb_6490, nothing as *const c_void),
    (0x1_412b_e630, instead::order as *const c_void),
    (0x1_40eb_5da0, instead::command as *const c_void),
    (0x1_40d8_a3b0, instead::end_state as *const c_void),
    (0x1_40ea_cf30, instead::use_target as *const c_void),
    (0x1_40e3_a4d0, instead::greet as *const c_void),
    (0x1_40e3_a7d0, instead::say_it as *const c_void),
    (0x1_40e3_b050, instead::has_order as *const c_void),
    (0x1_4126_4f40, instead::trade as *const c_void),
];

/// A `MultiActivateManager` with two who offer something.
fn manager() -> Address {
    let manager = zeros(0xe8);
    let table = zeros(0x20);
    for (place, function) in [
        nothing as extern "win64" fn() -> usize as usize,
        instead::look as extern "win64" fn(Address, Address) as usize,
        instead::offer as extern "win64" fn(Address, u32, Address) as usize,
        instead::chosen as extern "win64" fn(Address, u32) as usize,
    ]
    .into_iter()
    .enumerate()
    {
        write(table, place * 8, function);
    }
    let users = zeros(0x10);
    for number in 0..2_u32 {
        let user = zeros(0x18);
        write(user, 0, table);
        write(user, 8, 1_u32);
        write(user, 0x10, number);
        write(users, number as usize * 8, user);
    }
    write(manager, USERS, users);
    write(manager, USERS + 8, 2_u32);
    write(manager, USERS + 0x10, 2_u32);
    // The place for four is in the list itself.
    write(manager, BUTTONS, 0x8000_0004_u32);
    manager
}

/// What the two offer: the first some from the first slot on, and the second all four if it does.
fn any_offers(random: &mut Random) -> Offers {
    const TEXTS: [&str; 5] = ["Rob", "ROB", "Take", "", "Eat the corpse"];
    let first = [0, 0, 1, 2, 3, 4][random.below(6) as usize];
    let second = if random.below(2) == 0 { 4 } else { 0 };
    [first, second].map(|count| {
        let one = |random: &mut Random| (TEXTS[random.below(5) as usize], random.below(4) > 0);
        [0, 1, 2, 3].map(|slot| (slot < count).then(|| one(random)))
    })
}

fn situation() -> Situation {
    let is_paused = read::<u32>(the(global::MENUS), 0x1e0) > 0;
    Situation {
        is_open: is_open("MultiActivateMenu"),
        is_busy: is_open("DialogueMenu") || is_open("VATSMenu") || is_paused,
    }
}

/// The player looks at something, or at nothing any more.
fn look(has_target: bool, engine: &mut Engine) {
    let handle = zeros(8);
    let none: u32 = read(0x1_438c_ce04, 0);
    write(handle, 0, if has_target { 0x100 } else { none });
    call!(0x1_40b7_ac70, fn(Address, Address, Address) -> u32, the(MANAGER) + 8, handle, 0);
    let theirs = heard();
    let offer = |slot: Slot| {
        (0..2).find_map(|source| {
            let (text, is_enabled) = OFFERS.get()[source as usize][slot as usize]?;
            Some(Choice { slot, text: text.into(), is_enabled, source })
        })
    };
    let mut choices = std::mem::take(&mut engine.choices);
    choices.look(has_target, situation(), offer, engine);
    engine.choices = choices;
    assert_eq!(heard(), theirs);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn actions_are_offered_and_chosen_the_same() {
    let counts = Cell::new([0_u32; 2]);
    with_menus(&CHOOSING, || {
        let before = (read::<Address>(MANAGER, 0), read::<[u32; 2]>(SCREEN, 0));
        let settings_before =
            (read::<bool>(HAS_CURSOR, 0), [EDGE, BOTTOM_EDGE, SPEED].map(|place| read::<f32>(place, 0)));
        for round in 0..60 {
            begin_anew();
            let random = &mut Random::new(round + 1);
            write(the(global::MENUS), 0x1e0, 0_u32);
            write(MANAGER, 0, manager());
            write(SCREEN, 0, stage::SCREEN.size);
            let mut engine = Engine::default();
            engine.choosing.has_cursor = round % 5 != 4;
            if round % 3 == 0 {
                engine.choosing.edge = 0.35;
                engine.choosing.bottom_edge = 0.25;
                engine.choosing.speed = 3.5;
            }
            let choices::Settings { has_cursor, edge, bottom_edge, speed } = engine.choosing;
            write(HAS_CURSOR, 0, has_cursor);
            for (place, value) in [(EDGE, edge), (BOTTOM_EDGE, bottom_edge), (SPEED, speed)] {
                write(place, 0, value);
            }

            let mut pair = Pair::new(("MultiActivateMenu", Fit::ShowAll), CHOICES, choices::kind(), engine, 0);
            pair.open(0, Payload::None);
            for step in 0..60 {
                match random.below(10) {
                    0..4 => {
                        if random.below(3) > 0 {
                            OFFERS.set(any_offers(random));
                        }
                        look(random.below(4) > 0, &mut pair.engine);
                        pair.tell(MessageKind::ShowAgain, 0, Payload::None);
                    }
                    4 => {
                        // Other menus open and close.
                        let menus = ["DialogueMenu", "VATSMenu", "MultiActivateMenu", "PipboyMenu"];
                        let menu = menus[random.below(4) as usize];
                        change(|facts| {
                            if random.below(2) == 0 { facts.open.clear() } else { facts.open.push(menu.to_owned()) }
                        });
                        write(the(global::MENUS), 0x1e0, u32::from(random.below(8) == 0));
                        // `MenuOpenCloseEvent`
                        let event = zeros(0x10);
                        write(event, 0, read::<Address>(name("PipboyMenu"), 0));
                        call!(0x1_40b7_abf0, fn(Address, Address) -> u32, the(MANAGER), event);
                        let theirs = heard();
                        let mut choices = std::mem::take(&mut pair.engine.choices);
                        choices.menus_changed(situation(), &mut pair.engine);
                        pair.engine.choices = choices;
                        assert_eq!(heard(), theirs, "{round} {step}");
                    }
                    5 | 6 => {
                        let number = random.below(5);
                        let number =
                            if random.below(8) == 0 { Value::Integer(number as i32) } else { Value::Unsigned(number) };
                        pair.call("onButtonRelease", &[number]);
                    }
                    7 | 8 => {
                        let [width, height] = stage::SCREEN.size;
                        let place = [random.below(width + 1) as i32, random.below(height + 1) as i32];
                        let event = zeros(0x80);
                        write(event, 0x38, place);
                        pair.both(
                            &format!("the mouse at {place:?}"),
                            |menu| call!(0x1_40b7_baf0, fn(Address, Address), menu + 0x10, event),
                            |ours, reach| {
                                let input = Input::MouseMoved(place.map(|place| place as f32));
                                assert_eq!(ours.point(input, reach), Reaction::Handled);
                            },
                        );
                    }
                    _ => pair.advance(FRAME),
                }
                let manager = the(MANAGER);
                let rollover = read::<bool>(manager, HAS_ROLLOVER)
                    .then(|| if read::<u32>(manager, ROLLOVER) == 0 { Rollover::One } else { Rollover::Two });
                assert_eq!(pair.engine.choices.rollover(), rollover, "{round} {step}");
                let [menus, rollovers] = counts.get();
                let has_four = pair.engine.choices.all().len() == 4;
                counts.set([menus + u32::from(has_four), rollovers + u32::from(rollover.is_some())]);
            }
            pair.close(0, Payload::None);
        }
        write(MANAGER, 0, before.0);
        write(SCREEN, 0, before.1);
        write(HAS_CURSOR, 0, settings_before.0);
        for (place, value) in [EDGE, BOTTOM_EDGE, SPEED].into_iter().zip(settings_before.1) {
            write(place, 0, value);
        }
    });
    let counts = counts.get();
    println!("{counts:?}");
    assert!(counts.iter().all(|count| *count > 200));
}

/// Whether the player has a companion for whom there can be orders, and the handle of the companion.
const IS_ACTIVE: usize = 0x1_45a6_0020;
const CURRENT: usize = 0x1_45a6_004c;
const HANDLE: u32 = 0x100;
/// Default objects for keywords: nothing at all, no orders, no trade, and no talk.
const KEYWORDS: [usize; 4] = [0x1_458d_f008, 0x1_458d_f040, 0x1_458d_f0e8, 0x1_458d_f078];

/// Carries out an action for a companion, in the words of the stand-ins.
struct Order(Talk);

impl CompanionHost for Order {
    fn stop_commanding(&mut self) {
        say("nobody is commanded");
    }
    fn end_command_state(&mut self) {
        say("command ends");
    }
    fn use_target(&mut self) {
        say("use");
    }
    fn has_order(&self) -> bool {
        self.0.has_order
    }
    fn say_it_is_over(&mut self) {
        say("say 1 11");
    }
    fn is_talking(&self) -> bool {
        self.0.is_talking
    }
    fn greet_for_trade(&mut self) -> bool {
        say("greet 4 23");
        self.0.greets
    }
    fn trade(&mut self) {
        say("trade");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn companions_can_be_told_the_same() {
    let offered = Cell::new(0);
    with_menus(&CHOOSING, || {
        begin_anew();
        let before =
            (read::<bool>(IS_ACTIVE, 0), read::<u32>(CURRENT, 0), KEYWORDS.map(|place| read::<Address>(place, 0)));
        write(IS_ACTIVE, 0, true);
        for (number, place) in KEYWORDS.into_iter().enumerate() {
            write(place, 0, number + 1);
        }
        let listener = zeros(0x40);
        write(listener, 0, zeros(0x20));
        write(listener, 8, 1_u32);
        let mut commands = Commands::default();
        for round in 0..3000 {
            let random = &mut Random::new(round + 1);
            let mut rarely = || random.below(5) == 0;
            let companion = Companion {
                takes_orders: !rarely(),
                is_near: !rarely(),
                is_down: rarely(),
                is_looked_at: !rarely(),
                refuses: Refusals { all: rarely(), orders: rarely(), trade: rarely(), talk: rarely() },
            };
            let talk = Talk { has_order: !rarely(), is_talking: rarely(), greets: !rarely() };
            let order = ["Pick it up", "Attack", "Wait"][random.below(3) as usize];
            COMPANION.replace((companion, order, talk));
            let is_there = random.below(8) > 0;
            write(CURRENT, 0, if is_there { HANDLE } else { 0 });
            call!(0x1_409f_f8f0, fn(Address, Address), listener, zeros(8));
            commands.look(is_there.then_some(companion), || order.into());

            for slot in Slot::ALL {
                let offer = commands.offer(slot, ());
                let info = zeros(0x20);
                call!(0x1_409f_fa60, fn(Address, u32, Address), listener, slot as u32, info);
                let is_offered = read::<Address>(info, 0x10) != 0;
                let theirs = is_offered.then(|| (text_at(read(info, 0)), read::<bool>(info, 0x1c)));
                let ours = offer.map(|choice| (choice.text.to_string(), choice.is_enabled));
                assert_eq!(ours, theirs, "{round} {slot:?} {companion:?}");
                offered.set(offered.get() + u32::from(is_offered));
            }
            if is_there {
                let slot = Slot::ALL[random.below(4) as usize];
                call!(0x1_409f_fbe0, fn(Address, u32), listener, slot as u32);
                let theirs = heard();
                choose(slot, &mut Order(talk));
                assert_eq!(heard(), theirs, "{slot:?} {talk:?}");
            }
        }
        write(IS_ACTIVE, 0, before.0);
        write(CURRENT, 0, before.1);
        for (place, value) in KEYWORDS.into_iter().zip(before.2) {
            write(place, 0, value);
        }
    });
    assert!(offered.get() > 1000, "{}", offered.get());
}
