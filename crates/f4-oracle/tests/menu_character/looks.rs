//! The menu for looks: both menus show the same, and the same changes give the same faces.

mod around;
mod opening;

use std::{collections::BTreeSet, fmt::Write as _};

use f4_core::{name::Name, random::Random};
use f4_forms::person::Looks;
use f4_platform::input::layers::Actions;
use f4_ui::{
    Movie, Object, Value,
    menu::Action,
    menus::looks::{self, Mode, Pick, Question, Stick},
    movie::Input,
};
use f4_world::{Message, MessageKind, Payload};
use glam::Vec3;

use self::{
    around::{ASKED, Engine, global, scene, with_world},
    opening::{Case, open},
};
use super::{
    people::{RACES, known, sorted},
    player::Running,
    stage::{
        Data, Ours, Picture, Theirs, action, both, button_event, differences, message, reaction, read, set_frame_time,
        set_gamepad, take_done,
    },
    world::{Address, call, get, lock, memory, name, set},
};

const ROOT: &str = "root1.LooksMenu_mc";

/// Everything in an object of a movie, in words.
fn deep(movie: &mut dyn Movie, value: &Value, members: &[&str]) -> String {
    let Value::Object(object) = value else { return format!("{value:?}") };
    let mut all = String::new();
    if movie.member(object, "length") != Value::Undefined {
        let items = f4_ui::objects::items(movie, object);
        for item in items {
            let _ = write!(all, "[{}] ", deep(movie, &item, members));
        }
        return all;
    }
    for member in members {
        let value = movie.member(object, member);
        if value != Value::Undefined {
            let _ = write!(all, "{member}: {} ", deep(movie, &value, members));
        }
    }
    all
}

fn regions_of(movie: &mut dyn Movie, root: &Object) -> String {
    const MEMBERS: [&str; 17] = [
        "name",
        "regionID",
        "banterFlavor",
        "axisArray",
        "presetCount",
        "presetIndex",
        "presetIntensity",
        "presetsSupportIntensity",
        "associatedPresetGroup",
        "headPart",
        "buttonMapping",
        "axisIndex",
        "isSlider",
        "axisSliderValue",
        "isScalingAxis",
        "axisScalingValue",
        "text",
    ];
    let regions = movie.member(root, "FacialBoneRegions");
    deep(movie, &regions, &MEMBERS)
}

/// What a movie shows. The size of everything together depends on the bar with buttons, which only ours has taken over.
fn picture(movie: &mut Running) -> Picture {
    const SIZE: std::ops::Range<usize> = 7..9;

    let mut picture = read(movie);
    for (_, values) in picture.iter_mut().take(2) {
        values.drain(SIZE);
    }
    picture
}

/// The first place where two texts differ, with what is around it.
fn first_difference(ours: &str, theirs: &str) -> Option<[String; 2]> {
    let same = ours.bytes().zip(theirs.bytes()).take_while(|(ours, theirs)| ours == theirs).count();
    let around = |text: &str| text.chars().skip(same.saturating_sub(300)).take(400).collect::<String>();
    (ours != theirs).then(|| [around(ours), around(theirs)])
}

/// The time in milliseconds, as both menus see it.
#[derive(Debug, Default)]
struct Clock {
    now: u32,
    /// The buttons of the mouse that are down.
    buttons: [bool; 2],
}

const INPUT: usize = 0x10;

fn input_of(theirs: &Theirs) -> Address {
    theirs.menu.wrapping_byte_add(INPUT)
}

fn give_button(theirs: &Theirs, event: Address) {
    call!(0x1_40b3_e300, (Address, Address), input_of(theirs), event);
}

/// An event for a key, whose name is also where keys that count again look for it.
fn key_event(action: &Action) -> Address {
    let event = button_event(action);
    set(event, 0x28, name(&action.name));
    event
}

/// A button of the mouse, as the game has it.
fn mouse_button(button: u32, value: f32, held: f32) -> Address {
    let event = key_event(&action("", value, held));
    set(event, 0x8, 1_u32);
    set(event, 0x30, button);
    event
}

/// How long the frame is that follows each step.
const LAST: u32 = 119;

