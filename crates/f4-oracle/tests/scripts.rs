//! Lets the game's own code read the scripts of forms, and compares what it understands with the port.

#![expect(clippy::undocumented_unsafe_blocks, reason = "one comment for each function says it for all in it")]

use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::{CStr, c_char, c_void},
    fs, mem, ptr,
    sync::OnceLock,
};

use f4_core::{name::Name, random::Random};
use f4_formats::{
    plugin::{self, Fields, Item, Items, Record, Tag},
    reader,
};
use f4_forms::{
    Form, FormId, FormType,
    load_order::{Plugin, Slot},
    record::{Field, Origin},
    script::{Change, Event, Fragment, Fragments, Object, Property, Script, Scripts, Value},
};
use f4_oracle::{
    data,
    game::{Game, game},
};

/// Stands for a type of form of which only the scripts matter.
#[derive(Clone, Default)]
struct Holder<const TAG: u32>;

impl<const TAG: u32> FormType for Holder<TAG> {
    const TAG: Tag = Tag(TAG.to_le_bytes());

    fn read(&mut self, _: &mut Field<'_>) {}
}

const QUEST: u32 = u32::from_le_bytes(*b"QUST");
const LINE: u32 = u32::from_le_bytes(*b"INFO");
const SCENE: u32 = u32::from_le_bytes(*b"SCEN");
const PACKAGE: u32 = u32::from_le_bytes(*b"PACK");
const PERK: u32 = u32::from_le_bytes(*b"PERK");
const TERMINAL: u32 = u32::from_le_bytes(*b"TERM");

fn field(data: &[u8]) -> Vec<u8> {
    let size = (data.len() as u32).to_le_bytes();
    [b"XXXX\x04\0", &size[..], b"VMAD\0\0", data].concat()
}

/// Reads scripts with the port. Gives nothing if it says that the field is broken.
fn read(tag: Tag, data: &[u8]) -> Option<Scripts> {
    fn read_as<const TAG: u32>(data: &[u8]) -> Option<Scripts> {
        let plugin = Plugin {
            name: String::new(),
            header: plugin::Header::default(),
            slot: Slot::Normal(7),
            masters: Vec::new(),
        };
        let data = field(data);
        let record = Record::new(Holder::<TAG>::TAG, 0x800, 131, &data);
        let (form, unread) = Form::<Holder<TAG>>::read(&record, Origin { plugin: &plugin, texts: None }, None).unwrap();
        unread.is_empty().then_some(form.scripts)
    }
    match u32::from_le_bytes(tag.0) {
        QUEST => read_as::<QUEST>(data),
        LINE => read_as::<LINE>(data),
        SCENE => read_as::<SCENE>(data),
        PACKAGE => read_as::<PACKAGE>(data),
        PERK => read_as::<PERK>(data),
        TERMINAL => read_as::<TERMINAL>(data),
        _ => read_as::<0>(data),
    }
}

thread_local! {
    /// What the game wants to keep.
    static KEPT: RefCell<(BTreeMap<u64, Vec<Script>>, Fragments)> = RefCell::default();
}

/// `BSFixedString::QString`.
static TEXT: OnceLock<unsafe extern "win64" fn(usize) -> *const c_char> = OnceLock::new();

/// The text of a `BSFixedString`.
unsafe fn text(address: usize) -> String {
    // SAFETY: the callers vouch for the address.
    unsafe {
        let text = TEXT.get().unwrap()(address);
        if text.is_null() { String::new() } else { reader::text(CStr::from_ptr(text).to_bytes()).into_owned() }
    }
}

unsafe fn name(address: usize) -> Name {
    // SAFETY: as for `text`.
    Name::new(&unsafe { text(address) })
}

unsafe fn get<T: Copy>(address: usize) -> T {
    // SAFETY: the callers vouch for it.
    unsafe { (address as *const T).read_unaligned() }
}

fn change(number: u16) -> Change {
    [Change::New, Change::Edited, Change::Inherited, Change::Removed][usize::from(number)]
}

fn object(handle: u64) -> Option<Object> {
    let alias = (handle >> 32) as u16;
    // The original makes the first number of the plugin out of 0, which no form has.
    let form = FormId(if handle as u32 == 0x700_0000 { 0 } else { handle as u32 });
    let object = Object { form, alias: (alias != 0xffff).then_some(alias) };
    assert_eq!(handle >> 48, 0);
    (object.form != FormId(0) || object.alias.is_some()).then_some(object)
}

/// Reads a `BoundScript::PropertySetting`.
unsafe fn property(address: usize) -> Property {
    // SAFETY, here and in the next two: the places are those of the original's classes.
    unsafe { Property { name: name(address), change: change(get::<u16>(address + 10)), value: value(address + 8) } }
}

/// Reads a `BoundScript::SimpleValue`.
unsafe fn value(address: usize) -> Value {
    unsafe {
        let at = address + 8;
        let count: usize = get(at);
        match get::<u16>(address) {
            0 => Value::None,
            1 => Value::Object(object(get(at))),
            2 => Value::Text(text(at)),
            3 => Value::Integer(get(at)),
            4 => Value::Number(get(at)),
            5 => Value::Bool(get(at)),
            7 => {
                let items: usize = get(at + 8);
                let mut members: Vec<_> = (0..count).map(|item| property(items + item * 32)).collect();
                members.sort_by_key(|member| member.name.to_lowercase());
                Value::Struct(members)
            }
            kind @ 11..=17 => {
                let items: usize = get(at + 8);
                let item = |item: usize| match kind - 10 {
                    1 => Value::Object(object(get(items + item * 8))),
                    2 => Value::Text(text(items + item * 8)),
                    3 => Value::Integer(get(items + item * 8)),
                    4 => Value::Number(get(items + item * 4)),
                    5 => Value::Bool(get(items + item * 8)),
                    _ => value(items + item * 24),
                };
                Value::List((0..count).map(item).collect())
            }
            kind => panic!("a value of the type {kind}"),
        }
    }
}

/// Reads a `BoundScript`.
unsafe fn script(address: usize) -> Script {
    unsafe {
        let change_and_count: u32 = get(address + 0x10);
        let properties = (0..change_and_count as usize >> 3).map(|index| property(address + 0x18 + index * 32));
        let mut properties: Vec<_> = properties.collect();
        properties.sort_by_key(|property| property.name.to_lowercase());
        Script { name: name(address + 8), change: change((change_and_count & 7) as u16), properties }
    }
}

/// Stands in for `ObjectBindPolicy::AddBoundInfo`.
unsafe extern "win64" fn keep_scripts(_: usize, handle: u64, scripts: usize) {
    // SAFETY, for all of these: the game passes what the signature of the original says. The array begins with
    // its allocator, and holds smart pointers.
    unsafe {
        let (items, count): (usize, u32) = (get(scripts + 8), get(scripts + 0x18));
        let scripts = (0..count as usize).map(|index| get::<usize>(items + index * 8));
        let scripts: Vec<_> = scripts.filter(|&address| address != 0).map(|address| script(address)).collect();
        KEPT.with_borrow_mut(|kept| {
            let old = kept.0.entry(handle).or_default();
            for script in scripts {
                old.retain(|old| old.name != script.name);
                old.push(script);
            }
        });
    }
}

/// Stands in for `FragmentSystem::SetFragmentBoundInfo`.
unsafe extern "win64" fn keep_script(_: usize, form: u32, pointer: usize) {
    assert_eq!(form, 0x800);
    unsafe {
        let address: usize = get(pointer);
        KEPT.with_borrow_mut(|kept| kept.1.script = (address != 0).then(|| script(address)));
    }
}

unsafe fn keep_function(event: Event, script: usize, function: usize) {
    unsafe {
        let fragment = Fragment { event, script: name(script), function: name(function) };
        KEPT.with_borrow_mut(|kept| {
            kept.1.functions.retain(|old| old.event != event);
            kept.1.functions.push(fragment);
        });
    }
}

/// Stands in for `FragmentSystem::SetQuestFragment`.
unsafe extern "win64" fn keep_stage(_: usize, _: u32, stage: u32, entry: u32, script: usize, function: usize) {
    unsafe { keep_function(Event::Stage { stage, entry }, script, function) }
}

/// Stands in for the functions of `FragmentSystem` for events of which a form has only one.
unsafe extern "win64" fn keep_single<const EVENT: usize>(_: usize, _: u32, script: usize, function: usize) {
    unsafe { keep_function([Event::Begin, Event::End, Event::Change][EVENT], script, function) }
}

/// Stands in for the functions of `FragmentSystem` for events with a number.
unsafe extern "win64" fn keep_numbered<const EVENT: usize>(
    _: usize,
    _: u32,
    number: u32,
    script: usize,
    function: usize,
) {
    let event = [Event::Action, Event::PhaseBegin, Event::PhaseEnd, Event::PerkEntry, Event::MenuItem][EVENT];
    unsafe { keep_function(event(number), script, function) }
}

/// Stands in for `BSStorage`.
#[repr(C)]
struct Storage {
    functions: *const [*const c_void; 8],
    data: *const [u8],
    position: usize,
}

unsafe extern "win64" fn size(storage: *const Storage) -> usize {
    unsafe { (*storage).data.len() }
}

unsafe extern "win64" fn position(storage: *const Storage) -> usize {
    unsafe { (*storage).position }
}

/// Reads nothing and gives an error if there are not enough bytes.
unsafe extern "win64" fn read_bytes(storage: *mut Storage, count: usize, to: *mut u8) -> u32 {
    unsafe {
        let storage = &mut *storage;
        let Some(bytes) = (&*storage.data).get(storage.position..storage.position + count) else { return 1 };
        to.copy_from_nonoverlapping(bytes.as_ptr(), count);
        storage.position += count;
        0
    }
}

/// An object of the original of which only the table of its virtual functions and a few fields matter.
#[repr(C)]
struct Fake {
    functions: *const [usize; 64],
    fields: [usize; 16],
}

unsafe extern "win64" fn first_field(object: *const Fake) -> usize {
    unsafe { (*object).fields[0] }
}

unsafe extern "win64" fn same(_: usize, handle: u64) -> u64 {
    handle
}

unsafe extern "win64" fn no_alias(_: usize, kind: u32, handle: u64) -> bool {
    assert_eq!(kind, 0);
    handle >> 32 == 0xffff
}

unsafe extern "win64" fn form_of_handle(policy: *const Fake, _: u32, _: u64) -> usize {
    unsafe { first_field(policy) }
}

unsafe extern "win64" fn nothing() {}

/// Lets the game read scripts.
fn read_with_game(game: &Game, tag: Tag, data: &[u8]) -> Scripts {
    const FORM: u64 = 0xffff_0000_0800;
    let kind = match u32::from_le_bytes(tag.0) {
        QUEST => b'P',
        LINE => b'O',
        SCENE => b'~',
        PACKAGE => b'R',
        PERK => b'_',
        TERMINAL => b'7',
        _ => 0,
    };
    // A `TESForm` has its number at 0x14 and its type at 0x1a.
    let mut form = [0_u8; 0x40];
    form[0x14..0x18].copy_from_slice(&0x800_u32.to_le_bytes());
    form[0x1a] = kind;

    let mut functions = [0; 64];
    functions[1] = no_alias as *const () as usize;
    functions[6] = 0x1_412e_2350;
    functions[11] = same as *const () as usize;
    functions[12] = form_of_handle as *const () as usize;
    let handles = Fake { functions: &raw const functions, fields: [form.as_ptr().expose_provenance(); 16] };

    let mut functions = [0; 64];
    functions[0x198 / 8] = first_field as *const () as usize;
    let machine = Fake { functions: &raw const functions, fields: [(&raw const handles).expose_provenance(); 16] };

    let mut functions = [0; 64];
    functions[0x50 / 8] = 0x1_4131_d100;
    let policy = Fake { functions: &raw const functions, fields: [(&raw const machine).expose_provenance(); 16] };

    // A `TESFile`, which has the plugin's place in the load order at 0x370.
    let mut plugin = [0_u64; 0x400 / 8];
    plugin[0x370 / 8] = 7;
    let mut handle_reader = [0_u64; 8];
    let mut functions = [ptr::null(); 8];
    functions[1] = size as *const c_void;
    functions[2] = position as *const c_void;
    functions[4] = read_bytes as *const c_void;
    let mut storage = Storage { functions: &raw const functions, data, position: 0 };

    KEPT.take();
    // SAFETY: the signatures are those of the original, and the objects have all that it uses of them.
    unsafe {
        type Construct = unsafe extern "win64" fn(*mut u64, *const u64, *const Fake) -> usize;
        game.function::<Construct>(0x1_412e_4830)(handle_reader.as_mut_ptr(), plugin.as_ptr(), &raw const handles);
        type Load = unsafe extern "win64" fn(*const Fake, u64, *const u64, *mut Storage);
        let load = game.function::<Load>(0x1_426e_40e0);
        load(&raw const policy, FORM, handle_reader.as_ptr(), &raw mut storage);
    }
    let (mut scripts, fragments) = KEPT.take();
    let attached = scripts.remove(&FORM).unwrap_or_default();
    let aliases = scripts.into_iter().map(|(handle, scripts)| (object(handle).unwrap(), scripts)).collect();
    let has_fragments = fragments != Fragments::default();
    Scripts { attached, fragments: has_fragments.then_some(fragments), aliases }
}

/// Puts everything in one order, because the original has none, and spells all texts the same way.
fn sort(scripts: &mut Scripts) {
    fn sort_properties(properties: &mut [Property]) {
        properties.sort_by_key(|property| property.name.to_lowercase());
        properties.iter_mut().for_each(|property| sort_value(&mut property.value));
    }
    fn sort_value(value: &mut Value) {
        match value {
            Value::Struct(members) => sort_properties(members),
            Value::List(values) => values.iter_mut().for_each(sort_value),
            // The original spells a text like an equal one that it already has.
            Value::Text(text) => text.make_ascii_lowercase(),
            _ => {}
        }
    }
    let by_name = |scripts: &mut Vec<Script>| {
        scripts.sort_by_key(|script| script.name.to_lowercase());
        scripts.iter_mut().for_each(|script| sort_properties(&mut script.properties));
    };
    by_name(&mut scripts.attached);
    // The game keeps nothing if there is nothing.
    let mut aliases: BTreeMap<_, Vec<Script>> = BTreeMap::new();
    for (alias, new) in mem::take(&mut scripts.aliases) {
        let old = aliases.entry((alias.form, alias.alias)).or_default();
        for script in new {
            old.retain(|old| old.name != script.name);
            old.push(script);
        }
        by_name(old);
    }
    aliases.retain(|_, scripts| !scripts.is_empty());
    let aliases = aliases.into_iter().map(|((form, alias), scripts)| (Object { form, alias }, scripts));
    scripts.aliases = aliases.collect();
    scripts.fragments.take_if(|fragments| *fragments == Fragments::default());
    if let Some(fragments) = &mut scripts.fragments {
        fragments.functions.sort_by_key(|fragment| format!("{:?}", fragment.event));
        fragments.script.iter_mut().for_each(|script| sort_properties(&mut script.properties));
    }
}

fn compare(game: &Game, tag: Tag, data: &[u8]) {
    let mut ours = read(tag, data).unwrap_or_else(|| panic!("the port cannot read this {tag}: {data:?}"));
    let mut theirs = read_with_game(game, tag, data);
    sort(&mut ours);
    sort(&mut theirs);
    assert_eq!(ours, theirs, "{tag}: {data:?}");
}

/// Writes data for scripts that is valid but not useful.
struct Writer<'a> {
    random: &'a mut Random,
    data: Vec<u8>,
    handles: u16,
}

