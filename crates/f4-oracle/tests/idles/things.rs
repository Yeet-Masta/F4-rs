//! Animations of things, and what comes after an idle with several steps.

use std::{
    ffi::{CStr, CString, c_char},
    sync::{Mutex, PoisonError},
};

use f4_animation::{
    idles::waiting::{Follows, Waiting},
    objects::{CLOSE, Ended, Found, OPEN, Reaction, Resumed, Saved, Watch, graph_of_project},
};
use f4_core::{name::Name, random::Random};
use f4_oracle::{game::game, shading::Memory};

use crate::original::{Address, Replaced, Text, field, functions, object};

/// Where something in the world has its base, what is there only while it is loaded, and its other data.
const BASE: usize = 0xe0;
const LOADED: usize = 0xf0;
const EXTRA: usize = 0x100;
/// Where the data for loaded things has its flags: whether a thing is in the list of those that move, and whether it is
/// about to leave.
const LIST: usize = 0x20;
const IS_IN_LIST: u16 = 1 << 10;
const IS_LEAVING: u16 = 1 << 9;

/// What the stand-ins look at, and what they write down.
#[derive(Default)]
struct Scene {
    extra: Address,
    is_at_rest: bool,
    /// What the game did with the list of things that move: whether it put the thing in.
    list: Vec<bool>,
    saved: Saved,
    manager: Address,
    /// Two words for a door: the other side.
    door: [Address; 2],
    is_door: bool,
    finished: Option<CString>,
    /// Which sequences are over.
    over: Vec<Address>,
    notes: Vec<String>,
    opens: bool,
    root: Option<String>,
    project: Option<String>,
}

static SCENE: Mutex<Option<Scene>> = Mutex::new(None);

fn with_scene<R>(action: impl FnOnce(&mut Scene) -> R) -> R {
    action(SCENE.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn extra_data(_: Address, _: u8) -> Address {
    with_scene(|scene| scene.extra)
}

extern "win64" fn is_at_rest(_: Address) -> bool {
    with_scene(|scene| scene.is_at_rest)
}

/// Stands for `QueueAnimatedRefOperation`.
extern "win64" fn change_list(_: Address, goes_in: bool) {
    with_scene(|scene| scene.list.push(goes_in));
}

#[test]
#[ignore = "needs the game's executable"]
fn things_come_to_rest_at_the_same_time() {
    /// Where the data about a graph has the time until the next look, and whether it was at rest.
    const UNTIL_LOOK: usize = 0x20;
    const WAS_AT_REST: usize = 0x24;

    let mut game = game();
    // SAFETY: these stand for functions with the same signatures, which are named there.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            &[
                (0x1_4040_5e50, nothing as *const _), // Get3D
                (0x1_4043_1a60, nothing as *const _), // UpdateAnimation_GraphManager
                (0x1_4048_2bb0, nothing as *const _), // UpdateChildMarkerPositions
                (0x1_4004_36a0, extra_data as *const _),
                (0x1_4008_0680, extra_data as *const _),
                (0x1_41b1_0930, nothing as *const _), // LockForRead
                (0x1_41b1_0bf0, nothing as *const _), // UnlockRead
                (0x1_403e_1210, change_list as *const _),
                (0x1_4043_1690, is_at_rest as *const _),
            ],
        )
    };
    let random = &mut Random::new(31);
    let (mut left, mut came_back) = (0, 0);
    for _ in 0..500 {
        let (mut thing, mut loaded, mut extra) = (object(0x40, functions(&[])), Memory::new(), Memory::new());
        let other = Memory::new();
        let mut watch = Watch::new(random.below(30) as f32 / 10.0);
        thing.set(LOADED, loaded.address());
        // What wakes a thing looks for the other data from a part in the middle of it.
        thing.set(EXTRA, other.address());
        loaded.set(LIST, IS_IN_LIST);
        extra.set(UNTIL_LOOK, watch.until_look);
        with_scene(|scene| *scene = Scene { extra: extra.address(), ..Scene::default() });
        for _ in 0..60 {
            let at_rest = random.below(3) == 0;
            with_scene(|scene| {
                scene.is_at_rest = at_rest;
                scene.list.clear();
            });
            let changes = if random.below(6) == 0 {
                // SAFETY: the signature of `EventSuccessfullyProcessed`, which gets the part with the graph.
                unsafe {
                    let wake: unsafe extern "win64" fn(Address) = game.function(0x1_4043_1240);
                    wake(thing.address() + 0x48);
                }
                let comes_back = watch.wake();
                came_back += usize::from(comes_back);
                if comes_back { vec![true] } else { vec![] }
            } else {
                let seconds = random.below(8) as f32 / 10.0;
                // SAFETY: the signature of `UpdateAnimation`.
                unsafe {
                    game.function::<unsafe extern "win64" fn(Address, f32)>(0x1_4043_1710)(thing.address(), seconds);
                }
                match watch.update(seconds, || at_rest) {
                    Found::Leaves => vec![false],
                    Found::Nothing | Found::CameToRest => vec![],
                }
            };
            left += changes.iter().filter(|goes_in| !**goes_in).count();
            assert_eq!(changes, with_scene(|scene| scene.list.clone()));
            let theirs = Watch {
                until_look: extra.get(UNTIL_LOOK),
                is_at_rest: extra.get(WAS_AT_REST),
                has_left: loaded.get::<u16>(LIST) & IS_LEAVING != 0,
            };
            assert_eq!(watch, theirs);
        }
    }
    println!("{left} left, {came_back} came back");
    assert!(left > 800 && came_back > 500);
}