/// Lets a frame pass in both. Times are so that nothing happens right at the end of one.
fn frame(ours: &mut Ours<Engine>, theirs: &mut Theirs, clock: &mut Clock, milliseconds: u32) {
    clock.now += milliseconds;
    let seconds = milliseconds as f32 / 1000.0;
    set_frame_time(seconds);
    // SAFETY: a number in the image, `appTimer.uiLastTime`.
    unsafe { (0x1_45b5_b6d8 as *mut u64).write(clock.now.into()) };
    if clock.buttons[0] {
        give_button(theirs, mouse_button(0, 1.0, 0.5));
    }
    for action in &ours.engine.held {
        give_button(theirs, key_event(action));
    }
    for stick in &ours.engine.sticks {
        let (side, place) = match stick {
            Stick::Left(place) => (11_u32, place),
            Stick::Right(place) => (12, place),
        };
        let event = memory(0x80);
        set(event, 0x10, 3_u32);
        set(event, 0x30, side);
        set(event, 0x38, *place);
        call!(0x1_40b3_eb60, (Address, Address), input_of(theirs), event);
    }
    let now = clock.now;
    both(
        ours,
        theirs,
        |ours| ours.advance(seconds),
        |theirs| call!(0x1_40b3_d880, (Address, f32, u64), theirs.menu, seconds, now.into()),
    );
}

/// Calls a function of the game from both movies.
fn call_both(ours: &mut Ours<Engine>, theirs: &mut Theirs, function: &str, arguments: &[Value]) {
    let (answer, expected) =
        both(ours, theirs, |ours| ours.call(function, arguments), |theirs| theirs.call(function, arguments));
    assert_eq!(answer, expected, "{function}{arguments:?}");
}

/// Lets both fill a list of their movie.
fn list_both(ours: &mut Ours<Engine>, theirs: &mut Theirs, arguments: &[Value]) {
    const MEMBERS: [&str; 2] = ["text", "applied"];
    let fill = |list: &Value| [std::slice::from_ref(list), arguments].concat();
    let ours = {
        let list = ours.movie.create_array(&[]);
        let answer = ours.call("GetFeatureData", &fill(&list));
        (answer, deep(&mut ours.movie, &list, &MEMBERS))
    };
    let theirs = {
        let list = theirs.movie.create_array(&[]);
        let answer = theirs.call("GetFeatureData", &fill(&list));
        (answer, deep(&mut theirs.movie, &list, &MEMBERS))
    };
    assert_eq!(ours, theirs, "the list of {arguments:?}");
}

/// Lets a call ask for what there is. The game's menu reads whatever is behind the last one, and the movie does not ask
/// for that.
fn keep_within(function: &str, arguments: &mut [Value], ours: &mut Ours<Engine>) {
    let count = match function {
        "SetDetailColor" => ours.call("GetDetailColorCount", &arguments[..2]).unsigned(),
        "ChangePreset" => {
            let list = ours.movie.create_array(&[]);
            ours.call("GetFeatureData", &[list.clone(), Value::Integer(6), arguments[0].clone()]);
            f4_ui::objects::items(&mut ours.movie, list.object().unwrap()).len() as u32
        }
        // All pairs of changes are for the first two axes.
        "ChangeBoneRegionMorphSlider" => 2,
        _ => return,
    };
    let last = if function == "SetDetailColor" { 2 } else { 1 };
    arguments[last] = Value::Unsigned(arguments[last].unsigned() % count.max(1));
}

/// Moves the mouse in both.
fn move_mouse(ours: &mut Ours<Engine>, theirs: &mut Theirs, random: &mut Random) -> String {
    let mut place = [random.below(1920) as f32, random.below(1080) as f32];
    if random.below(4) == 0 {
        // Right at the edge.
        place[random.below(2) as usize] = [0.0, 1079.0][random.below(2) as usize];
    }
    move_mouse_to(ours, theirs, place);
    format!("the mouse at {place:?}")
}

fn move_mouse_to(ours: &mut Ours<Engine>, theirs: &mut Theirs, place: [f32; 2]) {
    // SAFETY: a pointer in the image, which `with_world` has set.
    let cursor = unsafe { *(0x1_45a6_7210 as *const Address) };
    set(cursor, 0x24, place.map(|side| side as i32));
    both(
        ours,
        theirs,
        |ours| ours.with(|menu, reach| menu.point(Input::MouseMoved(place), reach)),
        |theirs| {
            let event = memory(0x40);
            set(event, 0x10, 1_u32);
            // `LooksMenu::ShouldHandleEvent` and `LooksMenu::HandleEvent`
            if call!(0x1_40b3_e2c0, (Address, Address) -> bool, input_of(theirs), event) {
                call!(0x1_40b3_e7f0, (Address, Address), input_of(theirs), event);
            }
        },
    );
}

