//! The game's side: its own functions for scripts, on references that it made, with stand-ins for the rest of the game.

use std::{
    ffi::{CStr, CString, c_char, c_void},
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_formats::plugin::Tag;
use f4_forms::FormId;
use f4_gameplay::scripts::reference::activity::PlaceUse;
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};
use f4_script::ValueType;
use glam::Vec3;

use super::{
    plugin::{self, BASES, BODY, CHOICE, LIMBS, SCENE, VOICES},
    stage::{Side, theirs, with_theirs},
    world::alias_link,
};

/// An object of the game.
pub type Object = usize;

/// The forms and references that the game finds by number.
static KNOWN: Mutex<Vec<(FormId, Object)>> = Mutex::new(Vec::new());
/// What came out of a function that gives a list.
static LIST: Mutex<Vec<FormId>> = Mutex::new(Vec::new());

fn known() -> MutexGuard<'static, Vec<(FormId, Object)>> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn list() -> MutexGuard<'static, Vec<FormId>> {
    LIST.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}

/// Writes into an object of the game.
pub fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

pub fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { GameForm { address: object }.get(offset) }
}

/// Room for something of the game, which is never freed.
fn room(size: usize) -> Object {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

/// Values behind each other in memory.
fn array<T: Copy>(values: &[T]) -> Object {
    values.to_vec().leak().as_ptr().expose_provenance()
}

pub fn id_of(form: Object) -> FormId {
    FormId(if form == 0 { 0 } else { read(form, 0x14) })
}

/// The object with a number, or nothing for 0.
pub fn find(id: FormId) -> Object {
    known().iter().rev().find(|(known, _)| *known == id).map_or(0, |&(_, form)| form)
}

extern "win64" fn find_form(id: u32) -> Object {
    find(FormId(id))
}

/// The reference that has a list of extra data.
fn of_list(extra: Object) -> FormId {
    let all = known();
    let is_owner = |&&(id, thing): &&(FormId, Object)| is_thing(id) && read::<Object>(thing, EXTRA) == extra;
    all.iter().rev().find(is_owner).map_or(FormId(0), |&(id, _)| id)
}

fn is_thing(id: FormId) -> bool {
    (0xc00..0xe00).contains(&id.0) || id >= FormId(0xff00_0000)
}

/// Text that ends with a zero.
fn text(text: *const c_char) -> String {
    // SAFETY: the game passes such text.
    unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
}

const BASE: usize = 0xe0;
const CELL: usize = 0xb8;
const POSITION: usize = 0xd0;
const EXTRA: usize = 0x100;
const INVENTORY: usize = 0xf8;
/// Where references have what says their actor values.
const VALUES: usize = 0x58;
const ACTOR: u8 = 0x41;
/// Where locations have the list of what is special in them.
const SPECIAL: usize = 0xd0;

/// Stand-ins. What they ask and say has the same words as in `world.rs`.
mod stand_ins {
    use super::*;

    pub extern "win64" fn add_change(form: Object, changes: u32) -> bool {
        const NOTED: usize = 0x488;
        if is_thing(id_of(form)) {
            write(form, NOTED, read::<u32>(form, NOTED) | changes);
        }
        true
    }

    pub extern "win64" fn nothing() -> usize {
        0
    }

    pub extern "win64" fn itself(thing: Object) -> Object {
        thing
    }

    fn does(deed: String) {
        with_theirs(|side| side.does(deed));
    }

    fn ask(question: String) -> u32 {
        with_theirs(|side| side.ask(question))
    }

    pub extern "win64" fn lock_changed(thing: &Object) {
        does(format!("lock changed {}", id_of(*thing)));
    }

    pub extern "win64" fn look_again() {
        does("look again".to_owned());
    }

    pub extern "win64" fn activate(
        thing: Object,
        by: Object,
        item: Object,
        count: i32,
        only_usual: bool,
        from_script: bool,
        is_repeated: bool,
    ) -> bool {
        // What nobody uses is used as if the game did it.
        assert_eq!((item, count, from_script, is_repeated), (0, 1, by != 0, false));
        does(format!("activate {} by {} {only_usual}", id_of(thing), id_of(by)));
        ask(format!("activates {}", id_of(thing))) % 2 == 0
    }

    pub extern "win64" fn open_state(thing: Object) -> u32 {
        ask(format!("open {}", id_of(thing))) % 5
    }

    pub extern "win64" fn set_open_state(thing: Object, is_open: bool, at_once: bool) {
        assert!(!is_open && at_once);
        does(format!("close {}", id_of(thing)));
    }

    pub extern "win64" fn last_animation(thing: Object, name: *const c_char) {
        does(format!("last animation {} {}", id_of(thing), text(name)));
    }

    pub extern "win64" fn forget_animations(extra: Object) {
        does(format!("forget animations {}", of_list(extra)));
    }

    pub extern "win64" fn level(thing: Object) -> u16 {
        (ask(format!("level {}", id_of(thing))) % 90) as u16
    }

    /// Stands in for what asks the player's perks. It changes the number that it is given.
    pub extern "win64" fn forgives(_entry: u32, _who: Object, answer: &mut f32) -> bool {
        *answer = f32::from(u8::from(ask("forgives".to_owned()).is_multiple_of(2)));
        true
    }

    pub extern "win64" fn cell_owner(cell: Object) -> Object {
        usize::from(ask(format!("owned {}", id_of(cell))) % 3 > 0)
    }

    pub extern "win64" fn animations(extra: Object, _keywords: Object, _priority: u32) {
        does(format!("animations {}", of_list(extra)));
    }

    pub extern "win64" fn chosen_base(extra: Object) -> Object {
        let thing = of_list(extra);
        // Nobody asks this about items.
        let is_chosen = thing != FormId(0) && ask(format!("chosen {thing}")).is_multiple_of(3);
        if is_chosen { find(BASES[10].1) } else { 0 }
    }

    /// Stands in for what goes through the aliases that something is in, and looks for a link.
    pub extern "win64" fn each_alias(aliases: Object, finder: Object) {
        const FOUND: usize = 8;
        const KEYWORD: usize = 0x10;
        const THING: usize = 0x18;
        let keyword = Some(id_of(read(finder, KEYWORD))).filter(|&keyword| keyword != FormId(0));
        let link =
            with_theirs(|side| side.has_aliases.then(|| alias_link(side, FormId(read(aliases, THING)), keyword)));
        write(finder, FOUND, link.flatten().map_or(0, find));
    }

    pub extern "win64" fn is_dead(thing: Object, needs_to_be_mortal: bool) -> bool {
        assert!(!needs_to_be_mortal);
        ask(format!("dead {}", id_of(thing))) % 3 == 0
    }

    pub extern "win64" fn has_own_keyword(thing: Object, keyword: Object, _instance: Object) -> bool {
        ask(format!("has {} {}", id_of(thing), id_of(keyword))) % 2 == 0
    }

    pub extern "win64" fn scene(thing: Object) -> Object {
        with_theirs(|side| side.one_of(&[SCENE], format!("scene {}", id_of(thing)))).map_or(0, find)
    }

    fn voice(from: &str, extra: Object) -> Object {
        with_theirs(|side| side.one_of(&VOICES[1..], format!("voice {from} {}", of_list(extra)))).map_or(0, find)
    }

    pub extern "win64" fn voice_of_alias(extra: Object) -> Object {
        voice("of alias", extra)
    }

    pub extern "win64" fn voice_of_thing(extra: Object) -> Object {
        voice("of thing", extra)
    }

    pub extern "win64" fn voice_of_person(base: Object) -> Object {
        with_theirs(|side| side.one_of(&VOICES, format!("voice of person {}", id_of(base)))).map_or(0, find)
    }

    pub extern "win64" fn has_effect(thing: Object, keyword: Object, _item: Object) -> bool {
        // The game looks for none as well, and no effect has it.
        keyword != 0 && ask(format!("effect {} {}", id_of(thing), id_of(keyword))).is_multiple_of(2)
    }

    pub extern "win64" fn count_inside(thing: Object) -> u32 {
        ask(format!("inside {}", id_of(thing))) % 9
    }

    pub extern "win64" fn mass(thing: Object) -> f32 {
        ask(format!("mass {}", id_of(thing))) as f32 / 1000.0
    }

    fn value_of(what: &str, whose: Object, value: Object) -> f32 {
        with_theirs(|side| side.value(format!("{what} {} {}", id_of(whose), id_of(value))))
    }

    pub extern "win64" fn value(values: Object, value: Object) -> f32 {
        value_of("value", values - VALUES, value)
    }

    pub extern "win64" fn permanent_value(values: Object, value: Object) -> f32 {
        value_of("permanent value", values - VALUES, value)
    }

    pub extern "win64" fn base_value(values: Object, value: Object) -> f32 {
        value_of("base value", values - VALUES, value)
    }

    /// Where the base of somebody has what says their actor values.
    pub const VALUES_OF_PERSON: usize = 0x130;

    pub extern "win64" fn value_of_person(values: Object, value: Object) -> f32 {
        value_of("value of person", values - VALUES_OF_PERSON, value)
    }

    fn change(what: &str, values: Object, value: Object, by: f32) {
        does(format!("{what} {} {} by {}", id_of(values - VALUES), id_of(value), Side::number(by)));
    }

    pub extern "win64" fn set_value(values: Object, value: Object, to: f32) {
        change("set", values, value, to);
    }

    pub extern "win64" fn change_value(values: Object, layer: u32, value: Object, by: f32) {
        change(&format!("change {layer}"), values, value, by);
    }

    pub extern "win64" fn restore_value(values: Object, value: Object, by: f32) {
        change("restore", values, value, by);
    }

    pub extern "win64" fn is_child(who: Object) -> bool {
        ask(format!("child {}", id_of(who))) % 2 == 0
    }

    pub extern "win64" fn hurt(who: Object, attacker: Object, by: f32) {
        assert_eq!(attacker, 0);
        does(format!("hurt {} by {}", id_of(who), Side::number(by)));
    }

    pub extern "win64" fn is_knocked_down(who: Object) -> bool {
        ask(format!("knocked down {}", id_of(who))) % 3 == 0
    }

    pub extern "win64" fn can_move(who: Object) -> bool {
        ask(format!("can move {}", id_of(who))) % 3 > 0
    }

    pub extern "win64" fn body(_who: Object) -> Object {
        find(BODY)
    }

    pub extern "win64" fn act(action: Object) -> bool {
        // An action begins with its table of functions, and then has whom it is about.
        const WHO: usize = 8;
        does(format!("legs fail {}", id_of(read(action, WHO))));
        true
    }

    pub extern "win64" fn stagger(who: Object, strength: u32, _action: Object, by: Object) {
        const EXTRA_LARGE: u32 = 4;
        assert_eq!((strength, by), (EXTRA_LARGE, 0));
        does(format!("stagger {}", id_of(who)));
    }

    pub extern "win64" fn cripple(who: Object, part: Object) {
        const KIND: usize = 0x115;
        does(format!("cripple {} {}", id_of(who), read::<u8>(part, KIND)));
    }

    pub extern "win64" fn default_objects() -> Object {
        static ROOM: OnceLock<Object> = OnceLock::new();
        *ROOM.get_or_init(|| room(0x2000))
    }

    /// Stands in for what writes that something is wrong with a form.
    pub extern "win64" fn complain_about(
        form: Object,
        text: *const c_char,
        _machine: Object,
        _stack: u32,
        severity: u32,
    ) {
        let text = super::text(text);
        with_theirs(|side| side.complaints.push((severity, format!("{}: {text}.", id_of(form)))));
    }

    /// The function of the machine that writes into the log.
    pub extern "win64" fn complain(_machine: Object, message: Object, _stack: u32, severity: u32) {
        const GET_TEXT: usize = 8;
        const TEXT: usize = 0x1_41b4_1fe0;
        let mut text = 0_usize;
        let functions: Object = read(message, 0);
        // SAFETY: all messages have this function second, which fills an empty `BSFixedString`.
        unsafe {
            let get: unsafe extern "win64" fn(Object, &mut usize) =
                std::mem::transmute(read::<usize>(functions, GET_TEXT));
            get(message, &mut text);
            let read: unsafe extern "win64" fn(&usize) -> *const c_char = std::mem::transmute(TEXT);
            with_theirs(|side| side.complaints.push((severity, super::text(read(&text)))));
        }
    }

    /// Stand in for what makes lists of scripts. They are large answers, so their place comes first.
    pub extern "win64" fn list_type(place: Object) -> Object {
        write(place, 0, [0_usize; 2]);
        place
    }

    fn fill(items: Object, count: u32) {
        *list() = (0..count as usize).map(|item| id_of(read(items, item * 8))).collect();
    }

    /// For a `BSScrapArray`.
    pub extern "win64" fn fill_from_scrap(_place: Object, array: Object, _machine: Object) {
        fill(read(array, 8), read(array, 0x18));
    }

    /// For a `BSTArray`.
    pub extern "win64" fn fill_from_heap(_place: Object, array: Object, _machine: Object) {
        fill(read(array, 0), read(array, 0x10));
    }
}

/// The functions of the game that are stood in for.
fn replacements() -> Vec<(usize, *const c_void)> {
    use stand_ins::*;
    vec![
        (0x1_4015_2950, add_change as *const c_void),
        (0x1_4015_2c90, find_form as *const c_void),
        (0x1_4043_6740, lock_changed as *const c_void),
        (0x1_4016_4320, look_again as *const c_void),
        // What makes the list of those who look again.
        (0x1_4016_36d0, nothing as *const c_void),
        (0x1_4040_c750, activate as *const c_void),
        (0x1_4014_39b0, open_state as *const c_void),
        (0x1_4014_3720, set_open_state as *const c_void),
        (0x1_403e_dd20, last_animation as *const c_void),
        (0x1_4009_5c80, forget_animations as *const c_void),
        (0x1_4047_f570, level as *const c_void),
        (0x1_4056_0d00, forgives as *const c_void),
        (0x1_403b_3220, cell_owner as *const c_void),
        (0x1_4009_bc50, animations as *const c_void),
        (0x1_4008_f820, chosen_base as *const c_void),
        (0x1_400b_f330, each_alias as *const c_void),
        (0x1_4009_8be0, voice_of_alias as *const c_void),
        (0x1_4009_be00, voice_of_thing as *const c_void),
        (0x1_405b_ad60, voice_of_person as *const c_void),
        (0x1_40c6_bdd0, has_effect as *const c_void),
        (0x1_4040_3340, count_inside as *const c_void),
        (0x1_4063_b860, mass as *const c_void),
        (0x1_409c_c980, nothing as *const c_void),
        (0x1_40d8_9db0, is_knocked_down as *const c_void),
        (0x1_40d8_9c60, can_move as *const c_void),
        (0x1_40d6_fdc0, body as *const c_void),
        (0x1_40f1_e880, act as *const c_void),
        (0x1_40da_6a40, stagger as *const c_void),
        (0x1_40db_9ce0, cripple as *const c_void),
        (0x1_4006_b2a0, default_objects as *const c_void),
        (0x1_4135_9110, complain_about as *const c_void),
        (0x1_4144_4030, list_type as *const c_void),
        (0x1_4144_3f70, list_type as *const c_void),
        (0x1_413a_39d0, list_type as *const c_void),
        (0x1_4141_ff50, fill_from_scrap as *const c_void),
        (0x1_4141_fdf0, fill_from_scrap as *const c_void),
        (0x1_4139_4f80, fill_from_scrap as *const c_void),
        (0x1_4142_00b0, fill_from_heap as *const c_void),
        // What gives the cell of a world for what is always there. Here, the cell stands for the world as well.
        (0x1_4049_68a0, itself as *const c_void),
        // `BGSInventoryInterface::HandleItemRemoval`.
        (0x1_401a_4050, nothing as *const c_void),
    ]
}

/// The functions for scripts.
pub const FUNCTIONS: [(&str, usize); 52] = [
    ("Activate", 0x1_4140_2950),
    ("AddKeyword", 0x1_4140_2d40),
    ("AddTextReplacementData", 0x1_4140_2f40),
    ("BlockActivation", 0x1_4140_3e00),
    ("CountActorsLinkedToMe", 0x1_4140_4100),
    ("CountLinkedRefChain", 0x1_4140_4240),
    ("CountRefsLinkedToMe", 0x1_4140_41b0),
    ("DamageValue", 0x1_4140_4620),
    ("FindAllReferencesOfType", 0x1_4140_5770),
    ("FindAllReferencesWithKeyword", 0x1_4140_5b00),
    ("GetActorsLinkedToMe", 0x1_4140_6190),
    ("GetBaseObject", 0x1_4140_6780),
    ("GetBaseValue", 0x1_4140_6840),
    ("GetCurrentScene", 0x1_4141_6260),
    ("GetLinkedRef", 0x1_4141_62d0),
    ("GetLinkedRefChain", 0x1_4140_6cf0),
    ("GetLinkedRefChildren", 0x1_4140_6f40),
    ("GetLocRefTypes", 0x1_4140_70f0),
    ("GetLockLevel", 0x1_4140_70b0),
    ("GetMass", 0x1_4140_7250),
    ("GetNthLinkedRef", 0x1_4140_7280),
    ("GetOpenState", 0x1_4140_72f0),
    ("GetRefsLinkedToMe", 0x1_4140_6360),
    ("GetTriggerObjectCount", 0x1_4141_6310),
    ("GetValue", 0x1_4140_7880),
    ("GetValuePercentage", 0x1_4140_7970),
    ("GetVoiceType", 0x1_4141_6320),
    ("HasEffectKeyword", 0x1_4141_6340),
    ("HasKeyword", 0x1_4140_85f0),
    ("HasKeywordInFormList", 0x1_4140_8740),
    ("HasLocRefType", 0x1_4140_8990),
    ("IgnoreFriendlyHits", 0x1_4140_8ad0),
    ("IsActivateChild", 0x1_4140_8bc0),
    ("IsActivationBlocked", 0x1_4140_8be0),
    ("IsFurnitureInUse", 0x1_4140_8ca0),
    ("IsFurnitureMarkerInUse", 0x1_4140_8d80),
    ("IsIgnoringFriendlyHits", 0x1_4141_63a0),
    ("IsInDialogueWithPlayer", 0x1_4140_8dd0),
    ("IsLockBroken", 0x1_4140_8e40),
    ("IsLocked", 0x1_4140_8e70),
    ("Lock", 0x1_4140_94d0),
    ("ModValue", 0x1_4140_9690),
    ("RemoveKeyword", 0x1_4140_d630),
    ("ResetKeyword", 0x1_4140_dce0),
    ("RestoreValue", 0x1_4140_dee0),
    ("SetActivateTextOverride", 0x1_4140_e4f0),
    ("SetAttractionActive", 0x1_4140_ed10),
    ("SetLinkedRef", 0x1_4141_6440),
    ("SetLocRefType", 0x1_4140_f280),
    ("SetLockLevel", 0x1_4140_f200),
    ("SetOpen", 0x1_4140_f760),
    ("SetValue", 0x1_4140_fdb0),
];

/// What a function of the game gives.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Nothing,
    Whole(i32),
    Number(u32),
    Bool(bool),
    Form(Option<FormId>),
    List(Vec<FormId>),
}

