//! What saves say about objects and actors, against real saves and the game's own functions that load them.

use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
    slice,
    sync::MutexGuard,
    time::SystemTime,
};

use f4_formats::{
    plugin::{Header, Tag},
    save::Save,
};
use f4_forms::{
    FormId,
    load_order::{Found, LoadOrder, Slot},
};
use f4_oracle::{
    game::{self, Game, game},
    shading::Memory,
};
use f4_save::{
    BaseActorChanges, ChangedActor, ChangedObject, ChangedReference, Extra, FormNumbers, Reader, ReferenceChanges,
    SavedPlugins, Writer,
    actor::OnlyActor,
    reference::{CreatedFlags, CreatedReference, FarPlace, Place, Position},
};
use proptest::{
    prelude::Rng,
    test_runner::{RngAlgorithm, TestRng},
};

/// The saves in `private/saves`, or in the folder that `F4_SAVES` names. Tests only read them.
fn saves() -> Vec<Vec<u8>> {
    let folder = env::var_os("F4_SAVES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves"), PathBuf::from);
    let files = fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "fos"));
    files.sort();
    assert!(!files.is_empty(), "no saves in {}", folder.display());
    files.iter().map(|path| fs::read(path).unwrap()).collect()
}

/// What a save has about an object or an actor.
enum Changed {
    Object(ChangedObject),
    Actor(ChangedActor),
}

impl Changed {
    fn write(&self, writer: &mut Writer<'_>) {
        match self {
            Self::Object(object) => object.write(writer),
            Self::Actor(actor) => actor.write(writer),
        }
    }

    fn reference(&self) -> &ChangedReference {
        match self {
            Self::Object(object) => &object.reference,
            Self::Actor(actor) => &actor.reference,
        }
    }
}

/// Reads every object and every actor of a save.
fn each_reference(save: &Save<'_>, mut take: impl FnMut(FormId, ReferenceChanges, &[u8], Changed, &mut FormNumbers)) {
    let mut numbers = FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect());
    for form in &save.changed_forms {
        let id = Reader::new(&form.form, &numbers, form.layout).form().unwrap();
        let (contents, changes) = (form.unpack().unwrap(), ReferenceChanges::from_bits_retain(form.changes));
        let reader = Reader::new(&contents, &numbers, form.layout);
        let changed = match form.kind.tag() {
            Tag(tag) if tag == *b"REFR" => ChangedObject::read(id, changes, reader).map(Changed::Object),
            Tag(tag) if tag == *b"ACHR" => ChangedActor::read(id, changes, reader).map(Changed::Actor),
            _ => continue,
        };
        let changed = changed.unwrap_or_else(|error| panic!("{:?} with {changes:?}: {error}", form.form));
        take(id, changes, &contents, changed, &mut numbers);
    }
}