extern "win64" fn has_graph(_: Address) -> bool {
    with_scene(|scene| scene.saved.has_graph)
}

extern "win64" fn yes() -> bool {
    true
}

extern "win64" fn is_in_use(_: Address) -> bool {
    with_scene(|scene| scene.saved.is_in_use)
}

extern "win64" fn teleport(_: Address) -> Address {
    with_scene(|scene| if scene.is_door { scene.door.as_ptr().expose_provenance() } else { 0 })
}

extern "win64" fn last_finished(_: Address) -> *const c_char {
    with_scene(|scene| scene.finished.as_deref().map_or(std::ptr::null(), CStr::as_ptr))
}

extern "win64" fn manager(_: Address) -> Address {
    with_scene(|scene| scene.manager)
}

/// The sequences of a mesh: a `NiControllerManager`.
struct Manager {
    manager: Box<Memory>,
    sequences: Vec<Box<Memory>>,
    _list: Vec<Address>,
}

/// Where a sequence has its state, which is 0 if it does not play.
const STATE: usize = 0x68;

impl Manager {
    fn new(sequences: &[(&str, bool)], is_active: bool) -> Self {
        let table = functions(&[(0x140, stop as *const _)]);
        let sequences: Vec<_> = sequences
            .iter()
            .map(|&(name, plays)| {
                let mut sequence = Memory::new();
                sequence.set(0, table);
                sequence.set(0x10, Text::new(name));
                sequence.set(STATE, u32::from(plays));
                sequence
            })
            .collect();
        // Some places of the list are empty.
        let list: Vec<Address> = sequences.iter().flat_map(|sequence| [0, sequence.address()]).collect();
        let mut manager = Memory::new();
        manager.set(0x10, if is_active { IS_ACTIVE } else { 0 });
        manager.set(0x50, list.as_ptr());
        manager.set(0x5a, list.len() as u16);
        Self { manager, sequences, _list: list }
    }
}

/// The flag of a manager whose sequences play.
const IS_ACTIVE: u16 = 1 << 3;

const SEQUENCES: [&str; 6] = [OPEN, CLOSE, "Idle", "idle", "SpecialIdle", "Spin"];