/// The game with the forms of the plugin.
pub struct Original {
    pub game: MutexGuard<'static, Game>,
    /// Something that looks like the machine for scripts, as far as functions ask it.
    machine: Object,
}

/// A table of functions of the game, with some others in their places.
fn functions(from: Object, count: usize, others: &[(usize, *const c_void)]) -> Object {
    let table = room(count * 8);
    for place in 0..count {
        write(
            table,
            place * 8,
            if from == 0 { stand_ins::nothing as *const c_void as usize } else { read(from, place * 8) },
        );
    }
    for &(offset, function) in others {
        write(table, offset, function);
    }
    table
}

/// The tables of functions that references have here.
fn tables(original: Object) -> [Object; 2] {
    use stand_ins::*;
    static TABLES: OnceLock<[Object; 2]> = OnceLock::new();
    *TABLES.get_or_init(|| {
        let of_thing = [
            (0x2e0, scene as *const c_void),
            (0x3e8, itself as *const c_void),
            (0x3f0, is_child as *const c_void),
            (0x460, itself as *const c_void),
            (0x5f0, nothing as *const c_void),
            (0x600, is_dead as *const c_void),
            (0x628, has_own_keyword as *const c_void),
            (0x880, hurt as *const c_void),
        ];
        let of_values = [
            (0x08, value as *const c_void),
            (0x10, permanent_value as *const c_void),
            (0x18, base_value as *const c_void),
            (0x30, change_value as *const c_void),
            (0x40, restore_value as *const c_void),
            (0x48, set_value as *const c_void),
        ];
        [functions(original, 0x120, &of_thing), functions(0, 0x10, &of_values)]
    })
}

