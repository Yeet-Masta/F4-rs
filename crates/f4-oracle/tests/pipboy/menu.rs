//! The same calls of the movie, keys, sticks, movements of the mouse and messages for the game's `PipboyMenu` and ours.
//!
//! Each side has its arm behind it, which does random things in between. The pages are not there: their functions only
//! write down that they were called.

use std::{
    cell::RefCell,
    collections::BTreeSet,
    ffi::{CString, c_char, c_void},
    mem,
    rc::Rc,
};

use f4_core::{name::Name, random::Random};
use f4_oracle::game::{Game, text};
use f4_platform::input::{
    controls::Context,
    event::Signal,
    gamepad::{Direction, Side},
};
use f4_ui::{
    Calls, Features, Menu, Movie, Object, Reaction, Value,
    cursor::Cursor,
    menu::{Action, Behavior, Reach, Surface},
    movie::Input,
    pipboy::{
        Pipboy,
        data::{Group, New},
        menu::{self, Event, Host, Part, PipboyMenu, Request},
        pages::Page,
        screen::{self, Disturbance},
    },
};
use f4_world::{Message, MessageKind, Payload, ReferenceKey};

use super::{
    arm::{self, Ours, block, outside, step},
    original::{call, field, fixed, name_at, nothing, set_field, with_replaced},
};

type Log = Rc<RefCell<Vec<String>>>;

/// What the mouse points to on the screen in space, and how large the movie is.
const TOUCHED: [f32; 2] = [0.5, 0.25];
const BENT: [f32; 2] = [0.01, 0.02];
const SIZE: [i32; 2] = [800, 600];

impl Host for Ours {
    fn pipboy(&mut self) -> &mut Pipboy {
        &mut self.pipboy
    }

    fn random(&mut self) -> &mut Random {
        &mut self.random
    }

    fn request(&mut self, request: Request) {
        let line = match request {
            Request::Sound(name) => format!("sound {name}"),
            Request::MenuSound(name) => format!("menu sound {name}"),
            Request::Disturb(Disturbance::Roll { .. }) => "roll".into(),
            Request::Disturb(Disturbance::Shudder { .. }) => "shudder".into(),
            Request::Disturb(Disturbance::Burst { intensity, .. }) => format!("burst {}", intensity == 1.0),
            Request::StopEffects => "stop effects".into(),
            Request::Tutorial(name) => format!("tutorial {name}"),
            Request::TurnModel(angle) => format!("model {angle}"),
            Request::KeepKeys(is_on) => format!("keep keys {is_on}"),
            // Compared as a state, and with the constructor.
            Request::ShowModel(_) | Request::Open(_) => return,
        };
        self.world.note(line);
    }

    fn touch(&self, _: [i32; 2]) -> Option<[f32; 2]> {
        let place = [0, 1].map(|axis| (BENT[axis] + TOUCHED[axis]) * SIZE[axis] as f32);
        outside(|outside| outside.menu.is_touched).then_some(place)
    }
}

/// A part of a page that writes down what it hears.
struct Notes {
    group: Group,
    log: Log,
    has_radio_mode: bool,
}

impl Notes {
    fn note(&self, line: impl Into<String>) {
        self.log.borrow_mut().push(line.into());
    }
}

impl Part<Ours> for Notes {
    fn group(&self) -> Group {
        self.group
    }

    fn show(&mut self, _: &Object, _: &mut Reach<'_, Ours>) {
        self.note(format!("shows {}", self.group as u32));
    }

    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, Ours>) -> Value {
        let numbers: Vec<_> =
            arguments.iter().filter(|value| !matches!(value, Value::Object(_) | Value::Null)).map(shown).collect();
        match function {
            // What the original keeps of these is a number for the map.
            "ShowQuestOnMap" | "ShowWorkshopOnMap" => return Value::Undefined,
            "SetQuestActive" | "RegisterMap" | "SortItemList" | "ToggleRadioStationActiveStatus" => self.note(function),
            "onInvItemSelection" => self.note(format!("{function} {}", numbers[0])),
            _ => self.note(format!("{function} {}", numbers.join(" ")).trim_end()),
        }
        let allows = outside(|outside| outside.menu.allows);
        if function == "FastTravel" && allows {
            reach.engine.pipboy.arm.destination = Some(ReferenceKey::default());
            let message = Message { menu: Name::new("PipboyMenu"), kind: MessageKind::Hide, payload: Payload::None };
            reach.engine.messages.push(message);
        }
        allows.into()
    }

    fn hear(&mut self, event: Event, _: &mut Reach<'_, Ours>) {
        let group = self.group as u32;
        match event {
            Event::Opened | Event::Closed => {}
            Event::Entered | Event::Left if self.group == Group::Radio => {
                let enters = event == Event::Entered;
                if mem::replace(&mut self.has_radio_mode, enters) != enters {
                    self.note("radio mode");
                }
                self.note(format!("{} {group}", if enters { "hears" } else { "deaf" }));
            }
            Event::Entered => self.note(format!("hears {group}")),
            Event::Left if self.group == Group::Inventory => {
                self.note("no model");
                self.note(format!("deaf {group}"));
            }
            Event::Left => self.note(format!("deaf {group}")),
            Event::Tab(tab) if self.group == Group::Inventory => self.note(format!("tab {tab}")),
            Event::Tab(_) => {}
            Event::ItemsChanged => self.note("items changed"),
            Event::Stick(side, [right, up]) => self.note(format!("stick {} {right} {up}", side == Side::Left)),
        }
    }
}

fn shown(value: &Value) -> String {
    match value {
        Value::Bool(value) => value.to_string(),
        Value::Integer(value) => value.to_string(),
        Value::Unsigned(value) => value.to_string(),
        Value::Number(value) => (*value as f32).to_string(),
        Value::Text(value) => value.to_string(),
        other => panic!("not compared: {other:?}"),
    }
}

/// A movie that writes down what is done to it.
struct Screen {
    log: Log,
}

impl Movie for Screen {
    fn variable(&mut self, path: &str) -> Value {
        assert_eq!(path, "root1.Menu_mc");
        Object::new(1).into()
    }
    fn member(&mut self, _: &Object, _: &str) -> Value {
        Value::Undefined
    }
    fn set_member(&mut self, object: &Object, name: &str, value: Value) {
        assert_eq!(object.number(), 2);
        self.log.borrow_mut().push(format!("set {name} {}", shown(&value)));
    }
    fn create_object(&mut self, _: Option<&str>) -> Value {
        Value::Undefined
    }
    fn create_array(&mut self, _: &[Value]) -> Value {
        Value::Undefined
    }
    fn create_function(&mut self, _: &str) -> Value {
        Value::Undefined
    }
    fn elements(&mut self, _: &Object) -> Vec<Value> {
        Vec::new()
    }
    fn invoke(&mut self, object: &Object, function: &str, arguments: &[Value], _: &mut dyn Calls) -> Value {
        assert_eq!(object.number(), 1);
        // In the game, one of its own events carries this to the movie.
        let arguments: Vec<_> = arguments.iter().map(shown).collect();
        self.log.borrow_mut().push(format!("invoke {function} {}", arguments.join(" ")).trim_end().into());
        Value::Undefined
    }
    fn input(&mut self, input: Input, _: &mut dyn Calls) {
        let Input::MouseMoved([x, y]) = input else { panic!("only places are changed") };
        self.log.borrow_mut().push(format!("mouse 1 {x} {y}"));
    }
    fn advance(&mut self, _: f32, _: &mut dyn Calls) {}
    fn resize(&mut self, _: [u32; 2]) {}
}

