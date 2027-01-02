//! Scripts of forms: written back as records have them, and found.

use std::{cell::RefCell, collections::BTreeMap, ffi::c_void, fs, slice};

use f4_core::{name::Name, random::Random};
use f4_formats::plugin::{self, Fields, Header, Item, Items, Record, Tag};
use f4_forms::{
    Form, FormType,
    load_order::{Plugin, Slot},
    record::{Field, Origin},
    script::{
        Change, Script,
        extra::{find, write},
    },
};
use f4_oracle::{
    data,
    game::{Game, game},
};

/// Stands for a type of form of which only the scripts matter.
#[derive(Clone, Default)]
struct Holder;

impl FormType for Holder {
    const TAG: Tag = Tag(*b"MISC");

    fn read(&mut self, _: &mut Field<'_>) {}
}

/// The scripts in a field of a record, with the numbers of forms as they are in it.
fn read(data: &[u8]) -> Vec<Script> {
    let plugin = Plugin {
        name: String::new(),
        header: Header::default(),
        slot: Slot::Normal(0xff),
        masters: (0..=0xff).map(Slot::Normal).collect(),
    };
    let data = [b"XXXX\x04\0", &(data.len() as u32).to_le_bytes()[..], b"VMAD\0\0", data].concat();
    let record = Record::new(Holder::TAG, 0x800, 131, &data);
    Form::<Holder>::read(&record, Origin { plugin: &plugin, texts: None }, None).unwrap().0.scripts.attached
}

/// Names are spelled as they were the first time, in the game and here.
fn same_bytes(ours: &[u8], theirs: &[u8]) {
    assert!(ours.eq_ignore_ascii_case(theirs), "{ours:?}\n{theirs:?}");
}

#[test]
#[ignore = "needs the game's files"]
fn scripts_of_records_are_written_as_they_were() {
    fn visit(items: Items<'_>, counts: &mut BTreeMap<&str, u32>) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) => {
                    // Scripts come before all fields that are not of all types of forms.
                    let data = record.data().unwrap();
                    let fields = Fields::new(&data).take(3).map(Result::unwrap);
                    for field in fields.filter(|field| field.tag == Tag(*b"VMAD")) {
                        let scripts = read(field.data);
                        let bytes = write(&scripts, |form| form.0);
                        let result = if scripts.is_empty() {
                            // They have only fragments.
                            "without scripts"
                        } else if field.data.starts_with(&[6, 0, 2, 0]) {
                            // Fragments and the scripts of aliases follow.
                            same_bytes(&bytes, &field.data[..bytes.len()]);
                            assert_eq!(read(&bytes), scripts);
                            "the same"
                        } else {
                            "older"
                        };
                        *counts.entry(result).or_default() += 1;
                    }
                }
                Item::Group(group) => visit(group.items, counts),
            }
        }
    }
    let mut counts = BTreeMap::new();
    for path in data::files("esm") {
        visit(plugin::read(&fs::read(path).unwrap()).unwrap().1, &mut counts);
    }
    println!("{counts:?}");
    assert!(counts["the same"] > 10_000);
}

/// A `BSStorage`.
#[repr(C)]
struct Storage {
    functions: *const [usize; 16],
    /// Of these, the game looks at the place of a buffer, which is not there.
    unused: [usize; 5],
    data: Vec<u8>,
    position: usize,
}

unsafe extern "win64" fn size(storage: *const Storage) -> usize {
    // SAFETY: here and below, the game passes the storage that it was given.
    unsafe { (*storage).data.len() }
}

unsafe extern "win64" fn position(storage: *const Storage) -> usize {
    // SAFETY: as above.
    unsafe { (*storage).position }
}

unsafe extern "win64" fn read_bytes(storage: *mut Storage, count: usize, to: *mut u8) -> u32 {
    // SAFETY: as above, and there is room for what the game asks for.
    unsafe {
        let storage = &mut *storage;
        let Some(bytes) = storage.data.get(storage.position..storage.position + count) else { return 1 };
        to.copy_from_nonoverlapping(bytes.as_ptr(), count);
        storage.position += count;
    }
    0
}

unsafe extern "win64" fn write_bytes(storage: *mut Storage, count: usize, from: *const u8) -> u32 {
    // SAFETY: as above, and there are so many bytes.
    unsafe {
        let storage = &mut *storage;
        storage.data.truncate(storage.position);
        storage.data.extend_from_slice(slice::from_raw_parts(from, count));
        storage.position += count;
    }
    0
}

fn storage(data: Vec<u8>) -> Storage {
    let mut functions = [0; 16];
    functions[1] = size as *const () as usize;
    functions[2] = position as *const () as usize;
    functions[4] = read_bytes as *const () as usize;
    functions[5] = write_bytes as *const () as usize;
    Storage { functions: Box::leak(Box::new(functions)), unused: [0; 5], data, position: 0 }
}