impl Original {
    /// The game, which knows none of the references of earlier tests.
    pub fn new(seed: u32) -> Self {
        let mut game = game();
        for (address, function) in replacements() {
            // SAFETY: the stand-ins have the signatures of the originals, and all tests here want the same.
            unsafe { game.replace(address, function) };
        }
        *theirs() = Some(Side::new(seed));
        // The game holds on to references by places in a table, which it only prepares when it starts.
        static IS_READY: OnceLock<()> = OnceLock::new();
        IS_READY.get_or_init(|| {
            call!(game, 0x1_40d4_d320, fn());
            make_forms(&game);
        });
        known().retain(|&(id, _)| !is_thing(id));
        for cell in plugin::ROOMS {
            write(find(cell), 0x40, 1_u16);
        }
        for location in plugin::LOCATIONS {
            write(find(location), SPECIAL + 0x10, 0_u32);
        }
        static MACHINE: OnceLock<Object> = OnceLock::new();
        let machine = *MACHINE.get_or_init(|| {
            let machine = room(8);
            write(machine, 0, functions(0, 0x60, &[(0x1e0, stand_ins::complain as *const c_void)]));
            machine
        });
        Self { game, machine }
    }

    /// Makes a reference with its number. Somebody is one that says that it is an actor, and has room for what the game
    /// looks for there, as only functions for all references are called.
    pub fn add(&self, id: FormId, base: FormId, is_actor: bool) -> Object {
        const SIZE: usize = 0x490;
        /// Where the thread has whether new forms get no number.
        const HAS_NO_NUMBER: usize = 0x6fa;
        const IS_INITIALIZED: u32 = 1 << 3;
        /// The game never moves it between those that are there for now and for good.
        const IS_PERSISTENT: u16 = 1 << 6;

        let thing = room(SIZE);
        let has_no_number = self.game.thread_local::<bool>(HAS_NO_NUMBER);
        // SAFETY: the game has a flag there.
        let before = unsafe { has_no_number.replace(true) };
        call!(self.game, 0x1_403e_b590, fn(Object) -> Object, thing);
        // SAFETY: as above.
        unsafe { has_no_number.write(before) };
        let [of_thing, of_values] = tables(read(thing, 0));
        write(thing, 0, of_thing);
        write(thing, VALUES, of_values);
        write(thing, 0x10, IS_INITIALIZED);
        write(thing, 0x14, id.0);
        write(thing, 0x18, read::<u16>(thing, 0x18) | IS_PERSISTENT);
        write(thing, BASE, find(base));
        if is_actor {
            write(thing, 0x1a, ACTOR);
            // One whose animations depend on keywords.
            write(thing, 0x43c, 2_u32);
            let talks = with_theirs(|side| side.ask(format!("talks {id}"))).is_multiple_of(2);
            write(thing, 0x440, u32::from(talks) << 3);
        }
        known().push((id, thing));
        // What is in aliases has a list of them. Who goes through it is asked for the number.
        let aliases = self.add_extra(thing, 0x88, 0x20);
        write(aliases, 0x18, id.0);
        thing
    }