#[test]
#[ignore = "needs the game's executable"]
fn saves_keep_the_same_animations() {
    /// Where a cell has its state, and the state of one that is there.
    const CELL_STATE: usize = 0x44;
    const IS_ATTACHED: u8 = 8;

    let mut game = game();
    // SAFETY: these stand for functions with the same signatures, which are named there.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            &[
                (0x1_4081_cdb0, has_graph as *const _),
                (0x1_4047_c9a0, yes as *const _), // IsFurniture
                (0x1_4047_bbd0, is_in_use as *const _),
                (0x1_4047_fc20, teleport as *const _),
                (0x1_4008_b890, last_finished as *const _),
                (0x1_41c0_f840, manager as *const _),
            ],
        )
    };
    let random = &mut Random::new(32);
    let mut kept = [0; 4];
    for _ in 0..10_000 {
        let mut chance = |one_of: u32| random.below(one_of) == 0;
        let is_active = !chance(4);
        let plays: Vec<(&str, bool)> = SEQUENCES.iter().map(|&name| (name, chance(8))).collect();
        let sequences = Manager::new(&plays, is_active);
        let (is_door, leads_nowhere, has_mesh) = (chance(2), chance(2), !chance(5));
        let saved = Saved {
            has_graph: chance(3),
            is_in_use: chance(2),
            leads_nowhere: is_door && leads_nowhere,
            has_finished: chance(5),
            is_playing: has_mesh && is_active && plays.iter().any(|&(name, plays)| plays && Saved::counts(name)),
        };
        let (has_cell, is_attached) = (!chance(5), chance(2));
        let mut cell = Memory::new();
        cell.set(CELL_STATE, if is_attached { IS_ATTACHED } else { 7 });
        let mut thing = object(0x40, functions(&[]));
        thing.set(0xb8, if has_cell { cell.address() } else { 0 });
        with_scene(|scene| {
            *scene = Scene {
                saved,
                is_door,
                door: [usize::from(!leads_nowhere), 0],
                finished: saved.has_finished.then(|| c"Open".to_owned()),
                manager: if has_mesh { sequences.manager.address() } else { 0 },
                ..Scene::default()
            };
        });
        type Keeps = unsafe extern "win64" fn(Address) -> bool;
        // SAFETY: the signatures of `ShouldSaveAnimationOnUnloading` and `ShouldSaveAnimationOnSaving`.
        let theirs =
            unsafe { [0x1_4043_1500, 0x1_4043_1550].map(|keeps| game.function::<Keeps>(keeps)(thing.address())) };
        let ours = [saved.when_unloading(), saved.when_saving(has_cell && is_attached)];
        assert_eq!(ours, theirs, "{saved:?} {plays:?}");
        kept[usize::from(ours[0]) * 2 + usize::from(ours[1])] += 1;
    }
    println!("{kept:?}");
    assert!(kept[0] > 1_000 && kept[1] > 100 && kept[3] > 1_000);
}

/// Stands for `Deactivate` of a sequence.
unsafe extern "win64" fn stop(sequence: Address, _: f32, _: bool) {
    // SAFETY: the game passes one of our sequences.
    let name = unsafe { field::<Text>(sequence, 0x10) }.read();
    with_scene(|scene| scene.notes.push(format!("stop {name}")));
}

/// Stands for `PlaySequenceSounds`, which says whether a sequence is over.
extern "win64" fn is_over(sequence: Address, _: Address) -> bool {
    with_scene(|scene| scene.over.contains(&sequence))
}

/// Stands for `SetLastFinishedSequence`.
unsafe extern "win64" fn note_finished(_: Address, name: *const c_char) {
    // SAFETY: the game passes a text.
    let name = unsafe { CStr::from_ptr(name) }.to_str().unwrap().to_owned();
    with_scene(|scene| scene.notes.push(format!("finished {name}")));
}

/// Stands for `Get3D`. The mesh has controllers, and is never freed.
extern "win64" fn mesh() -> Address {
    static MESH: Mutex<Option<Box<Memory>>> = Mutex::new(None);
    let mut mesh = MESH.lock().unwrap_or_else(PoisonError::into_inner);
    let mesh = mesh.get_or_insert_with(Memory::new);
    mesh.set(0x8, 2_u32);
    mesh.set(0x18, 1_usize);
    mesh.address()
}

