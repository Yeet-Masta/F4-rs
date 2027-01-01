//! What saves say about people, quests and everything else but objects and actors, against real saves and the game's own
//! functions that load them.

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    ffi::c_void,
    fmt::Debug,
    fs,
    path::{Path, PathBuf},
    sync::MutexGuard,
};

use f4_formats::{
    plugin::Tag,
    reader::text,
    save::{Kind, Save},
};
use f4_forms::FormId;
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
    shading::Memory,
};
use f4_save::{
    BaseActorChanges, ChangedForm, FormNumbers, LongList, Part, PartContents, Reader, Text, Writer,
    base_actor::{
        Behavior, Body, ChangedBaseActor, Configuration, Face, FaceColors, FaceRegion, FactionRank, Morph, Spells, Tint,
    },
    location::Cleared,
    projectile::{Arrow, ChangedProjectile, Cone, Danger, Flight, FlightKind},
    quest::{
        AliasName, AliasReference, Aliases, ChangedQuest, CreatedForAlias, FilledAlias, GlobalValue, LocationAlias,
        Objective, ObjectiveState, Stage, StoryDetail, StoryEvent, StoryEvents, TextSet, Texts,
    },
    reference::FormFlags,
    scene::{Action, ActionKind, ChangedScene, Dialogue, Phase, RadioAction, SceneProgress, StartScene, Timer},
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

fn form_numbers(save: &Save<'_>) -> FormNumbers {
    FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect())
}

#[test]
#[ignore = "needs saves of the game"]
fn forms_are_read_and_written_again() {
    let mut counts = BTreeMap::<Kind, usize>::new();
    for data in saves() {
        let save = Save::read(&data).unwrap();
        let mut numbers = form_numbers(&save);
        for form in &save.changed_forms {
            let id = Reader::new(&form.form, &numbers, form.layout).form().unwrap();
            let contents = form.unpack().unwrap();
            let reader = Reader::new(&contents, &numbers, form.layout);
            let read = ChangedForm::read(form.kind, id, form.changes, reader)
                .unwrap_or_else(|error| panic!("{} {id:?} with {:#x}: {error}", form.kind, form.changes));
            let mut writer = Writer::new(&mut numbers);
            read.write(&mut writer);
            assert!(writer.finish() == *contents, "other bytes for {} {id:?} with {:#x}", form.kind, form.changes);
            *counts.entry(form.kind).or_default() += 1;
        }
    }
    println!("{counts:?}");
    for (tag, least) in [(b"QUST", 100), (b"NPC_", 100), (b"SCEN", 20), (b"CELL", 10), (b"FACT", 5), (b"FLST", 10)] {
        let kind = Kind::from_tag(Tag(*tag)).unwrap();
        assert!(counts[&kind] >= least, "only {} of {kind}", counts[&kind]);
    }
}

#[test]
#[ignore = "needs saves of the game"]
fn parts_are_read_and_written_again() {
    for data in saves() {
        let save = Save::read(&data).unwrap();
        let mut numbers = form_numbers(&save);
        let mut count = 0;
        for part in save.first.iter().chain(&save.second).chain(&save.third) {
            let kind = Part::from_number(part.number).unwrap();
            let read = PartContents::read(kind, Reader::new(part.contents, &numbers, save.layout))
                .unwrap_or_else(|error| panic!("{kind:?}: {error}"));
            assert_eq!(read.part(), kind);
            let mut writer = Writer::new(&mut numbers);
            read.write(&mut writer);
            assert!(writer.finish() == part.contents, "other bytes for {kind:?}");
            count += 1;
        }
        assert_eq!(count, Part::ALL.len());
    }
}

/// The game, with an object for the save that it loads.
struct Loader {
    game: MutexGuard<'static, Game>,
    /// The `BGSSaveLoadGame`, and the `BGSSaveLoadManager`, of which functions only ask whether they should do something.
    _objects: [Box<Memory>; 2],
}

