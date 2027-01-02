//! The game's own behavior graphs, which say how something moves: which animations play, and when they change.
//!
//! [`Game::behaviors`] starts what graphs need. Then [`Behaviors::character`] lets the game load a project of the owner
//! with its skeleton, graph and animations, and the [`Character`] can be asked what it does. All of this is the code that
//! moves people in the game, `BShkbAnimationGraph`. It lacks three things here: a scene, whose bones would be moved, a
//! physics world, and somebody to whom the graph belongs. Parts of graphs that ask for the last one get no answer.
//!
//! The game keeps one spelling of each name for everything, the one that it met first. So names of events and animations
//! can be in another case than in the file, depending on what was loaded before.

mod files;
mod limbs;
mod motion;
mod object;

use std::{
    collections::HashSet,
    ffi::{CString, c_char, c_void},
    marker::PhantomData,
    sync::Once,
};

use glam::{Quat, Vec3, Vec4};

use self::object::{Object, owned_text};
use super::{Vector, ask, call};
use crate::{
    game::{Game, stop, text},
    imports,
    shading::Memory,
};

/// `BSBehaviorGraphSwapSingleton::pInstance`, which adds graphs to others.
const ADDED_GRAPHS: usize = 0x1_45a5_8600;

/// The kinds of files that graphs consist of.
const BEHAVIOR_FILES: [&str; 2] = [".hkx", ".txt"];

/// What loads behavior graphs, which has been started.
#[derive(Clone, Copy)]
pub struct Behaviors<'a> {
    game: &'a Game,
}

/// Something with a behavior graph that runs: a `BShkbAnimationGraph`.
pub struct Character<'a> {
    game: &'a Game,
    graph: Box<Memory>,
    /// Stands for the bones of a scene. The game does as many as there are here, and then skips each, as it leads nowhere.
    scene: Vec<[usize; 2]>,
    /// What came out of the graph since the last step.
    events: Vec<Event>,
}

/// Something that the graph says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// Its name.
    pub name: String,
    /// What comes with it. Most have nothing.
    pub payload: String,
}

/// The state that a state machine is in.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// The name of the state machine.
    pub machine: String,
    /// The number of the state, by which transitions name it.
    pub id: i32,
    /// The name of the state.
    pub name: String,
    /// For how many seconds it has been in this state.
    pub time: f32,
    /// How many transitions are still going on.
    pub transitions: usize,
}

/// An animation that plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    /// What the graph calls it.
    pub name: String,
    /// The name of the animation, without its extension.
    pub animation: String,
    /// How many seconds of the animation pass in a second.
    pub speed: f32,
    /// How much of the pose comes from it, from 0 to 1.
    pub weight: f32,
    /// How much of the movement comes from it, from 0 to 1.
    pub motion_weight: f32,
    /// Where it is in the animation, in seconds.
    pub time: f32,
}

/// A part of the graph that is active.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// The name of its class.
    pub class: &'static str,
    /// What the graph calls it.
    pub name: String,
}

/// Where a bone is, relative to the one that it hangs on.
#[derive(Clone, Debug, PartialEq)]
pub struct Bone {
    /// Its name.
    pub name: String,
    /// Its place, in units of the game.
    pub translation: Vec3,
    /// How it is turned.
    pub rotation: Quat,
    /// Its size along each axis.
    pub scale: Vec3,
}

/// A `hkQsTransformf`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Place {
    translation: Vector,
    rotation: Vector,
    scale: Vector,
}

/// A `BSFixedString`.
#[repr(transparent)]
struct Name<'a> {
    entry: *const u8,
    game: PhantomData<&'a Game>,
}

const _: () = assert!(size_of::<Place>() == 0x30 && size_of::<Name>() == 8);