#[test]
#[ignore = "needs saves of the game"]
fn references_are_read_and_written_again() {
    /// How many forms have a bit, and for how many of them all that the bit stands for is known.
    type Table = BTreeMap<(&'static str, u32), (usize, usize)>;

    let (mut table, mut extra) = (Table::new(), BTreeMap::<u8, usize>::new());
    let (mut objects, mut actors) = (0, [0; 4]);
    for data in saves() {
        let save = Save::read(&data).unwrap();
        each_reference(&save, |id, changes, contents, changed, numbers| {
            let mut writer = Writer::new(numbers);
            changed.write(&mut writer);
            assert!(writer.finish() == contents, "other bytes than in the file for {id:?} with {changes:?}");

            let reference = changed.reference();
            for number in reference.extra.iter().flatten().map(f4_save::Extra::number) {
                *extra.entry(number).or_default() += 1;
            }
            let (kind, place) = match &changed {
                Changed::Object(object) => {
                    objects += 1;
                    ("REFR", &object.place)
                }
                Changed::Actor(actor) => {
                    if let Some(OnlyActor::Thinking { last, .. }) = &actor.actor {
                        // Otherwise something in front of it is longer or shorter than it seems.
                        assert!((-1.0..24.0).contains(&last.hour), "{id:?} thought at {}", last.hour);
                    }
                    actors[match actor.actor.as_ref().unwrap() {
                        OnlyActor::Thinking { .. } => 0,
                        OnlyActor::Moving { .. } => 1,
                        OnlyActor::Fighting { .. } => 2,
                        OnlyActor::Idle { .. } => 3,
                    }] += 1;
                    ("ACHR", &actor.place)
                }
            };
            let mut unread = reference.unread.as_ref().map_or(ReferenceChanges::empty(), |unread| unread.changes);
            if place.physics.as_ref().is_some_and(|physics| !physics.contents.is_empty()) {
                unread |= ReferenceChanges::MOVED_BY_PHYSICS;
            }
            if reference.animation.as_ref().is_some_and(|animation| !animation.contents.is_empty()) {
                unread |= ReferenceChanges::ANIMATION;
            }
            for bit in (0..32).filter(|bit| changes.bits() >> bit & 1 != 0) {
                let (all, known) = table.entry((kind, bit)).or_default();
                *all += 1;
                *known += usize::from(unread.bits() >> bit & 1 == 0);
            }
        });
    }
    for ((kind, bit), (all, known)) in &table {
        println!("{kind} bit {bit}: {known} of {all}");
    }
    println!("extra data: {extra:?}");
    println!("{objects} objects; actors: {actors:?}");
    assert!(objects > 1000, "only {objects} objects");
    assert!(actors[0] > 1000 && actors[1] > 100 && actors[3] > 10, "too few kinds of actors: {actors:?}");
    assert!(extra.len() > 30, "only {} kinds of extra data", extra.len());
    // These are the only parts that are kept as bytes.
    for ((kind, bit), (all, known)) in table {
        if !(ReferenceChanges::MOVED_BY_PHYSICS | ReferenceChanges::ANIMATION).bits() >> bit & 1 != 0 {
            assert_eq!(all, known, "{kind} bit {bit}");
        }
    }
}

/// The game, with an object for the save that it loads.
struct Loader {
    game: MutexGuard<'static, Game>,
    /// The `BGSSaveLoadGame`.
    save: Box<Memory>,
    /// The `BGSSaveLoadManager`, of which functions that write only ask whether they should.
    _manager: Box<Memory>,
}

impl Loader {
    /// Where a `BGSSaveLoadGame` has the version of the layout.
    const LAYOUT: usize = 0x364;

    fn new() -> Self {
        /// `pSaveLoadGame` and `pSaveLoadManager`.
        const SAVE: usize = 0x1_45a7_3360;
        const MANAGER: usize = 0x1_45a7_35c8;

        let game = game();
        let (mut save, manager) = (Memory::new(), Memory::new());
        // SAFETY: the constructor fills an object that is large enough. Both stay as long as the game is used.
        unsafe {
            game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_40cd_b990)(&raw const *save);
            game.global::<*const Memory>(SAVE).write(&raw const *save);
            game.global::<*const Memory>(MANAGER).write(&raw const *manager);
        }
        save.set(Self::LAYOUT, 68u8);
        Self { game, save, _manager: manager }
    }
}

/// A `BGSLoadFormBuffer` of the game that reads some bytes.
struct LoadBuffer<'a> {
    memory: Box<Memory>,
    data: &'a [u8],
}