// The game's side.

/// What the menu of the game finds in the place of the rest of the game.
pub struct Outside {
    menu: usize,
    /// The names of the functions of the movie, by number.
    functions: Vec<(String, u32)>,
    random: Random,
    is_touched: bool,
    /// What a page answers when it is asked whether something is possible.
    allows: bool,
    is_available: bool,
    /// Why the model of an item is not to be seen.
    reasons: BTreeSet<String>,
    is_visible: bool,
    /// The groups whose changes the pages want to hear of.
    hearing: BTreeSet<u32>,
    layer: [usize; 2],
}

impl Default for Outside {
    fn default() -> Self {
        Self {
            menu: 0,
            functions: Vec::new(),
            random: Random::new(1),
            is_touched: false,
            allows: false,
            is_available: true,
            reasons: BTreeSet::new(),
            is_visible: false,
            hearing: BTreeSet::new(),
            layer: [0; 2],
        }
    }
}

fn note(what: impl Into<String>) {
    outside(|outside| outside.world.note(what));
}

/// Where the parts of pages are in the menu, in the order of their groups.
const PARTS: [usize; 10] = [0x110, 0x130, 0x148, 0x160, 0x178, 0x190, 0x1a8, 0x1c0, 0x220, 0x240];

mod instead {
    use super::*;

    macro_rules! notes {
        ($($name:ident($($argument:ident: $type:ty),*) => $format:literal;)*) => {$(
            pub unsafe extern "win64" fn $name(_: usize $(, $argument: $type)*) {
                note(format!($format));
            }
        )*};
    }
    notes! {
        stimpak() => "UseStimpak";
        radaway() => "UseRadaway";
        stop_perk_sound() => "StopPerkSound";
        perk_sound(perk: u32) => "PlayPerkSound {perk}";
        select(item: i32) => "SelectItem {item}";
        show_selection(item: i32) => "onInvItemSelection {item}";
        show_model(item: i32) => "updateItem3D {item}";
        quick_key(item: i32, key: u32) => "SetQuickkey {item} {key}";
        drop_item(item: i32, count: u32) => "ItemDrop {item} {count}";
        sort() => "SortItemList";
        examine(item: i32) => "ExamineItem {item}";
        hide_items() => "onComponentViewToggle true";
        show_items() => "onComponentViewToggle false";
        activate_quest() => "SetQuestActive";
        objectives() => "onQuestSelection";
        register_map() => "RegisterMap";
        unregister_map() => "UnregisterMap";
        refresh_markers(marker: u32) => "RefreshMapMarkers {marker}";
        has_marker() => "HasSetPlayerMarkerRequest";
        set_marker(x: f32, y: f32) => "SetPlayerMarker {x} {y}";
        clear_marker() => "ClearPlayerMarker";
        center_marker(is_on: bool) => "CenterMarkerRequest {is_on}";
        new_tab(tab: u32) => "tab {tab}";
        items_changed() => "items changed";
        left_stick(right: f32, up: f32) => "stick true {right} {up}";
        right_stick(right: f32, up: f32) => "stick false {right} {up}";
        no_model() => "no model";
        add_keys(context: u32) => "keys {context}";
        remove_keys(context: u32) => "no keys {context}";
        roll() => "roll";
        shudder() => "shudder";
        large_burst() => "burst true";
        small_burst() => "burst false";
        stop_effects() => "stop effects";
    }

    pub unsafe extern "win64" fn favorite(component: u32) {
        note(format!("ToggleComponentFavorite {component}"));
    }
    pub unsafe extern "win64" fn may_travel(marker: u32) -> bool {
        note(format!("CheckHardcoreModeFastTravel {marker}"));
        outside(|outside| outside.menu.allows)
    }
    pub unsafe extern "win64" fn travel(_: usize, marker: u32) -> bool {
        note(format!("FastTravel {marker}"));
        outside(|outside| outside.menu.allows)
    }
    pub unsafe extern "win64" fn place_to_go(_: usize, handle: *mut u32, _: u32) -> *mut u32 {
        // SAFETY: the game wants to have a handle.
        unsafe { *handle = 77 };
        handle
    }
    pub unsafe extern "win64" fn play_radio(_: bool, _: bool) {
        note("ToggleRadioStationActiveStatus");
    }
    pub unsafe extern "win64" fn radio_mode(radio: usize) {
        const IS_ON: usize = 0x18;
        note("radio mode");
        // SAFETY: the game gives the part for the radio in its menu.
        unsafe { set_field(radio, IS_ON, !field::<bool>(radio, IS_ON)) };
    }
    pub unsafe extern "win64" fn hear(_: usize, _: usize, group: u32) {
        note(format!("hears {group}"));
        outside(|outside| outside.menu.hearing.insert(group));
    }
    pub unsafe extern "win64" fn deaf(_: usize, _: usize, group: u32) {
        note(format!("deaf {group}"));
        outside(|outside| outside.menu.hearing.remove(&group));
    }
    /// `UpdateData` of each part.
    pub unsafe extern "win64" fn show(part: usize) {
        let menu = outside(|outside| outside.menu.menu);
        let group = PARTS.iter().position(|place| menu + place == part).expect("a part of the menu");
        note(format!("shows {group}"));
    }
    pub unsafe extern "win64" fn is_available(_: usize) -> bool {
        outside(|outside| outside.menu.is_available)
    }
    pub unsafe extern "win64" fn name_function(_: usize, name: *const u8, number: u32) {
        // SAFETY: the game gives a name from its image.
        let name = unsafe { text(name) };
        outside(|outside| outside.menu.functions.push((name, number)));
    }

    /// A value of Scaleform, as [`shown`] writes ours.
    unsafe fn value(place: usize) -> String {
        // SAFETY: the kind, which says what is there.
        unsafe {
            match field::<u32>(place, 8) & 0x8f {
                2 => field::<bool>(place, 0x10).to_string(),
                3 => field::<i32>(place, 0x10).to_string(),
                4 => field::<u32>(place, 0x10).to_string(),
                other => panic!("a value of kind {other}"),
            }
        }
    }
    pub unsafe extern "win64" fn set_member(_: usize, object: usize, name: *const u8, new: usize, _: bool) -> bool {
        assert_eq!(object, 2);
        // SAFETY: the game gives a name and a value.
        note(unsafe { format!("set {} {}", text(name), value(new)) });
        true
    }
    pub unsafe extern "win64" fn invoke(
        _: usize,
        object: usize,
        _: usize,
        name: *const u8,
        arguments: usize,
        count: usize,
        _: bool,
    ) -> bool {
        assert_eq!(object, 1);
        // SAFETY: the game gives a name and so many values.
        let (name, arguments) = unsafe {
            let arguments: Vec<_> = (0..count).map(|index| value(arguments + index * 0x20)).collect();
            (text(name), arguments)
        };
        note(format!("invoke {name} {}", arguments.join(" ")).trim_end());
        true
    }
    pub unsafe extern "win64" fn assign(value: usize, other: usize) -> usize {
        // SAFETY: values of Scaleform without a count of who has them.
        unsafe { set_field(value, 0, field::<[u64; 4]>(other, 0)) };
        value
    }