impl<'a> Name<'a> {
    fn new(game: &'a Game, text: &str) -> Self {
        let text = CString::new(text).expect("names have no zero bytes");
        let mut name = Self { entry: std::ptr::null(), game: PhantomData };
        // SAFETY: the signature of its constructor. The game keeps each text as long as the process.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut Self, *const c_char)>(0x1_41b4_1d40)(
                &raw mut name,
                text.as_ptr(),
            );
        };
        name
    }

    /// The text of a name that the game has. It is empty if there is none.
    ///
    /// # Safety
    ///
    /// There must be one at the address.
    unsafe fn read(game: &Game, name: *const Self) -> String {
        // SAFETY: the signature of `QString`, and the caller vouches for the name.
        unsafe {
            let chars = game.function::<unsafe extern "win64" fn(*const Self) -> *const u8>(0x1_41b4_1fe0)(name);
            if chars.is_null() { String::new() } else { text(chars) }
        }
    }
}

/// Does a task at once. The game would give it to a thread for files, which there is none of here.
///
/// # Safety
///
/// Only for the game, which has a `IOManager` and a `IOTask` at the addresses.
unsafe extern "win64" fn complete_task(_manager: *const c_void, task: *mut c_void) -> bool {
    const STATE: usize = 0x34;
    const IS_DONE: u32 = 5;
    const TRY_COMPLETE: usize = 9;
    // SAFETY: the caller vouches for the task, whose function `TryCompleteTask` has this signature.
    unsafe {
        let functions = task.cast::<*const unsafe extern "win64" fn(*mut c_void) -> bool>().read();
        if !functions.add(TRY_COMPLETE).read()(task) {
            stop(format_args!("a task of the game cannot be completed"));
        }
        task.byte_add(STATE).cast::<u32>().write(IS_DONE);
    }
    true
}

/// `vprintf`, by which Havok tells what it does not like in a graph. It goes to where errors go.
///
/// # Safety
///
/// As for the function of the C runtime.
unsafe extern "win64" fn report(format: *const c_char, arguments: *const u64) -> i32 {
    let mut message = [0; 1024];
    // SAFETY: the caller vouches for its arguments. One byte stays free, so that the text ends.
    let length = unsafe { print(message.as_mut_ptr(), message.len() - 1, format, std::ptr::null(), arguments) };
    // SAFETY: the text ends within the message.
    eprintln!("{}", unsafe { text(message.as_ptr().cast()) });
    length
}

/// `_vsnprintf_l`, which is `_vsnprintf` with the rules of a language, for which there are always those of C here.
///
/// # Safety
///
/// As for the function of the C runtime.
unsafe extern "win64" fn print(
    buffer: *mut c_char,
    size: usize,
    format: *const c_char,
    _rules: *const c_void,
    arguments: *const u64,
) -> i32 {
    type Print = unsafe extern "win64" fn(*mut c_char, usize, *const c_char, *const u64) -> i32;
    let print = imports::find("_vsnprintf").expect("other tests use it too");
    // SAFETY: the signature of the stand-in, and the caller vouches for its arguments.
    unsafe { std::mem::transmute::<*const c_void, Print>(print)(buffer, size, format, arguments) }
}