/// Turns the camera around the body with the mouse, and changes how the body is built with a stick.
fn go_around_body(ours: &mut Ours<Engine>, theirs: &mut Theirs, clock: &mut Clock, random: &mut Random) -> String {
    const FACE: u32 = 1;
    const BODY: u32 = 2;

    let show = |ours: &mut Ours<Engine>, theirs: &mut Theirs, mode: u32| {
        let root = ours.root.clone();
        both(
            ours,
            theirs,
            |ours| ours.with(|_, reach| reach.movie.set_member(&root, "menuMode", mode.into())),
            |theirs| theirs.movie.set_member(&theirs.root, "menuMode", mode.into()),
        );
    };
    show(ours, theirs, BODY);
    if !clock.buttons[1] {
        press_mouse(ours, theirs, clock, 1);
    }
    let places = [(); 2].map(|()| [random.below(1920) as f32, random.below(1080) as f32]);
    for place in places {
        move_mouse_to(ours, theirs, place);
        ours.engine.sticks.push(Stick::Left([(); 2].map(|()| random.signed_unit() * 8.0)));
        frame(ours, theirs, clock, LAST);
    }
    press_mouse(ours, theirs, clock, 1);
    show(ours, theirs, FACE);
    format!("the mouse around the body: {places:?}")
}

/// Presses a button of the mouse, or lets it go.
fn click(ours: &mut Ours<Engine>, theirs: &mut Theirs, clock: &mut Clock, random: &mut Random) -> String {
    let button = random.below(2) as usize;
    press_mouse(ours, theirs, clock, button);
    format!("the button {button} {}", clock.buttons[button])
}

fn press_mouse(ours: &mut Ours<Engine>, theirs: &mut Theirs, clock: &mut Clock, button: usize) {
    let is_down = !clock.buttons[button];
    clock.buttons[button] = is_down;
    let event = mouse_button(button as u32, f32::from(u8::from(is_down)), if is_down { 0.0 } else { 0.5 });
    let pressed = action("", f32::from(u8::from(is_down)), if is_down { 0.0 } else { 0.5 });
    let input = Input::MouseButton { button: button as u8, is_down };
    both(
        ours,
        theirs,
        |ours| {
            ours.act(&pressed);
            ours.with(|menu, reach| menu.point(input, reach))
        },
        |theirs| give_button(theirs, event),
    );
}

/// Turns the wheel.
fn turn_wheel(ours: &mut Ours<Engine>, theirs: &mut Theirs, random: &mut Random) -> String {
    let by = if random.below(2) == 0 { 1.0 } else { -1.0 };
    let event = mouse_button(if by > 0.0 { 2048 } else { 2304 }, by * 120.0, 0.0);
    both(
        ours,
        theirs,
        |ours| {
            ours.act(&action("", by * 120.0, 0.0));
            ours.with(|menu, reach| menu.point(Input::Wheel(by), reach))
        },
        |theirs| give_button(theirs, event),
    );
    format!("the wheel {by}")
}

/// Holds a key for some frames.
fn hold_key(ours: &mut Ours<Engine>, theirs: &mut Theirs, clock: &mut Clock, random: &mut Random) -> String {
    const KEYS: [&str; 14] = [
        "Accept",
        "Cancel",
        "XButton",
        "YButton",
        "LShoulder",
        "RShoulder",
        "LTrigger",
        "RTrigger",
        "Left",
        "Right",
        "Up",
        "Down",
        "KeyLeft",
        "KeyRight",
    ];

    let key = KEYS[random.below(KEYS.len() as u32) as usize];
    let (press, release) = (action(key, 1.0, 0.0), action(key, 0.0, 0.7));
    let give = |ours: &mut Ours<Engine>, theirs: &mut Theirs, action: &Action| {
        let event = key_event(action);
        both(ours, theirs, |ours| ours.act(action), |theirs| give_button(theirs, event));
    };
    // Another key can be down already, and go up later.
    let other = (random.below(3) == 0).then(|| KEYS[random.below(KEYS.len() as u32) as usize]);
    if let Some(other) = other {
        give(ours, theirs, &action(other, 1.0, 0.0));
        // What it changed is only known here once it is shown, which must be before the player becomes the other one.
        frame(ours, theirs, clock, LAST);
    }
    give(ours, theirs, &press);
    let frames = random.below(6);
    for number in 0..frames {
        ours.engine.held.push(action(key, 1.0, 0.07 * (number + 1) as f32));
        frame(ours, theirs, clock, 68);
    }
    give(ours, theirs, &release);
    if let Some(other) = other {
        frame(ours, theirs, clock, LAST);
        give(ours, theirs, &action(other, 0.0, 0.8));
    }
    format!("the key {key} for {frames} frames, after {other:?}")
}