    /// Gives something extra data of a kind, which only has zeros.
    fn add_extra(&self, thing: Object, kind: u8, size: usize) -> Object {
        let extra = room(size);
        write(extra, 0x12, kind);
        call!(self.game, 0x1_4004_2fa0, fn(Object, Object) -> Object, self.extra(thing), extra)
    }

    pub fn extra(&self, thing: Object) -> Object {
        read(thing, EXTRA)
    }

    /// The extra data of a kind that something has.
    fn extra_of(&self, thing: Object, kind: u8) -> Object {
        call!(self.game, 0x1_4004_36a0, fn(Object, u8) -> Object, self.extra(thing), kind)
    }

    fn handle(&self, thing: Object) -> u32 {
        let mut handle = 0;
        call!(self.game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, thing, &mut handle);
        assert_ne!(handle, 0);
        handle
    }

    /// Lets a door lead to another one.
    pub fn lead(&self, from: Object, to: Object) {
        let teleport = room(0x28);
        call!(self.game, 0x1_400d_fe90, fn(Object) -> Object, teleport);
        write(teleport, 8, self.handle(to));
        call!(self.game, 0x1_4008_63c0, fn(Object, Object) -> Object, self.extra(from), teleport);
    }

    /// Links something to another thing for a keyword, whatever aliases say.
    pub fn link(&self, from: Object, to: Object, keyword: Option<FormId>) {
        with_theirs(|side| side.has_aliases = false);
        let keyword = keyword.map_or(0, find);
        call!(self.game, 0x1_4048_1020, fn(Object, Object, Object), from, to, keyword);
        with_theirs(|side| side.has_aliases = true);
    }