impl<'a> LoadBuffer<'a> {
    fn new(loader: &Loader, data: &'a [u8], changes: u32) -> Self {
        /// Where the `BGSLoadFormData` has the changes, and the version of the layout.
        const CHANGES: usize = 0x28 + 0x18;
        const LAYOUT: usize = 0x28 + 0x23;

        let mut memory = Memory::new();
        // SAFETY: the constructor fills an object that is large enough.
        unsafe {
            let construct = loader.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4012_3f00);
            construct(&raw mut *memory);
        }
        memory.set(0x08, data.as_ptr());
        memory.set(0x20, data.len() as u32);
        memory.set(CHANGES, changes);
        memory.set(LAYOUT, 68u8);
        Self { memory, data }
    }

    /// How many bytes the game read so far.
    fn position(&self) -> usize {
        self.memory.get::<u32>(0x24) as usize
    }

    /// Lets the game read a number of variable size.
    fn count(&mut self, loader: &Loader) -> u32 {
        // SAFETY: `BGSLoadGameBuffer::LoadVariableSizedValue`, for a buffer with enough bytes.
        unsafe {
            assert!(self.position() + 4 <= self.data.len(), "the game may read four bytes");
            loader.game.function::<unsafe extern "win64" fn(*mut Memory) -> u32>(0x1_40d0_6dc0)(&raw mut *self.memory)
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn numbers_of_variable_size_are_those_of_the_game() {
    /// More than a number takes.
    const SIZE: usize = 16;

    let loader = Loader::new();
    let edges = [0u32, 0x3f, 0x40, 0xff, 0x3fff, 0x4000, 0xffff, 0x1_0000, 0x3fff_ffff];
    let others = (0..30).flat_map(|bit| [1 << bit, (1 << bit) + 1, 0x2aaa_aaaa >> (29 - bit)]);
    let mut forms = FormNumbers::default();
    for number in edges.into_iter().chain(others) {
        let (mut memory, bytes) = (Memory::new(), [0u8; SIZE]);
        memory.set(0x08, bytes.as_ptr());
        memory.set(0x10, SIZE as u32);
        // SAFETY: `BGSSaveGameBuffer::SaveVariableSizedValue`, for a buffer that has enough room and need not grow.
        unsafe {
            loader.game.function::<unsafe extern "win64" fn(*mut Memory, u32)>(0x1_40d0_9c70)(&raw mut *memory, number);
        }
        // SAFETY: the game wrote that many of the bytes.
        let theirs = unsafe { slice::from_raw_parts(memory.get::<*const u8>(0x08), memory.get::<u32>(0x14) as usize) };

        let mut writer = Writer::new(&mut forms);
        writer.count(number);
        let mut ours = writer.finish();
        assert_eq!(ours, theirs, "{number:#x}");

        let size = ours.len();
        ours.resize(SIZE, 0xff);
        let mut buffer = LoadBuffer::new(&loader, &ours, 0);
        assert_eq!((buffer.count(&loader), buffer.position()), (number, size));
        let mut reader = Reader::new(&ours, &forms, 68);
        assert_eq!((reader.count().unwrap(), SIZE - reader.left()), (number, size));
    }
}

/// A plugin as the game has it, with its slot.
fn plugin(slot: Slot) -> Box<Memory> {
    let mut file = Memory::new();
    match slot {
        Slot::Normal(index) => file.set(0x370, index),
        Slot::Small(index) => {
            file.set(0x334, 1u32 << 9);
            file.set(0x372, index);
        }
    }
    file
}

#[test]
#[ignore = "needs the game's executable"]
fn forms_move_with_their_plugins_as_in_the_game() {
    /// The load order of today. Those that end in `.esl` are small.
    const TODAY: [&str; 7] = ["Fallout4.esm", "New.esm", "B.esm", "WasSmall.esm", "A.esm", "New.esl", "IsSmall.esl"];
    /// What a save could have: plugins that are where they were, moved, gone, small now, and ordinary now.
    const PLUGINS: [&[u8]; 6] = [b"Fallout4.esm", b"A.esm", b"Gone.esm", b"b.ESM", b"IsSmall.esl", b"A.esm"];
    const SMALL_PLUGINS: [&[u8]; 4] = [b"Gone.esl", b"New.esl", b"WasSmall.esm", b"IsSmall.esl"];
    /// The highest digits of the forms of the plugin that is ordinary now.
    const WAS_SMALL: u32 = 0xfe002;

    let found = TODAY.iter().map(|&name| Found {
        name: name.to_owned(),
        written: SystemTime::UNIX_EPOCH,
        header: Header { version: 1.0, ..Header::default() },
    });
    let chosen: String = TODAY.iter().map(|name| format!("*{name}\n")).collect();
    let today = LoadOrder::new(found.collect(), &[], &chosen).unwrap();
    let saved = SavedPlugins::new(&PLUGINS, &SMALL_PLUGINS, &today);

    let mut loader = Loader::new();
    let files: Vec<_> =
        today.plugins().iter().map(|plugin| (plugin.name.to_lowercase(), self::plugin(plugin.slot))).collect();
    let file = |name: &&[u8]| {
        let name = str::from_utf8(name).unwrap().to_lowercase();
        files.iter().find(|(plugin, _)| *plugin == name).map_or(0, |(_, file)| file.address())
    };
    for (offset, list) in [(0, &PLUGINS[..]), (0x18, &SMALL_PLUGINS)] {
        let list: Vec<usize> = list.iter().map(file).collect();
        loader.save.set(offset + 0x10, list.len() as u32);
        loader.save.set(offset, list.leak().as_ptr());
    }

    let (mut found, mut gone, mut repaired) = (0, 0, 0);
    let high = (0..8).map(|plugin| plugin << 24).chain((0..6).map(|plugin| 0xfe00_0000 | plugin << 12));
    for form in high.flat_map(|high| [0, 1, 0x14, 0x7ff, 0x800, 0xfff].map(|low| high | low)).chain([
        0x01ab_cdef,
        0xfd00_0800,
        0xfeff_f800,
    ]) {
        // SAFETY: `BGSSaveLoadGame::GetConvertedFormID`, for lists of plugins of which it only looks at the slots.
        let theirs = unsafe {
            let convert = loader.game.function::<unsafe extern "win64" fn(*const Memory, u32) -> u32>(0x1_40cd_e410);
            convert(&raw const *loader.save, form)
        };
        let ours = saved.convert(FormId(form)).unwrap_or_default();
        if form >> 12 == WAS_SMALL {
            // The original keeps the place that the plugin had among the small ones, and so misses the form.
            assert_eq!(theirs, ours.0 | (WAS_SMALL & 0xfff) << 12, "{form:#010x}");
            assert_eq!(ours.0 & 0xff_ffff, form & 0xfff);
            repaired += 1;
            continue;
        }
        assert_eq!(ours, FormId(theirs), "{form:#010x}");
        *if theirs == 0 { &mut gone } else { &mut found } += 1;
    }
    assert!(found > 20 && gone > 20, "{found} forms are there and {gone} are gone");
    assert_eq!(repaired, 6);
}

#[test]
#[ignore = "needs the game's executable"]
fn places_mean_the_same_as_in_the_game() {
    /// Forms of the types of objects and actors, by the numbers that the game has for them while it runs.
    const TYPES: [u32; 2] = [0x40, 0x41];
    /// For each kind of place: its size, whether it is that of a reference, and whether it is that of a cell.
    const SIZES: usize = 0x1_4378_9ac0;

    let loader = Loader::new();
    // What tells of each byte where it was: no two are the same.
    let bytes: Vec<u8> = (1..=34).collect();
    let bits = [1, 2, 3, 25].map(|bit| 1u32 << bit);
    let mut kinds = BTreeMap::<u32, usize>::new();
    for form in [0x0100_0800, 0xff00_0801] {
        for chosen in 0..1 << bits.len() {
            let changes: u32 = (0..bits.len()).filter(|bit| chosen >> bit & 1 != 0).map(|bit| bits[bit]).sum();
            let kind = TYPES.map(|kind| {
                // SAFETY: `BGSSaveLoadInitialData::GetInitialDataType`, which only looks at its arguments.
                unsafe {
                    type PlaceKind = unsafe extern "win64" fn(u32, u32, u32) -> u32;
                    loader.game.function::<PlaceKind>(0x1_40ce_aaa0)(form, kind, changes)
                }
            });
            assert_eq!(kind[0], kind[1]);
            let kind = kind[0];
            *kinds.entry(kind).or_default() += 1;
            // SAFETY: the table has an entry for each kind.
            let size: usize = unsafe { loader.game.global::<[u8; 3]>(SIZES).add(kind as usize).read()[0] }.into();

            // Behind the place come what physics does, and the list of extra data, both empty.
            let physics = if changes & 1 << 2 != 0 { 2 } else { 0 };
            let extra = usize::from(changes & 1 << 25 != 0);
            let mut data = bytes[..size].to_vec();
            data.resize(size + physics + extra, 0);
            let numbers = FormNumbers::default();
            // The three bytes of a form are never a place in the list here.
            for start in [0, 27, 28].into_iter().filter(|start| start + 3 <= size) {
                data[start] |= 0x40;
            }
            let reader = Reader::new(&data, &numbers, 68);
            let ours = ChangedObject::read(FormId(form), ReferenceChanges::from_bits_retain(changes), reader).unwrap();

            if kind == 0 {
                assert_eq!(ours.place.place, None);
                continue;
            }
            let mut theirs = Memory::new();
            // SAFETY: `BGSSaveLoadInitialData::LoadInitialDataStruct`, which fills a `ReferenceInitialData`.
            unsafe {
                type LoadPlace = unsafe extern "win64" fn(*const u8, u32, *mut Memory) -> u32;
                loader.game.function::<LoadPlace>(0x1_40ce_adf0)(data.as_ptr(), kind, &raw mut *theirs);
            }
            let position =
                Position { location: FormId(theirs.get(0)), position: theirs.get(0x14), angles: theirs.get(0x20) };
            let theirs = match kind {
                4 => Place::Near(position),
                5 => Place::Created(CreatedReference {
                    position,
                    flags: CreatedFlags::from_bits_retain(theirs.get(0x2c)),
                    base: FormId(theirs.get(4)),
                }),
                6 => Place::Far(FarPlace {
                    now: position,
                    original: FormId(theirs.get(8)),
                    original_cell: theirs.get::<[i32; 2]>(0xc).map(|place| i16::try_from(place).unwrap()),
                }),
                _ => panic!("a place of the kind {kind}"),
            };
            assert_eq!(ours.place.place, Some(theirs), "{form:#x} with {changes:#x}");
        }
    }
    assert_eq!(kinds.into_keys().collect::<Vec<_>>(), [0, 4, 5, 6]);
}

/// Reads a list with extra data of one kind from the beginning of `data`, and gives how many bytes it takes.
fn read_extra(data: &[u8], numbers: &FormNumbers) -> Option<(Extra, usize)> {
    // Only the right length leaves nothing and lacks nothing.
    (2..=data.len()).find_map(|length| {
        let reader = Reader::new(&data[..length], numbers, 68);
        let reference = ChangedObject::read(FormId(0x0100_0800), ReferenceChanges::GAME_ONLY, reader).ok()?.reference;
        Some((reference.extra?.pop()?, length))
    })
}

/// A list with one thing of this kind, and bytes for it.
fn list_of(kind: u8, contents: &[u8]) -> Vec<u8> {
    const ONE: u8 = 1 << 2;
    [&[ONE, kind], contents].concat()
}

#[test]
#[ignore = "needs the game's executable"]
fn extra_data_is_saved_for_the_same_changes_as_in_the_game() {
    /// `iExtraChangeFlags`: the bits for each kind.
    const CHANGES: usize = 0x1_436d_0f40;

    let (loader, numbers) = (Loader::new(), FormNumbers::default());
    let mut known = 0;
    for kind in 0..0xd6 {
        let Some((extra, _)) = read_extra(&list_of(kind, &[0; 200]), &numbers) else { continue };
        known += 1;
        assert_eq!(extra.number(), kind);
        // SAFETY: the table has an entry for each kind.
        let theirs = unsafe { loader.game.global::<u32>(CHANGES).add(kind.into()).read() };
        assert_eq!(extra.changes(), theirs, "{extra:?}");
    }
    assert!(known > 60, "only {known} kinds are known");
}

#[test]
#[ignore = "needs the game's executable"]
fn extra_data_is_as_long_as_in_the_game() {
    /// The game's code for these looks into the actor or object that the list belongs to, or into the list of all
    /// crimes, and there are none. Real saves have all three.
    const NEED_MORE: [u8; 3] = [0x2d, 0x34, 0xa1];
    /// The longest list that is tried.
    const LENGTH: usize = 300;

    let loader = Loader::new();
    // So many places that hardly any three bytes lie outside. No form is there, as in the game.
    let numbers = FormNumbers::new(vec![FormId(0); 0x8_0000]);
    let mut random = TestRng::deterministic_rng(RngAlgorithm::ChaCha);
    let mut kinds = BTreeMap::<u8, BTreeSet<usize>>::new();
    for kind in (0..0xd6).filter(|kind| !NEED_MORE.contains(kind)) {
        for round in 0..40 {
            // Mostly small numbers, so that lists are short. The first time only 0.
            let contents: Vec<u8> = (0..LENGTH)
                .map(|_| match random.next_u32() % 6 {
                    _ if round == 0 => 0,
                    0 => random.next_u32() as u8 & 0xf,
                    1 => 4,
                    _ => 0,
                })
                .collect();
            let data = list_of(kind, &contents);
            let Some((extra, size)) = read_extra(&data, &numbers) else { continue };

            let mut list = Memory::new();
            let mut buffer = LoadBuffer::new(&loader, &data, !0);
            // SAFETY: the constructor of `ExtraDataList`, and its `LoadGame`.
            unsafe {
                loader.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4008_0750)(&raw mut *list);
                loader.game.function::<unsafe extern "win64" fn(*mut Memory, *mut Memory)>(0x1_4009_d540)(
                    &raw mut *list,
                    &raw mut *buffer.memory,
                );
            }
            assert_eq!(buffer.position(), size, "{extra:?}");
            kinds.entry(kind).or_default().insert(size);
        }
    }
    println!("{} kinds with these lengths: {kinds:?}", kinds.len());
    assert!(kinds.len() > 60, "only {} kinds were compared", kinds.len());
    let of_many_lengths = kinds.values().filter(|sizes| sizes.len() > 1).count();
    assert!(of_many_lengths > 12, "only {of_many_lengths} kinds had lists in them");
}

#[test]
#[ignore = "needs the game's executable"]
fn changes_of_base_actors_have_the_bits_of_the_game() {
    /// The type of the bases of actors, by the number that the game has for it while it runs.
    const BASE_ACTOR: u32 = 0x2d;

    let loader = Loader::new();
    for bit in (0..32).map(|bit| 1 << bit) {
        // SAFETY: `BGSChangeFlags::GetFlagName`, which gives a text of its own.
        let name = unsafe {
            type FlagName = unsafe extern "win64" fn(u32, u32, bool) -> *const u8;
            game::text(loader.game.function::<FlagName>(0x1_40cd_6a60)(bit, BASE_ACTOR, true))
        };
        let is_known = BaseActorChanges::all().iter_names().any(|(_, known)| known.bits() == bit);
        assert_eq!(is_known, name != "Bad Flag Name", "{bit:#x} is {name}");
    }
}