/// Puts something else under the cursor.
fn aim(ours: &mut Ours<Engine>, case: &Case, random: &mut Random) -> String {
    let pick = any_pick(random);
    aim_at(ours, case, pick);
    format!("the pick {pick:?}")
}

fn any_pick(random: &mut Random) -> Pick {
    let shades = [0, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90, 95, 100, 105, 110, 115, 120, 125, 130];
    match random.below(8) {
        0 => Pick::Nothing,
        1 => Pick::Hair,
        2 => Pick::Eyes,
        _ => Pick::Face(shades[random.below(shades.len() as u32) as usize]),
    }
}

/// What is under the cursor if it is on the brows, if there are some.
fn pick_of_brows(ours: &Ours<Engine>, case: &Case) -> Option<Pick> {
    /// What the tints of brows are for, as in `Region::tint_slot`.
    const BROWS: u16 = 23;

    let sex = case.sexes[ours.engine.person];
    let brows = known().regions(case.race)[sex].iter().find(|region| region.tint_slot == Some(BROWS))?.id;
    let mapping = looks::Mapping::read(known().mapping(case.race, sex), |region| region == brows);
    (0..256).find(|shade| mapping.region_of_shade(*shade) == Some(brows)).map(Pick::Face)
}

fn aim_at(ours: &mut Ours<Engine>, case: &Case, pick: Pick) {
    scene(|scene| scene.pick = pick);
    ours.engine.picked = Some(pick);
    // `LooksMenu::ThrowPick`
    call!(0x1_40b4_1210, (),);
    ours.engine.basics.note(format!("looks for hair {}", case.mode != Mode::Face));
}

/// Changes something as the movie does it, which remembers before how it was, and maybe takes it back.
fn change_and_go_back(
    ours: &mut Ours<Engine>,
    theirs: &mut Theirs,
    clock: &mut Clock,
    case: &Case,
    random: &mut Random,
) -> String {
    // By the numbers of `Work`.
    let work = random.below(8) as usize;
    let pick = match random.below(3) {
        0 => Pick::Eyes,
        // What is chosen there is a tint, and no shape.
        1 if work == 7 => pick_of_brows(ours, case).unwrap_or_default(),
        _ => any_pick(random),
    };
    aim_at(ours, case, pick);
    frame(ours, theirs, clock, LAST);
    let region = Value::Unsigned(ours.engine.region.unwrap_or(u32::MAX));
    let [amount, place] = [Value::Number(f64::from(random.unit())), Value::Unsigned(random.below(8))];
    let (function, mut arguments) = [
        ("WeightPointChange", vec![amount.clone(), amount.clone()]),
        ("ChangeBoneRegionAxis", vec![region.clone(), Value::Unsigned(random.below(9)), amount.clone()]),
        ("ChangeHairColor", vec![place.clone()]),
        ("ChangeHairStyle", vec![place.clone()]),
        ("ChangeBeard", vec![place.clone()]),
        ("SetDetailIntensity", vec![Value::Unsigned(random.below(8)), place.clone(), amount, false.into()]),
        ("ChangeColor", vec![place.clone()]),
        ("ChangePreset", vec![region.clone(), place]),
    ][work]
        .clone();
    keep_within(function, &mut arguments, ours);
    let (remember, go_back) =
        [("CreateUndoPoint", "UndoLastAction"), ("CreateSavePoint", "LoadLastSave")][random.below(2) as usize];
    call_both(ours, theirs, remember, &[Value::Unsigned(work as u32), region]);
    call_both(ours, theirs, function, &arguments);
    frame(ours, theirs, clock, LAST);
    let goes_back = random.below(3) != 0;
    if goes_back {
        call_both(ours, theirs, go_back, &[]);
    }
    format!("{pick:?}, {remember}, {function}{arguments:?}, back {goes_back}")
}

