//! How many decals there can be on walls, which goes first, and how they fade.

use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_core::{
    maths::{Sphere, Transform},
    random::Random,
};
use f4_forms::{FormId, Link};
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_scene::decals::{
    Decal, facing,
    marks::{Limits, Mark, Marks, Need},
};
use glam::{Mat3, Vec3};

use crate::replace_all;

static LEAVING: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static SAVED: AtomicUsize = AtomicUsize::new(0);

/// Stands for `BSTextureDB::Request`: all textures are there.
unsafe extern "win64" fn has_texture() -> u32 {
    0
}
unsafe extern "win64" fn nothing() -> usize {
    0
}
unsafe extern "win64" fn texture_path(_: usize, _: u32) -> *const u8 {
    c"a.dds".as_ptr().cast()
}
/// Stands for `ProcessLists::AddTempEffect`.
unsafe extern "win64" fn let_leave(_: usize, decal: usize) {
    // SAFETY: the decal has the number of its users here. The game lets go of it after this.
    unsafe { *((decal + 8) as *mut u32) += 1 };
    LEAVING.lock().unwrap().push(decal);
}
/// Stands for `UpdateDecalLighting`, which tells the shader of a thing about decals on it.
unsafe extern "win64" fn prepare_thing(_: usize, _: usize, number: *mut u16) {
    // SAFETY: the game gives a place for the number.
    unsafe { *number = 3 };
}

/// A `BGSTextureSet` of the game whose textures are all there. It is never freed.
pub fn with_textures(game: &mut Game) -> usize {
    // SAFETY: no arguments are used.
    unsafe { replace_all(game, &[(0x1_41c9_6040, has_texture as *const c_void)]) };
    let functions: &mut [usize; 64] = Box::leak(Box::new([0; 64]));
    functions[0x148 / 8] = texture_path as *const () as usize;
    let textures = Box::leak(Memory::new());
    // The textures are its second base.
    textures.set(0x68, functions.as_ptr());
    textures.address()
}

/// The game's `BGSDecalManager`, with a player at the origin.
struct Theirs<'a> {
    game: &'a Game,
    manager: Box<Memory>,
    textures: usize,
    _functions: Box<[usize; 64]>,
    _player: Box<Memory>,
}

impl<'a> Theirs<'a> {
    const PLAYER: usize = 0x1_45aa_4388;
    const MANAGER: usize = 0x1_458d_4660;
    const MARKS: usize = 0x21b8;
    const LASTING: usize = 0x21d8;

    fn new(game: &'a mut Game) -> Self {
        let textures = with_textures(game);
        let functions: [(usize, *const c_void); 5] = [
            (0x1_4280_fa80, nothing as _),
            (0x1_40f0_d920, let_leave as _),
            (0x1_4018_2c10, prepare_thing as _),
            (0x1_427d_2570, nothing as _),
            (0x1_4018_5520, nothing as _),
        ];
        // SAFETY: the signatures are the same, or arguments and results are not used.
        unsafe { replace_all(game, &functions) };
        let [manager, mut player] = [(); 2].map(|()| Memory::new());
        let functions = Box::new([0usize; 64]);
        player.set(0, functions.as_ptr());
        // SAFETY: the signature of the constructor, and the places of the two objects.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize) -> usize>(0x1_4018_0690)(manager.address());
            SAVED.store(*game.global(Self::PLAYER), Ordering::Relaxed);
            game.global::<usize>(Self::PLAYER).write(player.address());
            game.global::<usize>(Self::MANAGER).write(manager.address());
        }
        LEAVING.lock().unwrap().clear();
        Self { game, manager, textures, _functions: functions, _player: player }
    }

    /// The decals in a list of the manager, as the addresses of effects.
    fn list(&self, offset: usize) -> Vec<usize> {
        let (items, count): (*const usize, u32) = (self.manager.get(offset), self.manager.get(offset + 0x10));
        // SAFETY: a `BSTArray` begins like this.
        (0..count as usize).map(|index| unsafe { *items.add(index) }).collect()
    }

    fn add(&self, place: Vec3, decal: &Decal, room: f32, on: Option<&Memory>, need: Need, lasts: bool) {
        #[repr(C, align(16))]
        struct Data([u32; 0xf0 / 4]);
        let mut data = Box::new(Data([0; 0xf0 / 4]));
        // SAFETY: the signature of the constructor.
        unsafe { self.game.function::<unsafe extern "win64" fn(*mut Data)>(0x1_4018_5a20)(&raw mut *data) };
        let mut set = |offset: usize, value: &[f32]| {
            for (index, value) in value.iter().enumerate() {
                data.0[offset / 4 + index] = value.to_bits();
            }
        };
        for (index, axis) in [decal.rotation.x_axis, decal.rotation.y_axis, decal.rotation.z_axis].iter().enumerate() {
            set(index * 16, &axis.to_array());
        }
        set(0x30, &place.to_array());
        set(0x8c, &decal.size.to_array());
        set(0xb8, &[room]);
        let pointers = (&raw mut *data).cast::<u8>();
        // SAFETY: these are fields of the data. The game counts the users of the thing.
        unsafe {
            pointers.add(0x78).cast::<usize>().write_unaligned(self.textures);
            pointers.add(0x68).cast::<usize>().write_unaligned(on.map_or(0, Memory::address));
            pointers.add(0xe0).write(on.is_some().into());
            pointers.add(0xcd).write(lasts.into());
            let add: unsafe extern "win64" fn(usize, *mut u8, bool, usize) = self.game.function(0x1_4018_0860);
            add(self.manager.address(), pointers, need == Need::Required, 0);
        }
    }

    fn begin_frame(&mut self) {
        self.manager.set(4, 0u32);
    }
}

