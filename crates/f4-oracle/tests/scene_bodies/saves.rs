//! What saves say about bodies, against the game's own function that writes it, and against the owner's saves.

use std::{
    env,
    ffi::c_void,
    fs,
    path::{Path, PathBuf},
};

use f4_core::maths::{AngleOrder, Transform, rotation::from_angles};
use f4_formats::save::Save;
use f4_forms::FormId;
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_physics::{METER, Pose};
use f4_save::{ChangedActor, ChangedObject, FormNumbers, Reader, ReferenceChanges, reference::Block};
use f4_world::body::{BodyState, Owner, SavedBodies, SavedBody, TieFlags};
use glam::{Quat, Vec3};

use super::{
    commands::{Both, any, any_place, samples},
    original::Thing,
};

/// The layout of the newest saves of the game.
pub const LAYOUT: u8 = 68;

/// A `TESObjectREFR` with all that the game looks at to save and to load the bodies of its mesh.
struct GameReference {
    memory: Box<Memory>,
    /// What it refers to.
    _parts: [Box<Memory>; 4],
}

impl GameReference {
    const LOADED: usize = 0xf0;
    const ROOT: usize = 0x8;

    fn new(thing: &Thing, position: Vec3, angles: Vec3) -> Self {
        const KIND: usize = 0x1a;
        const ANIMATIONS: usize = 0x48;
        const ANGLES: usize = 0xc0;
        const POSITION: usize = 0xd0;
        const EXTRA: usize = 0x100;
        const GET_3D: usize = 0x460;
        const IS_LOADED: usize = 0x20;
        /// `REFR`
        const REFERENCE: u8 = 0x40;

        /// Stands for `Get3D` of a reference.
        unsafe extern "win64" fn root(reference: *const Memory) -> usize {
            // SAFETY: the game only calls it for what is made here.
            unsafe { (*(*reference).get::<*const Memory>(GameReference::LOADED)).get(GameReference::ROOT) }
        }
        let [mut functions, mut holder, mut loaded, extra] = [(); 4].map(|()| Memory::new());
        for number in 0..0x200 {
            functions.set(number * 8, nothing as *const c_void);
            // Nothing has animations here.
            holder.set(number * 8, nothing as *const c_void);
        }
        functions.set(GET_3D, root as *const c_void);
        loaded.set(Self::ROOT, thing.root.address());
        loaded.set(IS_LOADED, 1_u8);
        let mut memory = Memory::new();
        memory.set(0, functions.address());
        memory.set(KIND, REFERENCE);
        memory.set(ANIMATIONS, holder.address());
        memory.set(ANGLES, angles);
        memory.set(POSITION, position);
        memory.set(Self::LOADED, loaded.address());
        memory.set(EXTRA, extra.address());
        Self { memory, _parts: [functions, holder, loaded, extra] }
    }

    /// Lets `SaveHavokData` write the bodies.
    fn save(&self, game: &Game) -> Vec<u8> {
        /// Where a `BGSSaveGameBuffer` has its bytes, how many fit, and how many there are.
        const BYTES: usize = 0x8;
        const ROOM: usize = 0x10;
        const COUNT: usize = 0x14;
        /// Whatever writes a save asks this whether it is a small one.
        const SAVING: usize = 0x1_45a7_35c8;
        let mut bytes = vec![0_u8; 0x1_0000];
        let mut buffer = Memory::new();
        // SAFETY: the signatures of the constructor of `BGSSaveFormBuffer` and of `SaveHavokData`.
        unsafe {
            let saving = game.global::<*mut Memory>(SAVING);
            if (*saving).is_null() {
                *saving = Box::leak(Memory::new());
            }
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_40d0_9300)(&raw mut *buffer);
            buffer.set(BYTES, bytes.as_mut_ptr());
            buffer.set(ROOM, bytes.len() as u32);
            let save: unsafe extern "win64" fn(*const Memory, *mut Memory) = game.function(0x1_403f_05d0);
            save(&raw const *self.memory, &raw mut *buffer);
        }
        bytes.truncate(buffer.get::<u32>(COUNT) as usize);
        bytes
    }

    /// Lets `LoadHavokData` read them again.
    fn load(&mut self, game: &Game, bytes: &[u8]) {
        const BYTES: usize = 0x8;
        const POSITION: usize = 0x24;

        extern "win64" fn version(_: usize) -> u8 {
            LAYOUT
        }
        let functions = [nothing as *const c_void, version as *const c_void];
        let mut buffer = Memory::new();
        // SAFETY: the signatures of the constructor of `BGSLoadFormBuffer` and of `LoadHavokData`, which asks the buffer
        // only for its version.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4012_3f00)(&raw mut *buffer);
            buffer.set(0, functions.as_ptr());
            buffer.set(BYTES, bytes.as_ptr());
            buffer.set(POSITION, 0_u32);
            let load: unsafe extern "win64" fn(*mut Memory, *mut Memory) = game.function(0x1_403f_0cd0);
            load(&raw mut *self.memory, &raw mut *buffer);
        }
    }
}

/// The saves in `private/saves`, or in the folder that `F4_SAVES` names. Tests only read them.
fn saves() -> Vec<Vec<u8>> {
    let folder = env::var_os("F4_SAVES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves"), PathBuf::from);
    let files = fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    let files = files.map(|file| file.unwrap().path());
    let files: Vec<_> = files.filter(|path| path.extension().is_some_and(|extension| extension == "fos")).collect();
    assert!(!files.is_empty(), "no saves in {}", folder.display());
    files.iter().map(|path| fs::read(path).unwrap()).collect()
}