impl Loader {
    fn new() -> Self {
        /// `pSaveLoadGame` and `pSaveLoadManager`.
        const SAVE: usize = 0x1_45a7_3360;
        const MANAGER: usize = 0x1_45a7_35c8;
        /// Where the game has its `Projectile::Manager`, which every projectile is added to.
        const PROJECTILES: usize = 0x1_458d_32f0;
        /// Where a `BGSSaveLoadGame` has the version of the layout.
        const LAYOUT: usize = 0x364;

        /// What the game does with the rest of the running game once it has read something. There is no such rest here.
        const AFTERWARDS: [usize; 2] = [
            // `TESActorBase::Reset3DForLoadedActors`: loads the models of actors again.
            0x1_405a_2b90,
            // `TESQuest::StartUp`.
            0x1_405d_9b50,
        ];

        let mut game = game();
        for function in AFTERWARDS {
            // SAFETY: none of them gives something back, and a function may leave its arguments alone.
            unsafe { game.replace(function, nothing as *const c_void) };
        }
        let (mut save, manager) = (Memory::new(), Memory::new());
        // SAFETY: the constructor fills an object that is large enough. Both stay as long as the game is used.
        unsafe {
            game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_40cd_b990)(&raw const *save);
            game.global::<*const Memory>(SAVE).write(&raw const *save);
            game.global::<*const Memory>(MANAGER).write(&raw const *manager);
            game.global::<*const Memory>(PROJECTILES).write(Box::leak(Memory::new()));
        }
        save.set(LAYOUT, LATEST);
        Self { game, _objects: [save, manager] }
    }

    /// Makes a form of this kind, as the game does for one of a save.
    fn form(&self, kind: Kind) -> GameForm {
        /// Keeps the game from looking for a free number for the form.
        const HAS_NO_NUMBER: usize = 0x6fa;

        let constructor = match &kind.tag().0 {
            b"PARW" => 0x1_40fa_2030,
            b"PBEA" => 0x1_40fa_4220,
            b"PFLA" => 0x1_40fb_6e00,
            b"PCON" => 0x1_40fa_7700,
            b"PBAR" => 0x1_40fa_2db0,
            _ => return self.game.create_form(kind.tag()).unwrap(),
        };
        let address = Box::leak(Memory::new()).address();
        // SAFETY: the constructors fill an object that is large enough, and the flag is a byte of this thread.
        unsafe {
            let has_no_number = self.game.thread_local::<u8>(HAS_NO_NUMBER);
            *has_no_number = 1;
            let construct = self.game.function::<unsafe extern "win64" fn(usize) -> usize>(constructor);
            self.game.with_actor_values(|| construct(address));
            *has_no_number = 0;
        }
        GameForm { address }
    }

    /// The kinds of events that can start a quest: the letters of each, and the numbers of the kinds of its details.
    fn event_kinds(&self) -> Vec<([u8; 4], Vec<u32>)> {
        /// `BGSStoryEventManager::QInstance`.
        const EVENTS: usize = 0x1_4038_ad70;
        // SAFETY: the object begins with the list of all kinds, each of which has its letters, and a pointer to the list
        // of its details, which begin with their kind.
        unsafe {
            let address = self.game.function::<unsafe extern "win64" fn() -> usize>(EVENTS)();
            let kinds = GameForm { address }.array::<[u64; 5]>(0);
            let kinds = kinds.into_iter().map(|[letters, details, ..]| {
                let details = GameForm { address: details as usize }.array::<[u32; 6]>(0);
                ((letters as u32).to_le_bytes(), details.iter().map(|&[kind, ..]| kind).collect())
            });
            kinds.collect()
        }
    }

    /// Gives a new form what its `LoadGame` counts on, because the record would have made it.
    fn prepare(&self, kind: Kind, form: &GameForm, ours: &ChangedForm) {
        /// Where a person has the lists of spells, and the race.
        const OF_PERSON: [usize; 2] = [0xf0, 0x1b8];
        /// Where a scene has the lists of its phases and actions.
        const PHASES: usize = 0x30;
        const ACTIONS: usize = 0x90;
        /// `BGSSceneAction::CreateAction`.
        const CREATE_ACTION: usize = 0x1_4059_7410;
        /// Where an action with packages has how many there are.
        const PACKAGES: usize = 0x38;

        if kind.tag().0 == *b"NPC_" {
            for offset in OF_PERSON {
                // SAFETY: a pointer is there, to an object whose lists are empty if it is all 0.
                unsafe { ((form.address + offset) as *mut usize).write(Box::leak(Memory::new()).address()) };
            }
        }
        let ChangedForm::Scene(ours) = ours else { return };
        let actions = ours.progress.actions.0.iter().map(|action| {
            // SAFETY: the signature is that of the original, which makes an action of each of the 7 kinds.
            let create = unsafe { self.game.function::<unsafe extern "win64" fn(u32) -> usize>(CREATE_ACTION) };
            // SAFETY: as above.
            let address = unsafe { create(number_of(&action.kind)) };
            if let ActionKind::Packages(package) = action.kind {
                // SAFETY: an action with packages has their number there.
                unsafe { ((address + PACKAGES) as *mut u32).write(package + 1) };
            }
            address
        });
        let phases = ours.progress.phases.0.iter().map(|_| Box::leak(Memory::new()).address());
        for (offset, list) in [(ACTIONS, actions.collect::<Vec<_>>()), (PHASES, phases.collect())] {
            let list = list.leak();
            // SAFETY: a list of pointers is there, which has its length at 0x10.
            unsafe {
                ((form.address + offset) as *mut usize).write(list.as_ptr().addr());
                ((form.address + offset + 0x10) as *mut u32).write(list.len() as u32);
            }
        }
    }
}

/// The number of a kind of action, from the list in the game's `SCENE_ACTION_TYPE`.
fn number_of(kind: &ActionKind) -> u32 {
    match kind {
        ActionKind::Dialogue(_) => 0,
        ActionKind::Packages(_) => 1,
        ActionKind::Timer(_) => 2,
        ActionKind::PlayerDialogue(_) => 3,
        ActionKind::StartScene(_) => 4,
        ActionKind::Answer => 5,
        ActionKind::Radio(_) => 6,
    }
}

/// Stands in for a function of the game that gives nothing back.
unsafe extern "win64" fn nothing() {}

/// The version of the layout that the last versions of the game write.
const LATEST: u8 = 68;

/// A `BGSLoadFormBuffer` of the game that reads some bytes.
struct LoadBuffer<'a> {
    memory: Box<Memory>,
    _data: &'a [u8],
}

impl<'a> LoadBuffer<'a> {
    /// Where it has its position.
    const POSITION: usize = 0x24;
    /// Where the `BGSLoadFormData` begins.
    const FORM: usize = 0x28;