impl Drop for Theirs<'_> {
    fn drop(&mut self) {
        // SAFETY: as in `new`.
        unsafe {
            self.game.global::<usize>(Self::PLAYER).write(SAVED.load(Ordering::Relaxed));
            self.game.global::<usize>(Self::MANAGER).write(0);
        }
    }
}

/// The field of an object of the game.
fn field<T: Copy>(address: usize, offset: usize) -> T {
    // SAFETY: the tests only ask for numbers in objects that the game has made.
    unsafe { ((address + offset) as *const T).read_unaligned() }
}

/// The decal that an effect of the game is for.
fn same_decal(effect: usize, ours: &Decal) {
    let decal: usize = field(effect, 0x38);
    let place: Vec3 = field(decal, 0xa0);
    // The game inverts a matrix of 4 by 4 for things that move, and takes the product apart into a quaternion.
    assert!(place.distance(ours.place) < 2e-2, "{place} instead of {}", ours.place);
    assert_eq!(field::<Vec3>(decal, 0xb0), ours.size);
    let rotation = Mat3::from_cols(field(decal, 0x70), field(decal, 0x80), field(decal, 0x90));
    assert!(rotation.abs_diff_eq(ours.rotation, 2e-4), "{rotation} instead of {}", ours.rotation);
}

#[test]
#[ignore = "needs the game's executable"]
fn old_decals_give_way_as_in_the_game() {
    let mut game = game();
    for most in [Limits::default().most, 37] {
        let limits = Limits { most, ..game.settings(0) };
        // SAFETY: the value of `uMaxDecals`.
        unsafe { game.global::<u32>(0x1_436d_85f8).write(most) };
        run(&mut game, &limits, most);
    }
    let _: Limits = game.settings(0);
}