    pub unsafe extern "win64" fn sound(name: *const u8) {
        // SAFETY: the game gives a name.
        let name = unsafe { text(name) };
        // What one hears of the Pip-Boy in power armor belongs to `Effect::Active`.
        if !name.starts_with("UIPipBoyAccessPowerArmor") {
            note(format!("sound {name}"));
        }
    }
    pub unsafe extern "win64" fn menu_sound(name: *const u8) {
        // SAFETY: the game gives a name.
        note(format!("menu sound {}", unsafe { text(name) }));
    }
    pub unsafe extern "win64" fn tutorial(_: usize, event: usize) {
        // SAFETY: the event begins with its name.
        note(format!("tutorial {}", unsafe { name_at(event) }));
    }
    pub unsafe extern "win64" fn random(min: i32, max: i32) -> i32 {
        outside(|outside| outside.menu.random.integer_between(min, max))
    }
    pub unsafe extern "win64" fn turn_model(_: usize, angle: *const f32) {
        // SAFETY: the game gives a point.
        note(format!("model {}", unsafe { *angle }));
    }
    pub unsafe extern "win64" fn hide_model(_: usize, reason: usize) {
        // SAFETY: the game gives a name.
        let reason = unsafe { name_at(reason) };
        outside(|outside| outside.menu.reasons.insert(reason));
    }
    pub unsafe extern "win64" fn unhide_model(_: usize, reason: usize) {
        // SAFETY: the game gives a name.
        let reason = unsafe { name_at(reason) };
        outside(|outside| outside.menu.reasons.remove(&reason));
    }
    pub unsafe extern "win64" fn set_visible(_: usize, is_visible: bool) {
        outside(|outside| outside.menu.is_visible = is_visible);
    }

    /// `IMenu::ProcessMessage`, which hands the mouse to the movie and passes on everything else.
    pub unsafe extern "win64" fn receive(_: usize, message: usize) -> u32 {
        // SAFETY: the game gives a message, and one with something for the movie has an event.
        unsafe {
            if field::<u32>(message, 0x10) == 5 {
                let event = field::<usize>(message, 0x18);
                match field::<u32>(event, 0) {
                    1 => note(format!("mouse 1 {} {}", field::<f32>(event, 8), field::<f32>(event, 12))),
                    kind => note(format!("mouse {kind}")),
                }
            }
        }
        2
    }
    pub unsafe extern "win64" fn wants_key(_: usize, event: usize) -> bool {
        // SAFETY: the game gives the event of a button: whether it is down, and since when.
        let (value, held) = unsafe { (field::<f32>(event, 0x38), field::<f32>(event, 0x3c)) };
        (value != 0.0 && held == 0.0) || (value == 0.0 && held >= 0.0)
    }
    /// `IMenu::HandleEvent` with a movie that wants no key.
    pub unsafe extern "win64" fn take_key(menu: usize, event: usize) {
        type Release = unsafe extern "win64" fn(usize, usize) -> bool;
        // SAFETY: the event of a button, with its name, and `PipboyMenu::OnButtonEventRelease`.
        unsafe {
            let name = event + NAME;
            note(format!("invoke ProcessUserEvent {} {}", name_at(name), field::<f32>(event, 0x38) != 0.0));
            let release = mem::transmute::<usize, Release>(0x1_40b9_5530);
            if field::<f32>(event, 0x38) == 0.0 && release(menu, name) {
                set_field(event, 0x24, 2_u32);
            }
        }
    }
    pub unsafe extern "win64" fn name_of_event(event: usize) -> usize {
        event + NAME
    }
    /// The data of a message, if it has some.
    pub unsafe extern "win64" fn data(message: usize) -> usize {
        // SAFETY: a made-up message.
        if unsafe { field::<bool>(message, HAS_DATA) } { message } else { 0 }
    }
    pub unsafe extern "win64" fn new_layer(_: usize, layer: *mut usize, _: usize) {
        // SAFETY: the game gives the place for a layer of its own.
        outside(|outside| unsafe { *layer = outside.menu.layer.as_ptr() as usize });
    }
    pub unsafe extern "win64" fn keep_keys(_: usize, _: u32, _: u32, _: bool, _: u32) {
        note("keep keys true");
    }
    pub unsafe extern "win64" fn release_layer(_: usize) -> u32 {
        note("keep keys false");
        1
    }

    pub unsafe extern "win64" fn touch(_: usize, _: bool, _: f32, _: f32) -> bool {
        outside(|outside| outside.menu.is_touched)
    }
    pub unsafe extern "win64" fn place(x: *mut f32, y: *mut f32) {
        // SAFETY: the game wants to have two numbers.
        unsafe { (*x, *y) = (TOUCHED[0], TOUCHED[1]) };
    }
    pub unsafe extern "win64" fn bend(x: *mut f32, y: *mut f32) {
        // SAFETY: the game wants to have two numbers.
        unsafe { (*x, *y) = (BENT[0], BENT[1]) };
    }
    pub unsafe extern "win64" fn view(_: usize, view: *mut [i32; 2]) {
        // SAFETY: the description of a view begins with its size.
        unsafe { *view = SIZE };
    }
    pub unsafe extern "win64" fn one() -> usize {
        1
    }
    /// What draws the menu on a thing in space, with that thing.
    pub unsafe extern "win64" fn renderer(_: usize) -> *const [usize; 0x40] {
        const { &[1; 0x40] }
    }
    /// A place with the address of an object.
    pub unsafe extern "win64" fn armor() -> *const usize {
        const { &1 }
    }
}

/// Where a made-up event of a button has its name.
const NAME: usize = 0x28;
/// Where a made-up message says whether it has data.
const HAS_DATA: usize = 0x100;