    pub fn set_cell(&self, thing: Object, cell: FormId) {
        write(thing, CELL, find(cell));
    }

    pub fn set_position(&self, thing: Object, position: Vec3) {
        write(thing, POSITION, position.to_array());
    }

    /// Lets something be open. This is a bit of its actions.
    pub fn set_open(&self, thing: Object) {
        call!(self.game, 0x1_4009_6550, fn(Object, u32), self.extra(thing), 4 | 1);
    }

    /// Gives something a lock, of which somebody tried to open it so often.
    pub fn add_lock(&self, thing: Object, level: u8, flags: u8, tries: u32) {
        let lock = call!(self.game, 0x1_4047_fd20, fn(Object) -> Object, thing);
        write(lock, 0, level);
        write(lock, 0x10, flags);
        write(lock, 0x14, tries);
    }

    /// Lets something be for this in its location, whichever that is.
    pub fn add_role(&self, thing: Object, role: FormId) {
        call!(self.game, 0x1_4008_d600, fn(Object, Object), self.extra(thing), find(role));
    }

    /// What is special in a location, and for what.
    pub fn special(&self, location: FormId) -> Vec<(FormId, FormId)> {
        let location = find(location);
        let items: Object = read(location, SPECIAL);
        let item = |place: usize| (id_of(read(items, place * 0x10)), FormId(read(items, place * 0x10 + 8)));
        (0..read::<u32>(location, SPECIAL + 0x10) as usize).map(item).collect()
    }