    fn new(loader: &Loader, data: &'a [u8], changes: u32, form: usize) -> Self {
        let mut memory = Memory::new();
        // SAFETY: the constructor fills an object that is large enough.
        unsafe {
            let construct = loader.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4012_3f00);
            construct(&raw mut *memory);
        }
        memory.set(0x08, data.as_ptr());
        memory.set(0x20, data.len() as u32);
        memory.set(Self::FORM + 0x10, form);
        memory.set(Self::FORM + 0x18, changes);
        memory.set(Self::FORM + 0x23, LATEST);
        Self { memory, _data: data }
    }

    /// How many bytes the game read so far.
    fn position(&self) -> usize {
        self.memory.get::<u32>(Self::POSITION) as usize
    }
}

/// How long contents are that are tried. What is read is shorter.
const LENGTH: usize = 700;

/// Made-up bytes: now and then any, but mostly small numbers, so that lists are short.
fn made_up(random: &mut TestRng, round: u32) -> Vec<u8> {
    let any = round % 2 == 1;
    (0..LENGTH)
        .map(|_| match random.next_u32() % 6 {
            _ if round == 0 => 0,
            0 if any => random.next_u32() as u8,
            0 => random.next_u32() as u8 & 0xf,
            1 => 4,
            _ => 0,
        })
        .collect()
}

/// So many places that hardly any three bytes lie outside. No form is there, as in the game.
fn no_forms() -> FormNumbers {
    FormNumbers::new(vec![FormId(0); 0x8_0000])
}

/// Reads something from the beginning of `data`, and gives how many bytes it takes: only the right length leaves nothing
/// and lacks nothing.
fn read_start<T>(data: &[u8], read: impl Fn(&[u8]) -> f4_formats::Result<T>) -> Option<(T, usize)> {
    (0..data.len()).find_map(|length| Some((read(&data[..length]).ok()?, length)))
}

/// Made-up bits of those that have a meaning.
fn some_bits(random: &mut TestRng, bits: u32) -> u32 {
    bits & random.next_u32()
}