impl Writer<'_> {
    fn below(&mut self, limit: i32) -> i32 {
        self.random.below(limit as u32) as i32
    }

    fn put<const N: usize>(&mut self, bytes: [u8; N]) {
        self.data.extend(bytes);
    }

    fn text(&mut self) {
        const TEXTS: [&[u8]; 8] = [b"One", b"ONE", b"Two", b"three", b"\xe9t\xe9", b"Four\0Five", b"six", b"Seven"];
        let text = TEXTS[self.below(8) as usize];
        self.put((text.len() as u16).to_le_bytes());
        self.data.extend(text);
    }

    /// Text, which sometimes is empty.
    fn text_or_none(&mut self) {
        if self.below(8) == 0 { self.put([0, 0]) } else { self.text() }
    }

    fn object(&mut self, must_have_alias: bool) {
        let form = (self.below(3) as u32 * 0x100_0801).to_le_bytes();
        let alias = if must_have_alias || self.below(2) == 0 { self.below(3) as u16 } else { 0xffff };
        if self.handles < 2 {
            self.put(form);
            self.put(alias.to_le_bytes());
            self.put([0, 0]);
        } else {
            self.put([0, 0]);
            self.put(alias.to_le_bytes());
            self.put(form);
        }
    }

    fn value(&mut self, kind: u8) {
        match kind {
            1 => self.object(false),
            2 => self.text_or_none(),
            3 => {
                let number = self.below(i32::MAX) - i32::MAX / 2;
                self.put(number.to_le_bytes());
            }
            4 => {
                let number = self.random.unit() * 100.0 - 50.0;
                self.put(number.to_le_bytes());
            }
            5 => {
                let number = self.below(3) as u8;
                self.put([number]);
            }
            7 => {
                let count = self.below(5);
                self.put(count.to_le_bytes());
                (0..count).for_each(|_| self.property(true));
            }
            _ => {}
        }
    }

    fn property(&mut self, is_member: bool) {
        const KINDS: [u8; 13] = [0, 1, 2, 3, 4, 5, 11, 12, 13, 14, 15, 7, 17];
        self.text_or_none();
        let kind = KINDS[self.below(if is_member { 11 } else { 13 }) as usize];
        let change = self.below(4) as u8;
        self.put([kind, change]);
        if kind > 10 {
            let count = self.below(4);
            self.put(count.to_le_bytes());
            (0..count).for_each(|_| self.value(kind - 10));
        } else {
            self.value(kind);
        }
    }

    fn script(&mut self) {
        if self.below(10) == 0 {
            // A script without a name has nothing else.
            self.put([0, 0]);
            return;
        }
        self.text();
        let (change, count) = (self.below(4) as u8, self.below(6) as u16);
        self.put([change]);
        self.put(count.to_le_bytes());
        (0..count).for_each(|_| self.property(false));
    }

    fn scripts(&mut self) {
        let count = self.below(4) as u16;
        self.handles = 1 + self.below(2) as u16;
        let version = 5 + self.below(2) as u8;
        self.put([version, 0]);
        self.put(self.handles.to_le_bytes());
        self.put(count.to_le_bytes());
        (0..count).for_each(|_| self.script());
    }

    fn function(&mut self) {
        self.put([1]);
        self.text_or_none();
        self.text_or_none();
    }

    fn fragments(&mut self, tag: u32) {
        let version = if tag == TERMINAL { self.below(4) } else { 2 + self.below(3) } as u8;
        self.put([version]);
        let (count, flags) = (self.below(5) as u16, self.below(8) as u8);
        match tag {
            QUEST => self.put(count.to_le_bytes()),
            LINE | SCENE | PACKAGE => self.put([flags]),
            _ => {}
        }
        if version < 3 && tag != TERMINAL {
            self.text_or_none();
        } else {
            self.script();
        }
        let bits = if tag == PACKAGE { 7 } else { 3 };
        match tag {
            LINE | SCENE | PACKAGE => (0..(flags & bits).count_ones()).for_each(|_| self.function()),
            _ => {}
        }
        if matches!(tag, SCENE | PERK | TERMINAL) {
            self.put(count.to_le_bytes());
        }
        for _ in 0..if matches!(tag, LINE | PACKAGE) { 0 } else { count } {
            if tag == SCENE {
                let kind = self.below(3) as u8;
                self.put([kind]);
            }
            for _ in 0..if tag == QUEST { 2 } else { 1 } {
                let number = self.below(3);
                self.put(number.to_le_bytes());
            }
            self.function();
        }
        if tag == QUEST {
            let handles = self.handles;
            let count = self.below(4) as u16;
            self.put(count.to_le_bytes());
            for _ in 0..count {
                self.handles = handles;
                self.object(true);
                self.scripts();
            }
        }
    }
}

