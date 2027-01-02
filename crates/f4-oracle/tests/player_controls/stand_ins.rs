//! The game's own controls, and what they call.

use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, c_char, c_void},
};

use f4_ai::life::Gun;
use f4_gameplay::{
    controls::Hand as Look,
    player::{
        Controls,
        controls::{
            Action, Axis, Casting, ControlSettings, Deed, Hand, HeldKeys, Hindrances, Hold, Input, Layer, Lesson, Now,
            Play, Steps, Surroundings, Tape,
        },
    },
};
use f4_oracle::{
    game::Game,
    shading::{Memory, nothing},
};

use super::{
    Happening,
    stage::{PICKED, Stage, actor, number},
};

/// What both sides have after a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    movement: [f32; 2],
    look: [f32; 2],
    walks_on: bool,
    runs: bool,
    is_toggling_view: bool,
    may_look_around: bool,
    held: HeldKeys,
    attack_held: f32,
    attack_was_held: Option<f32>,
    keys_down: [bool; 2],
    remembers_used: bool,
}

impl State {
    pub fn of(controls: &Controls, steps: Option<Steps>, stage: &Stage) -> Self {
        let steps = steps.unwrap_or_default();
        let look = match steps.look {
            None => [0.0; 2],
            Some(Look::Mouse([right, down])) => [right as f32, -(down as f32)],
            Some(Look::Stick(position)) => position,
        };
        Self {
            movement: steps.movement.into(),
            look,
            walks_on: controls.walks_on,
            runs: controls.runs,
            is_toggling_view: controls.is_toggling_view,
            may_look_around: controls.may_look_around,
            held: controls.saved(),
            attack_held: controls.attack_held(),
            attack_was_held: controls.attack_was_held(),
            keys_down: [controls.is_main_attack_down(), controls.is_other_attack_down()],
            remembers_used: stage.remembers_used,
        }
    }
}

/// The objects that the game's functions get.
#[derive(Clone, Copy)]
struct Objects {
    player: usize,
    thing: usize,
    base: usize,
    somebody_else: usize,
    weapon: usize,
    items: [usize; 2],
    chosen: [usize; 2],
    cast: [usize; 2],
    casters: [usize; 2],
    process: usize,
    thrown: usize,
    equipped: usize,
    character: usize,
    menus: usize,
    topics: usize,
    vats: usize,
    pip_boy: usize,
    video: usize,
    /// The names of the two menus that the handlers ask for.
    menu_names: [usize; 2],
}

thread_local! {
    static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) };
    static OBJECTS: Cell<Option<Objects>> = const { Cell::new(None) };
    static CLOCK: Cell<u64> = const { Cell::new(0) };
    static LOOK: Cell<[f32; 2]> = const { Cell::new([0.0; 2]) };
}

fn now() -> Now {
    STAGE.with_borrow(|stage| stage.as_ref().expect("there is a stage").now)
}

fn objects() -> Objects {
    OBJECTS.get().expect("there are objects")
}

/// Does a deed on the side of the game, and shows it the new state.
fn act(deed: Deed) -> bool {
    let works = STAGE.with_borrow_mut(|stage| stage.as_mut().expect("there is a stage").act(deed));
    show();
    works
}