impl Game {
    /// What loads behavior graphs, started when it is first asked for.
    ///
    /// From then on, the game does tasks with files at once in this process, as it has no thread for them.
    pub fn behaviors(&mut self) -> Behaviors<'_> {
        static STARTED: Once = Once::new();
        STARTED.call_once(|| {
            const ADD_TASK: usize = 0x1_41ca_3220;
            // SAFETY: the signature of `IOManager::AddTask`.
            unsafe { self.replace(ADD_TASK, complete_task as *const c_void) };
            self.havok();
            self.start_behaviors();
        });
        Behaviors { game: self }
    }

    fn start_behaviors(&self) {
        /// Functions of the C runtime that only Havok's text uses, by where the game has their addresses.
        const PARSE: usize = 0x1_42c1_7b60;
        const PARSE_INTEGER: usize = 0x1_42c1_7970;
        const PRINT: usize = 0x1_42c1_7b48;
        const REPORT: usize = 0x1_42c1_7ac0;
        /// What the game starts for graphs, in its order: events for everybody, the list of files with what tells others
        /// about changes in it, the store for what it loads for graphs, and what graphs share.
        const SYSTEMS: [usize; 8] = [
            0x1_41b1_afc0, // BSCore
            0x1_41b8_2500, // kinds of files and their stores
            0x1_41b8_23c0, // BSResource::EventSources
            0x1_41b8_ee70, // BSResource::ReadBuffer
            0x1_41b7_0360, // BSResource::Archive2
            0x1_41b7_16a0, // BSResource::SDirectory2
            0x1_414a_69f0, // BShkbHkxDB
            0x1_4080_2eb0, // AnimationSystemUtils
        ];
        /// What gives graphs answers about the one they belong to. `BSPassByTargetTriggerModifierInterface` is not among
        /// them, as it cannot do without one: graphs then take it that they have not passed their target. The rest of what
        /// the game starts together with these is for actors and needs more of it.
        const INTERFACES: [usize; 6] = [
            0x1_40f9_94f0, // BSDirectAtModifierInterface
            0x1_40f9_94c0, // BSAlignBoneModifierInterface
            0x1_40f9_9520, // BSLookAtModifierInterface
            0x1_40f9_9580, // BSRagdollContactListenerModifierInterface
            0x1_40f9_9490, // AnimationFileManagerSingleton
            0x1_40f9_95b0, // BSRagdollDriverInterface
        ];
        /// `AnimationVariableIDNames`, the variables that the game itself asks for, and how many of them there are.
        const VARIABLES: usize = 0x1_45ad_67b0;
        const VARIABLE_COUNT: u32 = 0x24;

        // SAFETY: these are the addresses of imports, and the stand-ins have the same signatures. The first one leaves out
        // the last argument, the rules of a language. The others are functions without arguments, a function that
        // takes an address and a number, and one that tells everybody that the lists of animations can be read, with an
        // event that has nothing in it.
        unsafe {
            *self.global(PARSE) = imports::find("strtod").expect("other tests use it too");
            *self.global(PARSE_INTEGER) = files::read_number as *const c_void;
            *self.global(PRINT) = print as *const c_void;
            *self.global(REPORT) = report as *const c_void;
            for start in SYSTEMS.into_iter().chain(INTERFACES) {
                self.function::<unsafe extern "win64" fn()>(start)();
            }
            self.function::<unsafe extern "win64" fn(usize, u32)>(0x1_4172_1220)(VARIABLES, VARIABLE_COUNT);
            files::register(self);
            let event = Memory::new();
            self.function::<unsafe extern "win64" fn(*const Memory)>(0x1_4012_2360)(&raw const *event);
        }
    }
}

impl<'a> Behaviors<'a> {
    /// The game, for its other functions.
    pub fn game(self) -> &'a Game {
        self.game
    }

    /// The contents of a file of the owner by its path, which starts with `Meshes`.
    pub fn file(self, path: &str) -> Option<Vec<u8>> {
        files::read(path)
    }

    /// Lets the game and [`file`](Self::file) find a made-up file, for the rest of the process. Its path starts with
    /// `Meshes`, and the owner must have no such file. As the game keeps what it has loaded, each needs a path of its own.
    pub fn add_file(self, path: &str, contents: Vec<u8>) {
        // SAFETY: this exists only when the game has started what graphs need.
        unsafe { files::add(self.game, path, contents) };
    }

    /// The paths of all files for graphs, in lower case and in order.
    pub fn files(self) -> Vec<&'static str> {
        files::paths()
    }

    /// Loads a project by its path below `Meshes` and starts its graph. There is none if the game refuses it, which it
    /// does if a file is missing.
    pub fn character(self, project: &str) -> Option<Character<'a>> {
        const NOBODY: usize = 0;
        let project = CString::new(project).expect("paths have no zero bytes");
        let graph = Memory::new();
        // SAFETY: the signatures of the constructor of `BShkbAnimationGraph`, with its owner and whether bones far away are
        // left out, and of its `InitImpl` and `ActivateImpl`. The object is smaller than its place.
        let is_loaded = unsafe {
            call(0x1_4161_b790, [graph.address(), NOBODY, 0, 0]);
            ask(0x1_4161_ede0, [graph.address(), project.as_ptr().expose_provenance(), 0, 0]) as u8 != 0
        };
        let mut character = Character { game: self.game, graph, scene: Vec::new(), events: Vec::new() };
        if !is_loaded {
            return None;
        }
        character.stand_in_for_scene();
        // SAFETY: as above.
        unsafe { call(0x1_4162_0dc0, [character.graph.address(), 0, 0, 0]) };
        Some(character)
    }
}