/// Answers what the player was asked last.
fn answer(ours: &mut Ours<Engine>, theirs: &mut Theirs, question: Question, random: &mut Random) -> String {
    let button = random.below(2);
    let callback = *lock(&ASKED);
    if let Some(message) = looks::answered(question, button) {
        // The question whether all is done ends in a message to the menu itself.
        if question == Question::Done {
            ours.engine.basics.messages.push(message);
        } else {
            ours.receive(&message);
        }
    }
    // `ExitConfirmCallback` and `ChangePresetConfirmCallback`
    let function = if question == Question::Done { 0x1_40b4_4460 } else { 0x1_40b4_4440 };
    call!(function, (usize, u8), callback, button as u8);
    if question == Question::Done && button != 0 {
        // The stack of menus makes this of the message, as the menu is open.
        let again = Message { menu: Name::new("LooksMenu"), kind: MessageKind::ShowAgain, payload: Payload::None };
        let (answer, expected) = both(ours, theirs, |ours| ours.receive(&again), |theirs| tell(theirs, 2));
        // Others below would get it from the game's menu, which does not matter to them.
        assert_eq!((answer, reaction(expected)), (f4_ui::Reaction::Handled, f4_ui::Reaction::PassOn));
    }
    format!("{question:?} answered with {button}")
}

/// Changes several things while a head is made, maybe with a point to go back to between them, and lets them happen.
fn change_while_loading(
    ours: &mut Ours<Engine>,
    theirs: &mut Theirs,
    clock: &mut Clock,
    random: &mut Random,
) -> String {
    const CHANGES: [&str; 5] =
        ["ChangeBeard", "ChangeHairStyle", "ChangeHairColor", "ChangeColor", "ChangePresetIntensity"];

    let mut done = String::new();
    let is_loading = |ours: &mut Ours<Engine>, is_loading| {
        ours.engine.scene.is_loading = is_loading;
        scene(|scene| scene.is_loading = is_loading);
    };
    is_loading(ours, true);
    for part in 0..2 {
        for _ in 0..random.below(4) {
            let (function, place) = (CHANGES[random.below(5) as usize], random.below(12));
            let value = if function == "ChangePresetIntensity" {
                Value::Number(f64::from(place) / 12.0)
            } else {
                Value::Unsigned(place)
            };
            _ = write!(done, "{function} {value:?}, ");
            call_both(ours, theirs, function, &[value]);
        }
        if part == 0 && random.below(3) != 0 {
            let work = random.below(8);
            _ = write!(done, "remember {work}, ");
            call_both(ours, theirs, "CreateSavePoint", &[Value::Unsigned(work), Value::Unsigned(u32::MAX)]);
        }
    }
    is_loading(ours, false);
    for _ in 0..random.below(4) {
        frame(ours, theirs, clock, LAST);
        // Something else can be changed at once between two frames.
        if random.below(2) == 0 {
            _ = write!(done, "another preset, ");
            call_both(ours, theirs, "ChangeCharacterPreset", &[false.into()]);
        }
    }
    done
}

/// Does one random thing in both menus, and says what.
fn step(ours: &mut Ours<Engine>, theirs: &mut Theirs, clock: &mut Clock, case: &Case, random: &mut Random) -> String {
    /// Multiples of 17, as no time that matters is one.
    const TIMES: [u32; 4] = [17, 34, 68, 119];

    match random.below(21) {
        0 | 1 => {
            let time = TIMES[random.below(4) as usize];
            frame(ours, theirs, clock, time);
            format!("{time} ms")
        }
        2 | 3 => move_mouse(ours, theirs, random),
        4 | 5 => click(ours, theirs, clock, random),
        6 => turn_wheel(ours, theirs, random),
        7..10 => hold_key(ours, theirs, clock, random),
        10 | 11 => {
            let stick = [(); 2].map(|()| random.signed_unit());
            let stick = if random.below(2) == 0 { Stick::Left(stick) } else { Stick::Right(stick) };
            ours.engine.sticks.push(stick);
            format!("{stick:?}")
        }
        12 | 13 => aim(ours, case, random),
        14 => {
            let (is_loading, is_moving) = (random.below(3) == 0, random.below(3) == 0);
            (ours.engine.scene.is_loading, ours.engine.scene.is_moving) = (is_loading, is_moving);
            scene(|scene| (scene.is_loading, scene.is_moving) = (is_loading, is_moving));
            let uses_gamepad = random.below(4) == 0;
            ours.engine.basics.uses_gamepad = uses_gamepad;
            set_gamepad(uses_gamepad);
            format!("loading {is_loading}, moving {is_moving}, a gamepad {uses_gamepad}")
        }
        15 if let Some(question) = ours.engine.asked.take() => answer(ours, theirs, question, random),
        18 => go_around_body(ours, theirs, clock, random),
        17 => change_while_loading(ours, theirs, clock, random),
        16 => change_and_go_back(ours, theirs, clock, case, random),
        _ => {
            let (function, mut arguments) = any_call(case, random);
            keep_within(function, &mut arguments, ours);
            if function == "GetFeatureData" {
                list_both(ours, theirs, &arguments);
            } else {
                call_both(ours, theirs, function, &arguments);
            }
            format!("{function}{arguments:?}")
        }
    }
}