#[test]
#[ignore = "needs the game's executable"]
fn sequences_end_in_the_same_way() {
    /// The flag of a loaded thing that is in the list of things with sequences that move.
    const MOVES: u16 = 1 << 6;

    let mut game = game();
    // SAFETY: these stand for functions with the same signatures, which are named there.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            &[
                (0x1_4040_5e50, mesh as *const _),
                (0x1_41c0_f840, manager as *const _),
                (0x1_4043_1d00, is_over as *const _),
                (0x1_403e_dd20, note_finished as *const _),
                (0x1_4014_3020, nothing as *const _), // HandleAnimEnd
                (0x1_403e_1210, change_list as *const _),
            ],
        )
    };
    let random = &mut Random::new(33);
    let mut still = 0;
    for _ in 0..3_000 {
        let plays: Vec<(&str, bool)> = SEQUENCES.iter().map(|&name| (name, random.below(3) == 0)).collect();
        let sequences = Manager::new(&plays, true);
        let over: Vec<bool> = plays.iter().map(|_| random.below(2) == 0).collect();
        let (base, mut loaded, mut thing) = (object(0x20, functions(&[])), Memory::new(), object(0x40, functions(&[])));
        loaded.set(LIST, MOVES);
        thing.set(BASE, base.address());
        thing.set(LOADED, loaded.address());
        with_scene(|scene| {
            let ended = sequences.sequences.iter().zip(&over).filter(|(_, over)| **over);
            *scene = Scene {
                manager: sequences.manager.address(),
                over: ended.map(|(sequence, _)| sequence.address()).collect(),
                ..Scene::default()
            };
        });
        // SAFETY: the signature of `UpdateAnimation_Controllers`.
        unsafe { game.function::<unsafe extern "win64" fn(Address, f32)>(0x1_4043_18e0)(thing.address(), 0.1) };
        let playing = plays.iter().zip(&over).filter(|((_, plays), _)| *plays);
        let ours = Ended::of(playing.map(|(&(name, _), &over)| (name, over)));
        // Names keep the spelling that the game has seen first.
        let notes = ours.finished.iter().flat_map(|name| [format!("stop {name}"), format!("finished {name}")]);
        let notes: Vec<String> = notes.map(|note| note.to_ascii_lowercase()).collect();
        let (theirs, list) = with_scene(|scene| (std::mem::take(&mut scene.notes), scene.list.clone()));
        assert_eq!(notes, theirs.iter().map(|note| note.to_ascii_lowercase()).collect::<Vec<_>>());
        assert_eq!(list, if ours.is_still { vec![false] } else { vec![] });
        assert_eq!(sequences.manager.get::<u16>(0x10) & IS_ACTIVE == 0, ours.is_still);
        still += usize::from(ours.is_still);
    }
    println!("{still} are still");
    assert!(still > 300);
}

/// Stands for `LoadStringA` of a save.
unsafe extern "win64" fn read_finished(_: Address, text: *mut u8) -> *mut u8 {
    with_scene(|scene| {
        let name = scene.finished.as_deref().unwrap_or(c"").to_bytes_with_nul();
        // SAFETY: the game has made room for 260 letters.
        unsafe { text.copy_from(name.as_ptr(), name.len()) };
    });
    text
}

extern "win64" fn opens(_: Address) -> bool {
    with_scene(|scene| scene.opens)
}

/// Stands for `SetDoorIDOpen`.
extern "win64" fn note_door(_: u32, is_open: bool) {
    with_scene(|scene| scene.notes.push(format!("door {is_open}")));
}

/// Stands for `SetSequencePosition`.
unsafe extern "win64" fn note_position(_: Address, _: Address, name: *const c_char, place: f32) {
    // SAFETY: the game passes a text.
    let name = unsafe { CStr::from_ptr(name) }.to_str().unwrap().to_owned();
    with_scene(|scene| scene.notes.push(format!("{name} {}", if place > 0.0 { "end" } else { "start" })));
}

/// Stands for `ReadBool` of a save: there is nobody whose clothes move.
unsafe extern "win64" fn read_no(_: Address, answer: *mut bool) {
    // SAFETY: the game passes a place for it.
    unsafe { answer.write(false) };
}

/// Stands for `GetBiped`: a place for an address, which is 0.
extern "win64" fn no_body() -> *const Address {
    static NOBODY: Address = 0;
    &raw const NOBODY
}