fn replacements() -> Vec<(usize, *const c_void)> {
    let mut all = arm::replacements();
    // Here one hears the Pip-Boy.
    all.retain(|(address, _)| *address != 0x1_412b_e2b0 && *address != 0x1_40ae_5ca0);
    all.extend([
        (0x1_40ae_5ca0, instead::renderer as *const c_void),
        (0x1_40b9_f8c0, instead::stimpak as *const c_void),
        (0x1_40b9_f970, instead::radaway as *const c_void),
        (0x1_40b9_fa80, instead::stop_perk_sound as *const c_void),
        (0x1_40b9_fa00, instead::perk_sound as *const c_void),
        (0x1_40b8_e470, instead::select as *const c_void),
        (0x1_40b8_e200, instead::show_selection as *const c_void),
        (0x1_40b8_e390, instead::show_model as *const c_void),
        (0x1_40b8_ef30, instead::quick_key as *const c_void),
        (0x1_40b8_e5e0, instead::drop_item as *const c_void),
        (0x1_40b8_eb40, instead::sort as *const c_void),
        (0x1_40b8_e4b0, instead::examine as *const c_void),
        (0x1_40b8_e950, instead::hide_items as *const c_void),
        (0x1_40b8_e980, instead::show_items as *const c_void),
        (0x1_40b8_f140, instead::favorite as *const c_void),
        (0x1_40b9_9880, instead::activate_quest as *const c_void),
        (0x1_40b9_9680, instead::objectives as *const c_void),
        (0x1_40b8_5d60, instead::register_map as *const c_void),
        (0x1_40b8_5e00, instead::unregister_map as *const c_void),
        (0x1_40b9_4e10, instead::refresh_markers as *const c_void),
        (0x1_40b9_69b0, instead::may_travel as *const c_void),
        (0x1_40b8_5e40, instead::travel as *const c_void),
        (0x1_40c2_36d0, instead::place_to_go as *const c_void),
        (0x1_40b8_5f30, instead::has_marker as *const c_void),
        (0x1_40b8_8120, instead::set_marker as *const c_void),
        (0x1_40b8_8100, instead::clear_marker as *const c_void),
        (0x1_40b8_7be0, instead::center_marker as *const c_void),
        (0x1_40cc_1cf0, nothing as *const c_void),
        (0x1_40cc_1b90, instead::play_radio as *const c_void),
        (0x1_40b9_b250, instead::radio_mode as *const c_void),
        (0x1_40b8_e890, nothing as *const c_void),
        (0x1_40b8_e9e0, nothing as *const c_void),
        (0x1_40b8_e920, instead::new_tab as *const c_void),
        (0x1_40b8_eed0, instead::items_changed as *const c_void),
        (0x1_40b8_8260, instead::left_stick as *const c_void),
        (0x1_40b8_83b0, instead::right_stick as *const c_void),
        (0x1_4128_c6e0, instead::no_model as *const c_void),
        (0x1_40c0_64b0, instead::hear as *const c_void),
        (0x1_40c0_64e0, instead::deaf as *const c_void),
        (0x1_40c0_6470, instead::is_available as *const c_void),
        (0x1_4211_0390, instead::name_function as *const c_void),
        (0x1_420d_05e0, instead::set_member as *const c_void),
        (0x1_420b_1d20, instead::invoke as *const c_void),
        (0x1_420b_9c80, nothing as *const c_void),
        (0x1_420b_9c30, nothing as *const c_void),
        (0x1_40a0_1aa0, instead::assign as *const c_void),
        (0x1_412b_e2b0, instead::sound as *const c_void),
        (0x1_412b_e320, instead::menu_sound as *const c_void),
        (0x1_40b1_4510, instead::tutorial as *const c_void),
        (0x1_41b1_2de0, instead::random as *const c_void),
        (0x1_40c2_0960, instead::roll as *const c_void),
        (0x1_40c2_0900, instead::shudder as *const c_void),
        (0x1_40c2_0840, instead::large_burst as *const c_void),
        (0x1_40c2_08a0, instead::small_burst as *const c_void),
        (0x1_412c_0b80, instead::stop_effects as *const c_void),
        (0x1_41b2_85a0, instead::add_keys as *const c_void),
        (0x1_41b2_8690, instead::remove_keys as *const c_void),
        (0x1_4204_43b0, nothing as *const c_void),
        (0x1_4211_3b70, nothing as *const c_void),
        (0x1_4128_bf60, instead::turn_model as *const c_void),
        (0x1_40b8_7b20, nothing as *const c_void),
        (0x1_4210_eed0, nothing as *const c_void),
        (0x1_4128_b720, instead::hide_model as *const c_void),
        (0x1_4128_b670, instead::unhide_model as *const c_void),
        (0x1_4210_f6c0, instead::set_visible as *const c_void),
        (0x1_4210_ee50, instead::receive as *const c_void),
        (0x1_4210_f6f0, instead::wants_key as *const c_void),
        (0x1_4210_f730, instead::take_key as *const c_void),
        (0x1_41b2_0a70, instead::new_layer as *const c_void),
        (0x1_41b2_1fc0, instead::keep_keys as *const c_void),
        (0x1_41b2_2460, instead::release_layer as *const c_void),
        (0x1_40cb_ce70, nothing as *const c_void),
        (0x1_41c9_3980, instead::one as *const c_void),
        (0x1_412c_1820, nothing as *const c_void),
        (0x1_412c_1830, instead::touch as *const c_void),
        (0x1_412c_1780, instead::place as *const c_void),
        (0x1_412c_17d0, instead::bend as *const c_void),
        (0x1_4127_ac70, instead::armor as *const c_void),
    ]);
    all
}

fn functions<const COUNT: usize>(own: [(usize, usize); COUNT]) -> usize {
    let mut functions = vec![nothing as *const () as usize; 0x40];
    for (index, function) in own {
        functions[index] = function;
    }
    functions.leak().as_ptr() as usize
}

struct Theirs<'a> {
    arm: arm::Theirs<'a>,
    menu: usize,
    of_message: usize,
    of_event: usize,
}

const PAGE: usize = 0x1_45a6_8260;
const TABS: usize = 0x1_45a6_8268;
/// The layer of keys that the game has while the player turns the arm.
const LAYER: usize = 0x1_45a6_82a0;
/// What the object of the menu with the functions for keys and sticks begins with.
const KEYS: usize = 0x10;

impl<'a> Theirs<'a> {
    fn new(game: &'a Game) -> Self {
        let arm = arm::Theirs::new(game);
        let menu = block();
        let (player_of_movie, world, nodes) = (block(), block(), block());
        let of_part = functions([(2, instead::show as *const () as usize)]);
        // SAFETY: a made-up menu, with the values of Scaleform for its place in the movie and for what it shows, and
        // global variables of the game.
        unsafe {
            for part in PARTS {
                set_field(menu, part, of_part);
                set_field(menu, part + 8, [menu + 0xf0, menu + 0x20]);
            }
            for (value, kind, number) in [(0x20, 0xa_u32, 1_usize), (0xf0, 0, 0)] {
                set_field(menu, value, 1_usize);
                set_field(menu, value + 8, kind);
                set_field(menu, value + 16, number);
            }
            set_field(player_of_movie, 0, functions([(0x68 / 8, instead::view as *const () as usize)]));
            set_field(menu, 0x40, player_of_movie);
            set_field(world, 0x140, nodes);
            set_field(0x1_45aa_4358, 0, world);
            set_field(PAGE, 0, 0_u32);
            set_field(TABS, 0, [0_u32; 5]);
            // Whether a stick was held, and the layer of keys of another test.
            set_field(0x1_45a6_833c, 0, false);
            set_field(LAYER, 0, 0_usize);
            // The manager of data, the one of keys, and the one of layers, which are only handed on.
            for global in [0x1_458d_0af0, 0x1_459d_a210, 0x1_458d_0780, 0x1_45a6_01b0] {
                set_field(global, 0, nodes);
            }
        }
        outside(|outside| {
            outside.menu.menu = menu;
            outside.menu.hearing.insert(Group::PlayerInfo as u32);
        });
        call!(game, 0x1_40b9_3d30, (usize), menu);
        let of_message = functions([(2, instead::data as *const () as usize)]);
        let of_event = functions([(2, instead::name_of_event as *const () as usize)]);
        Self { arm, menu, of_message, of_event }
    }

    fn call(&self, number: u32, arguments: &[Value]) -> Option<bool> {
        let values: Vec<[u64; 4]> = arguments.iter().map(scaleform).collect();
        let (mut parameters, mut result) = ([0_u64; 7], [0_u64; 4]);
        parameters[0] = result.as_mut_ptr() as u64;
        parameters[4] = values.as_ptr() as u64;
        parameters[5] = values.len() as u64;
        parameters[6] = number.into();
        call!(self.arm.game, 0x1_40b9_4080, (usize, *mut u64), self.menu, parameters.as_mut_ptr());
        (result[1] == 2).then_some(result[2] & 0xff != 0)
    }

    fn receive(&self, kind: u32, name: &str, truth: bool, has_data: bool, event: usize) -> u32 {
        let message = block();
        // SAFETY: the fields of a message and of its data.
        unsafe {
            set_field(message, 0, self.of_message);
            set_field(message, 0x10, kind);
            set_field(message, 0x18, event);
            set_field(message, 0x20, fixed(self.arm.game, name));
            set_field(message, 0x28, truth);
            set_field(message, HAS_DATA, has_data);
        }
        call!(self.arm.game, 0x1_40b9_35c0, (usize, usize) -> u32, self.menu, message)
    }

    /// Whether keys and sticks are for the menu.
    fn takes_keys(&self) -> bool {
        call!(self.arm.game, 0x1_40b9_4e50, (usize) -> bool, self.menu + KEYS)
    }