fn run(game: &mut Game, limits: &Limits, seed: u32) {
    let mut theirs = Theirs::new(game);
    let mut ours = Marks::<usize>::default();
    let mut random = Random::new(seed);
    let things: Vec<(Transform, Box<Memory>)> = (0..3)
        .map(|index| {
            let rotation = Mat3::from_rotation_x(index as f32) * Mat3::from_rotation_z(1.0);
            let place =
                Transform { rotation, translation: Vec3::new(50.0, index as f32, 3.0), scale: 1.0 + index as f32 };
            let mut memory = Memory::new();
            memory.set_transform(0x70, &place);
            memory.set(8, 1000u32);
            (place, memory)
        })
        .collect();
    // Each decal of ours has a number of its own in place of the impact.
    let mut pairs = HashMap::new();
    let [mut refused, mut left, mut removed] = [0; 3];
    for step in 0..3000u32 {
        let mut range = |most: f32| random.between(-most, most);
        let place = Vec3::new(range(900.0), range(300.0), range(10.0));
        let direction = Vec3::new(range(1.0), range(1.0), range(1.0));
        let size = Vec3::new(range(20.0).abs() + 1.0, range(20.0).abs() + 1.0, 32.0);
        let room = [0.0, 1.0, 16.0][random.below(3) as usize];
        let on = (random.below(5) == 0).then(|| random.below(3) as usize);
        // What the game does with the room on things that move is not what it means to do.
        let room = if on.is_some() { 0.0 } else { room };
        let need = if random.below(3) == 0 { Need::Required } else { Need::Optional };
        let lasts = random.below(40) == 0 && need == Need::Required;
        let world = Decal { place, rotation: facing(direction), size, quarter: None };
        let decal = on.map_or(world, |on| world.on(&things[on].0));
        let impact = Link::new(FormId(step));

        let count = |theirs: &Theirs| [Theirs::MARKS, Theirs::LASTING].map(|list| theirs.list(list));
        let before = count(&theirs);
        let leaving = LEAVING.lock().unwrap().len();
        theirs.add(place, &world, room, on.map(|on| &*things[on].1), need, lasts);
        let after = count(&theirs);
        let new = after.iter().flatten().find(|effect| !before.iter().flatten().any(|old| old == *effect));
        // A new one can also be where an old one was, which is still there to fade.
        let mark = Mark { decal, impact, cell: None, on };
        let id =
            if lasts { Some(ours.add_lasting(mark)) } else { ours.add(mark, place, room, Vec3::ZERO, need, limits) };
        assert_eq!(id.is_some(), new.is_some(), "decal {step}");
        left += LEAVING.lock().unwrap().len() - leaving;
        if let (Some(id), Some(&effect)) = (id, new) {
            same_decal(effect, &decal);
            pairs.insert(step, (effect, id));
        } else {
            refused += 1;
        }

        if random.below(25) == 0 {
            // Somebody takes one away.
            let list = theirs.list(Theirs::MARKS);
            let effect = list[random.below(list.len() as u32) as usize];
            let mut taken = 0usize;
            // SAFETY: the signature of `RemoveDecal`, which gives the decal to the caller.
            unsafe {
                let remove: unsafe extern "win64" fn(usize, *mut usize, u32) -> bool =
                    theirs.game.function(0x1_4018_2a40);
                assert!(remove(theirs.manager.address(), &mut taken, field(effect, 0x28)));
            }
            let (_, id) = pairs.values().find(|(other, _)| *other == effect).unwrap();
            ours.remove(*id);
            removed += 1;
        }
        if random.below(20) == 0 {
            theirs.begin_frame();
            let seconds = random.between(0.0, 3.0);
            LEAVING.lock().unwrap().retain(|&effect| {
                // SAFETY: the signature of `Update` of such an effect.
                unsafe {
                    theirs.game.function::<unsafe extern "win64" fn(usize, f32) -> bool>(0x1_4018_93d0)(effect, seconds)
                }
            });
            ours.update(seconds);
        }

        // The same are there, in the same order, and as visible.
        let visible = |effect: usize| field::<f32>(field(effect, 0x38), 0xc0);
        let lasting = theirs.list(Theirs::LASTING);
        let leaving = LEAVING.lock().unwrap().clone();
        let theirs_now: Vec<_> = lasting
            .into_iter()
            .chain(theirs.list(Theirs::MARKS))
            .chain(leaving)
            .map(|effect| (effect, visible(effect)))
            .collect();
        let ours_now: Vec<_> = ours.iter().map(|(mark, visibility)| (pairs[&mark.impact.id.0].0, visibility)).collect();
        assert_eq!(ours_now.len(), theirs_now.len(), "decal {step}");
        for (ours, theirs) in ours_now.iter().zip(&theirs_now) {
            assert_eq!(ours, theirs, "decal {step}");
        }
    }
    println!("{refused} refused, {left} gave way, {removed} removed");
    assert!(refused > 200 && left > 500 && removed > 50);
}

#[test]
#[ignore = "needs the game's executable"]
fn decals_near_a_thing_match() {
    /// The class of decals on walls, and the function that says whether one goes.
    const CLASS: usize = 0x1_458d_45f0;
    const GOES: usize = 0x1_4018_3be0;
    unsafe extern "win64" fn class(_: usize) -> usize {
        CLASS
    }

    let game = game();
    let mut random = Random::new(23);
    let mut functions = [0usize; 8];
    functions[2] = class as *const () as usize;
    let [mut effect, mut inner, mut thing] = [(); 3].map(|()| Memory::new());
    let mut gone = 0;
    for _ in 0..20_000 {
        let mut vector = |most: f32| Vec3::from_array([(); 3].map(|()| random.between(-most, most)));
        let (place, direction, center) = (vector(60.0), vector(1.0), vector(60.0));
        let size = vector(60.0).abs();
        let radius = vector(50.0).x.abs();
        let decal = Decal { place, rotation: facing(direction), size, quarter: None };
        inner.set_transform(0x70, &Transform { rotation: decal.rotation, translation: place, scale: size.x });
        inner.set(0xb0, size);
        effect.set(0, functions.as_ptr());
        effect.set(0x38, inner.address());
        thing.set(BOUND, center);
        thing.set(BOUND + 12, radius);
        let asked = [0usize, thing.address()];
        let mut goes = false;
        // SAFETY: the signature of this step through the list, which gets two things to compare with.
        unsafe {
            game.function::<unsafe extern "win64" fn(*const usize, usize, *mut bool) -> u32>(GOES)(
                asked.as_ptr(),
                effect.address(),
                &mut goes,
            );
        }
        let mut ours = Marks::<usize>::default();
        let mark = Mark { decal, impact: Link::new(FormId(1)), cell: None, on: None };
        ours.add(mark, place, 0.0, place, Need::Required, &Limits::default());
        ours.remove_near(&Sphere { center, radius });
        assert_eq!(ours.iter().count() == 0, goes, "{decal:?} and {center} with {radius}");
        gone += u32::from(goes);
    }
    println!("{gone} gone");
    assert!((2000..18_000).contains(&gone));
}

/// Where everything that has a place has the sphere around it.
const BOUND: usize = 0xb0;