/// Where a `BShkbAnimationGraph` has its parts.
mod place {
    /// The `hkbCharacter`.
    pub const CHARACTER: usize = 0x1c8;
    /// The pose of the character, a `hkbGeneratorOutput`.
    pub const POSE: usize = CHARACTER + 0x30;
    /// The `hkbCharacterSetup`, with the skeleton.
    pub const SETUP: usize = CHARACTER + 0x78;
    /// The bones of the scene, a `BSTArray`, and how many there are.
    pub const SCENE: usize = 0x2a0;
    pub const SCENE_LENGTH: usize = 0x2b0;
    /// What came out of the graph last, a `hkbGeneratorOutput`.
    pub const OUTPUT: usize = 0x390;
    /// What is common to all with this project: a `BShkbHkxDB::ProjectDBData`.
    pub const PROJECT: usize = 0x370;
    /// The `hkbBehaviorGraph`.
    pub const BEHAVIOR: usize = 0x378;
}

impl Character<'_> {
    /// Gives the graph as many bones as the skeleton has, or it would move none.
    fn stand_in_for_scene(&mut self) {
        // SAFETY: a skeleton has such a list.
        let bones = unsafe { self.skeleton().list::<[usize; 2]>("bones") }.len();
        self.scene = vec![[0; 2]; bones];
        self.graph.set(place::SCENE, self.scene.as_ptr());
        self.graph.set(place::SCENE_LENGTH, u32::try_from(bones).expect("skeletons are small"));
    }

    fn skeleton(&self) -> Object<'_> {
        const SKELETON: usize = 0x20;
        // SAFETY: a character that was loaded has a setup, and that has a `hkaSkeleton` here.
        let skeleton = unsafe {
            let setup = self.graph.get::<*const u8>(place::SETUP);
            Object::at(self.game, setup.add(SKELETON).cast::<*const u8>().read())
        };
        skeleton.expect("the game refuses characters without a skeleton")
    }

    /// Lets time pass, and gives what came out of the graph since the last step, in order.
    pub fn step(&mut self, seconds: f32) -> Vec<Event> {
        /// A `BSAnimationUpdateData`.
        #[repr(C)]
        struct Update {
            seconds: f32,
            eye: usize,
            channels: usize,
            least_bones: u16,
            /// Whether to take this time as it is, however far away the character is.
            is_forced: bool,
            can_interpolate: bool,
            is_visible: bool,
            /// Whether feet adapt to the ground, which there is none of here.
            moves_feet: bool,
        }
        let update = Update {
            seconds,
            eye: 0,
            channels: 0,
            least_bones: 0,
            is_forced: true,
            can_interpolate: false,
            is_visible: true,
            moves_feet: false,
        };
        // SAFETY: the signature of `UpdateImpl`.
        unsafe { call(0x1_4162_0ec0, [self.graph.address(), (&raw const update).expose_provenance(), 0, 0]) };
        // SAFETY: the signature of `GenerateImpl`.
        let events = self.with_events(|graph, events| unsafe { call(0x1_4162_1430, [graph, events, 0, 0]) });
        self.events.extend(events);
        std::mem::take(&mut self.events)
    }

    /// Sends an event to the graph. Says whether it changes a state.
    pub fn send(&mut self, event: &str) -> bool {
        let name = Name::new(self.game, event);
        let name = (&raw const name).expose_provenance();
        let mut is_used = false;
        let events = self.with_events(|graph, events| {
            // SAFETY: the signature of `ReceiveRequestImpl`.
            is_used = unsafe { ask(0x1_4162_16e0, [graph, name, events, 0]) } as u8 != 0;
        });
        self.events.extend(events);
        is_used
    }

    /// Calls `action` with the addresses of the graph and of a list for events, and gives what is in the list after it.
    fn with_events(&mut self, action: impl FnOnce(usize, usize)) -> Vec<Event> {
        const ITEMS: usize = 0x8;
        const LENGTH: usize = 0x18;
        let list = Memory::new();
        // SAFETY: the signatures of the constructor and destructor of a `BSTArray` of pairs of names, with memory for none at
        // first. It is smaller than its place.
        unsafe {
            call(0x1_4160_bcb0, [list.address(), 0, 0, 0]);
            action(self.graph.address(), list.address());
            let items = list.get::<*const [Name; 2]>(ITEMS);
            let events = (0..list.get::<u32>(LENGTH) as usize).map(|index| {
                let pair = items.add(index).cast::<Name>();
                Event { name: Name::read(self.game, pair), payload: Name::read(self.game, pair.add(1)) }
            });
            let events = events.collect();
            call(0x1_4160_c0b0, [list.address(), 0, 0, 0]);
            events
        }
    }

    /// The names of all events that the graph of the project knows, without those of [added](Self::add_graph) graphs.
    pub fn events(&self) -> Vec<String> {
        const NAMES: usize = 0xd8;
        const LENGTH: usize = 0xe8;
        // SAFETY: the project has a list of names here, which does not change.
        unsafe {
            let project = self.graph.get::<*const u8>(place::PROJECT);
            let names = project.add(NAMES).cast::<*const Name>().read();
            let length = project.add(LENGTH).cast::<u32>().read() as usize;
            (0..length).map(|index| Name::read(self.game, names.add(index))).collect()
        }
    }

    /// A variable of the graph that is a number with a fraction. There is none if the graph does not know the name.
    pub fn real(&self, variable: &str) -> Option<f32> {
        // SAFETY: the function for these numbers.
        unsafe { self.variable(0x1_4162_6b00, variable) }
    }

    /// A variable of the graph that is a whole number, or 0 or 1 for no and yes.
    pub fn integer(&self, variable: &str) -> Option<i32> {
        // SAFETY: the function for these numbers.
        unsafe { self.variable(0x1_4162_6b10, variable) }
    }

    /// Asks a `GetVariableImpl`.
    ///
    /// # Safety
    ///
    /// The address must be that of the function for values of this type.
    unsafe fn variable<T: Default>(&self, address: usize, variable: &str) -> Option<T> {
        let name = Name::new(self.game, variable);
        let mut value = T::default();
        // SAFETY: the caller vouches for the function, which has this signature.
        let is_known = unsafe {
            let get: unsafe extern "win64" fn(*const Memory, *const Name, *mut T) -> bool = self.game.function(address);
            get(&raw const *self.graph, &raw const name, &raw mut value)
        };
        is_known.then_some(value)
    }

    /// Sets a variable that is a number with a fraction. Says whether the graph knows it.
    pub fn set_real(&mut self, variable: &str, value: f32) -> bool {
        // SAFETY: the function for these numbers.
        unsafe { self.set_variable(0x1_4162_6a10, variable, value) }
    }

    /// Sets a variable that is a whole number, or 0 or 1 for no and yes. Says whether the graph knows it.
    pub fn set_integer(&mut self, variable: &str, value: i32) -> bool {
        // SAFETY: the function for these numbers.
        unsafe { self.set_variable(0x1_4162_6a20, variable, value) }
    }

    /// Calls a `SetVariableImpl`.
    ///
    /// # Safety
    ///
    /// The address must be that of the function for values of this type.
    unsafe fn set_variable<T>(&mut self, address: usize, variable: &str, value: T) -> bool {
        let name = Name::new(self.game, variable);
        // SAFETY: the caller vouches for the function, which has this signature.
        unsafe {
            let set: unsafe extern "win64" fn(*mut Memory, *const Name, T) -> bool = self.game.function(address);
            set(&raw mut *self.graph, &raw const name, value)
        }
    }

    /// Adds a graph for a task, such as for a weapon, with the folders that its animations come from. The first folder that
    /// has an animation counts. People have little more than these in their own graph: each added one becomes a state of it,
    /// which events for it lead to.
    ///
    /// Gives the number of this graph with these folders, which the game's lists of animations name it by, or nothing if it
    /// cannot be loaded.
    pub fn add_graph(&mut self, graph: &str, folders: &[&str]) -> Option<u64> {
        const IS_LOADED: i32 = 2;

        let game = self.game;
        let name = Name::new(game, graph);
        // They stay as long as the process, as the game only copies the names in them.
        let [paths, others] = [(); 2].map(|()| Box::into_raw(Memory::new()).cast_const());
        let mut handle = 0_u64;
        let priority = 1; // the second highest, as nothing else is waiting
        // SAFETY: the signatures of the constructor of a `BSTObjectArena`, of `Add` for one with names, and of
        // `InitializeSubGraph` and `IsSubGraphLoaded` of `BSBehaviorGraphSwapSingleton`.
        let response = unsafe {
            for list in [paths, others] {
                game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_4170_b160)(list);
            }
            for folder in folders {
                let folder = CString::new(*folder).expect("paths have no zero bytes");
                game.function::<unsafe extern "win64" fn(*const Memory, *const c_char)>(0x1_4060_9120)(
                    paths,
                    folder.as_ptr(),
                );
            }
            type Load = unsafe extern "win64" fn(
                *const c_void,
                *mut Memory,
                *const Name,
                *const Memory,
                *const Memory,
                *const i32,
                *mut u64,
            ) -> bool;
            type IsLoaded = unsafe extern "win64" fn(*const c_void, *mut Memory, *const u64, *const i32) -> i32;
            let graphs = *game.global::<*const c_void>(ADDED_GRAPHS);
            let character = &raw mut *self.graph;
            let load: Load = game.function(0x1_416f_3890);
            if !load(graphs, character, &raw const name, paths, others, &raw const priority, &raw mut handle) {
                return None;
            }
            game.function::<IsLoaded>(0x1_416f_3a80)(graphs, character, &raw const handle, &raw const priority)
        };
        // A handle is the number with all bits turned round.
        (response == IS_LOADED).then_some(!handle)
    }

    /// Takes away a graph that was [added](Self::add_graph), by its number. It plays on until something else does. Says
    /// whether it was there.
    pub fn remove_graph(&mut self, graph: u64) -> bool {
        type Release = unsafe extern "win64" fn(*const c_void, *mut Memory, *const u64, *mut u64, bool) -> bool;
        let handle = !graph;
        let mut identifier = 0;
        // SAFETY: the signature of `ReleaseSubGraph`. The last argument lets it list all transitions anew at once.
        unsafe {
            let graphs = *self.game.global::<*const c_void>(ADDED_GRAPHS);
            let release: Release = self.game.function(0x1_416f_3bc0);
            release(graphs, &raw mut *self.graph, &raw const handle, &raw mut identifier, true)
        }
    }

    /// Lets go of graphs that were removed and have ended, which an actor of the game does before each step.
    pub fn forget_removed(&mut self) {
        /// The list of graphs of a `BSAnimationGraphManager`, which has room for one without other memory.
        const GRAPHS: usize = 0x40;
        const IS_INSIDE: u32 = 1 << 31;
        let mut manager = Memory::new();
        manager.set(GRAPHS, IS_INSIDE);
        manager.set(GRAPHS + 8, self.graph.address());
        manager.set(GRAPHS + 0x10, 1_u32);
        // SAFETY: the signature of `UpdateForManager`, which only asks the manager for its graphs.
        unsafe {
            let graphs = *self.game.global::<*const c_void>(ADDED_GRAPHS);
            let update: unsafe extern "win64" fn(*const c_void, *const Memory) = self.game.function(0x1_416f_3350);
            update(graphs, &raw const *manager);
        }
    }

    fn behavior(&self) -> Object<'_> {
        // SAFETY: a character that was loaded has a `hkbBehaviorGraph` here.
        let graph = unsafe { Object::at(self.game, self.graph.get(place::BEHAVIOR)) };
        graph.expect("the game refuses characters without a graph")
    }

    /// The parts of the graph that are active, in the order in which the game updates them.
    fn active(&self) -> Vec<Object<'_>> {
        const NODE: usize = 0x8;
        // SAFETY: a graph that runs has a list of `hkbNodeInfo`, each of which has a node here. Nothing changes them
        // meanwhile.
        unsafe {
            let active = self.behavior().get::<*const super::Array<*const u8>>("activeNodes");
            let Some(active) = active.as_ref() else { return Vec::new() };
            let nodes = active.items().iter().map(|node| node.add(NODE).cast::<*const u8>().read());
            nodes.filter_map(|node| Object::at(self.game, node)).collect()
        }
    }

    /// The parts of the graph that are active, in the order in which the game updates them. Parts of classes that are in no
    /// file of the game are left out.
    pub fn nodes(&self) -> Vec<Node> {
        let active = self.active().into_iter();
        // SAFETY: each node has a name.
        active.map(|node| Node { class: node.class().name, name: unsafe { node.text("name") } }).collect()
    }

    /// The names of the classes of the graph and its active nodes, and of what belongs to them: effects, conditions, lists
    /// and so on.
    pub fn classes(&self) -> HashSet<&'static str> {
        self.active().into_iter().chain([self.behavior()]).flat_map(Object::parts).collect()
    }

    /// The states of all active state machines, in the order in which the game updates them.
    pub fn states(&self) -> Vec<State> {
        let machines = self.active().into_iter().filter(|node| node.class().is_a("hkbStateMachine"));
        machines
            .map(|machine| {
                // SAFETY: the members of `hkbStateMachine` and `hkbStateMachineStateInfo`. Lists of the running game have a
                // length as all others, and the length is all that is read of them.
                unsafe {
                    let id = machine.get("currentStateId");
                    let states = machine.links("states");
                    let state = states.into_iter().find(|state| state.get::<i32>("stateId") == id);
                    State {
                        machine: machine.text("name"),
                        id,
                        name: state.map(|state| state.text("name")).unwrap_or_default(),
                        time: machine.get::<f32>("timeInState"),
                        transitions: machine.list::<*const u8>("activeTransitions").len(),
                    }
                }
            })
            .collect()
    }

    /// The animations that play, as the game itself counts them.
    pub fn clips(&self) -> Vec<Clip> {
        /// Items come in blocks of this many, and after each block there is the address of the next one.
        const BLOCK: usize = 32;
        const FIRST_BLOCK: usize = 0x8;
        const LENGTH: usize = 0x38;
        /// An `AnimationGraphData::WeightedClipData`.
        #[repr(C)]
        struct Playing {
            graph: u64,
            name: *const u8,
            animation: *const u8,
            speed: f32,
            weight: f32,
            motion_weight: f32,
            time: f32,
            flags: [bool; 3],
        }
        #[repr(C)]
        struct Block {
            clips: [Playing; BLOCK],
            next: *const Self,
        }
        const _: () = assert!(size_of::<Playing>() == 0x30);

        let list = Memory::new();
        // SAFETY: the signatures of the constructor and destructor of a `BSTObjectArena`, and of `QueryAnimationsImpl`, which
        // wants to know how much time to add.
        unsafe {
            call(0x1_4170_b160, [list.address(), 0, 0, 0]);
            let query: unsafe extern "win64" fn(*const Memory, f32, *const Memory) -> bool =
                self.game.function(0x1_4162_1b70);
            query(&raw const *self.graph, 0.0, &raw const *list);
            let mut clips = Vec::new();
            let mut block = list.get::<*const Block>(FIRST_BLOCK);
            for index in 0..list.get::<u32>(LENGTH) as usize {
                if index > 0 && index % BLOCK == 0 {
                    block = (*block).next;
                }
                let clip = &(*block).clips[index % BLOCK];
                clips.push(Clip {
                    name: Name::read(self.game, (&raw const clip.name).cast()),
                    animation: Name::read(self.game, (&raw const clip.animation).cast()),
                    speed: clip.speed,
                    weight: clip.weight,
                    motion_weight: clip.motion_weight,
                    time: clip.time,
                });
            }
            call(0x1_4080_5660, [list.address(), 0, 0, 0]);
            clips
        }
    }

    /// The pose after the last step.
    pub fn pose(&self) -> Vec<Bone> {
        self.pose_of(place::POSE)
    }

    /// The pose of a `hkbGeneratorOutput` of the graph, by its place there.
    fn pose_of(&self, output: usize) -> Vec<Bone> {
        /// What comes out of a graph has tracks: where the character is, how it moved, and then the pose.
        const TRACK: usize = 2;
        const HEADERS: usize = 0x10;
        /// A `hkbGeneratorOutput::TrackHeader`.
        #[derive(Clone, Copy)]
        #[repr(C)]
        struct Header {
            capacity: i16,
            length: i16,
            offset: i16,
            item_size: i16,
            weight: f32,
            flags: i8,
            kind: i8,
        }
        const _: () = assert!(size_of::<Header>() == 0x10);

        let skeleton = self.skeleton();
        // SAFETY: the members of a skeleton, and the pose of the character that the game has made for it.
        unsafe {
            let names = skeleton.list::<[*const u8; 2]>("bones").into_iter().map(|[name, _]| owned_text(name));
            let tracks = self.graph.get::<*const *const u8>(output).read();
            let header = tracks.add(HEADERS + TRACK * 0x10).cast::<Header>().read();
            let [offset, length] = [header.offset, header.length]
                .map(|number| usize::try_from(number).expect("no track begins or ends before the first"));
            let places = tracks.add(offset).cast::<Place>();
            names
                .take(length)
                .enumerate()
                .map(|(index, name)| {
                    let Place { translation, rotation, scale } = places.add(index).read();
                    Bone {
                        name,
                        translation: translation.into(),
                        rotation: Quat::from_vec4(Vec4::from_array(rotation.0)),
                        scale: scale.into(),
                    }
                })
                .collect()
        }
    }
}

impl Drop for Character<'_> {
    fn drop(&mut self) {
        // The list of bones is not the game's to free.
        self.graph.set(place::SCENE, 0_usize);
        self.graph.set(place::SCENE_LENGTH, 0_u32);
        // SAFETY: the signatures of `DeactivateImpl`, which can do without a list for events, and of the destructor, which
        // leaves its own memory alone.
        unsafe {
            call(0x1_4162_68c0, [self.graph.address(), 0, 0, 0]);
            call(0x1_4161_bb00, [self.graph.address(), 0, 0, 0]);
        }
    }
}