/// The place of a form that the game made, or that it left. The buffer for the rest begins behind it.
fn place_size(loader: &Loader, kind: u32, form: FormId, changes: u32) -> (u32, usize) {
    /// For each kind of place: its size, whether it is that of a reference, and whether it is that of a cell.
    const SIZES: usize = 0x1_4378_9ac0;
    // SAFETY: `BGSSaveLoadInitialData::GetInitialDataType`, which only looks at its arguments. The table has an entry
    // for each kind.
    unsafe {
        type PlaceKind = unsafe extern "win64" fn(u32, u32, u32) -> u32;
        let place = loader.game.function::<PlaceKind>(0x1_40ce_aaa0)(form.0, kind, changes);
        (place, loader.game.global::<[u8; 3]>(SIZES).add(place as usize).read()[0].into())
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_game_reads_the_same_forms() {
    /// For references only what was not compared with the game before: the scale is enough to see where the rest begins.
    const OF_REFERENCES: u32 = 1 << 4;

    let (loader, numbers) = (Loader::new(), no_forms());
    let mut random = TestRng::deterministic_rng(RngAlgorithm::ChaCha);
    let mut lengths = BTreeMap::<Kind, BTreeSet<usize>>::new();
    // Those of the references have a test of their own.
    for kind in (2..).map_while(Kind::from_number) {
        for round in 0..60 {
            let is_placed = is_projectile(kind) || kind.tag().0 == *b"PHZD";
            let id = if is_placed { FormId(0xff00_0801) } else { FormId(0x0100_0800) };
            let bits = match &kind.tag().0 {
                _ if is_placed => OF_REFERENCES,
                // If a cell was not left, the save does not say whether it is outdoors.
                b"CELL" => 0x7000_000f,
                _ => !0,
            };
            let changes = some_bits(&mut random, bits) | if round % 3 == 0 { bits } else { 0 };
            let data = made_up(&mut random, round);
            let read = |data: &[u8]| ChangedForm::read(kind, id, changes, Reader::new(data, &numbers, LATEST));
            let Some((ours, size)) = read_start(&data, read) else { continue };

            compare_loaded(&loader, kind, id, changes, &data, &ours, size);
            lengths.entry(kind).or_default().insert(size);
        }
    }
    println!("{} kinds with these lengths: {lengths:?}", lengths.len());
    assert_eq!(lengths.len(), 48, "not every kind was compared");
}

/// Lets the game read `data` into a new form, and compares what it has then with `ours`.
fn compare_loaded(
    loader: &Loader,
    kind: Kind,
    id: FormId,
    changes: u32,
    data: &[u8],
    ours: &ChangedForm,
    size: usize,
) -> GameForm {
    let form = loader.form(kind);
    loader.prepare(kind, &form, ours);
    // SAFETY: every form has its type there.
    let number: u8 = unsafe { form.get(0x1a) };
    let (_, place) = place_size(loader, number.into(), id, changes);
    let mut buffer = LoadBuffer::new(loader, data, changes, form.address);
    buffer.memory.set(LoadBuffer::POSITION, place as u32);
    load(loader, &form, &mut buffer);
    assert_eq!(buffer.position(), size, "{kind} with {changes:#x}: {ours:?}");
    compare(loader, &form, ours);
    form
}

fn is_projectile(kind: Kind) -> bool {
    matches!(&kind.tag().0, b"PMIS" | b"PGRE" | b"PBEA" | b"PFLA" | b"PBAR" | b"PCON" | b"PARW")
}

#[test]
#[ignore = "needs the game's executable"]
fn the_game_reads_what_we_write() {
    let loader = Loader::new();
    let form_flags = Some(FormFlags { record: 0, game: 5 });
    let mut number = 0u32;
    // No two numbers are the same, so none can take the place of another.
    let mut next = || {
        number += 1;
        number
    };

    let kinds = [
        ActionKind::Dialogue(Dialogue { loop_timer: 1.5, input_layer: u32::MAX }),
        ActionKind::Packages(next()),
        ActionKind::Timer(Timer { elapsed: 2.5, is_end_reached: true, is_script_done: false, length: 3.5 }),
        ActionKind::PlayerDialogue(FormId(next())),
        ActionKind::StartScene(StartScene { scene: FormId(next()), phase: 300, ends_with_greeting: true }),
        ActionKind::Answer,
        ActionKind::Radio(RadioAction {
            sound: FormId(next()),
            length: 4.5,
            is_done: true,
            playing: next(),
            topic: FormId(next()),
        }),
    ];
    let actions = kinds.into_iter().zip(0..).map(|(kind, index)| Action {
        kind,
        is_active: index % 2 == 0,
        is_done: index % 3 == 0,
    });
    let scene = ChangedForm::Scene(Box::new(ChangedScene {
        form_flags: form_flags.clone(),
        progress: SceneProgress {
            phase: 1,
            actions: LongList(actions.collect()),
            phases: LongList(vec![
                Phase { is_end_reached: true, is_script_done: false, is_active: false },
                Phase { is_end_reached: false, is_script_done: false, is_active: true },
            ]),
            flags: next(),
            speaker: next(),
            target: FormId(next()),
            stays_turned: true,
        },
    }));

    let (kind, details) = loader.event_kinds().into_iter().max_by_key(|(_, details)| details.len()).unwrap();
    let event = StoryEvent {
        number: next(),
        kind,
        details: LongList(details.into_iter().map(|kind| detail(kind, next())).collect()),
    };
    let quest = ChangedForm::Quest(Box::new(ChangedQuest {
        form_flags: form_flags.clone(),
        flags: Some(0x68f3),
        delay: Some(5.5),
        stages: Some(vec![Stage { number: 10, is_done: true }, Stage { number: 20, is_done: false }]),
        objectives: Some(vec![Objective { number: next(), state: ObjectiveState::ShownFailed }]),
        aliases: Some(Aliases {
            is_starting: false,
            references: LongList(vec![
                FilledAlias { alias: next(), reference: AliasReference::InWorld(FormId(next())) },
                FilledAlias {
                    alias: next(),
                    reference: AliasReference::Created(CreatedForAlias {
                        reference: FormId(0xff00_0900),
                        base: FormId(next()),
                        location: FormId(next()),
                        original_location: FormId(next()),
                        location_type: FormId(next()),
                    }),
                },
            ]),
            locations: LongList(vec![LocationAlias { alias: next(), location: FormId(next()) }]),
            event: Some(event),
        }),
        texts: Some(Texts {
            newest: next(),
            sets: vec![TextSet {
                number: next(),
                names: vec![
                    AliasName { alias: next(), named_after: FormId(next()) },
                    AliasName { alias: next(), named_after: FormId(next()) },
                ],
                values: vec![GlobalValue { global: FormId(next()), value: 6.5 }],
                journal_stage: 1000,
                journal_text: 7,
            }],
        }),
        ran: Some(true),
    }));

    let person = ChangedForm::BaseActor(Box::new(ChangedBaseActor {
        form_flags: form_flags.clone(),
        configuration: Some(Configuration {
            flags: 0x30,
            experience_offset: -2,
            level: 3,
            level_range: [4, 5],
            disposition: 6,
            from_template: 0,
            bleedout: -8,
            unused: [0; 2],
        }),
        factions: Some(vec![FactionRank { faction: FormId(next()), rank: -1 }]),
        spells: Some(Spells { spells: vec![FormId(next())], leveled: vec![FormId(next())], shouts: Vec::new() }),
        behavior: Some(Behavior {
            aggression: 1,
            confidence: 2,
            energy: 50,
            morality: 3,
            mood: 0,
            assistance: 2,
            minds_distance: true,
            unused: 0,
            distances: [100, 200, 300],
            no_slow_approach: true,
            unused_end: [0; 3],
        }),
        name: Some(Text(Box::from(&b"Somebody"[..]))),
        is_female: Some(true),
        skills: Some([1, 2, 3, 4, 5, 6, 7, 8]),
        class: Some(FormId(next())),
        // The game would look for the race, which is not there.
        races: None,
        face: Some(Box::new(Face {
            colors: Some(FaceColors {
                hair: FormId(next()),
                beard: FormId(next()),
                skin: [10, 20, 30, 40],
                textures: FormId(next()),
            }),
            parts: vec![FormId(next()), FormId(next())],
            morphs: Some(LongList(
                (1..4).map(|index| Morph { number: 1000 + index, amount: index as f32 / 4.0 }).collect(),
            )),
            regions: LongList(vec![
                FaceRegion {
                    number: next(),
                    position: [0.1, 0.2, 0.3],
                    rotation: [0.4, 0.5, 0.6],
                    scale: [0.7, 0.8, 0.9],
                },
                FaceRegion { number: next(), position: [1.0; 3], rotation: [2.0; 3], scale: [3.0; 3] },
            ]),
            tints: LongList(vec![Tint { number: 9, color: [1, 2, 3, 4], strength: 0.5 }]),
        })),
        body: Some(Body { regions: LongList(vec![0.25, 0.5, 0.75]), weight: [0.2, 0.3, 0.5] }),
        outfit: Some(FormId(next())),
        sleep_outfit: Some(FormId(next())),
    }));

    let without_race = !BaseActorChanges::RACE.bits();
    for (tag, changes, ours) in [(b"SCEN", !0, scene), (b"QUST", !0, quest), (b"NPC_", without_race, person)] {
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        ours.write(&mut writer);
        let data = writer.finish();
        let (kind, id) = (Kind::from_tag(Tag(*tag)).unwrap(), FormId(0x0100_0800));
        let form = compare_loaded(&loader, kind, id, changes, &data, &ours, data.len());
        if let ChangedForm::BaseActor(ours) = &ours {
            same_text(&loader, &form, 0x128, ours.name.as_ref());
            // Each value has its bits there: how aggressive, confident, energetic and moral, and whom they help.
            let bits = 1 | 2 << 2 | 50 << 5 | 3 << 13 | 2 << 18 | 1 << 20;
            same(&form, 0x100, &bits);
            same(&form, 0x104, &[100u16, 200, 300]);
        }
        let read = ChangedForm::read(kind, id, changes, Reader::new(&data, &numbers, LATEST)).unwrap();
        assert_eq!(read, ours);
    }
}

/// A detail of an event, by the number in the game's `STORY_EVENT_MEMBER_TYPE`.
fn detail(kind: u32, value: u32) -> StoryDetail {
    match kind {
        0 => StoryDetail::Reference(FormId(value)),
        1 => StoryDetail::Form(FormId(value)),
        2 => StoryDetail::Location(FormId(value)),
        3 => StoryDetail::Value(value),
        4 => StoryDetail::Keyword(FormId(value)),
        5 => StoryDetail::None,
        _ => panic!("a detail of the kind {kind}"),
    }
}

/// Calls the `LoadGame` of a form.
fn load(loader: &Loader, form: &GameForm, buffer: &mut LoadBuffer<'_>) {
    /// The place of `LoadGame` in the table of virtual functions.
    const LOAD: usize = 18;
    type Load = unsafe extern "win64" fn(usize, *mut Memory);
    // SAFETY: every form begins with a pointer to its table of virtual functions, and `LoadGame` is at this place.
    unsafe {
        let function = (form.get::<usize>(0) as *const usize).add(LOAD).read();
        let load = loader.game.function::<Load>(function);
        loader.game.with_actor_values(|| load(form.address, &raw mut *buffer.memory));
    }
}

/// Compares what the game has now with what we read. Links to forms are not compared, as the game finds no form, except
/// where it keeps their numbers.
fn compare(loader: &Loader, form: &GameForm, ours: &ChangedForm) {
    match ours {
        ChangedForm::Projectile(ours) => compare_projectile(form, ours),
        ChangedForm::Hazard(ours) => {
            let Danger { age, lifetime, target_timer, radius, magnitude, flags, .. } = ours.danger.as_ref().unwrap();
            same(form, 0x11c, &[*age, *lifetime, *target_timer, *radius, *magnitude].map(f32::to_bits));
            same(form, 0x148, flags);
        }
        ChangedForm::BaseActor(ours) => compare_base_actor(form, ours),
        ChangedForm::Quest(ours) => compare_quest(form, ours),
        ChangedForm::Scene(ours) => compare_scene(form, &ours.progress),
        ChangedForm::Cell(ours) => {
            /// Those flags that the game takes as those of the record. The others go into another field.
            const OF_RECORD: u16 = 0x2264;
            if let Some(flags) = ours.flags {
                // SAFETY: a cell has two sets of flags there.
                let [of_record, of_game] = unsafe { form.get::<[u16; 2]>(0x40) };
                assert_eq!((of_record & OF_RECORD, of_game), (flags.bits() & OF_RECORD, flags.bits() & !OF_RECORD));
            }
            same_text(loader, form, 0x28, ours.name.as_ref());
        }
        ChangedForm::Location(ours) => {
            if let Some(Cleared { is_cleared, was_ever_cleared }) = ours.cleared {
                same_answers(form, 0x134, [is_cleared, was_ever_cleared]);
            }
            // SAFETY: these lists have a keyword and a value, a number, and a kind and a number in each place.
            let (keywords, references, special) =
                unsafe { (form.array::<[u32; 4]>(0x110), form.array::<u32>(0xb8), form.array::<[u32; 4]>(0xd0)) };
            if let Some(ours) = &ours.keywords {
                let ours: Vec<_> = ours.iter().map(|keyword| keyword.value.to_bits()).collect();
                assert_eq!(keywords.iter().map(|&[_, _, value, _]| value).collect::<Vec<_>>(), ours);
            }
            if let Some(ours) = &ours.references {
                assert_eq!(references, ours.iter().map(|form| form.0).collect::<Vec<_>>());
            }
            if let Some(ours) = &ours.special_references {
                let ours: Vec<_> = ours.iter().map(|special| special.reference.0).collect();
                assert_eq!(special.iter().map(|&[_, _, reference, _]| reference).collect::<Vec<_>>(), ours);
            }
        }
        ChangedForm::EncounterZone(ours) => {
            if let Some(ours) = &ours.visits {
                same(form, 0x38, &[ours.left, ours.entered, ours.reset]);
                same(form, 0x44, &ours.level);
            }
        }
        ChangedForm::Faction(ours) => {
            if let Some(flags) = &ours.flags {
                same(form, 0x58, flags);
            }
            if let Some(ours) = &ours.crimes {
                same(form, 0xf0, &[ours.violent, ours.other]);
                // The clock of the AI stands at 0.
                same(form, 0xf8, &[ours.resisted_arrest, ours.enemy_time].map(f32::to_bits));
            }
            if let Some(restocked) = &ours.restocked {
                same(form, 0xd8, restocked);
            }
        }
        ChangedForm::Relationship(ours) => {
            if let Some(level) = &ours.level {
                same(form, 0x38, level);
            }
        }
        ChangedForm::FormList(ours) => {
            if let Some(LongList(added)) = &ours.added {
                same(form, 0x40, &u32::try_from(added.len()).unwrap());
                // SAFETY: a pointer to a list of the numbers that no form has, if there are any.
                let list = GameForm { address: unsafe { form.get(0x38) } };
                if list.address != 0 {
                    // SAFETY: as above.
                    let theirs = unsafe { list.array::<u32>(0) };
                    assert_eq!(theirs, added.iter().map(|form| form.0).collect::<Vec<_>>());
                }
            }
        }
        ChangedForm::NamingRules(ours) => {
            // SAFETY: a list of numbers that take the place of pointers until all forms are loaded.
            let theirs = unsafe { form.array::<u64>(0x118) };
            assert_eq!(theirs.len(), ours.sources.len());
        }
        ChangedForm::Ingredient(ours) => {
            if let Some(uses) = &ours.uses {
                same(form, 0x180, uses);
            }
        }
        ChangedForm::Book(ours) => {
            if let Some(flags) = &ours.flags {
                same(form, 0x170, flags);
            }
            if let Some(value) = &ours.value {
                same(form, 0xd0, value);
            }
        }
        // The place of the name and the value differs from kind to kind.
        ChangedForm::Activator(_)
        | ChangedForm::Item(_)
        | ChangedForm::LeveledList(_)
        | ChangedForm::QuestNode(_)
        | ChangedForm::Flags(_) => {}
        ChangedForm::Object(_) | ChangedForm::Actor(_) | ChangedForm::CreatedPackage(_) => unreachable!(),
    }
}

/// Checks that the game has this value at an offset.
#[track_caller]
fn same<T: Copy + PartialEq + Debug>(form: &GameForm, offset: usize, ours: &T) {
    // SAFETY: the caller names a place where the game has such a value, which are numbers, or what was read as `bool`.
    let theirs = unsafe { form.get::<T>(offset) };
    assert_eq!(theirs, *ours, "at {offset:#x}");
}

/// Checks that the game has these answers at an offset, where everything but 0 is a yes.
#[track_caller]
fn same_answers<const N: usize>(form: &GameForm, offset: usize, ours: [bool; N]) {
    // SAFETY: the caller names a place where the game has as many bytes.
    let theirs = unsafe { form.get::<[u8; N]>(offset) };
    assert_eq!(theirs.map(|answer| answer != 0), ours, "at {offset:#x}");
}

/// Checks that the game has this text at an offset.
#[track_caller]
fn same_text(loader: &Loader, form: &GameForm, offset: usize, ours: Option<&Text>) {
    if let Some(ours) = ours {
        // The game stops at a 0.
        let ours: Vec<u8> = ours.0.iter().copied().take_while(|&letter| letter != 0).collect();
        // SAFETY: the caller names a place where the game has a text.
        assert_eq!(unsafe { loader.game.text(form.address + offset) }, text(&ours), "at {offset:#x}");
    }
}

fn compare_projectile(form: &GameForm, ours: &ChangedProjectile) {
    let (flight, kind) = ours.flight.as_ref().unwrap();
    same(form, 0x260, &flight.flags);
    let Flight { power, speed_factor, range, age, damage, opacity, explosion_timer, blink_timer, .. } = flight;
    same(
        form,
        0x218,
        &[*power, *speed_factor, *range, *age, *damage, *opacity, *explosion_timer, *blink_timer].map(f32::to_bits),
    );
    same(form, 0x250, &flight.equip_index);
    same(form, 0x180, &flight.direction.map(f32::to_bits));
    same(form, 0x18c, &flight.velocity.map(f32::to_bits));
    same(form, 0x254, &flight.distance.to_bits());
    same(form, 0x160, &flight.offset.translation.map(f32::to_bits));
    same(form, 0x16c, &flight.offset.scale.to_bits());
    same(form, 0x25c, &flight.scale.to_bits());
    same(form, 0x1d0, &flight.casting_source);
    same(form, 0x200, &flight.target_limb);
    // SAFETY: the list of what it hit has things of this size.
    let impacts = unsafe { form.array::<[u8; 0x60]>(0x110) };
    assert_eq!(impacts.len(), flight.impacts.len());
    for (theirs, ours) in impacts.iter().zip(&flight.impacts) {
        let theirs = GameForm { address: theirs.as_ptr().addr() };
        same(&theirs, 0, &ours.position.map(f32::to_bits));
        same(&theirs, 0xc, &ours.normal.map(f32::to_bits));
        same(&theirs, 0x38, &ours.limb);
        same(&theirs, 0x3c, &ours.layer);
        same(&theirs, 0x48, &ours.result);
        same(&theirs, 0x4c, &ours.decal_size.to_bits());
        same(&theirs, 0x50, &ours.shape_part);
        same(&theirs, 0x54, &[ours.body_count, ours.body]);
        // That it did what it does is forgotten, as it has no model yet.
        same_answers(&theirs, 0x58, [false, ours.is_spell_cast, ours.is_effect_made, ours.is_backface]);
    }
    match kind {
        FlightKind::Missile(missile) | FlightKind::Arrow(Arrow { missile, .. }) => {
            same(form, 0x2a0, &missile.limb_offset.map(f32::to_bits));
            same(form, 0x2b8, &missile.result);
        }
        FlightKind::Flame(ours) => same(form, 0x270, &[ours.timer, ours.angle].map(f32::to_bits)),
        FlightKind::Cone(Cone { result, tangent, start_radius, environment_timer, origin }) => {
            same(form, 0x270, result);
            same(form, 0x274, &[*environment_timer, *tangent, *start_radius].map(f32::to_bits));
            same(form, 0x280, &origin.map(f32::to_bits));
        }
        FlightKind::Barrier(width) => same(form, 0x270, &width.to_bits()),
        FlightKind::Grenade | FlightKind::Beam => {}
    }
}

fn compare_base_actor(form: &GameForm, ours: &ChangedBaseActor) {
    /// Where the `TESActorBaseData` has the `ACBS` of the record.
    const CONFIGURATION: usize = 0x70;
    const IS_FEMALE: u32 = 1;

    if let Some(ours) = &ours.configuration {
        // SAFETY: the flags are there. The sex has a bit of its own.
        let flags: u32 = unsafe { form.get(CONFIGURATION) };
        assert_eq!(flags & !IS_FEMALE, ours.flags & !IS_FEMALE);
        same(form, CONFIGURATION + 4, &ours.experience_offset);
        same(form, CONFIGURATION + 6, &[ours.level, ours.level_range[0], ours.level_range[1], ours.disposition]);
        same(form, CONFIGURATION + 0xe, &ours.from_template);
        same(form, CONFIGURATION + 0x10, &ours.bleedout);
    }
    if let Some(ours) = &ours.is_female {
        // SAFETY: as above.
        assert_eq!(unsafe { form.get::<u32>(CONFIGURATION) } & IS_FEMALE != 0, *ours);
    }
    if let Some(ours) = &ours.skills {
        same(form, 0x238, ours);
    }
    if let Some(ours) = &ours.body {
        // SAFETY: a pointer to a list of numbers, if there are any.
        let regions = GameForm { address: unsafe { form.get(0x2d8) } };
        if !ours.regions.0.is_empty() {
            // SAFETY: as above.
            let theirs = unsafe { regions.array::<u32>(0) };
            assert_eq!(theirs, ours.regions.0.iter().map(|size| size.to_bits()).collect::<Vec<_>>());
        }
        same(form, 0x278, &ours.weight.map(f32::to_bits));
    }
    let Some(ours) = &ours.face else { return };
    if let Some(colors) = &ours.colors {
        same(form, 0x2ea, &colors.skin);
    }
    if let Some(LongList(morphs)) = &ours.morphs {
        let ours = morphs.iter().map(|morph| (morph.number, [morph.amount.to_bits()])).collect();
        // SAFETY: a pointer to a table of numbers.
        assert_eq!(unsafe { table::<1>(form.get(0x2f8)) }, ours);
    }
    if !ours.regions.0.is_empty() {
        let ours = ours.regions.0.iter().map(|region| {
            let [[a, b, c], [d, e, f], [g, h, i]] =
                [region.position, region.rotation, region.scale].map(|part| part.map(f32::to_bits));
            (region.number, [a, b, c, d, e, f, g, h, i])
        });
        // SAFETY: a pointer to a table with nine numbers in each place.
        assert_eq!(unsafe { table::<9>(form.get(0x2e0)) }, ours.collect());
    }
}

/// What a `BSTHashMap` has in it, whose keys and values are numbers of four bytes.
///
/// # Safety
///
/// There must be such a table, with values of this size.
unsafe fn table<const N: usize>(address: usize) -> BTreeMap<u32, [u32; N]> {
    let table = GameForm { address };
    // SAFETY: the caller vouches for the table, which has its capacity and its places there. Behind the value of each
    // place is a pointer, which is 0 if it is empty.
    unsafe {
        let (capacity, places): (u32, usize) = (table.get(0xc), table.get(0x28));
        let next = (4 + 4 * N).next_multiple_of(8);
        let places = (0..capacity as usize).map(|index| GameForm { address: places + index * (next + 8) });
        places.filter(|place| place.get::<usize>(next) != 0).map(|place| (place.get(0), place.get(4))).collect()
    }
}

fn compare_scene(form: &GameForm, ours: &SceneProgress) {
    same(form, 0xcc, &ours.phase);
    same(form, 0x28, &ours.flags);
    same(form, 0xc8, &ours.speaker);
    same_answers(form, 0xe0, [ours.stays_turned]);
    // SAFETY: lists of pointers, which `Loader::prepare` put there.
    let (phases, actions) = unsafe { (form.array::<usize>(0x30), form.array::<usize>(0x90)) };
    assert_eq!((phases.len(), actions.len()), (ours.phases.0.len(), ours.actions.0.len()));
    for (address, ours) in phases.into_iter().zip(&ours.phases.0) {
        same_answers(&GameForm { address }, 0x12, [ours.is_active, ours.is_script_done, ours.is_end_reached]);
    }
    for (address, ours) in actions.into_iter().zip(&ours.actions.0) {
        let theirs = GameForm { address };
        // SAFETY: each action has its two answers in the bits of a byte there.
        let flags: u8 = unsafe { theirs.get(0x14) };
        assert_eq!((flags & 1 != 0, flags & 2 != 0), (ours.is_active, ours.is_done));
        match &ours.kind {
            ActionKind::Dialogue(ours) => same(&theirs, 0x48, &ours.loop_timer.to_bits()),
            ActionKind::Packages(package) => same(&theirs, 0x20, package),
            ActionKind::Timer(ours) => {
                same(&theirs, 0x28, &ours.elapsed.to_bits());
                same_answers(&theirs, 0x2c, [ours.is_script_done, ours.is_end_reached]);
                same(&theirs, 0x30, &ours.length.to_bits());
            }
            ActionKind::StartScene(ours) => {
                same(&theirs, 0x40, &ours.phase);
                same_answers(&theirs, 0x42, [ours.ends_with_greeting]);
            }
            ActionKind::Radio(ours) => {
                same(&theirs, 0x48, &ours.length.to_bits());
                same(&theirs, 0x4c, &ours.playing);
                same_answers(&theirs, 0x50, [ours.is_done]);
            }
            ActionKind::PlayerDialogue(_) | ActionKind::Answer => {}
        }
    }
}

fn compare_quest(form: &GameForm, ours: &ChangedQuest) {
    /// Those flags that are taken from a save. The others stay as the record has them.
    const SAVED: u16 = 0x68f3;

    if let Some(flags) = ours.flags {
        // SAFETY: the flags are there.
        assert_eq!(unsafe { form.get::<u16>(0xf4) } & SAVED, flags & SAVED);
    }
    if let Some(delay) = &ours.delay {
        same(form, 0xf0, &delay.to_bits());
    }
    if let Some(ran) = ours.ran {
        same_answers(form, 0x2b6, [ran]);
    }
    if let Some(event) = ours.aliases.as_ref().and_then(|aliases| aliases.event.as_ref()) {
        // SAFETY: a pointer to the event.
        same(&GameForm { address: unsafe { form.get(0x2c8) } }, 0, &event.number);
    }
    let Some(ours) = &ours.texts else { return };
    same(form, 0x50, &ours.newest);
    // SAFETY: a list of pointers to the sets.
    let sets = unsafe { form.array::<usize>(0x38) };
    assert_eq!(sets.len(), ours.sets.len());
    for (address, ours) in sets.into_iter().zip(&ours.sets) {
        let theirs = GameForm { address };
        same(&theirs, 0, &ours.number);
        // SAFETY: a list of two numbers each, and one of a pointer and a number.
        let (names, values) = unsafe { (theirs.array::<[u32; 2]>(8), theirs.array::<[u32; 4]>(0x20)) };
        assert_eq!(names, ours.names.iter().map(|name| [name.alias, name.named_after.0]).collect::<Vec<_>>());
        let values: Vec<_> = values.iter().map(|&[_, _, value, _]| value).collect();
        assert_eq!(values, ours.values.iter().map(|value| value.value.to_bits()).collect::<Vec<_>>());
        same(&theirs, 0x38, &ours.journal_stage);
        same(&theirs, 0x3a, &ours.journal_text);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn events_have_the_details_of_their_kind() {
    /// Where an event has its number, and its details.
    const DETAILS: usize = 8;

    let loader = Loader::new();
    let kinds = loader.event_kinds();
    assert!(kinds.len() > 20, "only {} kinds of events", kinds.len());
    let (mut numbers, mut values) = (FormNumbers::default(), 0);
    for (index, (kind, details)) in (0u32..).zip(kinds) {
        let details: Vec<_> = (100..).zip(&details).map(|(value, &kind)| detail(kind, value)).collect();
        let event = StoryEvent { number: 7, kind, details: LongList(details) };
        let mut writer = Writer::new(&mut numbers);
        // The part with all events that wait has them in the same form.
        PartContents::StoryEvents(StoryEvents { next: 8, events: vec![event.clone()] }).write(&mut writer);
        let data = writer.finish()[5..].to_vec();

        let theirs = Memory::new();
        let theirs = GameForm { address: theirs.address() };
        let mut buffer = LoadBuffer::new(&loader, &data, 0, 0);
        // SAFETY: `BGSStoryEvent::LoadGame`, for an event that is large enough.
        unsafe {
            let load = loader.game.function::<unsafe extern "win64" fn(usize, *mut Memory)>(0x1_407e_c940);
            load(theirs.address, &raw mut *buffer.memory);
        }
        assert_eq!(buffer.position(), data.len(), "{event:?}");
        same(&theirs, 0, &[7, index]);
        for (place, detail) in event.details.0.iter().enumerate() {
            if let StoryDetail::Value(value) = detail {
                same(&theirs, DETAILS + 8 * place, value);
                values += 1;
            }
        }
    }
    assert!(values > 5, "only {values} numbers were compared");
}