/// An object of the original of which only the table of its virtual functions and its first field matter.
fn fake(named: &[(usize, *const c_void)], field: usize) -> usize {
    let mut functions = [zero as *const () as usize; 64];
    for (place, function) in named {
        functions[*place] = function.addr();
    }
    let functions = Box::leak(Box::new(functions)).as_ptr().expose_provenance();
    Box::leak(Box::new([functions, field])).as_ptr().expose_provenance()
}

unsafe extern "win64" fn zero() -> usize {
    0
}

unsafe extern "win64" fn yes() -> bool {
    true
}

unsafe extern "win64" fn first_field(object: *const usize) -> usize {
    // SAFETY: it is one of `fake`.
    unsafe { *object.add(1) }
}

unsafe extern "win64" fn same(_: usize, handle: u64) -> u64 {
    handle
}

/// The form of a handle, and what it is based on.
const OWN: u64 = 0xffff_0000_0800;
const BASE: u64 = 0xffff_0000_0900;

unsafe extern "win64" fn parent(_: usize, handle: u64) -> u64 {
    if handle == OWN { BASE } else { NOBODY }
}

/// The handle of nothing.
const NOBODY: u64 = 0xffff_0000_0000;

unsafe extern "win64" fn nobody(_: usize) -> u64 {
    NOBODY
}

thread_local! {
    /// The scripts that the game asks about, and the one that is wanted.
    static ASKED: RefCell<(Vec<Name>, Option<Name>)> = RefCell::default();
}

/// An `IFindBoundObjectFunctor`, which wants one script.
unsafe extern "win64" fn is_wanted(_: usize, script: *const *const *const u8) -> bool {
    // SAFETY: it is a pointer to a pointer to a `BoundScript`, which has its name at 8. Names have their letters at 0x18.
    let name = unsafe { f4_oracle::game::text((*(*script).add(1)).add(0x18)) };
    ASKED.with_borrow_mut(|(asked, wanted)| {
        asked.push(Name::new(&name));
        Some(Name::new(&name)) == *wanted
    })
}

/// A `GameScript::ObjectBindPolicy` of the original.
struct Policy<'a> {
    game: &'a Game,
    address: usize,
    /// What translates the numbers of forms between the game and a plugin.
    numbers: usize,
}

impl<'a> Policy<'a> {
    fn new(game: &'a Game, has_base: bool) -> Self {
        let has_base = if has_base { yes as *const c_void } else { zero as _ };
        let named = [(6, nobody as *const c_void), (8, has_base), (9, parent as _), (11, same as _)];
        let handles = fake(&named, 0);
        let machine = fake(&[(0x198 / 8, first_field as _)], handles);
        // The first plugin of the load order, whose forms have the numbers that they have in it.
        let plugin = Box::leak(Box::new([0_usize; 0x80])).as_ptr();
        let object = Box::leak(Box::new([0_usize; 0x20])).as_mut_ptr();
        let numbers = Box::leak(Box::new([0_usize; 8])).as_mut_ptr();
        // SAFETY: the signatures are those of the original, and there is enough room for both objects.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut usize) -> usize>(0x1_4137_dc70)(object);
            *object = *(fake(&[], 0) as *const usize);
            *object.add(1) = machine;
            *object.add(2) = machine;
            type Construct = unsafe extern "win64" fn(*mut usize, *const usize, usize) -> usize;
            game.function::<Construct>(0x1_412e_4830)(numbers, plugin, handles);
        }
        Self { game, address: object.expose_provenance(), numbers: numbers.expose_provenance() }
    }

    /// Gives a form the scripts of a field.
    fn load(&self, handle: u64, data: &[u8]) {
        type Load = unsafe extern "win64" fn(usize, u64, usize, *mut Storage);
        // SAFETY: the signature is that of the original, and the objects have all that it uses of them.
        unsafe {
            self.game.function::<Load>(0x1_426e_40e0)(self.address, handle, self.numbers, &mut storage(data.to_vec()));
        }
    }

    /// Writes the scripts of a form, and gives the size that the game expects.
    fn write(&self, handle: u64) -> (Vec<u8>, u32) {
        type Write = unsafe extern "win64" fn(usize, u64, usize, *mut Storage);
        type Size = unsafe extern "win64" fn(usize, u64) -> u32;
        // If it has no room at all, the game writes nothing.
        let mut storage = storage(vec![0]);
        // SAFETY: as above.
        let size = unsafe {
            self.game.function::<Write>(0x1_426e_3e90)(self.address, handle, self.numbers, &mut storage);
            self.game.function::<Size>(0x1_426e_3d10)(self.address, handle)
        };
        (storage.data, size)
    }

    /// Whether a form has scripts of its own.
    fn has(&self, handle: u64) -> bool {
        // SAFETY: as above.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(usize, u64) -> bool>(0x1_426e_29d0)(self.address, handle)
        }
    }

    /// Whether a form or its base has a script, and the scripts that the game looks at on its way.
    fn find(&self, handle: u64, name: &Name) -> (bool, Vec<Name>) {
        type Find = unsafe extern "win64" fn(usize, u64, usize) -> bool;
        ASKED.set((Vec::new(), Some(*name)));
        let wanted = fake(&[(1, is_wanted as _)], 0);
        // SAFETY: as above.
        let found = unsafe { self.game.function::<Find>(0x1_426e_43a0)(self.address, handle, wanted) };
        (found, ASKED.take().0)
    }
}