    fn key(&self, name: &str, value: f32, held: f32) -> bool {
        let event = block();
        // SAFETY: the fields of a `ButtonEvent`.
        unsafe {
            set_field(event, 0, self.of_event);
            set_field(event, NAME, fixed(self.arm.game, name));
            set_field(event, 0x38, value);
            set_field(event, 0x3c, held);
        }
        call!(self.arm.game, 0x1_40b9_4eb0, (usize, usize), self.menu + KEYS, event);
        // SAFETY: as above.
        unsafe { field::<u32>(event, 0x24) == 2 }
    }

    fn stick(&self, is_left: bool, position: [f32; 2], before: u32, now: u32) {
        let event = block();
        // SAFETY: the fields of a `ThumbstickEvent`.
        unsafe {
            set_field(event, 0x30, if is_left { 11_u32 } else { 12 });
            set_field(event, 0x38, position);
            set_field(event, 0x40, [before, now]);
        }
        call!(self.arm.game, 0x1_40b9_5210, (usize, usize), self.menu + KEYS, event);
    }

    fn toggle(&self, name: &str, is_open: bool) {
        let event = [fixed(self.arm.game, name), usize::from(is_open)];
        call!(
            self.arm.game,
            0x1_40b9_5620,
            (usize, *const usize, usize) -> u32,
            self.menu + 0xe0,
            event.as_ptr(),
            0
        );
    }
}

/// The value of Scaleform for one of ours. Objects are lists, but for the one that the movie shows.
fn scaleform(value: &Value) -> [u64; 4] {
    let (kind, bits) = match *value {
        Value::Bool(value) => (2, value.into()),
        Value::Integer(value) => (3, u64::from(value.cast_unsigned())),
        Value::Unsigned(value) => (4, value.into()),
        Value::Number(value) => (5, value.to_bits()),
        Value::Text(ref text) => {
            let text = CString::new(&**text).expect("no zero bytes");
            (6, text.into_raw().cast::<c_char>() as u64)
        }
        Value::Object(ref object) => (if object.number() == 2 { 8 } else { 9 }, object.number()),
        Value::Undefined | Value::Null => (0, 0),
    };
    [1, kind, bits, 0]
}

/// Arguments that a function may be called with: mostly the right ones.
fn arguments(function: &str, random: &mut Random) -> Vec<Value> {
    let list = || Value::from(Object::new(3));
    let small = random.below(6);
    let (integer, unsigned) = (Value::Integer(small as i32 - 1), Value::Unsigned(small));
    let flag = Value::Bool(small % 2 == 0);
    let mut all = match function {
        "PlaySound" => vec!["UITest".into()],
        "PopulatePipboyInfoObj" => vec![Object::new(2).into()],
        // For a sixth page, the game reads beyond its list of tabs. We stay where we are.
        "onNewPage" => vec![Value::Unsigned(small % 5)],
        "onNewTab"
        | "PlayPerkSound"
        | "ToggleComponentFavorite"
        | "ShowQuestOnMap"
        | "ShowWorkshopOnMap"
        | "FastTravel"
        | "CheckHardcoreModeFastTravel"
        | "RefreshMapMarkers" => vec![unsigned],
        "SelectItem" | "updateItem3D" | "ExamineItem" => vec![integer],
        "onComponentViewToggle" | "onShowHotKeys" | "CenterMarkerRequest" | "onModalOpen" => vec![flag],
        "onInvItemSelection" => vec![integer, list(), list(), list()],
        "SetQuickkey" | "ItemDrop" => vec![integer, unsigned],
        "onQuestSelection" => vec![list(), list(), list()],
        "SetPlayerMarker" => vec![0.25_f64.into(), 1.5_f64.into()],
        "SortItemList" | "SetQuestActive" | "RegisterMap" | "ToggleRadioStationActiveStatus" => vec![list()],
        _ => vec![],
    };
    // These two are not checked by the game, and would read beyond what there is.
    let is_checked = !matches!(function, "CheckHardcoreModeFastTravel" | "RefreshMapMarkers");
    match random.below(12) {
        0 if is_checked => all.push(list()),
        1 if is_checked => {
            all.pop();
        }
        // Another kind. Which kind of number it is does not count for us.
        2 if is_checked && function != "PopulatePipboyInfoObj" && !all.is_empty() => {
            let index = random.below(all.len() as u32) as usize;
            all[index] = Value::Null;
        }
        _ => {}
    }
    all
}

/// Our menu, with what it finds while it works.
struct Mine {
    menu: PipboyMenu<Ours>,
    movie: Screen,
    behavior: Behavior,
    cursor: Cursor,
    open: Vec<Name>,
    wants_to_walk: bool,
}