/// What physics has to say about each reference of a save.
fn blocks(data: &[u8]) -> Vec<(FormId, Block)> {
    let save = Save::read(data).unwrap();
    let numbers = FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect());
    let block = |form: &f4_formats::save::ChangedForm| {
        let id = Reader::new(&form.form, &numbers, form.layout).form().unwrap();
        let (contents, changes) = (form.unpack().unwrap(), ReferenceChanges::from_bits_retain(form.changes));
        let reader = Reader::new(&contents, &numbers, form.layout);
        let place = match &form.kind.tag().0 {
            b"REFR" => ChangedObject::read(id, changes, reader).unwrap().place,
            b"ACHR" => ChangedActor::read(id, changes, reader).unwrap().place,
            _ => return None,
        };
        Some((id, place.physics?))
    };
    save.changed_forms.iter().filter_map(block).collect()
}

#[test]
#[ignore = "needs saves of the game"]
fn bodies_in_saves_are_read_and_written_again() {
    let [mut things, mut bodies, mut awake, mut animated, mut severed, mut leaning, mut empty] = [0; 7];
    for data in saves() {
        for (id, block) in blocks(&data) {
            let saved = SavedBodies::read(&block).unwrap_or_else(|error| panic!("{id:?}: {error}"));
            let Some(saved) = saved else {
                empty += 1;
                continue;
            };
            assert!(saved.write(block.layout) == block, "{id:?} has other bytes: {saved:?}");
            things += 1;
            bodies += saved.bodies.len();
            severed += saved.severed;
            leaning += usize::from(saved.lean.is_some());
            for SavedBody { pose, state, velocity } in saved.bodies {
                let is_rotation = pose.is_none_or(|pose| (pose.rotation.length() - 1.0).abs() < 1e-3);
                assert!(is_rotation, "{id:?} has {pose:?}");
                awake += usize::from(velocity.is_some());
                animated += usize::from(state.is_some_and(|state| state.contains(BodyState::ANIMATED)));
            }
        }
    }
    println!(
        "{things} things and {empty} without any, {bodies} bodies, {awake} awake, {animated} animated, {severed} severed, {leaning} lean"
    );
    assert!(things > 1000 && awake > 100 && animated > 1000, "there are too few");
}

/// Compares two numbers of a save.
#[track_caller]
fn close(what: &str, ours: Vec3, theirs: Vec3, tolerance: f32) {
    assert!(ours.abs_diff_eq(theirs, tolerance), "{what}: ours {ours}, theirs {theirs}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn bodies_are_saved_and_come_back_as_in_the_game() {
    let game = game();
    let samples = samples(41);
    let mut random = any(7);
    let (mut saved, mut animated) = (0, 0);
    for _ in 0..100 {
        let mut both = Both::new(&game);
        let sample = &samples[random.below(samples.len() as u32) as usize];
        both.add(sample, any_place(&mut random, 1.0), random.below(2) == 0);
        both.animate(&mut random);
        for _ in 0..random.below(8) {
            both.command(&mut random);
        }
        both.update();
        // Both know now what wakes.
        both.compare();
        both.prepare();

        let block = |contents| Block { layout: LAYOUT, contents };
        let theirs = GameReference::new(&both.things[0].theirs, Vec3::ZERO, Vec3::ZERO).save(&game);
        let read = SavedBodies::read(&block(theirs.clone())).unwrap().unwrap();
        assert!(read.write(LAYOUT).contents == theirs, "other bytes for {read:?}");
        let ours = both.things[0].ours.saved(&both.physics, None);
        assert_eq!((ours.bodies.len(), ours.severed, ours.lean), (read.bodies.len(), read.severed, None));
        for (ours, theirs) in ours.bodies.iter().zip(&read.bodies) {
            assert_eq!((ours.state, ours.velocity.is_some()), (theirs.state, theirs.velocity.is_some()));
            assert_eq!(ours.pose.is_some(), theirs.pose.is_some());
            if let Some((ours, theirs)) = ours.pose.zip(theirs.pose) {
                close("position", ours.position, theirs.position, 0.08);
                assert!(ours.rotation.dot(theirs.rotation).abs() > 0.9999, "ours {ours:?}, theirs {theirs:?}");
            }
            if let Some((ours, theirs)) = ours.velocity.zip(theirs.velocity) {
                close("velocity", ours.linear, theirs.linear, 0.05 + theirs.linear.length() * 1e-3);
                let spin = theirs.angular / METER;
                close("spin", ours.angular / METER, spin, 2e-3 + spin.length() * 1e-3);
            }
            saved += 1;
            animated += usize::from(ours.state.is_some_and(|state| state.contains(BodyState::ANIMATED)));
        }

        // New things of the same kind, somewhere else, get that state from the game's bytes.
        let mut fresh = Both::new(&game);
        let (position, angles) = (any_place(&mut random, 1.0).translation, Vec3::new(0.3, -0.4, 2.0));
        let home = Transform { rotation: from_angles(AngleOrder::Xyz, angles), translation: position, scale: 1.0 };
        fresh.add(sample, home, random.below(2) == 0);
        for &part in &sample.nodes {
            if both.things[0].ours.parts()[part].flags().contains(TieFlags::ANIMATED) {
                fresh.set_animated(0, part);
            }
        }
        let home = Pose { position, rotation: Quat::from_mat3(&home.rotation) };
        // No time goes by while a save is loaded.
        fresh.stage.set_times(0.0, 0.0);
        let (physics, thing) = (&mut fresh.physics, &mut fresh.things[0]);
        assert_eq!(thing.ours.restore(physics, &read, home, Owner::Thing), Ok(Vec::new()));
        GameReference::new(&thing.theirs, position, angles).load(&game, &theirs);
        fresh.was_put = true;
        fresh.compare();
    }
    println!("{saved} bodies, {animated} of them animated");
    assert!(saved > 100 && animated > 10, "there are too few");
}
