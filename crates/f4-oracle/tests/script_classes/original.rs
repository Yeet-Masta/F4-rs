//! The game's side: its own functions for scripts, on forms that it read, with stand-ins for the rest of the game.

use std::{
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_void},
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_formats::{plugin::Tag, reader};
use f4_forms::FormId;
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};
use f4_script::ValueType;

use super::{
    records::{self, RECORDS, Raw},
    side::{Side, theirs, with_theirs},
    world::{self, BUSY, MADE_FORM, SETTINGS, is_actor, things},
};

/// An object of the game.
pub type Object = usize;

/// The forms and references that the game finds by number.
static KNOWN: Mutex<Option<HashMap<FormId, Object>>> = Mutex::new(None);
/// What came out of a function that gives a list.
static LIST: Mutex<Vec<FormId>> = Mutex::new(Vec::new());

fn known<R>(action: impl FnOnce(&mut HashMap<FormId, Object>) -> R) -> R {
    action(KNOWN.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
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
pub fn room(size: usize) -> Object {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

/// Values behind each other in memory.
fn array<T: Copy>(values: &[T]) -> Object {
    values.to_vec().leak().as_ptr().expose_provenance()
}

/// The number of a form. What the game has read may only have the number of another form in the place of its address.
pub fn id_of(form: Object) -> FormId {
    u32::try_from(form).map_or_else(|_| FormId(read(form, ID)), records::form_id)
}

/// Text that ends with a zero.
fn text(text: *const c_char) -> String {
    // SAFETY: the game passes such text.
    reader::text(unsafe { CStr::from_ptr(text) }.to_bytes()).into_owned()
}

/// The text of a `BSFixedString`.
fn fixed_text(place: *const usize) -> String {
    const TEXT: usize = 0x1_41b4_1fe0;
    // SAFETY: the signature of that function, which gives an empty text for none.
    unsafe {
        let read: unsafe extern "win64" fn(*const usize) -> *const c_char = std::mem::transmute(TEXT);
        text(read(place))
    }
}

const ID: usize = 0x14;
const FLAGS: usize = 0x10;
const TYPE: usize = 0x1a;
const USES: usize = 0x28;
/// Where references have what is asked for their keywords, and their base.
const LABELS: usize = 0x50;
const BASE: usize = 0xe0;
const REFERENCE: u8 = 0x40;
const ACTOR: u8 = 0x41;
const COMPONENT: u8 = 8;

/// Stand-ins. What they ask and say has the same words as in `world.rs`.
mod stand_ins {
    use super::*;

    pub extern "win64" fn find_form(id: u32) -> Object {
        known(|known| known.get(&FormId(id)).copied().unwrap_or(0))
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

    pub extern "win64" fn has_keyword(labels: Object, keyword: Object, _instance: Object) -> bool {
        ask(format!("has {} {}", id_of(labels - LABELS), id_of(keyword))).is_multiple_of(2)
    }

    pub extern "win64" fn player_knows(form: Object) -> bool {
        ask(format!("knows {}", id_of(form))).is_multiple_of(2)
    }

    pub extern "win64" fn magic_cost(magic: Object, caster: Object) -> f32 {
        assert_eq!(caster, 0);
        with_theirs(|side| world::cost(side, id_of(magic)))
    }

    pub extern "win64" fn is_dead(who: Object, needs_to_be_mortal: bool) -> bool {
        assert!(!needs_to_be_mortal);
        ask(format!("dead {}", id_of(who))).is_multiple_of(4)
    }

    /// Stands in for what finds a reference by its handle, which is its number here. Whoever asks counts as a user.
    pub extern "win64" fn resolve(handle: &u32, found: &mut Object) -> bool {
        *found = find_form(*handle);
        if *found != 0 {
            write(*found, USES, read::<u32>(*found, USES) + 1);
        }
        *found != 0
    }

    pub extern "win64" fn make_handle(handle: &mut u32, thing: Object) {
        *handle = id_of(thing).0;
    }

    pub extern "win64" fn zone_of(who: Object) -> Object {
        let zone = with_theirs(|side| world::zone_of(side, id_of(who), RECORDS.of(b"ECZN")));
        find_form(zone.0)
    }

    pub extern "win64" fn linked(who: Object, keyword: Object) -> Object {
        usize::from(ask(format!("link {} {}", id_of(who), id_of(keyword))).is_multiple_of(2))
    }

    pub extern "win64" fn story_manager() -> Object {
        0
    }

    /// The number that the next event gets.
    const EVENT: u32 = 77;

    pub extern "win64" fn tell(_manager: Object, _kind: u32, event: Object) -> u32 {
        let (keyword, place) = (id_of(read(event, 0)), id_of(read(event, 8)));
        let [first, second, a, b]: [u32; 4] = read(event, 0x10);
        does(format!("story {keyword} {place} {} {} {a} {b}", FormId(first), FormId(second)));
        EVENT
    }

    pub extern "win64" fn wait_for_event(_manager: Object, event: u32, stack: u32, _machine: Object) {
        assert_eq!(event, EVENT);
        does(format!("{stack} waits for the story"));
    }

    pub extern "win64" fn show_terminal(_pipboy: Object, terminal: Object) -> Object {
        does(format!("terminal {}", id_of(terminal)));
        0
    }

    pub extern "win64" fn is_loaded(thing: Object) -> bool {
        !ask(format!("loaded {}", id_of(thing))).is_multiple_of(3)
    }

    pub extern "win64" fn place_in_hand<'a>(who: Object, place: &'a mut u32, weapon: &Object) -> &'a mut u32 {
        *place = ask(format!("hand {} {}", id_of(who), id_of(*weapon))) % 4;
        place
    }

    pub extern "win64" fn fire(_tasks: Object, weapon: Object, from: Object, place: u32, ammo: Object) {
        does(format!("fire {} from {} at {place} with {}", id_of(weapon), id_of(from), id_of(ammo)));
    }

    fn set_text(place: &mut usize, text: &str) {
        const SET: usize = 0x1_41b4_1e70;
        let text = CString::new(text).unwrap();
        // SAFETY: the signature of `BSFixedString::operator=`, and such an object.
        unsafe {
            let set: unsafe extern "win64" fn(*mut usize, *const c_char) = std::mem::transmute(SET);
            set(place, text.as_ptr());
        }
    }

    pub extern "win64" fn message_text(_message: Object, place: &mut usize) -> u32 {
        set_text(place, &with_theirs(|side| side.text.clone()));
        0
    }

    pub extern "win64" fn condition(_conditions: Object, _who: Object, _other: Object) -> bool {
        with_theirs(Side::next_condition)
    }

    pub extern "win64" fn notice(words: *const c_char, _sound: Object, is_shown_once: bool, _: bool) {
        assert!(is_shown_once);
        does(format!("notice {}", text(words)));
    }

    /// The last thing that wants to know which button was pressed.
    pub static CALLBACK: Mutex<Object> = Mutex::new(0);

    pub extern "win64" fn show_box(
        _menus: Object,
        title: *const c_char,
        words: *const c_char,
        callback: Object,
        _kind: u32,
        buttons: Object,
        _: bool,
        _: bool,
    ) {
        const STACK: usize = 0x10;
        assert_eq!(text(title), "");
        // A `BSScrapArray` of texts.
        let (items, count): (Object, u32) = (read(buttons, 8), read(buttons, 0x18));
        let button = |place: usize| read::<*const c_char>(items, place * 0x10);
        let button = |place| if button(place).is_null() { String::new() } else { text(button(place)) };
        let buttons: Vec<_> = (0..count as usize).map(button).collect();
        does(format!("box {} with {buttons:?} for {}", text(words), read::<u32>(callback, STACK)));
        *CALLBACK.lock().unwrap() = callback;
    }

    pub extern "win64" fn show_help(
        _manager: Object,
        message: Object,
        event: *const usize,
        seconds: f32,
        pause: f32,
        times: i32,
        context: *const usize,
        priority: i32,
    ) {
        let (message, event, context) = (id_of(message), fixed_text(event), fixed_text(context));
        let [seconds, pause] = [seconds, pause].map(Side::number);
        does(format!("help {message} {event} {seconds} {pause} {times} {context} {priority}"));
    }

    pub extern "win64" fn end_help(_manager: Object, message: Object) {
        does(format!("end help {}", id_of(message)));
    }

    pub extern "win64" fn end_all_help(_manager: Object) {
        does("end all help".to_owned());
    }

    pub extern "win64" fn reset_help(_manager: Object, event: *const usize) {
        does(format!("reset help {}", fixed_text(event)));
    }

    fn wait(seconds: f32, stack: u32, kind: &str) {
        does(format!("{stack} waits {} {kind}", Side::number(seconds)));
    }

    pub extern "win64" fn wait_played(_timers: Object, seconds: f32, stack: u32, _machine: Object) {
        wait(seconds, stack, "played");
    }

    pub extern "win64" fn wait_with_menus(_timers: Object, seconds: f32, stack: u32, _machine: Object) {
        wait(seconds, stack, "with menus");
    }

    pub extern "win64" fn wait_in_world(_timers: Object, hours: f32, stack: u32, _machine: Object) {
        wait(hours, stack, "in world");
    }

    pub extern "win64" fn call_global(
        _machine: Object,
        script: *const usize,
        function: *const usize,
        _arguments: Object,
        stack: u32,
    ) {
        does(format!("{stack} calls {}.{}", fixed_text(script), fixed_text(function)));
    }

    /// The function of the machine that begins with a global function of a script. It always finds it here.
    pub extern "win64" fn begin(
        _machine: Object,
        script: *const usize,
        function: *const usize,
        _arguments: Object,
        _who_waits: Object,
    ) -> bool {
        does(format!("calls {}.{}", fixed_text(script), fixed_text(function)));
        true
    }

    const SETTING_VALUE: usize = 8;
    const SETTING_NAME: usize = 0x10;

    fn setting_name(setting: Object) -> String {
        text(read(setting, SETTING_NAME))
    }

    /// Stands in for what looks for a setting in a file. The first one is asked about all, and does not have the last
    /// ones, so that the second one is asked too.
    pub extern "win64" fn find_setting(file: Object, name: *const c_char) -> Object {
        static SETTING: OnceLock<Vec<Object>> = OnceLock::new();
        let all = SETTING.get_or_init(|| {
            let setting = |name: &&str| {
                let setting = room(0x18);
                write(setting, SETTING_NAME, CString::new(*name).unwrap().into_raw().expose_provenance());
                setting
            };
            SETTINGS.iter().map(setting).collect()
        });
        let name = text(name);
        let found = all.iter().copied().find(|&setting| setting_name(setting).eq_ignore_ascii_case(&name));
        let is_preference = |setting| all[all.len() / 2..].contains(&setting);
        found.filter(|&setting| is_preference(setting) == (file == PREFERENCES)).unwrap_or(0)
    }

    /// What the game finds in the places for its two collections of settings.
    pub const INI: usize = 1;
    pub const PREFERENCES: usize = 2;

    pub extern "win64" fn setting_changed(setting: Object) {
        let name = setting_name(setting);
        let value = read::<u32>(setting, SETTING_VALUE);
        let value = if name.starts_with('b') { value & 0xff } else { value };
        does(format!("{name} is {value}"));
    }

    pub extern "win64" fn set_setting(setting: Object, value: *const c_char) -> Object {
        does(format!("{} is {}", setting_name(setting), text(value)));
        setting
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
        let mut text = 0_usize;
        let functions: Object = read(message, 0);
        // SAFETY: all messages have this function second, which fills an empty `BSFixedString`.
        unsafe {
            let get: unsafe extern "win64" fn(Object, &mut usize) =
                std::mem::transmute(read::<usize>(functions, GET_TEXT));
            get(message, &mut text);
        }
        with_theirs(|side| side.complaints.push((severity, fixed_text(&raw const text))));
    }

    /// The function of the machine that lets a script go on.
    pub extern "win64" fn go_on(_machine: Object, stack: u32, value: &[u64; 2]) {
        let [kind, value] = *value;
        does(match kind {
            3 => format!("{stack} gets {}", value as i32),
            5 => format!("{stack} gets {}", value as u8 != 0),
            _ => panic!("no function here gives a value of the type {kind}"),
        });
    }

    /// Stands in for what makes the type of a list for scripts. It is a large answer, so its place comes first.
    pub extern "win64" fn list_type(place: Object) -> Object {
        write(place, 0, [0_usize; 2]);
        place
    }

    /// Stands in for what makes a list for scripts out of a `BSScrapArray`.
    pub extern "win64" fn fill(_place: Object, array: Object, _machine: Object) {
        let (items, count): (Object, u32) = (read(array, 8), read(array, 0x18));
        *list() = (0..count as usize).map(|item| id_of(read(items, item * 8))).collect();
    }
}

/// The functions of the game that are stood in for.
fn replacements() -> Vec<(usize, *const c_void)> {
    use stand_ins::*;
    vec![
        (0x1_4015_2c90, find_form as *const c_void),
        // What notes that a form has to be saved.
        (0x1_4015_2950, nothing as *const c_void),
        (0x1_4007_8da0, magic_cost as *const c_void),
        // The extra data of references here has nothing in it.
        (0x1_4008_a430, nothing as *const c_void),
        (0x1_4000_ab60, resolve as *const c_void),
        (0x1_4000_a8a0, make_handle as *const c_void),
        (0x1_4047_f420, zone_of as *const c_void),
        (0x1_4048_1000, linked as *const c_void),
        (0x1_4038_ad70, story_manager as *const c_void),
        (0x1_407e_d840, tell as *const c_void),
        (0x1_4134_b360, wait_for_event as *const c_void),
        (0x1_40c1_f0c0, show_terminal as *const c_void),
        (0x1_403f_4d40, is_loaded as *const c_void),
        (0x1_40df_fdd0, place_in_hand as *const c_void),
        (0x1_40d5_85d0, fire as *const c_void),
        (0x1_404b_59f0, message_text as *const c_void),
        (0x1_4072_af80, condition as *const c_void),
        (0x1_40ae_1e90, notice as *const c_void),
        (0x1_412a_d4e0, show_box as *const c_void),
        (0x1_4127_6800, show_help as *const c_void),
        (0x1_4127_6b20, end_help as *const c_void),
        (0x1_4127_6b50, end_all_help as *const c_void),
        (0x1_4127_6af0, reset_help as *const c_void),
        (0x1_4146_d670, wait_played as *const c_void),
        (0x1_4146_d820, wait_with_menus as *const c_void),
        (0x1_4146_d9d0, wait_in_world as *const c_void),
        (0x1_4137_5790, call_global as *const c_void),
        // What makes the two collections of settings.
        (0x1_4002_4120, nothing as *const c_void),
        (0x1_4010_a0a0, nothing as *const c_void),
        (0x1_4051_6d70, find_setting as *const c_void),
        (0x1_41c9_1e10, setting_changed as *const c_void),
        (0x1_41c9_1f50, set_setting as *const c_void),
        (0x1_4135_9110, complain_about as *const c_void),
        (0x1_413a_39d0, list_type as *const c_void),
        (0x1_4139_4f80, fill as *const c_void),
    ]
}

/// What a function of the game gives.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Nothing,
    Whole(i32),
    Number(u32),
    Bool(bool),
    Form(Option<FormId>),
    Text(String),
    List(Vec<FormId>),
}

/// The bits of a number. All that are none are the same.
pub fn bits(number: f32) -> u32 {
    if number.is_nan() { f32::NAN.to_bits() } else { number.to_bits() }
}

/// What a script gives a function.
#[derive(Clone, Copy, Debug)]
pub enum Word {
    /// A whole number, or where something is.
    Whole(u64),
    Number(f32),
}

impl Word {
    fn bits(self) -> u64 {
        match self {
            Self::Whole(value) => value,
            Self::Number(number) => number.to_bits().into(),
        }
    }
}

/// A table of functions that do nothing, with some others in their places.
fn functions(others: &[(usize, *const c_void)]) -> Object {
    const COUNT: usize = 0x120;
    let table = room(COUNT * 8);
    for place in 0..COUNT {
        write(table, place * 8, stand_ins::nothing as *const c_void as usize);
    }
    for &(offset, function) in others {
        write(table, offset, function);
    }
    table
}

/// The game with the forms of its plugin.
pub struct Original {
    pub game: MutexGuard<'static, Game>,
    /// Something that looks like the machine for scripts, as far as functions ask it.
    machine: Object,
    calendar: Object,
}

impl Original {
    /// The game, which knows none of the forms of earlier tests, as these are changed.
    pub fn new(seed: u32) -> Self {
        let mut game = game();
        for (address, function) in replacements() {
            // SAFETY: the stand-ins have the signatures of the originals, and all tests here want the same.
            unsafe { game.replace(address, function) };
        }
        *theirs() = Some(Side::new(seed));
        known(HashMap::clear);
        static MACHINE: OnceLock<Object> = OnceLock::new();
        let machine = *MACHINE.get_or_init(|| {
            use stand_ins::{begin, complain, go_on};
            let of_machine =
                [(0x160, begin as *const c_void), (0x188, go_on as *const c_void), (0x1e0, complain as *const c_void)];
            let machine = room(0x10);
            write(machine, 0, functions(&of_machine));
            machine
        });
        let original = Self { game, machine, calendar: room(0x40) };
        original.put_globals();
        original.set_moment(0, false, true);
        original
    }

    /// Puts objects into the places where the game looks for its managers.
    fn put_globals(&self) {
        const INI: usize = 0x1_45ed_b528;
        const PREFERENCES: usize = 0x1_45b5_be58;
        const SAVES: usize = 0x1_45a7_3360;
        const ACTORS: usize = 0x1_458c_ee98;
        /// Where the lists of actors are, of which each is for another amount of care.
        const LISTS: usize = 0xa0;
        // The time is made of variables that scripts can change too.
        for place in 0..6 {
            const YEAR: u32 = 0x35;
            write(self.calendar, 8 + place as usize * 8, self.form(FormId(YEAR + place)));
        }
        let actors = room(0x200);
        for (place, level) in BUSY.iter().enumerate() {
            let list = room(0x18);
            write(list, 0, array(&level.iter().map(|who| who.0).collect::<Vec<_>>()));
            write(list, 0x10, level.len() as u32);
            write(actors, LISTS + place * 8, list);
        }
        for (address, value) in [
            (INI, stand_ins::INI),
            (PREFERENCES, stand_ins::PREFERENCES),
            (SAVES, room(0x400)),
            (ACTORS, actors),
            (CALENDAR, self.calendar),
            (PROGRAM, room(0x200)),
            (STORY, room(0x100)),
        ] {
            self.set_global(address, value);
        }
    }

    fn set_global<T>(&self, address: usize, value: T) {
        // SAFETY: the game has a value of this size there.
        unsafe { self.game.global::<T>(address).write(value) };
    }

    /// Sets the year, month, day, hour, days that have passed, and how fast time goes.
    pub fn set_calendar(&self, values: [f32; 6]) {
        for (place, value) in values.into_iter().enumerate() {
            write(read(self.calendar, 8 + place * 8), 0x30, value);
        }
    }

    pub fn set_moment(&self, milliseconds: u64, is_in_menu: bool, has_begun: bool) {
        const MILLISECONDS: usize = 0x1_45b5_b6d8;
        self.set_global(MILLISECONDS, milliseconds);
        // SAFETY: the test has put objects there.
        unsafe {
            write(*self.game.global::<Object>(PROGRAM), 0x1d0, is_in_menu);
            write(*self.game.global::<Object>(STORY), 0xd0, has_begun);
        }
    }

    /// Makes something in the world that is one of a form, or takes it away.
    pub fn place(&self, thing: FormId, base: FormId) {
        use stand_ins::{has_keyword, is_dead, itself, player_knows};
        const IN_USE: u32 = 0x200;
        let object = room(0x490);
        let of_thing = [
            (0x190, itself as *const c_void),
            (0x198, itself as *const c_void),
            (0xd8, player_knows as *const c_void),
            (0x600, is_dead as *const c_void),
        ];
        write(object, 0, functions(&of_thing));
        write(object, LABELS, functions(&[(8, has_keyword as *const c_void)]));
        write(object, ID, thing.0);
        write(object, TYPE, if is_actor(thing) { ACTOR } else { REFERENCE });
        write(object, USES, IN_USE);
        write(object, BASE, self.form(base));
        known(|known| known.insert(thing, object));
    }

    pub fn place_all(&self, base: impl Fn(FormId) -> FormId) {
        things().for_each(|thing| self.place(thing, base(thing)));
    }

    pub fn set_flags(&self, thing: FormId, flags: u32) {
        write(self.form(thing), FLAGS, flags);
    }

    /// Makes the junk that the game made, which tells what the player knows.
    pub fn make_form(&self) {
        let form = self.load(MADE_FORM, &Raw { tag: Tag(*b"MISC"), flags: 0, version: 131, data: Vec::new() });
        // In front of its functions, a table has what a class is made of.
        let own = read::<Object>(form, 0) - 8;
        let table = array(&(0..0x100).map(|place| read::<usize>(own, place * 8)).collect::<Vec<_>>()) + 8;
        write(table, 0xd8, stand_ins::player_knows as *const c_void);
        write(form, 0, table);
    }

    /// Lets the game forget something that it can only find by its number.
    pub fn take_away(&self, form: FormId) {
        known(|known| known.remove(&form));
    }

    fn load(&self, id: FormId, raw: &Raw) -> Object {
        // The game looks for keywords, and for what is in lists, when it reads what has them.
        let listed = raw.named(*b"LNAM").filter(|_| raw.tag.0 == *b"FLST");
        for other in raw.keywords().chain(listed) {
            self.form(other);
        }
        let form = if READ.iter().any(|tag| **tag == raw.tag.0) {
            self.game.load_form_with(raw.tag, raw.flags, raw.version, &raw.data)
        } else {
            self.game.create_form(raw.tag).unwrap()
        };
        let form = form.address;
        write(form, ID, id.0);
        known(|known| known.insert(id, form));
        self.link(form, raw.tag);
        form
    }

    /// The object of a form, which the game reads when it is needed for the first time.
    pub fn form(&self, id: FormId) -> Object {
        if let Some(form) = known(|known| known.get(&id).copied()) {
            return form;
        }
        match RECORDS.raw.get(&id) {
            Some(raw) => self.load(id, raw),
            None => {
                // One that the game itself defines.
                let tag = RECORDS.forms.type_of(id).unwrap_or_else(|| panic!("there is no {id}"));
                self.load(id, &Raw { tag, flags: 0, version: 131, data: Vec::new() })
            }
        }
    }

    /// Puts the addresses of other forms in the place of their numbers, where functions here look at these forms.
    fn link(&self, form: Object, tag: Tag) {
        let keywords = call!(self.game, 0x1_4014_14e0, fn(Object) -> Object, form);
        if keywords != 0 {
            let (items, count): (Object, u32) = (read(keywords, 0x10), read(keywords, 0x18));
            self.link_items(items, count, 8);
        }
        match &tag.0 {
            b"FLST" => {
                let items: Object = read(form, 0x20);
                let all = (0..read::<u32>(form, 0x30) as usize).map(|place| id_of(read(items, place * 8)));
                // The game leaves out what does not exist.
                let all = all.filter(|&other| RECORDS.forms.type_of(other).is_some());
                let all: Vec<_> = all.map(|other| self.form(other)).collect();
                // The game adds to it later, so it has to have made the memory.
                let memory = call!(self.game, 0x1_4000_30d0, fn(u32) -> Object, (all.len().max(1) * 8) as u32);
                all.iter().enumerate().for_each(|(place, &other)| write(memory, place * 8, other));
                write(form, 0x20, memory);
                write(form, 0x28, all.len().max(1) as u32);
                write(form, 0x30, all.len() as u32);
            }
            b"COBJ" => self.link_pairs(read(form, 0x50)),
            b"MISC" => self.link_pairs(read(form, 0x158)),
            b"DIAL" => {
                let branch: Object = read(form, 0x38);
                write(form, 0x38, if branch == 0 { 0 } else { self.form(id_of(branch)) });
                let quest = RECORDS.forms.topics.get(id_of(form)).and_then(|topic| topic.data.quest);
                write(form, 0x40, quest.map_or(0, |quest| quest.id.0 as Object));
            }
            b"INFO" => {
                let topic = RECORDS.forms.answers.get(id_of(form)).and_then(|answer| answer.data.topic);
                write(form, 0x20, topic.map_or(0, |topic| self.form(topic.id)));
            }
            _ => {}
        }
    }

    /// Links an array of forms with numbers, if there is one.
    fn link_pairs(&self, pairs: Object) {
        if pairs != 0 {
            self.link_items(read(pairs, 0), read(pairs, 0x10), 0x10);
        }
    }

    fn link_items(&self, items: Object, count: u32, size: usize) {
        for place in 0..count as usize {
            let other: Object = read(items, place * size);
            if u32::try_from(other).is_ok_and(|other| other != 0) {
                write(items, place * size, self.form(id_of(other)));
            }
        }
    }

    /// Calls a function for scripts. `thing` is what it is called on, or 0 for a global one.
    pub fn call(
        &self,
        address: usize,
        thing: Object,
        arguments: &[Word],
        result: &ValueType,
        is_latent: bool,
    ) -> Answer {
        list().clear();
        let machine = self.machine as u64;
        let mut all = vec![Word::Whole(machine), Word::Whole(STACK.into()), Word::Whole(thing as u64)];
        // Large answers go to the place in the first argument.
        let has_place = !is_latent && matches!(result, ValueType::Text | ValueType::List(_));
        let place = room(0x10);
        if has_place {
            all.insert(0, Word::Whole(place as u64));
        }
        all.extend(arguments);
        if is_latent {
            assert!(self.raw_call::<bool>(address, &all), "no function here refuses to begin");
            return Answer::Nothing;
        }
        match result {
            ValueType::Number => Answer::Number(bits(self.raw_call(address, &all))),
            ValueType::Text => {
                self.raw_call::<u64>(address, &all);
                Answer::Text(fixed_text(place as *const usize))
            }
            ValueType::List(_) => {
                self.raw_call::<u64>(address, &all);
                Answer::List(list().clone())
            }
            _ => {
                let answer: u64 = self.raw_call(address, &all);
                match result {
                    ValueType::Integer => Answer::Whole(answer as i32),
                    ValueType::Bool => Answer::Bool(answer as u8 != 0),
                    ValueType::Object(_) => Answer::Form((answer != 0).then(|| id_of(answer as Object))),
                    _ => Answer::Nothing,
                }
            }
        }
    }

    fn raw_call<R>(&self, address: usize, all: &[Word]) -> R {
        type Function<D, R> =
            unsafe extern "win64" fn(u64, u64, u64, D, u64, u64, u64, u64, u64, u64, u64, u64, u64) -> R;
        let mut words = [0; 13];
        for (word, given) in words.iter_mut().zip(all) {
            *word = given.bits();
        }
        let [a, b, c, d, e, f, g, h, i, j, k, l, m] = words;
        // SAFETY: the first three arguments are whole numbers or addresses. Only the fourth one is in another register if
        // it is a number, and all others go over the stack, where the game leaves those alone that it does not want.
        unsafe {
            match all.get(3) {
                Some(&Word::Number(number)) => {
                    self.game.function::<Function<f32, R>>(address)(a, b, c, number, e, f, g, h, i, j, k, l, m)
                }
                _ => self.game.function::<Function<u64, R>>(address)(a, b, c, d, e, f, g, h, i, j, k, l, m),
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

    /// Presses a button of the last box.
    pub fn press(&self, button: i8) {
        let callback = *stand_ins::CALLBACK.lock().unwrap();
        call!(self.game, 0x1_413b_0170, fn(Object, i8), callback, button);
    }

    /// Whether the text of a message can have numbers in it.
    pub fn takes_numbers(&self, text: &str) -> bool {
        let text = CString::new(text).unwrap();
        call!(self.game, 0x1_404b_5cf0, fn(*const c_char) -> bool, text.as_ptr())
    }

    /// What is in a list, in the order in which scripts see it. Some of it may be gone.
    pub fn listed(&self, list: FormId) -> Vec<FormId> {
        let list = self.form(list);
        let numbers: Object = read(list, 0x38);
        let count = if numbers == 0 { 0 } else { read::<u32>(numbers, 0x10) };
        let by_number = (0..count as usize).map(|place| FormId(read(read(numbers, 0), place * 4)));
        let forms = (0..read::<u32>(list, 0x30) as usize).map(|place| id_of(read(read(list, 0x20), place * 8)));
        by_number.chain(forms).collect()
    }

    /// The value of a variable.
    pub fn variable(&self, variable: FormId) -> u32 {
        bits(read(self.form(variable), 0x30))
    }

    pub fn set_said(&self, answer: FormId) {
        const SAID: u16 = 1 << 14;
        let answer = self.form(answer);
        write(answer, 0x44, read::<u16>(answer, 0x44) | SAID);
    }

    /// Whether a conversation can begin with a branch.
    pub fn is_beginning(&self, branch: FormId) -> bool {
        read::<u32>(self.form(branch), 0x20) & 1 != 0
    }

    /// When the player left an area, and its level.
    pub fn zone(&self, zone: FormId) -> (u32, u16) {
        let zone = self.form(zone);
        (read(zone, 0x38), read(zone, 0x44))
    }

    pub fn set_zone(&self, zone: FormId, left_at: u32, level: u16) {
        let zone = self.form(zone);
        write(zone, 0x38, left_at);
        write(zone, 0x44, level);
    }

    /// What scripts added to a leveled list, in its order there: what, from which level on, and how many.
    pub fn entries(&self, list: FormId) -> Vec<(FormId, u16, u16)> {
        const LIST: usize = 0x68;
        let list = self.form(list) + LIST;
        let (added, count): (Object, u8) = (read(list, 0x20), read(list, 0x28));
        let mut entries: Vec<Object> = (0..usize::from(count)).map(|place| read(added, place * 8)).collect();
        entries.sort_unstable();
        entries.into_iter().map(|entry| (id_of(read(entry, 0)), read(entry, 0x12), read(entry, 0x10))).collect()
    }

    /// How many entries a leveled list has in all.
    pub fn entry_count(&self, list: FormId) -> usize {
        read::<u8>(self.form(list), 0x68 + 0x29).into()
    }

    /// The order and the property of each rule in each set, and the forms whose rules were added.
    pub fn rules(&self, rules: FormId) -> (Vec<Vec<(u16, u8)>>, Vec<FormId>) {
        let rules = self.form(rules);
        let set = |set: usize| {
            let (items, count): (Object, u32) = (read(rules, 0x28 + set * 0x18), read(rules, 0x38 + set * 0x18));
            let rule = |place: usize| (read(items, place * 0x38 + 0x2e), read(items, place * 0x38 + 0x2c));
            (0..count as usize).map(rule).collect()
        };
        let sources = (0..read::<u32>(rules, 0x128) as usize).map(|place| id_of(read(read(rules, 0x118), place * 8)));
        ((0..10).map(set).collect(), sources.collect())
    }

    /// Whether forms of its type can have keywords.
    pub fn can_have_keywords(&self, form: FormId) -> bool {
        call!(self.game, 0x1_4014_14e0, fn(Object) -> Object, self.form(form)) != 0
    }

    /// Whether the game knows that something is a component, which the test needs for what junk consists of.
    pub fn is_component(&self, form: FormId) -> bool {
        read::<u8>(self.form(form), TYPE) == COMPONENT
    }
}

/// Types of which functions here look at more than the type. The game does not read the others, as some of them want to be
/// in lists that are not there. Answers are only read after their topic, which is all that matters of them.
const READ: [&[u8; 4]; 43] = [
    b"ACTI", b"ADDN", b"ALCH", b"AMMO", b"ARMO", b"ARTO", b"BOOK", b"CMPO", b"COBJ", b"CONT", b"DIAL", b"DLBR",
    b"DOOR", b"ECZN", b"ENCH", b"FLOR", b"FLST", b"FURN", b"GLOB", b"IDLM", b"INGR", b"INNR", b"KEYM", b"KYWD",
    b"LCTN", b"LIGH", b"LVLI", b"LVLN", b"LVSP", b"MESG", b"MGEF", b"MISC", b"MSTT", b"NOTE", b"NPC_", b"PACK",
    b"RACE", b"SCRL", b"SPEL", b"STAT", b"TACT", b"TERM", b"WEAP",
];

/// The script that calls everything.
pub const STACK: u32 = 7;
/// Where the game has its calendar, the program itself, and who tells the story.
const CALENDAR: usize = 0x1_458d_0ac0;
const PROGRAM: usize = 0x1_45aa_4278;
const STORY: usize = 0x1_458d_0778;