#[test]
#[ignore = "needs the game's executable"]
fn things_look_the_same_after_loading() {
    /// What reads animations from a save: the table of `AnimationStreamLoadGame`.
    const STREAM: usize = 0x1_42c8_97f8;
    const DOOR: u8 = 0x20;
    const LAMP: u8 = 0x22;

    let mut game = game();
    // SAFETY: the table is in the image, and has a function there that reads a byte.
    let read_bool: Address = unsafe { field(STREAM, 0x40) };
    // SAFETY: these stand for functions with the same signatures, which are named there.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            &[
                (0x1_4081_d120, nothing as *const _), // LoadAnimationGraphManager
                (0x1_4040_5e50, nothing as *const _), // Get3D
                (0x1_41c0_f840, nothing as *const _), // GetNiControllerManager
                (0x1_40d0_6c40, read_finished as *const _),
                (0x1_4008_8c80, note_finished as *const _),
                (0x1_4014_2ba0, opens as *const _),
                (0x1_427b_0320, note_door as *const _),
                (0x1_403f_2c70, note_position as *const _),
                (0x1_403f_2f60, nothing as *const _), // LoadControllerManager
                (0x1_40f8_f910, nothing as *const _), // the destructor of the stream
                (read_bool, read_no as *const _),
            ],
        )
    };
    for name in ["Open", "Close", "open", "CLOSE", "Spin", ""] {
        for (kind, opens) in [(DOOR, true), (LAMP, true), (LAMP, false)] {
            let base = object(kind, functions(&[]));
            let mut thing = object(0x40, functions(&[(0x508, no_body as *const _)]));
            thing.set(BASE, base.address());
            with_scene(|scene| {
                *scene = Scene { opens, finished: Some(CString::new(name).unwrap()), ..Scene::default() };
            });
            let save = Memory::new();
            // SAFETY: the signature of `LoadAnimation`.
            unsafe {
                let load: unsafe extern "win64" fn(Address, Address) -> bool = game.function(0x1_4043_0040);
                assert!(load(thing.address(), save.address()));
            }
            let mut notes = Vec::new();
            if !name.is_empty() {
                let Resumed { sequence, is_at_end, is_open } = Resumed::after(name, opens);
                notes.push(format!("finished {name}"));
                notes.extend(is_open.filter(|_| kind == DOOR).map(|is_open| format!("door {is_open}")));
                notes.push(format!("{sequence} {}", if is_at_end { "end" } else { "start" }));
            }
            assert_eq!(notes, with_scene(|scene| std::mem::take(&mut scene.notes)));
        }
    }
}

extern "win64" fn note_sound(_: Address) {
    with_scene(|scene| scene.notes.push("sound".to_owned()));
}

extern "win64" fn note_silence(_: Address) {
    with_scene(|scene| scene.notes.push("silence".to_owned()));
}

/// Stands for `InitChildActivates`.
extern "win64" fn note_use(_: Address, _: Address) {
    with_scene(|scene| scene.notes.push("use".to_owned()));
}

/// Stands for `GetObjectByName` in a mesh that has every node.
unsafe extern "win64" fn note_node(_: Address, name: *const Text) -> Address {
    // SAFETY: the game passes one of its names.
    let name = unsafe { name.read() }.read();
    with_scene(|scene| scene.notes.push(format!("loosen {name}")));
    1
}

/// Stands for `SetBoneCulled`.
unsafe extern "win64" fn note_bone(_: Address, name: *const Text, is_hidden: bool) {
    // SAFETY: the game passes one of its names.
    let name = unsafe { name.read() }.read();
    with_scene(|scene| scene.notes.push(format!("hide {name} {is_hidden}")));
}

/// Stands for `HandleAnimEnd` of something that opens.
extern "win64" fn note_opening(_: Address, is_open: bool) {
    with_scene(|scene| scene.notes.push(format!("open {is_open}")));
}