/// Gives the scripts of all records of the owner's plugins.
fn each_field(mut use_field: impl FnMut(Tag, &[u8])) {
    fn visit(items: Items<'_>, use_field: &mut impl FnMut(Tag, &[u8])) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) => {
                    // They come before all fields that are not of all types of forms.
                    for field in Fields::new(&record.data().unwrap()).take(3).map(Result::unwrap) {
                        if field.tag == Tag(*b"VMAD") {
                            use_field(record.tag, field.data);
                        }
                    }
                }
                Item::Group(group) => visit(group.items, use_field),
            }
        }
    }
    for path in data::files("esm") {
        visit(plugin::read(&fs::read(path).unwrap()).unwrap().1, &mut use_field);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn scripts_mean_the_same() {
    let mut game = game();
    // SAFETY: the signatures are those of the original.
    unsafe {
        TEXT.get_or_init(|| game.function(0x1_401b_2e10));
        for (address, function) in [
            (0x1_426e_3080, keep_scripts as *const c_void),
            (0x1_412d_83c0, keep_script as _),
            (0x1_412d_4b40, keep_stage as _),
            (0x1_412d_5280, keep_single::<0> as _),
            (0x1_412d_53f0, keep_single::<1> as _),
            (0x1_412d_5900, keep_single::<0> as _),
            (0x1_412d_5a70, keep_single::<1> as _),
            (0x1_412d_6fd0, keep_single::<0> as _),
            (0x1_412d_7140, keep_single::<1> as _),
            (0x1_412d_72b0, keep_single::<2> as _),
            (0x1_412d_5be0, keep_numbered::<0> as _),
            (0x1_412d_5e40, keep_numbered::<1> as _),
            (0x1_412d_6160, keep_numbered::<2> as _),
            (0x1_412d_79c0, keep_numbered::<3> as _),
            (0x1_412d_7ec0, keep_numbered::<4> as _),
            // What reports errors.
            (0x1_426e_7bb0, nothing as _),
            (0x1_4132_2250, nothing as _),
        ] {
            game.replace(address, function);
        }
    }
    let mut counts = BTreeMap::new();
    each_field(|tag, data| {
        compare(&game, tag, data);
        *counts.entry(tag.to_string()).or_insert(0) += 1;
    });
    println!("{} records: {counts:?}", counts.values().sum::<i32>());

    let mut random = Random::new(5);
    for round in 0..20_000 {
        let tag = [0, QUEST, LINE, SCENE, PACKAGE, PERK, TERMINAL][round % 7];
        let mut writer = Writer { random: &mut random, data: Vec::new(), handles: 0 };
        writer.scripts();
        if tag != 0 && round % 5 > 0 {
            // The numbers of forms in the script of the fragments are written as in the others.
            writer.fragments(tag);
        }
        let data = writer.data;
        compare(&game, Tag(tag.to_le_bytes()), &data);
    }
}