/// Gives the game's menu a message of a kind.
fn tell(theirs: &Theirs, kind: u32) -> u32 {
    call!(0x1_40b3_d7a0, (Address, Address) -> u32, theirs.menu, message("LooksMenu", kind, &Data::Nothing))
}

/// Something that the movie can call.
fn any_call(case: &Case, random: &mut Random) -> (&'static str, Vec<Value>) {
    let regions = known().regions(case.race);
    let regions = regions[if case.has_two { random.below(2) as usize } else { case.sexes[0] }];
    let region = Value::Unsigned(regions[random.below(regions.len() as u32) as usize].id);
    let mut below = |limit: u32| random.below(limit);
    let [axis, group, place, color] = [Value::Unsigned(below(9)), below(8).into(), below(12).into(), below(8).into()];
    let feature = Value::Integer(below(7).cast_signed());
    let is_on = Value::Bool(below(2) == 0);
    let (choice, work, kind) = (Value::Unsigned(below(24)), Value::Integer(below(8).cast_signed()), below(42));
    // Percents, as the menu has.
    let amount = Value::Number((f64::from(random.below(101)) - 50.0) / 50.0);
    let part = Value::Number(f64::from(random.below(101)) / 100.0);
    match kind {
        0 => ("ConfirmAndCloseMenu", vec![]),
        1 => ("ChangeSex", vec![]),
        2 | 3 => ("ChangeCharacterPreset", vec![is_on]),
        4 => ("HighlightBoneRegion", vec![region]),
        5 => ("ClearBoneRegionTint", vec![]),
        // Regions of ghouls have some that the race does not, which the original does not survive.
        9 | 10 if case.race == RACES[0] => ("ChangeBoneRegionMorphSlider", vec![region, axis, amount]),
        6..11 => ("ChangeBoneRegionAxis", vec![region, axis, amount]),
        11 | 12 => ("ChangePreset", vec![region, place]),
        13 => ("ChangePresetIntensity", vec![part]),
        14 => ("GetLastCharacterPreset", vec![]),
        15 => ("StartBodyEdit", vec![]),
        16 => ("EndBodyEdit", vec![]),
        17 => ("SetSculptMode", vec![is_on]),
        18 => ("SetFeatureMode", vec![is_on]),
        19 => ("SetBumpersRepeat", vec![is_on]),
        20 => ("ChangeBeard", vec![choice]),
        21 => ("ChangeHairStyle", vec![choice]),
        22 => ("ChangeHairColor", vec![choice]),
        23 => ("ChangeColor", vec![choice]),
        24 => ("GetStepperMax", vec![feature, if is_on.is_true() { u32::MAX.into() } else { group }]),
        25 => ("GetStepperCurrent", vec![feature]),
        26 => ("NotifyForWittyBanter", vec![feature]),
        27 => ("SetHairHighlight", vec![is_on]),
        28 => ("CreateUndoPoint", vec![work, region]),
        29 => ("UndoLastAction", vec![]),
        30 => ("CreateSavePoint", vec![work, region]),
        31 => ("LoadLastSave", vec![]),
        32 => ("GetDetailIntensity", vec![group, place, is_on]),
        // What is only tried out is known by its place alone, and the movie takes it off before it shows another group.
        33 => ("SetDetailIntensity", vec![Value::Unsigned(3), place, part, true.into()]),
        34 => {
            // The movie never asks for more than everything, but only the lowest byte would be left of it.
            let strength = match random.below(4) {
                0 => 2.6_f32.into(),
                1 => 3e9_f32.into(),
                _ => Value::Number(random.unit().into()),
            };
            ("SetDetailIntensity", vec![group, place, strength, false.into()])
        }
        35 => match random.below(4) {
            0 => ("GetDetailColorCount", vec![group, place]),
            1 => ("GetDetailColor", vec![group, place]),
            2 => ("GetHasDetailsApplied", vec![]),
            _ => ("GetExtraGroupName", vec![group]),
        },
        36 => ("SetDetailColor", vec![group, place, color]),
        37 => ("ClearDetails", vec![]),
        39 => ("ClearPickData", vec![]),
        40 => ("ClearTemporaryDetail", vec![Value::Unsigned(3)]),
        38 => ("WeightPointChange", vec![part, amount]),
        _ => {
            let within = match feature.integer() {
                6 => region,
                _ if is_on.is_true() => u32::MAX.into(),
                _ => group,
            };
            ("GetFeatureData", vec![feature, within])
        }
    }
}