fn put<T>(object: usize, offset: usize, value: T) {
    // SAFETY: all objects are `Memory` that is never freed, which is larger than every offset here.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

fn get<T: Copy>(object: usize, offset: usize) -> T {
    // SAFETY: as for `put`.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

/// Writes what the game reads itself into its objects.
fn show() {
    let now = now();
    let objects = objects();
    let hinders = |hindrance| now.hindrances.contains(hindrance);

    let sneaks = if now.is_sneaking { 0x800 } else { 0 };
    let builds = u32::from(hinders(Hindrances::BUILDING)) << 21;
    let posture = (now.weapon as u32) << 1 | u32::from(now.blocks) << 4 | sneaks | (now.gun as u32) << 14 | builds;
    put(objects.player, 0x134, posture);
    put(objects.player, 0x130, u32::from(hinders(Hindrances::NOT_ALIVE)) << 17);
    put(objects.player, 0xdfe, u8::from(hinders(Hindrances::LED_AWAY)));
    put(objects.player, 0xcf2, u8::from(now.has_bound_hands) << 2);
    if now.is_peaceful {
        put(objects.player, 0xce0, 0.0f32);
    } else if get::<f32>(objects.player, 0xce0) <= 0.0 {
        put(objects.player, 0xce0, 1.0f32);
    }
    let hold = match now.hold {
        None => 0u32,
        Some(Hold::Carried) => 1,
        Some(Hold::Telekinesis) => 2,
    };
    put(objects.player, 0xce8, hold);
    put(objects.character, 0x300, u32::from(now.can_jump) << 10);
    put(objects.menus, 0x1e0, u32::from(hinders(Hindrances::PAUSE)));
    put(objects.topics, 0x4c, now.is_talking);
    put(objects.vats, 0x40, u32::from(now.is_in_vats));
    put(objects.pip_boy, 0x1c6, hinders(Hindrances::PIP_BOY_OPENS));
    put(objects.pip_boy, 0x1c7, hinders(Hindrances::PIP_BOY_CLOSES));
    put(objects.pip_boy, 0x1a8, u32::from(hinders(Hindrances::PIP_BOY_LOWERED)));
    put(objects.video, 0x30, u32::from(hinders(Hindrances::VIDEO)));

    if let Some(weapon) = now.held {
        put(objects.weapon, 0x2cf, if weapon.is_gun { 9u8 } else { 1 });
        put(objects.weapon, 0x2a8, u32::from(weapon.is_automatic) << 15 | u32::from(weapon.repeats) << 16);
        put(objects.weapon, 0x270, if weapon.pause.is_some() { 1.0f32 } else { 0.0 });
    }
    for (index, hand) in now.hands.iter().enumerate() {
        put(objects.player, 0x3e8 + index * 8, objects.chosen[index]);
        let caster = hand.caster.unwrap_or_default();
        put(objects.casters[index], 0x28, if caster.spell.is_some() { objects.cast[index] } else { 0 });
        let state: u32 = match caster.state {
            Casting::Other => 0,
            Casting::Charging => 1 + index as u32,
            Casting::Ready => 3,
            Casting::Released => 4,
            Casting::Casting => 5,
            Casting::GoingOn => 6,
        };
        put(objects.casters[index], 0x30, state);
    }
    if let Some(picked) = now.picked {
        put(objects.thing, 0x1a, if picked.person.is_some() { 0x41u8 } else { 0x40 });
        put(objects.thing, 0x130, if picked.person.is_some_and(|person| person.is_down) { 0xe_0000u32 } else { 0 });
        put(objects.base, 0x1a, if picked.tape.is_some() { 0x32u8 } else { 0x28 });
        put(objects.base, 0x100, if picked.tape == Some(Tape::Screen) { 2u8 } else { 0 });
    }
    put(objects.thrown, 0x2cf, if now.thrown.is_some_and(|thrown| thrown.shows_way) { 10u8 } else { 11 });
}

/// What the game calls instead of its own functions.
mod calls {
    use super::*;

    type Address = usize;

    /// Questions with a yes or a no.
    macro_rules! answers {
        ($($name:ident: $answer:expr;)*) => {$(
            pub extern "win64" fn $name() -> bool {
                let answer: fn(&Now) -> bool = $answer;
                answer(&now())
            }
        )*};
    }

    answers! {
        never: |_| false;
        uses_gamepad: |now| now.has_gamepad;
        can_run: |now| now.can_run;
        wants_to_sprint: |now| now.wants_to_sprint;
        is_sprinting: |now| now.is_sprinting;
        is_crippled: |now| now.is_crippled;
        swims: |now| now.is_swimming;
        is_in_air: |now| now.is_in_air;
        rides: |now| now.is_riding;
        has_power_armor: |now| now.has_power_armor;
        has_room: |now| now.has_room_to_leave;
        has_rank: |now| now.can_launch_core;
        can_aim: |now| now.can_aim;
        shoots: |now| now.is_shooting;
        strikes: |now| now.is_striking;
        can_throw: |now| now.can_throw;
        casts_with_both: |now| now.casts_with_both;
        can_cast_with_both: |now| now.can_cast_with_both;
        takes_commands: |now| now.picked.and_then(|picked| picked.person).is_some_and(|person| person.takes_commands);
        needs_healing: |now| now.picked.and_then(|picked| picked.person).is_some_and(|person| person.needs_healing);
        is_turned: |now| now.is_turned_by_dialogue;
        is_used_long: |now| now.picked.is_some_and(|picked| picked.is_held_for_use);
        is_led: |now| now.hindrances.contains(Hindrances::LED);
        is_dying: |now| now.hindrances.contains(Hindrances::DYING);
        makes_robot: |now| now.hindrances.contains(Hindrances::ROBOT);
        takes_any_thing: |now| now.held.is_some_and(|weapon| weapon.takes_any_thing);
    }

    pub extern "win64" fn feature(_: Address, feature: u32) -> bool {
        match feature {
            2 => now().may_use_things,
            0x80 => now().may_carry,
            _ => panic!("nobody asks for feature {feature}"),
        }
    }

    pub extern "win64" fn action_group(_: Address, group: u32) -> bool {
        match group {
            1 => now().may_move,
            0x40 => now().may_fight,
            0x100 => now().may_open_pip_boy,
            _ => panic!("nobody asks for actions {group}"),
        }
    }

    pub extern "win64" fn scope_menu() -> Address {
        objects().menu_names[0]
    }

    pub extern "win64" fn workshop_menu() -> Address {
        objects().menu_names[1]
    }

    pub extern "win64" fn is_menu_open(_: Address, name: Address) -> bool {
        let index = objects().menu_names.iter().position(|&menu| menu == name);
        [now().is_scope_open, now().is_building][index.expect("only these are asked for")]
    }

    pub extern "win64" fn has_view(_: Address, view: u32) -> bool {
        match view {
            // The free camera, with which one may move while building.
            3 => false,
            12 => now().is_in_shot,
            _ => panic!("nobody asks for view {view}"),
        }
    }

    pub extern "win64" fn speed() -> f32 {
        if now().is_moving { 1.0 } else { 0.0 }
    }

    pub extern "win64" fn character() -> Address {
        objects().character
    }

    pub extern "win64" fn seat() -> u32 {
        u32::from(now().is_seated)
    }

    pub extern "win64" fn points() -> f32 {
        if now().can_launch_core { 1.0 } else { 0.0 }
    }

    pub extern "win64" fn form() -> Address {
        objects().base
    }

    pub extern "win64" fn weapon(_: Address, place: *mut [Address; 2], _: u32) -> *mut [Address; 2] {
        // SAFETY: the game passes a place for an object and its instance, and there is none.
        unsafe { place.write([if now().held.is_some() { objects().weapon } else { 0 }, 0]) };
        place
    }

    pub extern "win64" fn item(_: Address, place: *mut [Address; 2], index: u32) -> *mut [Address; 2] {
        // SAFETY: as in `weapon`.
        unsafe { place.write([objects().items[(index & 0xff) as usize], 0]) };
        place
    }

    pub extern "win64" fn kind(item: Address) -> i16 {
        let index = objects().items.iter().position(|&other| other == item).expect("only these are asked for");
        now().kinds[index].map_or(-1, i16::from)
    }

    pub extern "win64" fn ammunition() -> Address {
        if now().has_ammunition { objects().base } else { 0 }
    }

    pub extern "win64" fn rounds() -> u32 {
        now().rounds
    }

    pub extern "win64" fn shots_per_second() -> f32 {
        // No pause is a number of shots that the game takes for none.
        let pause = now().held.and_then(|weapon| weapon.pause).unwrap_or(0.0);
        if pause > 0.0 { 1.0 / pause } else { 0.0 }
    }

    pub extern "win64" fn attack_state() -> u32 {
        if now().holds_attack { 9 } else { 2 }
    }

    pub extern "win64" fn attack() -> u32 {
        number_of(now().attack)
    }

    /// An item that is equipped counts as thrown if the attack with its index goes on.
    pub extern "win64" fn is_attacking_with() -> bool {
        now().is_throwing
    }

    pub extern "win64" fn equipped() -> Address {
        let equipped = objects().equipped;
        put(equipped, 0x10, u32::from(now().thrown.is_some()));
        equipped
    }

    pub extern "win64" fn entry_point(entry: u32, _: Address, value: *mut f32) -> bool {
        const SHOWS_WAY: u32 = 0x85;
        assert_eq!(entry, SHOWS_WAY);
        // SAFETY: the game passes its number.
        unsafe { value.write(1.0) };
        now().thrown.is_some_and(|thrown| thrown.shows_way)
    }

    pub extern "win64" fn can_cast(_: Address, hand: u32) -> bool {
        now().hands[hand as usize].can_cast
    }

    pub extern "win64" fn caster(_: Address, hand: u32) -> Address {
        if now().hands[hand as usize].caster.is_some() { objects().casters[hand as usize] } else { 0 }
    }

    fn hand_of(caster: Address) -> Hand {
        if caster == objects().casters[0] { Hand::Left } else { Hand::Right }
    }

    pub extern "win64" fn hand_number(caster: Address) -> u32 {
        hand_of(caster) as u32
    }

    /// The hand of a spell, and whether it is cast already.
    fn spell_of(item: Address) -> (Hand, bool) {
        let objects = objects();
        let all = [objects.chosen, objects.cast];
        let index = all.as_flattened().iter().position(|&other| other == item).expect("only these are used");
        (if index % 2 == 0 { Hand::Left } else { Hand::Right }, index >= 2)
    }

    fn spell(item: Address) -> f4_gameplay::player::controls::Spell {
        let (hand, is_cast) = spell_of(item);
        let hand = now().hands[hand as usize];
        if is_cast { hand.caster.and_then(|caster| caster.spell) } else { hand.spell }.expect("there is a spell")
    }

    pub extern "win64" fn takes_both_hands(item: Address) -> bool {
        spell(item).takes_both_hands
    }

    pub extern "win64" fn is_for_oneself(item: Address) -> bool {
        spell(item).is_for_oneself
    }

    pub extern "win64" fn casting_type(item: Address) -> u32 {
        if spell(item).goes_on { 2 } else { 1 }
    }

    pub extern "win64" fn charge_time(item: Address) -> f32 {
        spell(item).charge
    }

    pub extern "win64" fn picked(_: Address, handle: *mut u32) -> *mut u32 {
        // SAFETY: the game passes a place for a handle. 0 is for nothing here.
        unsafe { handle.write(if now().picked.is_some() { PICKED as u32 } else { 0 }) };
        handle
    }

    pub extern "win64" fn resolve(handle: *const u32, place: *mut Address) -> bool {
        // SAFETY: the game passes a handle and a place for a pointer. Nothing is ever freed here.
        unsafe {
            place.write(if *handle == PICKED as u32 { objects().thing } else { 0 });
            *handle != 0
        }
    }

    pub extern "win64" fn handle_of(_: Address, handle: *mut u32) -> *mut u32 {
        // SAFETY: as above.
        unsafe { handle.write(PICKED as u32) };
        handle
    }

    pub extern "win64" fn aimed_at(_: Address, place: *mut Address) {
        let objects = objects();
        let somebody = match now().aimed_at.map(number) {
            None => 0,
            Some(PICKED) => {
                // Who is aimed at may not be what is looked at any more.
                if now().picked.and_then(|picked| picked.person).is_some() {
                    objects.thing
                } else {
                    objects.somebody_else
                }
            }
            Some(_) => objects.somebody_else,
        };
        // SAFETY: as above.
        unsafe { place.write(somebody) };
    }

    pub extern "win64" fn commanded() -> Address {
        if now().commands { objects().somebody_else } else { 0 }
    }

    pub extern "win64" fn workshop(status: *mut u8) -> Address {
        // SAFETY: the game passes a place for the answer.
        unsafe { status.write(0) };
        if now().has_workshop { objects().base } else { 0 }
    }

    pub extern "win64" fn ticks() -> u64 {
        CLOCK.get()
    }

    // From here on, deeds.

    pub extern "win64" fn do_action(_: Address, action: u32, priority: u32) -> bool {
        assert_eq!(priority, 2);
        act(Deed::Play(play(action)))
    }

    pub extern "win64" fn draw(_: Address, is_out: bool) {
        act(Deed::Draw(is_out));
    }

    pub extern "win64" fn change_gun(_: Address, gun: u32) -> bool {
        assert!(gun == 0 || gun == Gun::Aiming as u32);
        act(Deed::Aim(gun != 0))
    }

    pub extern "win64" fn set_variable(_: Address, _: Address, value: i32) -> bool {
        act(Deed::AimTogether(value != 0))
    }

    pub extern "win64" fn teach(_: Address, event: *const *const Address) {
        // SAFETY: the event begins with a text of the game's pool, which has its letters behind a header.
        let name = unsafe { CStr::from_ptr((*event).byte_add(0x18).cast::<c_char>()) };
        act(Deed::Teach(match name.to_str().expect("names are plain") {
            "IronSightsEntered" => Lesson::Aims,
            "IronSightsExited" => Lesson::StopsAiming,
            "SneakModeEntered" => Lesson::Sneaks,
            "SneakModeExited" => Lesson::StopsSneaking,
            other => panic!("{other}"),
        }));
    }

    pub extern "win64" fn tell_of_shot() {
        // The test compares the time afterwards, in the player.
        act(Deed::TellOfShot { silence: SILENCE.get() });
    }

    thread_local! {
        pub static SILENCE: Cell<f32> = const { Cell::new(0.0) };
    }

    pub extern "win64" fn tell_of_blow() {
        act(Deed::TellOfBlow);
    }

    pub extern "win64" fn tell_of_spell(_: Address, event: *const Address) {
        // SAFETY: the event is the spell.
        let (hand, is_cast_already) = spell_of(unsafe { *event });
        act(Deed::TellOfSpell { hand, is_cast_already });
    }

    pub extern "win64" fn cast(caster: Address) {
        act(Deed::Cast(hand_of(caster)));
    }

    pub extern "win64" fn cast_both() {
        act(Deed::CastBoth);
    }

    pub extern "win64" fn release_spell(caster: Address) {
        act(Deed::ReleaseSpell(hand_of(caster)));
    }

    pub extern "win64" fn break_off(caster: Address, gives_back: bool) {
        act(Deed::BreakOffSpell { hand: hand_of(caster), gives_back });
    }

    pub extern "win64" fn note(_: Address, action: u32, thing: Address) {
        const AT_SOMETHING: u32 = 2;
        const ON_THEMSELVES: u32 = 12;
        assert!((action == AT_SOMETHING || action == ON_THEMSELVES) && thing == 0);
        act(Deed::NoteSpell { is_for_oneself: action == ON_THEMSELVES });
    }

    /// The sound for something that is armed, or the one for what does not work, which comes with a message.
    pub extern "win64" fn sound(sound: Address) {
        if sound == objects().thrown {
            act(Deed::SoundArmed);
        }
    }

    pub extern "win64" fn message(text: *const c_char) {
        // SAFETY: a text of a setting.
        let text = unsafe { CStr::from_ptr(text) }.to_str().expect("these are plain");
        act(match text {
            "Your hands are bound." => Deed::SayBound,
            "You can't exit your armor here." => Deed::SayNoRoom,
            other => panic!("{other}"),
        });
    }

    /// Deeds without anything else to say.
    macro_rules! deeds {
        ($($name:ident: $deed:expr;)*) => {$(
            pub extern "win64" fn $name() -> bool {
                act($deed)
            }
        )*};
    }

    deeds! {
        show_way: Deed::ShowWay;
        hide_way: Deed::HideWay;
        launch_core: Deed::LaunchCore;
        jump: Deed::Jump;
        stop_sneaking: Deed::StopSneaking;
        toggle_sprint: Deed::ToggleSprint;
        use_picked: Deed::UsePicked;
        pick_up: Deed::PickUp;
        put_down: Deed::PutDown;
        leave_power_armor: Deed::LeavePowerArmor;
        begin_command: Deed::BeginCommand(actor(PICKED));
        stop_tape: Deed::StopTape;
        play_tape: Deed::PlayTape(true);
        load_tape: Deed::PlayTape(false);
        picked_changed: Deed::TellPickedChanged;
        ask_to_look_away: Deed::AskToLookAway;
        stop_turning: Deed::StopTurning;
        leave_dialogue: Deed::LeaveDialogue;
    }

    pub extern "win64" fn throw(_: Address, held: f32) {
        act(Deed::ThrowCarried(held));
    }

    pub extern "win64" fn turn(_: Address, axis: u8, angle: f32) {
        act(Deed::TurnCarried { axis: [Axis::X, Axis::Y, Axis::Z][axis as usize], angle });
    }

    pub extern "win64" fn open_workshop(status: *mut u8) -> Address {
        // SAFETY: the game passes a place for the answer.
        unsafe { status.write(0) };
        if act(Deed::OpenWorkshop) { objects().base } else { 0 }
    }

    /// A layer is its number twice: the handler keeps the address, and the game wants the number from it.
    pub extern "win64" fn new_layer(_: Address, place: *mut Address, name: *const c_char) {
        // SAFETY: a name that the game gives, and the handler's place for the layer.
        unsafe {
            let layer = Memory::new();
            let layer = Box::leak(layer);
            layer.set(8, u32::from(CStr::from_ptr(name).to_bytes().starts_with(b"Toggle")));
            place.write(layer.address());
        }
    }

    fn layer_of(layer: Address) -> Layer {
        if get::<u32>(layer, 8) == 1 { Layer::Viewing } else { Layer::Using }
    }

    /// Follows each `new_layer`, so it finds the layer in one of the two handlers.
    pub extern "win64" fn forbid(_: Address, _: u32, actions: u32, is_allowed: u32) {
        assert_eq!((actions, is_allowed), (0x100, 0));
        let [using, viewing] = HANDLERS.get().map(|handler| get::<usize>(handler, 0x28));
        let shown = FORBIDDEN.get();
        let layer = if using != shown[0] { Layer::Using } else { Layer::Viewing };
        FORBIDDEN.set([using, viewing]);
        act(Deed::ForbidPipBoy(layer));
    }

    thread_local! {
        /// The handlers for using things and for the view.
        pub static HANDLERS: Cell<[Address; 2]> = const { Cell::new([0; 2]) };
        /// The layers that they have, as far as `forbid` has seen them.
        pub static FORBIDDEN: Cell<[Address; 2]> = const { Cell::new([0; 2]) };
    }

    pub extern "win64" fn release_layer(layer: Address) -> u32 {
        let released = layer_of(layer);
        let mut forbidden = FORBIDDEN.get();
        forbidden[usize::from(released == Layer::Viewing)] = 0;
        FORBIDDEN.set(forbidden);
        act(Deed::AllowPipBoy(released));
        1
    }

    /// Stands for `ProcessLookControls`, which `turning` compares.
    pub extern "win64" fn look(data: Address) {
        LOOK.set(get(data, 8));
    }

    /// Stands for `HandleMovementInput`, of which only this is about the keys. `course` compares the rest.
    pub extern "win64" fn walk_on(controls: Address) {
        if get::<bool>(controls, 0x88) {
            put(controls, 0x48, 1.0f32);
        }
    }

    pub extern "win64" fn load(_: Address, place: *mut u8) {
        let mut saved = SAVED.get();
        // SAFETY: the game passes a place for a byte.
        unsafe { place.write(u8::from(saved[0])) };
        saved.rotate_left(1);
        SAVED.set(saved);
    }

    thread_local! {
        /// What is read next from a save.
        pub static SAVED: Cell<[bool; 3]> = const { Cell::new([false; 3]) };
    }
}

thread_local! {
    /// The four letters of each action that the game knows by number, from the game itself.
    static CODES: RefCell<Vec<[u8; 4]>> = const { RefCell::new(Vec::new()) };
}

fn play(number: u32) -> Play {
    let code = CODES.with_borrow(|codes| codes[number as usize]);
    *Play::ALL.iter().find(|play| play.code() == code).unwrap_or_else(|| panic!("{number:#x} has no name here"))
}

fn number_of(play: Play) -> u32 {
    CODES.with_borrow(|codes| codes.iter().position(|code| *code == play.code())).expect("the game has it") as u32
}

/// What the handlers call, apart from virtual functions.
fn replaced() -> Vec<(usize, *const c_void)> {
    use calls::*;
    vec![
        (0x1_41b2_0d70, feature as *const c_void),
        (0x1_41b2_0ce0, action_group as *const c_void),
        (0x1_4204_c1b0, scope_menu as *const c_void),
        (0x1_4204_ca50, workshop_menu as *const c_void),
        (0x1_4204_2160, is_menu_open as *const c_void),
        (0x1_4124_e7f0, has_view as *const c_void),
        (0x1_40eb_3220, is_led as *const c_void),
        (0x1_40d7_8770, is_dying as *const c_void),
        (0x1_409e_6e10, makes_robot as *const c_void),
        (0x1_41b2_d300, nothing as *const c_void),
        (0x1_41b2_d3a0, nothing as *const c_void),
        (0x1_41b2_bf70, uses_gamepad as *const c_void),
        (0x1_40d7_2380, can_run as *const c_void),
        (0x1_40db_8460, wants_to_sprint as *const c_void),
        (0x1_40db_87e0, is_sprinting as *const c_void),
        (0x1_40db_8820, speed as *const c_void),
        (0x1_40df_76c0, is_crippled as *const c_void),
        (0x1_40e2_3070, swims as *const c_void),
        (0x1_40d7_2930, is_in_air as *const c_void),
        (0x1_40d7_29f0, never as *const c_void),
        (0x1_4002_4370, rides as *const c_void),
        (0x1_40d7_3a00, character as *const c_void),
        (0x1_409c_c980, has_power_armor as *const c_void),
        (0x1_409c_cb90, has_room as *const c_void),
        (0x1_401e_2d10, form as *const c_void),
        (0x1_40da_6600, has_rank as *const c_void),
        (0x1_40df_fd00, weapon as *const c_void),
        (0x1_40df_f9a0, item as *const c_void),
        (0x1_4013_f770, kind as *const c_void),
        (0x1_40db_4ea0, ammunition as *const c_void),
        (0x1_40d8_ea40, rounds as *const c_void),
        (0x1_4034_d0b0, shots_per_second as *const c_void),
        (0x1_4030_d220, takes_any_thing as *const c_void),
        (0x1_40e0_07c0, attack_state as *const c_void),
        (0x1_40ca_5b80, attack as *const c_void),
        (0x1_40ef_c560, can_aim as *const c_void),
        (0x1_40e0_0c70, shoots as *const c_void),
        (0x1_40e0_0c10, strikes as *const c_void),
        (0x1_40f0_e900, never as *const c_void),
        (0x1_40e0_0a20, is_attacking_with as *const c_void),
        (0x1_40e7_ace0, nothing as *const c_void),
        (0x1_40e7_ad00, equipped as *const c_void),
        (0x1_40f4_2ef0, can_throw as *const c_void),
        (0x1_4056_0d00, entry_point as *const c_void),
        (0x1_40e1_3c50, can_cast as *const c_void),
        (0x1_40e1_3a10, casts_with_both as *const c_void),
        (0x1_40e1_3a30, can_cast_with_both as *const c_void),
        (0x1_4007_7930, is_for_oneself as *const c_void),
        (0x1_409d_ddf0, picked as *const c_void),
        (0x1_4000_ac90, resolve as *const c_void),
        (0x1_4041_1410, handle_of as *const c_void),
        (0x1_4047_c9a0, never as *const c_void),
        (0x1_40ef_e5b0, aimed_at as *const c_void),
        (0x1_40da_74b0, takes_commands as *const c_void),
        (0x1_40ca_55d0, needs_healing as *const c_void),
        (0x1_40eb_5ce0, commanded as *const c_void),
        (0x1_40ea_3ac0, is_turned as *const c_void),
        (0x1_401e_e670, workshop as *const c_void),
        (0x1_40f4_2fe0, do_action as *const c_void),
        (0x1_40e0_5100, change_gun as *const c_void),
        (0x1_4081_d3f0, set_variable as *const c_void),
        (0x1_40b1_4510, teach as *const c_void),
        (0x1_4043_8a10, tell_of_shot as *const c_void),
        (0x1_40f4_b7f0, tell_of_blow as *const c_void),
        (0x1_40f4_b4f0, tell_of_spell as *const c_void),
        (0x1_40c6_3050, cast as *const c_void),
        (0x1_40e1_38d0, cast_both as *const c_void),
        (0x1_40c6_6c10, release_spell as *const c_void),
        (0x1_40fe_15b0, nothing as *const c_void),
        (0x1_40c6_3910, break_off as *const c_void),
        (0x1_40eb_3400, note as *const c_void),
        (0x1_40ec_7bc0, show_way as *const c_void),
        (0x1_40ec_4930, hide_way as *const c_void),
        (0x1_40c8_e910, nothing as *const c_void),
        (0x1_412b_e3f0, sound as *const c_void),
        (0x1_40ae_1e90, message as *const c_void),
        (0x1_409c_bc40, launch_core as *const c_void),
        (0x1_40d7_3770, jump as *const c_void),
        (0x1_40d7_2510, stop_sneaking as *const c_void),
        (0x1_40eb_9000, toggle_sprint as *const c_void),
        (0x1_40ea_cf30, use_picked as *const c_void),
        (0x1_40ea_dab0, pick_up as *const c_void),
        (0x1_40ea_dcb0, put_down as *const c_void),
        (0x1_40ea_dcd0, throw as *const c_void),
        (0x1_40eb_0260, turn as *const c_void),
        (0x1_409c_ee60, leave_power_armor as *const c_void),
        (0x1_40d8_a3b0, begin_command as *const c_void),
        (0x1_40eb_9cd0, stop_tape as *const c_void),
        (0x1_40eb_9a30, play_tape as *const c_void),
        (0x1_40c1_f0f0, load_tape as *const c_void),
        (0x1_4016_4320, picked_changed as *const c_void),
        (0x1_40ca_3090, ask_to_look_away as *const c_void),
        (0x1_40ea_3ae0, stop_turning as *const c_void),
        (0x1_412b_9d30, leave_dialogue as *const c_void),
        (0x1_40ea_38b0, nothing as *const c_void),
        (0x1_401e_e6f0, open_workshop as *const c_void),
        (0x1_41b2_0a70, new_layer as *const c_void),
        (0x1_41b2_1ea0, forbid as *const c_void),
        (0x1_41b2_2460, release_layer as *const c_void),
        (0x1_40f4_6000, look as *const c_void),
        (0x1_40f4_4870, walk_on as *const c_void),
        (0x1_40d0_6e20, load as *const c_void),
        // Locks, which only this thread would take.
        (0x1_41b1_0930, nothing as *const c_void),
        (0x1_41b1_0bf0, nothing as *const c_void),
        (0x1_4002_44d0, nothing as *const c_void),
    ]
}

/// A table of virtual functions of which all others stop the test.
fn functions(own: &[(usize, *const c_void)]) -> usize {
    extern "win64" fn unexpected() {
        let here = 0usize;
        // SAFETY: what is above on the stack was written by the callers.
        let stack = unsafe { std::slice::from_raw_parts(&raw const here, 64) };
        let callers: Vec<_> = stack.iter().filter(|value| (0x1_4000_1000..0x1_42c0_0000).contains(*value)).collect();
        eprintln!("the game called a virtual function that its stand-in does not have, from one of {callers:x?}");
        std::process::abort();
    }
    let mut functions = [unexpected as *const c_void; 0x140];
    for &(offset, function) in own {
        functions[offset / 8] = function;
    }
    Box::leak(Box::new(functions)).as_ptr().addr()
}

fn object(functions: usize) -> usize {
    let object = Box::leak(Memory::new());
    object.set(0, functions);
    object.address()
}

/// The game's `PlayerControls`.
pub struct Original<'a> {
    game: &'a Game,
    controls: usize,
    silence: f32,
}

impl<'a> Original<'a> {
    pub fn new(game: &'a mut Game, settings: &ControlSettings) -> Self {
        for (address, function) in replaced() {
            // SAFETY: the signatures are those of the original, or leave out arguments that are not needed.
            unsafe { game.replace(address, function) };
        }
        let game = &*game;
        make_objects(game);
        read_codes(game);
        calls::SILENCE.set(settings.silence_after_shot);

        let controls = object(0);
        // SAFETY: the object is large enough, and all 0 is what its constructor makes of these fields.
        unsafe { game.function::<extern "win64" fn(usize)>(0x1_40f4_4cc0)(controls) };
        put(controls, 0x89, settings.runs);
        calls::HANDLERS.set([0x210, 0x238].map(|offset| get(controls, offset)));
        calls::FORBIDDEN.set([0; 2]);
        // When the first of two keys went down, which is a static variable there.
        put(0x1_45ad_45c0, 0, 0u64);
        // SAFETY: a place for the address of the only `PlayerControls`.
        unsafe { *game.global::<usize>(0x1_459d_a218) = controls };
        Self { game, controls, silence: settings.silence_after_shot }
    }

    pub fn set_stage(&mut self, stage: Stage) {
        STAGE.set(Some(stage));
        show();
    }

    pub fn with_stage<R>(&mut self, change: impl FnOnce(&mut Stage) -> R) -> R {
        let result = STAGE.with_borrow_mut(|stage| change(stage.as_mut().expect("there is a stage")));
        show();
        result
    }

    /// The game's text for a name.
    fn text(&self, name: &str) -> usize {
        let name = std::ffi::CString::new(name).expect("names are plain");
        let mut text = 0;
        // SAFETY: the constructor of `BSFixedString`.
        unsafe {
            self.game.function::<extern "win64" fn(*mut usize, *const c_char)>(0x1_41b4_1d40)(&mut text, name.as_ptr())
        };
        text
    }

    fn event(&self, input: Input) -> usize {
        /// The table of `ButtonEvent`. All other events tell their names in the same way.
        const EVENT: usize = 0x1_42d1_e238;
        let event = object(EVENT);
        let (kind, name) = match input {
            Input::Press(press) => {
                put(event, 0x38, [press.value, press.held]);
                (0u32, press.action)
            }
            Input::Mouse(way) => {
                put(event, 0x38, way);
                (1, Action::Look)
            }
            Input::Stick { action, position } => {
                put(event, 0x38, position);
                (4, action)
            }
            Input::Connection => {
                put(event, 0x10, 5u32);
                return event;
            }
        };
        put(event, 0x10, kind);
        put(event, 0x28, self.text(name.name()));
        event
    }

    pub fn frame(&mut self, inputs: &[Input], clock: u64, seconds: f32) -> State {
        CLOCK.set(clock);
        LOOK.set([0.0; 2]);
        // SAFETY: how long the frame takes.
        unsafe { *self.game.global::<f32>(0x1_45b5_b6d4) = seconds };
        let events: Vec<_> = inputs.iter().map(|&input| self.event(input)).collect();
        for pair in events.windows(2) {
            put(pair[0], 0x18, pair[1]);
        }
        let was_peaceful = now().is_peaceful;
        // SAFETY: the function gets its object and a list of events.
        unsafe {
            self.game.function::<extern "win64" fn(usize, usize)>(0x1_40f4_43b0)(
                self.controls,
                events.first().copied().unwrap_or(0),
            );
        }
        // `show` overwrites a silence of no length.
        if was_peaceful && !now().is_peaceful && self.silence > 0.0 {
            assert_eq!(get::<f32>(objects().player, 0xce0), self.silence);
        }
        for event in events {
            // SAFETY: made in `object`, and the handlers keep no events.
            drop(unsafe { Box::from_raw(event as *mut Memory) });
        }
        self.state()
    }

    fn state(&self) -> State {
        let controls = self.controls;
        let attack: usize = get(controls, 0x220);
        let was_held: f32 = get(attack, 0x64);
        State {
            movement: get(controls, 0x44),
            look: LOOK.get(),
            walks_on: get(controls, 0x88),
            runs: get(controls, 0x89),
            is_toggling_view: get(controls, 0x8a),
            may_look_around: get(controls, 0x8b),
            held: self.held(),
            attack_held: get(attack, 0x60),
            attack_was_held: (was_held >= 0.0).then_some(was_held),
            keys_down: [get(attack, 0x73), get(attack, 0x72)],
            remembers_used: get::<u32>(objects().player, 0xa5c) != get::<u32>(0x1_438c_ce04, 0),
        }
    }

    fn held(&self) -> HeldKeys {
        let is_held = |offset| get(get::<usize>(self.controls, offset), 0x20);
        HeldKeys { sprints: is_held(0x1f0), attacks: is_held(0x220), runs: is_held(0x228) }
    }

    /// Something happens between two frames. Saving gives what the game writes.
    pub fn happen(&mut self, happening: Happening, clock: u64) -> Option<HeldKeys> {
        CLOCK.set(clock);
        let controls = self.controls;
        // SAFETY: the functions of the game get the parts of the object that listen to each event, and events.
        unsafe {
            let listen = |address, part: usize, event: &Memory| {
                self.game.function::<extern "win64" fn(usize, usize, usize)>(address)(
                    controls + part,
                    event.address(),
                    0,
                );
            };
            let call = |address| self.game.function::<extern "win64" fn(usize)>(address)(controls);
            let mut event = Memory::new();
            match happening {
                Happening::MenuOpens | Happening::MenuCloses => {
                    event.set(8, matches!(happening, Happening::MenuOpens));
                    listen(0x1_40f4_2980, 0x18, &event);
                }
                Happening::Dialogue | Happening::Waiting(_) => {
                    let is_dialogue = matches!(happening, Happening::Dialogue);
                    event.set(0, self.text(if is_dialogue { "DialogueMenu" } else { "SitWaitMenu" }));
                    event.set(8, !matches!(happening, Happening::Waiting(false)));
                    listen(0x1_40f4_2820, 0x10, &event);
                }
                Happening::List(is_open) => {
                    event.set(0xb8, is_open);
                    listen(0x1_40f4_2a20, 0x38, &event);
                }
                Happening::Sits => {
                    event.set(0, objects().player);
                    listen(0x1_40f4_29b0, 0x20, &event);
                }
                Happening::MayNotMove => {
                    event.set(0, [0u32, 1]);
                    listen(0x1_40f4_29e0, 0x28, &event);
                }
                Happening::Blocked(is_blocked) => put(controls, 0x251, is_blocked),
                Happening::Saved => {
                    let mut bytes = [0u8; 3];
                    event.set(8, bytes.as_mut_ptr());
                    event.set(0x10, [3u32, 0]);
                    self.game.function::<extern "win64" fn(usize, usize)>(0x1_40f4_3e60)(controls, event.address());
                    let [sprints, attacks, runs] = bytes.map(|byte| byte != 0);
                    return Some(HeldKeys { sprints, attacks, runs });
                }
                Happening::Loaded(keys) => {
                    calls::SAVED.set([keys.sprints, keys.attacks, keys.runs]);
                    self.game.function::<extern "win64" fn(usize, usize)>(0x1_40f4_3f30)(controls, 0);
                }
                Happening::Reverted => call(0x1_40f4_3ff0),
                Happening::TogglingForgotten => call(0x1_40f4_37a0),
                Happening::HeldForgotten => call(0x1_40f4_3bf0),
            }
        }
        None
    }
}

/// Reads which action has which number: the game's list of names and letters for default objects.
fn read_codes(game: &Game) {
    const LIST: usize = 0x1_436e_bc50;
    const COUNT: usize = 0x18a;
    const ENTRY: usize = 0x20;
    let codes = (0..COUNT).map(|index| {
        // SAFETY: a list in the game's data.
        unsafe { game.global::<[u8; 4]>(LIST + index * ENTRY + 12).read() }
    });
    CODES.set(codes.collect());
}

fn make_objects(game: &Game) {
    use calls::*;

    let person: &[(usize, *const c_void)] = &[
        (0x188, is_used_long as *const c_void),
        (0x3e0, caster as *const c_void),
        (0x648, draw as *const c_void),
        (0x7f0, never as *const c_void),
    ];
    let player = object(functions(person));
    put(player, 0x128, functions(&[(0x120, seat as *const c_void)]));
    put(player, 0x58, functions(&[(8, points as *const c_void)]));
    let thing = object(functions(person));
    put(thing, 0x20, functions(&[]));
    // Nobody lets go of it for the last time.
    put(thing, 0x28, 0x200u32);
    let somebody_else = object(functions(person));
    put(somebody_else, 0x28, 0x200u32);
    let spells = functions(&[
        (0x3d8, takes_both_hands as *const c_void),
        (0x348, casting_type as *const c_void),
        (0x368, charge_time as *const c_void),
    ]);
    let hands = functions(&[(0xb0, hand_number as *const c_void)]);
    let made = Objects {
        player,
        thing,
        base: object(0),
        somebody_else,
        weapon: object(0),
        items: [object(0), object(0)],
        chosen: [object(spells), object(spells)],
        cast: [object(spells), object(spells)],
        casters: [object(hands), object(hands)],
        process: object(0),
        thrown: object(0),
        equipped: object(0),
        character: object(0),
        menus: object(0),
        topics: object(0),
        vats: object(0),
        pip_boy: object(0),
        video: object(0),
        menu_names: [object(0), object(0)],
    };
    put(made.thing, 0xe0, made.base);
    put(made.player, 0x300, made.process);
    // An equipped item is its form, its instance, and its index.
    let item = object(made.thrown);
    put(made.equipped, 0, item);
    put(made.thrown, 0x1a, 0x2bu8);

    let videos = object(0);
    put(videos, 0x18, made.video);
    let singletons = [
        (0x1_45aa_4388, made.player),
        (0x1_459d_6fd0, made.player),
        (0x1_458d_0898, made.menus),
        (0x1_458d_0780, object(0)),
        (0x1_458c_eb28, object(0)),
        (0x1_458c_eb30, made.topics),
        (0x1_458e_2a30, made.vats),
        (0x1_458e_2b30, object(0)),
        (0x1_459d_9dd0, made.pip_boy),
        (0x1_4659_3be8, videos),
        (0x1_458c_ee98, object(0)),
        (0x1_45a5_f668, object(0)),
        (0x1_45a5_fa60, object(0)),
        (0x1_458d_42c0, object(0)),
        (0x1_45a6_01b8, object(0)),
        (0x1_459d_bd50, made.thrown),
        (0x1_42c1_7510, calls::ticks as *const () as usize),
    ];
    for (place, address) in singletons {
        // SAFETY: the game keeps the address of each there.
        unsafe { *game.global::<usize>(place) = address };
    }
    OBJECTS.set(Some(made));
}