impl Mine {
    fn with<R>(&mut self, engine: &mut Ours, work: impl FnOnce(&mut PipboyMenu<Ours>, &mut Reach<'_, Ours>) -> R) -> R {
        let Self { menu, movie, behavior, cursor, open, .. } = self;
        work(menu, &mut Reach { movie, engine, behavior, cursor, open, functions: &[], added: &[] })
    }
}

/// Moves a stick for both menus. The directions are the game's numbers.
fn move_stick(
    mine: &mut Mine,
    ours: &mut Ours,
    theirs: &Theirs<'_>,
    seconds: f32,
    is_left: bool,
    position: [f32; 2],
    [before, now]: [u32; 2],
) {
    const DIRECTIONS: [Option<Direction>; 5] =
        [None, Some(Direction::Up), Some(Direction::Right), Some(Direction::Down), Some(Direction::Left)];
    let signal = Signal::Stick {
        side: if is_left { Side::Left } else { Side::Right },
        position,
        before: DIRECTIONS[before as usize],
        now: DIRECTIONS[now as usize],
    };
    let is_taken = mine.with(ours, |menu, reach| menu.stick(&signal, seconds, reach));
    assert_eq!(is_taken, theirs.takes_keys());
    if is_taken {
        theirs.stick(is_left, position, before, now);
    }
}

/// Sends the same message to both menus.
fn send(random: &mut Random, mine: &mut Mine, ours: &mut Ours, theirs: &Theirs<'_>) -> (String, bool) {
    let flag = random.below(2) == 1;
    let message = |kind, payload| Message { menu: Name::new("PipboyMenu"), kind, payload };
    let (kind, name, payload) = match random.below(8) {
        0 => (MessageKind::Show, "", Payload::Bool(true)),
        1 => (MessageKind::Show, "", Payload::None),
        2 => (MessageKind::Hide, "", Payload::None),
        3 if random.below(4) == 0 => (MessageKind::Hide, "", Payload::Bool(true)),
        4 if random.below(4) == 0 => (MessageKind::Hide, "ClosingAllMenus", Payload::Text("ClosingAllMenus".into())),
        5 => (MessageKind::Update, "OnPipboyOpening", Payload::Text("OnPipboyOpening".into())),
        6 => {
            let name = "TerminalRenderOverride";
            (MessageKind::Update, name, Payload::Named(Name::new(name), Box::new(Payload::Bool(flag))))
        }
        _ => (MessageKind::InventoryUpdate, "", Payload::Unsigned(1)),
    };
    let (number, truth) = match (kind, &payload) {
        (MessageKind::Show, _) => (1, payload == Payload::Bool(true)),
        (MessageKind::Hide, _) => (3, payload == Payload::Bool(true)),
        (MessageKind::Update, _) => (0, flag),
        _ => (7, false),
    };
    let sent = message(kind, payload.clone());
    let reaction = mine.with(ours, |menu, reach| menu.receive(&sent, reach));
    let has_data = payload != Payload::None;
    let answer = theirs.receive(number, name, truth, has_data, 0);
    // What opens and closes a menu is not passed on, so there the game does not tell these two apart.
    assert_eq!(reaction == Reaction::Refused, answer == 1, "{sent:?}");
    let closed = kind == MessageKind::Hide && reaction != Reaction::Refused;
    if number == 1 && truth {
        // The pages that one does not see hear on here, which changes nothing that one sees.
        let seen = ours.pipboy.pages.page.groups();
        let is_seen = |group: &u32| seen.iter().any(|seen| *seen as u32 == *group);
        let info = Group::PlayerInfo as u32;
        outside(|outside| outside.menu.hearing.retain(|group| *group == info || is_seen(group)));
    }
    (format!("{sent:?}"), closed)
}

/// Presses a key, or lets it go, for both menus.
fn press(random: &mut Random, ends_turning: bool, mine: &mut Mine, ours: &mut Ours, theirs: &Theirs<'_>) -> String {
    let name = ["Select", "Select", "Cancel", "Pipboy", "ZoomIn", "ZoomOut", "Accept"][random.below(7) as usize];
    let (value, held) = [(1.0, 0.0), (0.0, 0.2), (1.0, 0.5)][random.below(3) as usize];
    let (name, value, held) = if ends_turning { ("Select", 0.0, 0.2) } else { (name, value, held) };
    let action = Action { name: Name::new(name), value, held, is_forbidden: false };
    let is_wanted = mine.menu.wants(&action);
    let mut is_taken = false;
    // A key that is only held reaches nobody, as we do not wait for it.
    if is_wanted {
        ours.flush();
        ours.world.note(format!("invoke ProcessUserEvent {name} {}", action.is_new()));
        is_taken = mine.with(ours, |menu, reach| menu.act(&action, reach));
    }
    assert_eq!(is_wanted, theirs.takes_keys() && held != 0.5, "{name}");
    if is_wanted {
        assert_eq!(is_taken, theirs.key(name, value, held), "{action:?}");
    }
    format!("the key {action:?}")
}

/// Calls a function of both menus, as the movie does.
fn call_both(random: &mut Random, mine: &mut Mine, ours: &mut Ours, theirs: &Theirs<'_>) -> String {
    let functions = outside(|outside| outside.menu.functions.clone());
    let (name, number) = &functions[random.below(functions.len() as u32) as usize];
    if name == "toggleMovementToDirectional" {
        mine.wants_to_walk ^= true;
    }
    let arguments = match &**name {
        "toggleMovementToDirectional" => vec![mine.wants_to_walk.into()],
        name => arguments(name, random),
    };
    let result = mine.with(ours, |menu, reach| menu.call(name, &arguments, reach));
    let result = if let Value::Bool(result) = result { Some(result) } else { None };
    assert_eq!(result, theirs.call(*number, &arguments), "the answer to {name}");
    format!("{name} {arguments:?}")
}

/// Opens or closes a menu in front of both.
fn toggle_both(random: &mut Random, mine: &mut Mine, theirs: &Theirs<'_>) -> String {
    const MENUS: [&str; 7] =
        ["BookMenu", "Console", "ExamineMenu", "LevelUpMenu", "PipboyHolotapeMenu", "TerminalMenu", "HUDMenu"];
    let name = MENUS[random.below(7) as usize];
    let is_open = !mine.open.contains(&Name::new(name));
    // These two are never open together. When one closes, the game would forget that the other hides the menu.
    let hiding = ["ExamineMenu", "PipboyHolotapeMenu"];
    if is_open && hiding.contains(&name) && hiding.iter().any(|name| mine.open.contains(&Name::new(name))) {
        return "nothing".into();
    }
    if is_open {
        mine.open.push(Name::new(name));
    } else {
        mine.open.retain(|open| **open != *name);
    }
    theirs.toggle(name, is_open);
    // The game hides the list of things once more behind a program, and we say so with the model.
    outside(|outside| outside.world.log.borrow_mut().retain(|line| !line.starts_with("onComponentView")));
    format!("the menu {name}, {is_open}")
}

/// Does one thing with both menus. Returns what it was, and whether the menus are closed now.
fn act(random: &mut Random, mine: &mut Mine, ours: &mut Ours, theirs: &Theirs<'_>, seconds: f32) -> (String, bool) {
    let flag = random.below(2) == 1;
    let message = |kind, payload| Message { menu: Name::new("PipboyMenu"), kind, payload };
    // Who turns the arm lets go of the key some time.
    let ends_turning = ours.pipboy.arm.is_turning() && random.below(5) == 0;
    let what = match if ends_turning { 9 } else { random.below(20) } {
        0..9 => call_both(random, mine, ours, theirs),
        9..11 => press(random, ends_turning, mine, ours, theirs),
        11..13 => {
            let position = [0; 2].map(|_| random.between(-1.0, 1.0));
            let position = match random.below(4) {
                0 => [0.0; 2],
                1 => [position[0].signum(), position[1]],
                _ => position,
            };
            let (before, now) = (random.below(2) * random.below(5), random.below(5));
            move_stick(mine, ours, theirs, seconds, flag, position, [before, now]);
            format!("the left stick {flag}, {position:?}, {before} to {now}")
        }
        13 => {
            let is_down = random.below(2) == 1;
            let (input, kind) = match random.below(3) {
                0 => (Input::MouseMoved([3.0, 4.0]), 1_u32),
                1 => (Input::MouseButton { button: 0, is_down }, if is_down { 2 } else { 3 }),
                _ => (Input::Wheel(1.0), 4),
            };
            if mine.with(ours, |menu, reach| menu.point(input, reach)) != Reaction::Refused {
                ours.world.note(if kind == 1 { "mouse 1 3 4".into() } else { format!("mouse {kind}") });
            }
            let event = block();
            // SAFETY: the kind and the place of an event of the mouse.
            unsafe {
                set_field(event, 0, kind);
                set_field(event, 8, [3.0_f32, 4.0]);
            }
            theirs.receive(5, "", false, true, event);
            format!("{input:?}")
        }
        14 => {
            return send(random, mine, ours, theirs);
        }
        15 => {
            let uses_gamepad = !ours.world.uses_gamepad;
            (ours.world.uses_gamepad, ours.world.has_gamepad) = (uses_gamepad, uses_gamepad || flag);
            theirs.arm.set_world(&ours.world, seconds);
            let sent = message(MessageKind::InputDeviceChanged, Payload::None);
            mine.with(ours, |menu, reach| menu.receive(&sent, reach));
            theirs.receive(11, "", false, false, 0);
            format!("another device, a gamepad {uses_gamepad}")
        }
        16 => toggle_both(random, mine, theirs),
        _ => {
            let mut arm = mem::take(&mut ours.pipboy.arm);
            let what = step(random, &mut arm, ours, &theirs.arm, seconds);
            ours.pipboy.arm = arm;
            // It can begin and end to turn the arm without a key, and then no key has to be given back.
            let layer = outside(|outside| outside.menu.layer.as_ptr() as usize);
            // SAFETY: where the game keeps the layer of keys for this.
            unsafe { set_field(LAYER, 0, if ours.pipboy.arm.is_turning() { layer } else { 0 }) };
            what
        }
    };
    (what, false)
}

/// A frame: both menus hand to the movie what is different in random groups.
fn pass_frame(random: &mut Random, mine: &mut Mine, ours: &mut Ours, theirs: &Theirs<'_>, seconds: f32) {
    let is_available = random.below(8) != 0;
    outside(|outside| outside.menu.is_available = is_available);
    let tree = &mut ours.pipboy.tree;
    let status = tree.group(Group::Status);
    tree.insert(status, Name::new("IsDataUnavailable"), !is_available);
    let changed: Vec<_> = Group::ALL.into_iter().filter(|_| random.below(5) == 0).collect();
    for group in &changed {
        let entry = tree.group(*group);
        tree.push(entry, New::Object);
        tree.insert(entry, Name::new("text"), New::Object);
    }
    mine.with(ours, |menu, reach| menu.update(seconds, reach));

    let game = theirs.arm.game;
    // SAFETY: how long the frame is.
    unsafe { set_field(0x1_45b5_b6d0, 0, seconds) };
    call!(game, 0x1_40b9_3c80, (usize, f32, u64), theirs.menu, seconds, 0);
    // This comes in the game whenever a menu is on top.
    theirs.receive(0, "", false, false, 0);
    for group in changed.into_iter().map(|group| group as u32) {
        if outside(|outside| outside.menu.hearing.contains(&group)) {
            call!(game, 0x1_40ba_0030, (usize) -> u32, theirs.menu + PARTS[group as usize]);
        }
    }
}

/// Messages wait until the menu is done, so their place among everything else means nothing. Neither does the order of
/// what the movie and the game do with a key.
fn sorted(log: &Log) -> (Vec<String>, Vec<String>) {
    let (messages, mut others): (Vec<_>, Vec<_>) = log.take().into_iter().partition(|line| line.starts_with("message"));
    if others.iter().any(|line| line.starts_with("invoke ProcessUserEvent")) {
        others.sort();
    }
    (messages, others)
}

#[test]
#[ignore = "needs the game"]
fn the_menu_does_the_same() {
    /// What has to happen at least once, or else this would prove less than it says.
    const ALL: [&str; 17] = [
        "roll",
        "shudder",
        "burst true",
        "burst false",
        "radio mode",
        "stick true",
        "stick false",
        "keep keys true",
        "keep keys false",
        "invoke gotoPrevTab",
        "invoke gotoNextTab",
        "invoke onRightThumbstickInput",
        "invoke TryToSetPage",
        "invoke ProcessUserEvent L3",
        "mouse 1",
        "mouse 3",
        "items changed",
    ];
    let mut missing: Vec<String> = ALL.map(String::from).to_vec();
    with_replaced(&replacements(), |game| {
        for seed in 1..=300 {
            let random = &mut Random::new(seed);
            let mut ours = Ours::default();
            let theirs = Theirs::new(game);
            let log = Rc::clone(&ours.world.log);
            let part = |group: &Group| -> Box<dyn Part<Ours>> {
                Box::new(Notes { group: *group, log: Rc::clone(&log), has_radio_mode: false })
            };
            let settings = game.settings(0);
            ours.pipboy.screen = game.settings(0);
            let parts = Group::ALL[..10].iter().map(part).collect();
            let kind = menu::kind::<Ours>(settings, Vec::new);
            let mut mine = Mine {
                menu: PipboyMenu::new(settings, parts),
                movie: Screen { log: Rc::clone(&ours.world.log) },
                behavior: kind.behavior,
                cursor: Cursor::default(),
                open: Vec::new(),
                wants_to_walk: false,
            };
            // The movie does this first.
            let begins = [Value::from(Object::new(2))];
            theirs.arm.set_world(&ours.world, 0.1);
            mine.with(&mut ours, |menu, reach| menu.call("PopulatePipboyInfoObj", &begins, reach));
            theirs.call(2, &begins);
            let _ = ours.pipboy.tree.take_changes();
            if seed % 10 == 0 {
                // A stick that is held on the map still changes the tab of the next page.
                for page in [Page::Map, Page::Data] {
                    let page = [Value::from(page as u32)];
                    mine.with(&mut ours, |menu, reach| menu.call("onNewPage", &page, reach));
                    theirs.call(3, &page);
                    move_stick(&mut mine, &mut ours, &theirs, 0.1, true, [1.0, 0.0], [0, 0]);
                }
            }
            for count in 0..60 {
                // The game forgets what keys a gamepad needs if it is changed without a message.
                let gamepads = (ours.world.uses_gamepad, ours.world.has_gamepad);
                arm::change_world(&mut ours.world, random);
                (ours.world.uses_gamepad, ours.world.has_gamepad) = gamepads;
                let (is_touched, allows) = (random.below(3) != 0, random.below(2) == 1);
                outside(|outside| (outside.menu.is_touched, outside.menu.allows) = (is_touched, allows));
                let seconds = random.between(0.001, 0.1);
                theirs.arm.set_world(&ours.world, seconds);

                let (what, is_closed) = act(random, &mut mine, &mut ours, &theirs, seconds);
                ours.flush();
                let what = format!("{what}, series {seed}, step {count}");
                if is_closed {
                    // The destructor of the game gives back keys, and comes later.
                    // It does not end the turning of the arm, and the next time nothing could be done with the menu.
                    let ends_turning = |line: &str| line == "keep keys false" && !ours.pipboy.arm.is_turning();
                    log.borrow_mut().retain(|line| !line.starts_with("no keys") && !ends_turning(line));
                    assert!(!ours.pipboy.arm.is_turning(), "{what}");
                }
                let theirs_log = outside(|outside| Rc::clone(&outside.world.log));
                for line in theirs_log.borrow().iter() {
                    missing.retain(|event| !line.starts_with(&**event));
                }
                assert_eq!(sorted(&log), sorted(&theirs_log), "{what}");
                if is_closed {
                    break;
                }
                pass_frame(random, &mut mine, &mut ours, &theirs, seconds);
                ours.flush();
                assert_eq!(sorted(&log), sorted(&theirs_log), "the frame after {what}");
                compare(&mine, &ours, &theirs, &what);
            }
        }
    });
    assert!(missing.is_empty(), "never seen: {missing:?}");
}

fn compare(mine: &Mine, ours: &Ours, theirs: &Theirs<'_>, what: &str) {
    let pages = ours.pipboy.pages;
    // SAFETY: global variables of the game, and fields of its menu and of its `UI`.
    let (page, tabs, flags, walks, name) = unsafe {
        let walks = field::<u32>(theirs.arm.interface, 0x200) > 0;
        (field::<u32>(PAGE, 0), field::<[u32; 5]>(TABS, 0), field::<u32>(theirs.menu, 0x58), walks, theirs.menu + 0x48)
    };
    assert_eq!((pages.page as u32, Page::ALL.map(|page| pages.tab(page))), (page, tabs), "page and tabs after {what}");
    let features = mine.behavior.features;
    assert_eq!(features.contains(Features::SHOWS_CURSOR), flags & 4 != 0, "the mouse after {what}");
    assert_eq!(features.contains(Features::DRAWS_CURSOR), flags & 0x1_0000 != 0, "where the mouse is after {what}");
    assert_eq!(features.contains(Features::WALKING_IS_DIRECTION), walks, "walking after {what}");
    outside(|outside| {
        assert_eq!(mine.behavior.is_hidden, !outside.menu.is_visible, "hidden after {what}");
    });
    if let Surface::Screen = mine.behavior.surface {
        // SAFETY: the name of what the menu is drawn on. Nobody has said it to the made-up menu at the start.
        let surface = unsafe { name_at(name) };
        assert_eq!(surface, "", "where it is drawn after {what}");
    }
}

#[test]
#[ignore = "needs the game"]
fn the_movie_finds_the_same_functions() {
    with_replaced(&replacements(), |game| {
        let _theirs = Theirs::new(game);
        let names: Vec<_> = outside(|outside| outside.menu.functions.iter().map(|(name, _)| name.clone()).collect());
        let kind = menu::kind::<Ours>(game.settings(0), Vec::new);
        assert_eq!(kind.functions, names);
        assert_eq!(names.len(), 39);
    });
}

/// The numbers of each disturbance, and which one comes when.
#[test]
#[ignore = "needs the game"]
fn the_screen_is_disturbed_the_same() {
    /// Where the effect has the strength and fading of static, the strength and length of shaking, when that began, and
    /// the count and rate of rolling.
    const FIELDS: [usize; 6] = [0x44, 0x48, 0x5c, 0x60, 0x58, 0x64];
    thread_local! {
        static EFFECT: usize = block();
        static ROLL: RefCell<(i32, bool)> = RefCell::default();
    }
    unsafe extern "win64" fn effect(_: usize) -> usize {
        EFFECT.with(|effect| *effect)
    }
    unsafe extern "win64" fn roll(_: i32, _: i32) -> i32 {
        ROLL.with_borrow(|(roll, _)| *roll)
    }
    unsafe extern "win64" fn sound(_: usize) {
        ROLL.with_borrow_mut(|(_, is_heard)| *is_heard = true);
    }
    use screen::Event::{Detail, Opened, OtherMap, Page, Tab};

    let functions: [(usize, *const c_void); 4] = [
        (0x1_40ae_5ca0, instead::one as *const c_void),
        (0x1_40ae_6a40, effect as *const c_void),
        (0x1_41b1_2de0, roll as *const c_void),
        (0x1_412b_e2b0, sound as *const c_void),
    ];
    with_replaced(&functions, |game| {
        for seed in 0..40 {
            let settings: screen::Settings = game.settings(seed);
            let limits = [settings.tab_variation, settings.page_variation].map(|limit| limit.saturating_sub(1));
            let rolls = (0..100).chain(limits).chain([settings.tab_variation, settings.page_variation]);
            for (number, roll) in (0..5_u32).flat_map(|number| rolls.clone().map(move |roll| (number, roll))) {
                ROLL.set((roll, false));
                let effect = EFFECT.with(|effect| *effect);
                const UNTOUCHED: f32 = -12345.0;
                for place in FIELDS {
                    // SAFETY: a made-up effect.
                    unsafe { set_field(effect, place, UNTOUCHED) };
                }
                call!(game, 0x1_40c2_0720, (usize, u32), 0, number);
                // SAFETY: as above.
                let numbers = FIELDS.map(|place| unsafe { field::<f32>(effect, place) }.to_bits());

                let event = [Opened, Tab, Page, Detail, OtherMap][number as usize];
                let (disturbance, is_heard) = settings.disturbance(event, roll);
                let mut expected = [UNTOUCHED; 6];
                match disturbance {
                    Some(Disturbance::Burst { intensity, fading }) => {
                        expected[..2].copy_from_slice(&[intensity, fading]);
                    }
                    Some(Disturbance::Shudder { intensity, duration }) => {
                        expected[2..4].copy_from_slice(&[intensity, duration]);
                    }
                    Some(Disturbance::Roll { count, rate }) => expected[4..].copy_from_slice(&[count, rate]),
                    None => {}
                }
                let heard = ROLL.with_borrow(|(_, is_heard)| *is_heard);
                assert_eq!((expected.map(f32::to_bits), is_heard), (numbers, heard), "{event:?} with {roll}");
            }
        }
        game.settings::<screen::Settings>(0);
    });
}

/// The keys that go straight to a page.
#[test]
#[ignore = "needs the game"]
fn keys_choose_the_same_page() {
    with_replaced(&[], |game| {
        let mut pages = Pipboy::default().pages;
        for name in ["QuickMap", "Pipboy", "QuickStats", "QuickRadio", "QuickInventory", "Jump", "QuickData"] {
            pages.choose(Name::new(name));
            call!(game, 0x1_40b9_57c0, (*const usize), &fixed(game, name));
            // SAFETY: a number of the game.
            assert_eq!(pages.page as u32, unsafe { field::<u32>(PAGE, 0) }, "{name}");
        }
    });
}

/// What the game's menu is like when it is made, and what it takes from the keys.
#[test]
#[ignore = "needs the game"]
fn the_menu_is_of_the_same_kind() {
    /// Is drawn on a thing in space.
    const ON_MODEL: u32 = 0x8000;
    /// The app on a phone can go on.
    const ALLOWS_PHONE: u32 = 0x80_0000;
    const FEATURES: [(u32, Features); 4] = [
        (0x1, Features::PAUSES),
        (0x100, Features::IS_UPDATED),
        (0x2000, Features::SHOWS_ITEMS),
        (0x20_0000, Features::SHOWN_UNDER_PAUSE),
    ];
    let mut all = replacements();
    let left_out = [
        // Opening the movie, its bar with buttons and its colors, the HUD, the camera, and who hears what.
        0x1_4211_0ad0,
        0x1_40b0_6da0,
        0x1_40b3_26d0,
        0x1_40ae_1ff0,
        0x1_4124_a850,
        0x1_405d_12a0,
        0x1_40b9_7fe0,
        0x1_4040_f230,
        0x1_40b9_7090,
    ];
    all.extend(left_out.map(|function| (function, nothing as *const c_void)));
    with_replaced(&all, |game| {
        let theirs = Theirs::new(game);
        // What menus are drawn on that do not say so. This one does.
        // SAFETY: a global variable of the game, which points to an object with a name.
        unsafe { set_field(0x1_45a6_00f0, 0, block()) };
        let mut world = arm::World::default();
        for uses_gamepad in [false, true] {
            world.uses_gamepad = uses_gamepad;
            theirs.arm.set_world(&world, 0.1);
            let menu = block();
            call!(game, 0x1_40b9_3020, (usize, usize) -> usize, menu, 0);
            // SAFETY: fields of `IMenu`, and of the made-up mouse.
            let (flags, depth, surface) =
                unsafe { (field::<u32>(menu, 0x58), field::<u8>(menu, 0x64), name_at(menu + 0x48)) };
            let log = outside(|outside| outside.world.log.take());

            let settings: menu::Settings = game.settings(0);
            let kind = menu::kind::<Ours>(settings, Vec::new);
            let expected: u32 = FEATURES.iter().map(|(bit, _)| bit).sum();
            let cursor = if uses_gamepad { 0x1_0000 } else { 0 };
            assert_eq!(flags, expected | ON_MODEL | ALLOWS_PHONE | cursor);
            let features = FEATURES.iter().fold(Features::empty(), |all, (_, feature)| all | *feature);
            assert_eq!(kind.behavior.features, features | Features::NAVIGATES | Features::HAS_BUTTONS);
            assert_eq!((depth, kind.behavior.depth), (8, f4_ui::Depth::Pipboy));
            assert_eq!(kind.behavior.surface, Surface::Model(Name::new(&surface)));
            // The stack adds the first two for all menus that navigate.
            let keys = [Context::Menu, Context::Sticks, kind.behavior.keys.expect("keys of its own")];
            assert_eq!(
                log,
                keys.map(|context| format!("keys {}", context as u32))
                    .into_iter()
                    .chain(["hears 9".into()])
                    .collect::<Vec<_>>()
            );
            // SAFETY: the speed of the made-up mouse, which is the object that several names stand for.
            let speed = unsafe { field::<f32>(field(0x1_45a6_7210, 0), 0x4c) };
            assert_eq!(speed, settings.cursor_speed);
        }
    });
}