/// Compares everything that both did and have.
fn compare(ours: &mut Ours<Engine>, case: &Case, where_it_is: &str) {
    let (mut done, mut expected) = (ours.engine.basics.take_done(), take_done());
    // Ours does some things at the next frame, and both come together here.
    done.deeds.sort();
    expected.deeds.sort();
    assert_eq!(done, expected, "{where_it_is}");
    let their_scene = scene(|scene| scene.clone());
    assert_eq!(ours.engine.scene.lit, their_scene.lit, "{where_it_is}");
    if let (Some(ours), Some(theirs)) = (ours.engine.scene.target, their_scene.target) {
        // One looks at a point 100 away. The original turns it with other functions for sines.
        let distance = Vec3::from_array(ours).distance(Vec3::from_array(theirs));
        assert!(distance < 0.01, "{where_it_is}: {ours:?} and {theirs:?}");
    }
    // SAFETY: a byte in the image.
    let meets_camera = unsafe { (global::MEETS_CAMERA as *const bool).read() };
    assert_eq!(ours.engine.meets_camera, meets_camera, "{where_it_is}");
    // Tints wait while a head is made, and the game hears of them afterwards.
    let is_waiting = ours.engine.scene.is_loading;
    for (place, person) in case.people.iter().enumerate().filter(|_| !is_waiting) {
        if let Some(looks) = ours.engine.looks[place].clone() {
            // The same part can come first again, which is nothing to show. The order is compared at the end.
            let [ours, theirs] = [sorted(looks), known().looks(*person)].map(|mut looks| {
                looks.head_parts.sort();
                looks
            });
            assert_same_looks(&ours, &theirs, &format!("{where_it_is}, person {place}"));
        }
    }
}

