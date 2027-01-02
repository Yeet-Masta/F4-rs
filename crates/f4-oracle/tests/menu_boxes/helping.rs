//! Help with the controls.

use std::{cell::Cell, ffi::c_void, sync::Arc};

use f4_core::random::Random;
use f4_forms::FormId;
use f4_ui::menus::help::{Help, HelpMessages, Settings, Shown, Surroundings, Text};

use super::stage::{
    Address, Replacement, begin_anew, call, change, facts, global, heard, is_open, name, name_at, nothing, read, say,
    the, with_menus, write, zeros,
};

/// `bShowTutorials:Interface`
const IS_SHOWN: usize = 0x1_4380_9ef0;
/// The size of one in the list of `HelpMessageManager`.
const ONE: usize = 0x40;

thread_local! {
    /// What the buttons are at the moment, which changes the texts.
    static BUTTONS: Cell<u32> = const { Cell::new(0) };
}

fn text_of(message: u32) -> Text {
    let buttons = BUTTONS.get();
    Text {
        text: format!("Help {message} with {buttons}").into(),
        missing_buttons: u32::from((message + buttons) % 4 == 0),
    }
}

mod instead {
    use super::*;

    /// `BGSMessage::GetConvertedDescription`
    pub extern "win64" fn convert(message: Address, place: Address) -> u32 {
        let Text { text, missing_buttons } = super::text_of(read(message, 0x14));
        write(place, 0, read::<Address>(name(&text), 0));
        missing_buttons
    }
    /// `BSInputDeviceManager::QGamepad`
    pub extern "win64" fn gamepad(_: Address) -> Address {
        extern "win64" fn is_active(_: Address) -> bool {
            facts(|facts| facts.uses_gamepad)
        }
        let (gamepad, table) = (zeros(8), zeros(0x60));
        write(table, 0x58, is_active as extern "win64" fn(Address) -> bool);
        write(gamepad, 0, table);
        gamepad
    }
    /// `BSTEventSource<TutorialEvent>::Notify`
    pub extern "win64" fn tell(_: Address, event: Address) {
        assert_eq!(name_at(event), "MessageDoneDisplaying");
        let form: Address = read(event, 8);
        let form = (form != 0).then(|| FormId(read(form, 0x14)));
        say(format!("over {form:?}"));
    }
}

const HELPING: [Replacement; 5] = [
    (0x1_404b_59f0, instead::convert as *const c_void),
    (0x1_41b2_bfd0, instead::gamepad as *const c_void),
    (0x1_40b1_4510, instead::tell as *const c_void),
    // `BSInputEventQueue::RestartTimeCount`
    (0x1_41b2_d3a0, nothing as *const c_void),
    // `atexit`
    (0x1_4293_6bcc, nothing as *const c_void),
];

struct Around;

impl Surroundings for Around {
    fn is_paused(&self) -> bool {
        read::<u32>(the(global::MENUS), 0x1e0) > 0
    }
    fn is_menu_open(&self, menu: &str) -> bool {
        is_open(menu)
    }
    fn uses_gamepad(&self) -> bool {
        facts(|facts| facts.uses_gamepad)
    }
    fn text_of(&self, message: FormId) -> Text {
        text_of(message.0)
    }
}

/// What the game's list has, in our words.
fn all_of(manager: Address) -> (Vec<Shown>, Option<usize>, i32) {
    let (items, count): (Address, u32) = (read(manager, 0x20), read(manager, 0x30));
    let one = |place: usize| {
        let item = items + place * ONE;
        let message: Address = read(item, 0);
        let text = |offset: usize| -> Arc<str> { name_at(item + offset).into() };
        Shown {
            message: (message != 0).then(|| FormId(read(message, 0x14))),
            // The game keeps each name once, in the case in which it came first.
            event: text(8).to_lowercase().into(),
            text: text(0x10),
            context: text(0x18),
            seconds: read(item, 0x20),
            pause: read(item, 0x24),
            elapsed: read(item, 0x28),
            times_left: read(item, 0x2c),
            group: read(item, 0x34),
            is_active: read(item, 0x38),
            tells_end: read(item, 0x39),
        }
    };
    let current: u32 = read(manager, 0x38);
    ((0..count as usize).map(one).collect(), (current < count).then_some(current as usize), read(manager, 0x3c))
}