    /// Says what something is used together with. The game only has the numbers of those that are not there yet.
    pub fn use_with(&self, thing: Object, by_handle: &[FormId], by_number: &[FormId]) {
        let mut next = 0;
        for &other in by_handle.iter().rev() {
            let parent = array(&[self.handle(find(other)), 0]);
            next = array(&[parent, next]);
        }
        if next != 0 {
            write(self.add_extra(thing, 0x52, 0x40), 0x20, [read::<usize>(next, 0), read(next, 8)]);
        }
        if !by_number.is_empty() {
            let numbers: Vec<_> = by_number.iter().map(|other| [other.0, 0]).collect();
            let extra = self.add_extra(thing, 0xb3, 0x40);
            write(extra, 0x18, numbers.len() as u32);
            write(extra, 0x20, array(&numbers));
            write(extra, 0x28, numbers.len() as u32);
        }
    }

    /// Says who is at which places of furniture.
    pub fn set_places(&self, furniture: Object, places: &[(u32, PlaceUse)]) {
        /// The clock of the game stands at 0.
        const LATER: f32 = 5.0;
        let gone = self.handle(furniture) ^ 1 << 25;
        let entry = |&(place, usage): &(u32, PlaceUse)| match usage {
            PlaceUse::ExpectedGone => [gone, place, LATER.to_bits()],
            _ => [self.handle(furniture), place, LATER.to_bits()],
        };
        let of = |is_taken: bool| -> Vec<_> {
            let fits = |usage| (usage == PlaceUse::Taken) == is_taken && usage != PlaceUse::Free;
            places.iter().filter(|(_, usage)| fits(*usage)).map(entry).collect()
        };
        // Whoever is late is not expected any more.
        let late = (21 + 9, PlaceUse::Free);
        let mut expected = of(false);
        expected.extend(
            places
                .iter()
                .filter(|(_, usage)| *usage == PlaceUse::Free)
                .chain([&late])
                .map(|&(place, _)| [self.handle(furniture), place, (-1.0_f32).to_bits()]),
        );
        for (kind, entries) in [(0x12, of(true)), (0x7e, expected)] {
            let extra = self.add_extra(furniture, kind, 0x30);
            write(extra, 0x18, array(&entries));
            write(extra, 0x20, entries.len() as u32);
            write(extra, 0x28, entries.len() as u32);
        }
    }

    /// Puts the player into a room with these things, or to squares with cells. Each has its place in the grid.
    pub fn enter(&self, room_with: Option<&[Object]>, squares: &[([i32; 2], Vec<Object>)], rest: &[Object]) {
        const PLAYER_PLACE: usize = 0x1_45aa_4288;
        const THINGS: usize = 0x70;
        let fill = |cell: Object, things: &[Object]| {
            write(cell, THINGS, array(things));
            write(cell, THINGS + 0x10, things.len() as u32);
            cell
        };
        let place = room(0x200);
        if let Some(things) = room_with {
            write(place, 0x58, fill(room(0x100), things));
        } else {
            let cells: Vec<Object> = squares
                .iter()
                .map(|([x, y], things)| {
                    let cell = fill(room(0x100), things);
                    let outside = room(0x40);
                    write(outside, 0x1c, [*x as f32 * 4096.0, *y as f32 * 4096.0]);
                    write(cell, 0x50, outside);
                    // It can be seen.
                    write(cell, 0x44, 8_u8);
                    cell
                })
                .collect();
            let grid = room(0x40);
            write(grid, 0x10, squares.len().isqrt() as u32);
            write(grid, 0x18, array(&cells));
            write(place, 0x18, grid);
            // The world gives the cell for what is always there.
            write(place, 0xd8, fill(room(0x100), rest));
        }
        // SAFETY: the game has a pointer there.
        unsafe { self.game.global::<Object>(PLAYER_PLACE).write(place) };
    }