fn assert_same_looks(ours: &Looks, theirs: &Looks, where_it_is: &str) {
    assert_eq!(ours.weight, theirs.weight, "{where_it_is}");
    assert_eq!(ours.head_parts, theirs.head_parts, "{where_it_is}");
    assert_eq!((ours.hair_color, ours.beard_color), (theirs.hair_color, theirs.beard_color), "{where_it_is}");
    assert_eq!(ours.face_shapes, theirs.face_shapes, "{where_it_is}");
    // The movie can make numbers that are none.
    assert_eq!(format!("{:?}", ours.face_bones), format!("{:?}", theirs.face_bones), "{where_it_is}");
    assert_eq!(ours.tints, theirs.tints, "{where_it_is}");
    assert_eq!(
        (ours.height, ours.face, ours.body_tint),
        (theirs.height, theirs.face, theirs.body_tint),
        "{where_it_is}"
    );
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_changes_give_the_same_face() {
    with_world(|world| {
        let (known, mut redraws, mut called) = (known(), 0, BTreeSet::new());
        for round in 0..24 {
            let random = &mut Random::new(round);
            set_gamepad(false);
            let (mut ours, mut theirs, case) = open(world, known, random, round.into());
            let mut clock = Clock::default();
            compare(&mut ours, &case, &format!("round {round}, at the beginning"));
            for number in 0..90 {
                let what = step(&mut ours, &mut theirs, &mut clock, &case, random);
                // What changed is shown at once, as enough time passes.
                frame(&mut ours, &mut theirs, &mut clock, LAST);
                ours.engine.last_presets[ours.engine.person] = ours.call("GetLastCharacterPreset", &[]);
                let where_it_is = format!("round {round}, step {number}: {what}");
                compare(&mut ours, &case, &where_it_is);
                called.extend(what.split_once('[').map(|(function, _)| function.to_owned()));
                if number % 6 == 5 {
                    let group = Value::Unsigned(number / 6 % 4);
                    let detail = vec![group.clone(), Value::Unsigned(number / 24)];
                    for (function, arguments) in [
                        ("GetExtraGroupName", vec![group]),
                        ("GetHasDetailsApplied", vec![]),
                        ("GetDetailColorCount", detail.clone()),
                        ("GetDetailColor", detail),
                    ] {
                        call_both(&mut ours, &mut theirs, function, &arguments);
                        called.insert(function.to_owned());
                    }
                    for feature in 0..6 {
                        call_both(&mut ours, &mut theirs, "GetStepperCurrent", &[Value::Integer(feature)]);
                    }
                    let root = ours.root.clone();
                    let regions = regions_of(&mut ours.movie, &root);
                    let root = theirs.root.clone();
                    let expected = regions_of(&mut theirs.movie, &root);
                    assert_eq!(first_difference(&regions, &expected), None, "{where_it_is}");
                    let different = differences(&picture(&mut ours.movie), &picture(&mut theirs.movie));
                    assert!(different.is_empty(), "{where_it_is}: {different:#?}");
                }
            }
            redraws += ours.engine.redraws;
            close(&mut ours, &mut theirs, &case);
        }
        assert!(redraws > 200, "{redraws}");
        let functions = looks::kind::<Engine>().functions;
        let missing: Vec<_> = functions.iter().filter(|function| !called.contains(&***function)).collect();
        assert!(missing.is_empty(), "nobody called {missing:?}");
    });
}

/// Closes both, and lets the game's menu do what it does when it is gone.
fn close(ours: &mut Ours<Engine>, theirs: &mut Theirs, case: &Case) {
    let hide = Message { menu: Name::new("LooksMenu"), kind: MessageKind::Hide, payload: Payload::None };
    let (answer, expected) = both(ours, theirs, |ours| ours.receive(&hide), |theirs| tell(theirs, 3));
    assert_eq!(answer, reaction(expected));
    assert!(ours.engine.layers.allow_actions(Actions::POINT_OF_VIEW));
    // `LooksMenu::~LooksMenu`
    call!(0x1_40b3_ced0, (Address), theirs.menu);

    let (person, looks) = ours.engine.finished.take().unwrap();
    let [first, second] = looks.map(|looks| looks.map(|looks| sorted(*looks)));
    // What `Change::Finish` says: who the player is now, and who looks like whom.
    let (player, husband) = if person == 1 { (second, first) } else { (first, None) };
    let player = player.unwrap();
    let sex = |person: Address| (get::<u32>(person, 0x70) & 1) as usize;
    let [their_player, _, their_husband] = case.people;
    assert_eq!(sex(their_player), if person == 1 { 1 } else { case.sexes[0] });
    let same = |ours: &Looks, theirs: Address, what: &str| assert_same_looks(ours, &known().looks(theirs), what);
    same(&player, their_player, "the player at the end");
    if let Some(husband) = husband {
        same(&husband, their_husband, "the husband at the end");
    }
    if matches!(case.mode, Mode::Beginning | Mode::Everything) {
        same(&player, case.spouses[sex(their_player)], "the one of the couple that the player is");
    }
    let mut done = ours.engine.basics.take_done();
    done.deeds.push("0 is dressed".into());
    if matches!(case.mode, Mode::Hair | Mode::Face) {
        done.deeds.push("0 stands up".into());
    }
    let mut expected = take_done();
    done.deeds.sort();
    expected.deeds.sort();
    assert_eq!(done, expected);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn looks_is_the_same_kind_of_menu() {
    with_world(|world| {
        let (mut ours, mut theirs, case) = open(world, known(), &mut Random::new(0), 0);
        assert_eq!(ours.behavior.features - f4_ui::menu::Features::HAS_BUTTONS, theirs.features());
        assert_eq!(ours.behavior.depth, theirs.depth());
        ours.engine.basics.take_done();
        take_done();
        close(&mut ours, &mut theirs, &case);
    });
}