#[test]
#[ignore = "needs the game's executable"]
fn things_react_to_the_same_events() {
    const EVENTS: [&str; 15] = [
        "SoundPlay",
        "soundplayat",
        "SoundStop",
        "SoundRelease",
        "SoundAnimationEnd",
        "GraphDeleting",
        "ObjectActivated",
        "TurnDynamic",
        "CullBone",
        "Open",
        "close",
        "IsOn",
        "IsOff",
        "Reset",
        "",
    ];
    let mut game = game();
    // SAFETY: these stand for functions with the same signatures, which are named there.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            &[
                (0x1_4041_1410, mesh as *const _), // GetHandle
                (0x1_4016_c210, note_sound as *const _),
                (0x1_4043_0fb0, note_silence as *const _),
                (0x1_4048_1850, note_use as *const _),
                (0x1_4040_5e50, nothing as *const _), // Get3D
                (0x1_41c9_3980, note_node as *const _),
                (0x1_40d5_a260, nothing as *const _), // QueueHavokMotionChange
                (0x1_4041_1730, note_bone as *const _),
                (0x1_4014_2ba0, opens as *const _),
                (0x1_4014_30f0, note_opening as *const _),
            ],
        )
    };
    let thing = object(0x40, functions(&[]));
    for event in EVENTS {
        for text in ["", "Lid"] {
            for opens in [true, false] {
                with_scene(|scene| *scene = Scene { opens, ..Scene::default() });
                let mut said = Memory::new();
                said.set(8, Text::new(event));
                said.set(0x10, Text::new(text));
                // SAFETY: the signature of `ProcessEvent`, which gets the part of a thing that hears events.
                unsafe {
                    let hear: unsafe extern "win64" fn(Address, Address, Address) -> u32 = game.function(0x1_4043_05e0);
                    hear(thing.address() + 0x38, said.address(), 0);
                }
                let ours = Reaction::to(event, text, opens).map(|reaction| match reaction {
                    Reaction::Sound => "sound".to_owned(),
                    Reaction::StopSounds => "silence".to_owned(),
                    Reaction::UseOthers => "use".to_owned(),
                    Reaction::Loosen(node) => format!("loosen {node}"),
                    Reaction::Hide(bone) => format!("hide {bone} true"),
                    Reaction::Opened => "open true".to_owned(),
                    Reaction::Closed => "open false".to_owned(),
                });
                let theirs = with_scene(|scene| std::mem::take(&mut scene.notes));
                assert_eq!(Vec::from_iter(ours), theirs, "{event} {text} {opens}");
            }
        }
    }
}

/// Stands for `GetProjectRootBehavior`.
unsafe extern "win64" fn root_behavior(project: *const Text, behavior: *mut Text) -> bool {
    with_scene(|scene| {
        // SAFETY: the game passes one of its names.
        scene.project = Some(unsafe { project.read() }.read());
        let Some(root) = &scene.root else { return false };
        // SAFETY: the game passes a place for a name.
        unsafe { behavior.write(Text::new(root)) };
        true
    })
}

/// Stands for `RetrieveBehaviorGraphDataFrom3D`.
unsafe extern "win64" fn project_of_mesh(mesh: Address, _: Address, project: *mut Text) -> bool {
    // SAFETY: the test passes the address of a text as the mesh, and the game a place for a name.
    unsafe { project.write(Text::new(CStr::from_ptr(std::ptr::with_exposed_provenance(mesh)).to_str().unwrap())) };
    true
}

#[test]
#[ignore = "needs the game's executable"]
fn graphs_of_things_have_the_same_name() {
    type Find = unsafe extern "win64" fn(*const c_char, *const c_char, *mut Text);
    let mut game = game();
    // SAFETY: these stand for functions with the same signatures, which are named there.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            &[(0x1_416e_87d0, root_behavior as *const _), (0x1_4080_29f0, project_of_mesh as *const _)],
        )
    };
    let projects = [
        r"Props\Door\DoorProject.hkx",
        "Props/Door/Door.Small.hkx",
        r"Actors\Dog\Dog.nif",
        "Door.hkx",
        r"Props\Door\Door",
    ];
    let roots = [
        Some(r"Behaviors\Root.hkx"),
        Some(r"..\Shared\Root.hkx"),
        Some("./Any/Root.hkx"),
        Some(r"..\..\..\..\Root.hkx"),
        None,
    ];
    for project in projects {
        for root in roots {
            for has_mesh in [true, false] {
                with_scene(|scene| *scene = Scene { root: root.map(str::to_owned), ..Scene::default() });
                let path = CString::new(project).unwrap();
                let mut theirs = Text::new("");
                let mesh = if has_mesh { path.as_ptr() } else { std::ptr::null() };
                // SAFETY: the signature of `GetBehaviorGraphNameFromModelAnd3D`.
                unsafe { game.function::<Find>(0x1_405a_b930)(path.as_ptr(), mesh, &raw mut theirs) };
                let mut asked = None;
                let ours = graph_of_project(project, |name| {
                    asked = Some(name.to_owned());
                    root.map(str::to_owned)
                });
                assert_eq!(ours.unwrap_or_else(|| Name::new("")), Name::new(&theirs.read()), "{project} {root:?}");
                assert_eq!(asked, with_scene(|scene| scene.project.clone()));
            }
        }
    }
}