    pub fn set_speaker(&self, speaker: Object) {
        const TALK: usize = 0x1_458c_eb30;
        let talk = room(0x100);
        write(talk, 0x14, self.handle(speaker));
        // SAFETY: the game has a pointer there.
        unsafe { self.game.global::<Object>(TALK).write(talk) };
    }

    /// Lets scripts have added these forms to a list of the plugin. The game keeps those that it made by number.
    pub fn set_added(&self, list: FormId, added: &[FormId]) {
        let (made, others): (Vec<FormId>, Vec<FormId>) = added.iter().partition(|form| form.0 >= 0xff00_0000);
        let forms: Vec<_> = plugin::listed(list).into_iter().chain(others).map(find).collect();
        let list = find(list);
        write(list, 0x20, array(&forms));
        write(list, 0x30, forms.len() as u32);
        let numbers = room(0x18);
        write(numbers, 0, array(&made));
        write(numbers, 0x10, made.len() as u32);
        write(list, 0x38, numbers);
    }

    /// Gives somebody a stack with a single item, which scripts know by this number.
    pub fn carry(&self, owner: Object, base: FormId, number: u16) -> Object {
        let allocate = |size: u32| call!(self.game, 0x1_4000_30d0, fn(u32) -> Object, size);
        if read::<Object>(owner, INVENTORY) == 0 {
            let inventory = allocate(0x80);
            call!(self.game, 0x1_401a_b0e0, fn(Object, Object, &u32) -> Object, inventory, 0, &0);
            write(owner, INVENTORY, inventory);
        }
        let extra = call!(self.game, 0x1_4008_0750, fn(Object) -> Object, allocate(0x28));
        call!(self.game, 0x1_4009_7c70, fn(Object, u16, u32), extra, number, id_of(owner).0);
        let inventory: Object = read(owner, INVENTORY);
        call!(self.game, 0x1_401a_b460, fn(Object, Object, u32, Object, u16), inventory, find(base), 1, extra, 0);
        extra
    }

    /// Calls a function for scripts. `thing` is what it is called on, as it wants to have that.
    pub fn call(&self, address: usize, thing: u64, arguments: &[u64], result: &ValueType) -> Answer {
        const STACK: u64 = 7;
        type Function<R> = unsafe extern "win64" fn(u64, u64, u64, u64, u64, u64, u64) -> R;
        list().clear();
        let machine = self.machine as u64;
        let mut all = [machine, STACK, thing, 0, 0, 0, 0];
        all[3..3 + arguments.len()].copy_from_slice(arguments);
        let [a, b, c, d, e, f, g] = all;
        // SAFETY: all arguments are whole numbers or pointers, or numbers that go over the stack. Large answers go to
        // the place in the first one.
        unsafe {
            match result {
                ValueType::Number => {
                    let answer = self.game.function::<Function<f32>>(address)(a, b, c, d, e, f, g);
                    Answer::Number(if answer.is_nan() { f32::NAN.to_bits() } else { answer.to_bits() })
                }
                ValueType::List(_) => {
                    let place = room(0x10) as u64;
                    self.game.function::<Function<u64>>(address)(place, a, b, c, d, e, f);
                    Answer::List(list().clone())
                }
                _ => {
                    let answer = self.game.function::<Function<u64>>(address)(a, b, c, d, e, f, g);
                    match result {
                        ValueType::Integer => Answer::Whole(answer as i32),
                        ValueType::Bool => Answer::Bool(answer as u8 != 0),
                        ValueType::Object(_) => Answer::Form((answer != 0).then(|| id_of(answer as Object))),
                        _ => Answer::Nothing,
                    }
                }
            }
        }
    }

    /// What a script gives for text, which is never freed.
    pub fn text(&self, text: &str) -> u64 {
        let place = room(8);
        let text = CString::new(text).unwrap();
        call!(self.game, 0x1_41b4_1d40, fn(Object, *const c_char) -> Object, place, text.as_ptr());
        place as u64
    }

    /// What was noted about something that has to be saved.
    pub fn changes(&self, thing: Object) -> u32 {
        read(thing, 0x488)
    }

    /// What scripts said about a keyword of something with this extra data.
    pub fn keyword_change(&self, extra: Object, keyword: FormId) -> Option<bool> {
        let mut has_it = false;
        let is_known =
            call!(self.game, 0x1_4008_9bc0, fn(Object, Object, &mut bool) -> bool, extra, find(keyword), &mut has_it);
        is_known.then_some(has_it)
    }