const EVENTS: [&str; 5] = ["jump", "sprint", "activate", "vats", "looted"];
const CONTEXTS: [&str; 5] = ["", "", "NoMenu", "PipboyMenu", "ContainerMenu"];

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::too_many_lines, reason = "one arm for each kind of step")]
fn help_comes_and_goes_the_same() {
    let counts = Cell::new([0_u32; 3]);
    with_menus(&HELPING, || {
        let shown_before: bool = read(IS_SHOWN, 0);
        let forms: Vec<_> = (1..=6_u32)
            .map(|number| {
                let form = zeros(0x80);
                write(form, 0x14, number);
                write(form, 0x78, u32::from(number == 3) << 1);
                form
            })
            .collect();
        for round in 0..400 {
            begin_anew();
            let random = &mut Random::new(round + 1);
            write(the(global::MENUS), 0x1e0, 0_u32);
            let settings = Settings { is_shown: round % 20 != 19 };
            write(IS_SHOWN, 0, settings.is_shown);
            let manager = zeros(0x50);
            write(manager, 0x38, u32::MAX);
            let mut ours = HelpMessages::default();
            for step in 0..60 {
                let event = EVENTS[random.below(5) as usize];
                let about = match random.below(14) {
                    0..3 => {
                        let number = random.below(7);
                        let form = number.checked_sub(1).map_or(0, |place| forms[place as usize]);
                        let help = Help {
                            message: (number > 0).then_some(FormId(number)),
                            event: event.into(),
                            seconds: [-1.0, 0.0, 0.5, 1.5][random.below(4) as usize],
                            pause: [0.0, 1.0, 2.5][random.below(3) as usize],
                            times: random.below(5) as i32 - 1,
                            context: CONTEXTS[random.below(5) as usize].into(),
                            group: random.below(3) as i32,
                            is_box: number == 3,
                        };
                        call!(
                            0x1_4127_6800,
                            fn(Address, Address, Address, f32, f32, i32, Address, i32),
                            manager,
                            form,
                            name(event),
                            help.seconds,
                            help.pause,
                            help.times,
                            name(&help.context),
                            help.group
                        );
                        ours.add(help, &settings, &Around);
                        "new help"
                    }
                    3 | 4 => {
                        // An `InputEvent` for the action, or for another device.
                        extern "win64" fn action(event: Address) -> Address {
                            event + 0x28
                        }
                        static TABLE: [extern "win64" fn(Address) -> Address; 3] = [action; 3];
                        const DEVICE_CONNECT: u32 = 5;
                        let is_device = random.below(4) == 0;
                        let input = zeros(0x40);
                        write(input, 0, TABLE.as_ptr());
                        write(input, 0x10, if is_device { DEVICE_CONNECT } else { 0 });
                        let meaning = if is_device { "" } else { event };
                        write(input, 0x28, read::<Address>(name(meaning), 0));
                        call!(0x1_4127_7190, fn(Address, Address), manager, input);
                        let has_any = !ours.all.is_empty();
                        ours.act(meaning);
                        if is_device {
                            // `ProcessEvent` for `ControlsRemappedEvent`, which comes when keys have other meanings
                            if random.below(2) == 0 {
                                call!(0x1_4127_7470, fn(Address) -> u32, manager + 0x10);
                                ours.buttons_changed();
                            }
                            BUTTONS.set(BUTTONS.get() + 1);
                            if has_any {
                                ours.buttons_changed();
                            }
                        }
                        "a key"
                    }
                    5 => {
                        call!(0x1_4127_6af0, fn(Address, Address), manager, name(event));
                        ours.reset(event);
                        "a reset"
                    }
                    6 => {
                        let number = random.below(6);
                        call!(0x1_4127_6b20, fn(Address, Address), manager, forms[number as usize]);
                        ours.end_message(FormId(number + 1));
                        "the end of a record"
                    }
                    7 if random.below(8) == 0 => {
                        call!(0x1_4127_6b50, fn(Address), manager);
                        ours.end_all();
                        "the end of all"
                    }
                    8 => {
                        let menu = ["PipboyMenu", "ContainerMenu"][random.below(2) as usize];
                        change(|facts| {
                            if random.below(2) == 0 {
                                facts.open.clear();
                            } else {
                                facts.open.push(menu.to_owned());
                            }
                            facts.uses_gamepad = random.below(2) == 0;
                        });
                        write(the(global::MENUS), 0x1e0, u32::from(random.below(3) == 0));
                        "menus"
                    }
                    9 if random.below(8) == 0 => {
                        // The game keeps what a save has, and looks at the buttons again.
                        let (all, current, group) = all_of(manager);
                        ours = HelpMessages::from_save(all, current, group);
                        write(manager, 0x48, true);
                        "a save"
                    }
                    10 if random.below(20) == 0 => {
                        call!(0x1_4127_7050, fn(Address), manager);
                        ours = HelpMessages::default();
                        "a new game"
                    }
                    _ => {
                        let seconds = [0.1, 0.5, 1.0][random.below(3) as usize];
                        write(global::REAL_SECONDS, 0, seconds);
                        let text = zeros(0x10);
                        call!(0x1_4127_6bf0, fn(Address, Address), manager, text);
                        let theirs = read::<bool>(text, 8).then(|| name_at(text));
                        let mut over = Vec::new();
                        let text = ours.go_on(seconds, &Around, &mut over);
                        assert_eq!(text.as_deref(), theirs.as_deref(), "{round} {step}");
                        let over: Vec<_> = over.iter().map(|form| format!("over {form:?}")).collect();
                        assert_eq!(over, heard(), "{round} {step}");
                        let [times, shown, ended] = counts.get();
                        counts.set([times + 1, shown + u32::from(text.is_some()), ended + over.len() as u32]);
                        "time"
                    }
                };
                let (all, current, group) = all_of(manager);
                assert_eq!(ours.all, all, "{round} {step}: {about}");
                assert_eq!(ours.current.filter(|current| *current < all.len()), current, "{round} {step}: {about}");
                assert_eq!(ours.group, group, "{round} {step}: {about}");
            }
        }
        write(the(global::MENUS), 0x1e0, 0_u32);
        write(IS_SHOWN, 0, shown_before);
    });
    let counts = counts.get();
    println!("{counts:?}");
    assert!(counts.iter().all(|count| *count > 500));
}