/// Stands for `GetAnimationSequencer`.
extern "win64" fn sequencer(_: Address) -> Address {
    with_scene(|scene| scene.manager)
}

/// Stands for `CreateCopy`, which the game keeps: the address says which one it is.
unsafe extern "win64" fn copy(data: Address) -> Address {
    let mut copy = Memory::new();
    // SAFETY: the test has written the number of this data there.
    unsafe { copy.set(0x24, field::<u32>(data, 0x24)) };
    Box::leak(copy).address()
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_steps_wait() {
    const EVENTS: [&str; 6] = ["JumpUp", "JumpDown", "NA_Turn", "na_wait", "Sit", "X"];
    const HEARD: [&str; 9] = [
        "JumpUp",
        "JumpUp_End",
        "jumpdown_end",
        "JumpDown_En",
        "_End",
        "NA_Turn_End",
        "Sit_End",
        "na_wait_END",
        "X_End",
    ];

    let game = game();
    let random = &mut Random::new(35);
    let steps = Memory::new();
    let mut taken = 0;
    for _ in 0..200 {
        let mut waiting = Waiting::default();
        let mut original = Memory::new();
        // An empty table marks the end of its lists with an address of its own.
        original.set(0x20, steps.address());
        let somebody = object(0x41, functions(&[(0x2b8, sequencer as *const _)]));
        with_scene(|scene| *scene = Scene { manager: original.address(), ..Scene::default() });
        for number in 0..30_u32 {
            if random.below(2) == 0 {
                let event = EVENTS[random.below(6) as usize];
                let has_more = random.below(3) > 0;
                let mut data = Memory::new();
                data.set(0, functions(&[(0x18, sequencer as *const _), (0x20, copy as *const _)]));
                data.set(0x24, number);
                data.set(0x28, Text::new(event));
                data.set(0x40, if has_more { steps.address() } else { 0 });
                // SAFETY: the signature of `EvaluateSequence`.
                let follows = unsafe {
                    game.function::<unsafe extern "win64" fn(Address) -> bool>(0x1_4016_ae90)(data.address())
                };
                let ours = Follows::after(event, has_more);
                let result = match ours {
                    Follows::Nothing => 0_u32,
                    Follows::Waits => 1,
                    Follows::AtOnce => 2,
                };
                assert_eq!((result, result > 0), (data.get(0x38), follows));
                if ours == Follows::Waits {
                    waiting.add(Name::new(event), number);
                }
            } else {
                let event = HEARD[random.below(9) as usize];
                let mut heard = Memory::new();
                heard.set(0, somebody.address());
                heard.set(8, Text::new(event));
                // SAFETY: the signature of `TriggerNextAnim`.
                let next = unsafe {
                    let next: unsafe extern "win64" fn(Address, Address) -> Address = game.function(0x1_4016_af20);
                    next(heard.address(), 0)
                };
                // SAFETY: the game gives one of our copies.
                let theirs = (next != 0).then(|| unsafe { field::<u32>(next, 0x24) });
                let ours = waiting.take(event);
                assert_eq!(ours, theirs, "{event}");
                taken += usize::from(ours.is_some());
            }
        }
    }
    println!("{taken} went on");
    assert!(taken > 300);
}