    pub fn is_attraction_ignored(&self, thing: Object, keyword: FormId) -> bool {
        call!(self.game, 0x1_4009_b560, fn(Object, Object) -> bool, self.extra(thing), find(keyword))
    }

    pub fn use_text(&self, thing: Object) -> Option<FormId> {
        let extra = self.extra_of(thing, 0xc4);
        (extra != 0).then(|| id_of(read(extra, 0x18)))
    }

    pub fn limits(&self, thing: Object) -> u32 {
        let extra = self.extra_of(thing, 0xa0);
        if extra == 0 { 0 } else { read(extra, 0x18) }
    }

    /// The lock that something has itself: level, flags, and how often somebody tried.
    pub fn lock(&self, thing: Object) -> Option<(u8, u8, u32)> {
        let extra = self.extra_of(thing, 0x2a);
        let lock: Object = if extra == 0 { 0 } else { read(extra, 0x18) };
        (lock != 0).then(|| (read(lock, 0), read(lock, 0x10), read(lock, 0x14)))
    }

    /// What labels in a name stand for.
    pub fn tokens(&self, extra: Object) -> Vec<FormId> {
        let extra = call!(self.game, 0x1_4004_36a0, fn(Object, u8) -> Object, extra, 0x99);
        let pairs: Object = if extra == 0 { 0 } else { read(extra, 0x38) };
        if pairs == 0 {
            return Vec::new();
        }
        let items: Object = read(pairs, 0);
        (0..read::<u32>(pairs, 0x10) as usize).map(|place| id_of(read(items, place * 0x10 + 8))).collect()
    }

    pub fn cell_flags(&self, cell: FormId) -> u16 {
        read(find(cell), 0x40)
    }

    pub fn flags(&self, thing: Object) -> u32 {
        read(thing, 0x10)
    }

    pub fn set_flags(&self, thing: Object, flags: u32) {
        write(thing, 0x10, self.flags(thing) | flags);
    }
}

/// Makes the forms of the plugin, as far as functions look into them.
fn make_forms(game: &Game) {
    let make = |tag: Tag, id: FormId| {
        let form = game.create_form(tag).unwrap().address;
        write(form, 0x14, id.0);
        known().push((id, form));
        form
    };
    let kinds: [(&[u8; 4], &[FormId]); 9] = [
        (b"KYWD", &plugin::KEYWORDS),
        (b"LCRT", &plugin::ROLES),
        (b"LCTN", &plugin::LOCATIONS),
        (b"MESG", &plugin::MESSAGES),
        (b"VTYP", &VOICES),
        (b"SCEN", &[SCENE]),
        (b"FLST", &plugin::LISTS),
        (b"AVIF", &[CHOICE]),
        (b"CELL", &plugin::ROOMS),
    ];
    for (tag, ids) in kinds {
        for &id in ids {
            make(Tag(*tag), id);
        }
    }
    write(find(CHOICE), 0x16c, 4_u32);
    for (tag, id) in BASES {
        let form = make(Tag(*tag), id);
        match tag {
            b"FURN" | b"TERM" => write(form, 0x17c, plugin::PLACES),
            b"TACT" => write(form, 0x150, find(VOICES[0])),
            b"NPC_" => {
                let values = functions(0, 0x10, &[(8, stand_ins::value_of_person as *const c_void)]);
                write(form, stand_ins::VALUES_OF_PERSON, values);
            }
            _ => {}
        }
        let role = role_of(game, form);
        // Whoever can be for something in a location is, but for the second person.
        assert_eq!(role != 0 && id != BASES[10].1, plugin::has_role(tag, id), "{id}");
        if plugin::has_role(tag, id) {
            write(role, 8, find(plugin::ROLES[0]));
        }
    }
    // Items of the first kind have a keyword.
    let item = call!(game, 0x1_4014_14e0, fn(Object) -> Object, find(BASES[0].1));
    write(item, 0x10, array(&[find(plugin::KEYWORDS[0])]));
    write(item, 0x18, 1_u32);
    for value in game.actor_values().into_iter().filter(|value| value.address != 0) {
        known().push((id_of(value.address), value.address));
    }
    let body = make(Tag(*b"BPTD"), BODY);
    for (kind, value, can_be_crippled) in LIMBS {
        let part = room(0x200);
        write(part, 0x100, find(value));
        write(part, 0x114, [u8::from(can_be_crippled) << 5, kind]);
        write(body, 0x58 + usize::from(kind) * 8, part);
    }
}

/// Where a base has what its things are for in their locations.
pub fn role_of(game: &Game, form: Object) -> Object {
    call!(game, 0x1_4015_4b60, fn(Object, u32) -> Object, form, 0x524c_4643)
}

/// Whether things in the world can be one of a form.
pub fn can_be_placed(game: &Game, form: Object) -> bool {
    const IS_BOUND_OBJECT: usize = 0x170;
    let function: usize = read(read(form, 0), IS_BOUND_OBJECT);
    call!(game, function, fn(Object) -> bool, form)
}