/// Made-up data of a field.
struct Writer<'a> {
    random: &'a mut Random,
    data: Vec<u8>,
}

impl Writer<'_> {
    fn count(&mut self, limit: u32) -> u32 {
        self.random.below(limit)
    }

    fn text(&mut self) {
        let text: &[u8] =
            [&b"Alpha"[..], b"Beta", b"Ma\xeda", b"", b"Gamma", "Шлем".as_bytes()][self.count(6) as usize];
        self.data.extend((text.len() as u16).to_le_bytes());
        self.data.extend(text);
    }

    fn value(&mut self, kind: u8) {
        match kind {
            1 => {
                let alias = [0xffff, 3, 0][self.count(3) as usize];
                self.data.extend([0_u16, alias].map(u16::to_le_bytes).concat());
                let form = self.count(3) * 0x801;
                self.data.extend(form.to_le_bytes());
            }
            2 => self.text(),
            3 | 4 => {
                let number = self.random.unit() * 100.0 - 50.0;
                self.data.extend(number.to_le_bytes());
            }
            5 => {
                let value = self.count(2) as u8;
                self.data.push(value);
            }
            7 => {
                let count = self.count(4);
                self.data.extend(count.to_le_bytes());
                (0..count).for_each(|_| self.property(5));
            }
            _ => {}
        }
    }

    fn property(&mut self, kinds: u32) {
        self.text();
        let kind = [1, 2, 3, 4, 5, 0, 7][self.count(kinds) as usize];
        let count = self.count(4);
        let is_list = kind != 0 && count > 0 && self.count(2) == 0;
        let change = self.count(4) as u8;
        self.data.extend([if is_list { kind + 10 } else { kind }, change]);
        if is_list {
            self.data.extend(count.to_le_bytes());
            (0..count).for_each(|_| self.value(kind));
        } else {
            self.value(kind);
        }
    }

    fn scripts(mut self) -> Vec<u8> {
        let (count, mut names) = (self.count(4) as u16, vec!["One", "ONE", "Two", "Three", "Four"]);
        names.remove(self.count(2) as usize);
        self.data.extend([6, 2, count].map(u16::to_le_bytes).concat());
        for _ in 0..count {
            // The game keeps both of two scripts with the same name if they come together, and we the last one.
            let name = names.swap_remove(self.count(names.len() as u32) as usize);
            self.data.extend((name.len() as u16).to_le_bytes());
            self.data.extend(name.as_bytes());
            let (change, count) = (self.count(4) as u8, self.count(6) as u16);
            self.data.push(change);
            self.data.extend(count.to_le_bytes());
            (0..count).for_each(|_| self.property(7));
        }
        self.data
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn scripts_are_written_and_found_the_same() {
    let game = game();
    let mut random = Random::new(11);
    let (mut sizes, mut found, mut hidden) = (0, [0; 2], 0);
    for round in 0..4000 {
        let policy = Policy::new(&game, round % 4 > 0);
        let [own, base] = [OWN, BASE].map(|handle| {
            policy.load(handle, &Writer { random: &mut random, data: Vec::new() }.scripts());
            let (bytes, size) = policy.write(handle);
            let scripts = read(&bytes);
            assert_eq!(policy.has(handle), !scripts.is_empty());
            let ours = write(&scripts, |form| form.0);
            if scripts.is_empty() {
                // The game writes that there are none, and says that it needs no room for it.
                assert_eq!((&*bytes, size, &*ours), (&[6, 0, 2, 0, 0, 0][..], 0, &[][..]));
            } else {
                same_bytes(&ours, &bytes);
                assert_eq!(ours.len(), size as usize);
            }
            sizes += size;
            scripts
        });
        for (handle, own, base) in [(OWN, &own, &*base), (BASE, &base, &[])] {
            for name in ["one", "Two", "Three", "Four", "Five"].map(Name::new) {
                let (is_there, theirs) = policy.find(handle, &name);
                let mut asked = Vec::new();
                let script = find(own, base, |script| {
                    asked.push(script.name);
                    script.name == name
                });
                if own.iter().any(|script| script.change == Change::Removed) {
                    // Then the game hides everything of the base, where we hide only the script that is removed.
                    assert_eq!(is_there, find(own, &[], |script| script.name == name).is_some());
                    hidden += u32::from(!is_there && script.is_some());
                } else {
                    assert_eq!((script.is_some(), asked), (is_there, theirs));
                }
                found[usize::from(script.is_some())] += 1;
            }
        }
    }
    println!("{sizes} bytes, {found:?} scripts, {hidden} hidden by the game");
    assert!(found.iter().all(|&count| count > 1000), "{found:?}");
}
