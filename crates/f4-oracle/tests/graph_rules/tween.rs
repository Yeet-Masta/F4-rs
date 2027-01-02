//! What carries a character to another place, beside the game's own functions.

use std::ffi::c_void;

use f4_animation::{
    Placement,
    graph::{Tween, Tweening},
};
use f4_core::random::Random;
use f4_formats::hkx::Packfile;
use f4_oracle::game::{Game, game};
use glam::{Quat, Vec3, Vec4};

use super::{graphs, read};

/// Where a `BSTweenerModifier` has its members.
const MOVES: usize = 0x58;
const TURNS: usize = 0x59;
const HAS_DURATION: usize = 0x5a;
const DURATION: usize = 0x5c;
const TRANSLATION: usize = 0x60;
const ROTATION: usize = 0x70;

/// Memory for an object of the game.
#[repr(C, align(16))]
struct Memory([u8; 0x200]);

impl Memory {
    fn new() -> Box<Self> {
        Box::new(Self([0; 0x200]))
    }

    fn put<const N: usize>(&mut self, at: usize, value: [u8; N]) {
        self.0[at..at + N].copy_from_slice(&value);
    }

    fn put_vector(&mut self, at: usize, vector: Vec4) {
        for (index, number) in vector.to_array().into_iter().enumerate() {
            self.put(at + 4 * index, number.to_le_bytes());
        }
    }

    fn vector(&self, at: usize) -> Vec4 {
        let numbers = self.0[at..at + 16].as_chunks().0.iter().map(|bytes| f32::from_le_bytes(*bytes));
        Vec4::from_slice(&numbers.collect::<Vec<_>>())
    }
}

/// The game's own modifier, with the place of a character that it works on.
struct Theirs<'a> {
    game: &'a Game,
    modifier: Box<Memory>,
    /// A `hkbGeneratorOutput` with one track, which is the place of the character.
    tracks: Box<Memory>,
}

/// Where the place is in the tracks.
const PLACE: u8 = 0x40;

impl<'a> Theirs<'a> {
    fn new(game: &'a Game, tween: &Tween) -> Self {
        let mut modifier = Memory::new();
        // SAFETY: the signature of the constructor of `BSTweenerModifier`, which is smaller than its place.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut Memory) -> *mut Memory>(0x1_41f7_62e0)(&raw mut *modifier);
        }
        modifier.put(MOVES, [u8::from(tween.translation.is_some())]);
        modifier.put(TURNS, [u8::from(tween.rotation.is_some())]);
        modifier.put(HAS_DURATION, [u8::from(tween.duration.is_some())]);
        modifier.put(DURATION, tween.duration.unwrap_or(7.0).to_le_bytes());
        modifier.put_vector(TRANSLATION, tween.translation.unwrap_or(Vec3::ONE).extend(0.0));
        modifier.put_vector(ROTATION, Vec4::from(tween.rotation.unwrap_or(Quat::from_rotation_x(1.0))));
        let mut tracks = Memory::new();
        tracks.put(0x14, [PLACE, 0]);
        Self { game, modifier, tracks }
    }

    fn set_place(&mut self, place: &Placement) {
        let at = usize::from(PLACE);
        self.tracks.put_vector(at, place.translation.extend(0.0));
        self.tracks.put_vector(at + 0x10, place.rotation.into());
        self.tracks.put_vector(at + 0x20, place.scale.extend(1.0));
    }

    fn start(&mut self, place: &Placement) {
        const OUTPUT_OF_CHARACTER: usize = 0x30;
        self.set_place(place);
        let output = [&raw const *self.tracks];
        let mut character = Memory::new();
        character.put(OUTPUT_OF_CHARACTER, output.as_ptr().expose_provenance().to_le_bytes());
        let context = [&raw const *character];
        type Activate = unsafe extern "win64" fn(*mut Memory, *const *const Memory);
        // SAFETY: the signature of `activate`, which reads only the place of the character from its context.
        unsafe { self.game.function::<Activate>(0x1_41f7_6400)(&raw mut *self.modifier, context.as_ptr()) };
    }

    fn step(&mut self, seconds: f32, played: f32) {
        const DURATION_OF_SYNC: usize = 0x80;
        type Update = unsafe extern "win64" fn(*mut Memory, *const c_void, f32);
        type Sync = unsafe extern "win64" fn(*mut Memory, *const c_void, *const Memory);
        let mut sync = Memory::new();
        sync.put(DURATION_OF_SYNC, played.to_le_bytes());
        // SAFETY: the signatures of `update` and `modifySyncInfo`, neither of which uses the context.
        unsafe {
            self.game.function::<Update>(0x1_41f7_6450)(&raw mut *self.modifier, std::ptr::null(), seconds);
            self.game.function::<Sync>(0x1_41f7_6470)(&raw mut *self.modifier, std::ptr::null(), &raw const *sync);
        }
    }

    fn place(&mut self, place: &Placement) -> Placement {
        self.set_place(place);
        let output = [&raw const *self.tracks];
        type Modify = unsafe extern "win64" fn(*mut Memory, *const c_void, *const *const Memory);
        // SAFETY: the signature of `modify`, which does not use the context.
        unsafe {
            let modify = self.game.function::<Modify>(0x1_41f7_64b0);
            modify(&raw mut *self.modifier, std::ptr::null(), output.as_ptr());
        }
        let at = usize::from(PLACE);
        Placement {
            translation: self.tracks.vector(at).truncate(),
            rotation: Quat::from_vec4(self.tracks.vector(at + 0x10)),
            scale: self.tracks.vector(at + 0x20).truncate(),
        }
    }
}

fn random_place(random: &mut Random) -> Placement {
    let mut number = |most: f32| random.between(-most, most);
    Placement {
        translation: Vec3::from_array([0; 3].map(|_| number(5000.0))),
        rotation: Quat::from_array([0; 4].map(|_| number(1.0))).normalize(),
        scale: Vec3::ONE,
    }
}

/// The game makes the length of rotations 1 with an approximation that is good for 22 bits, and glam adds up what is
/// between two places in another order.
#[test]
#[ignore = "needs the game's executable and files"]
fn characters_are_carried_to_the_same_places() {
    const TOLERANCE: f32 = 1e-6;
    let game = &mut *game();
    // This starts Havok, which notes the time of what it does.
    game.behaviors();
    let mut random = Random::new(5);
    let mut on_the_way = 0;
    for round in 0..500 {
        let goal = random_place(&mut random);
        let tween = Tween {
            translation: (random.below(3) > 0).then_some(goal.translation),
            rotation: (random.below(3) > 0).then_some(goal.rotation),
            duration: (random.below(2) > 0).then(|| random.between(0.0, 3.0)),
        };
        let start = random_place(&mut random);
        let (mut ours, mut theirs) = (Tweening::new(start), Theirs::new(game, &tween));
        theirs.start(&start);
        for step in 0..30 {
            let seconds = random.between(0.0, 0.3);
            let played = if random.below(3) == 0 { 0.0 } else { random.between(0.0, 4.0) };
            ours.step(&tween, seconds, played);
            theirs.step(seconds, played);
            let place = random_place(&mut random);
            let (ours, theirs) = (ours.place(&tween, place), theirs.place(&place));
            let size = start.translation.length() + goal.translation.length();
            let is_same = ours.translation.abs_diff_eq(theirs.translation, size * TOLERANCE)
                && ours.rotation.abs_diff_eq(theirs.rotation, TOLERANCE)
                && ours.scale == theirs.scale;
            assert!(is_same, "round {round}, step {step}: {ours:?} instead of {theirs:?} by {tween:?}");
            on_the_way += usize::from(tween.translation.is_some_and(|goal| goal != ours.translation));
        }
    }
    assert!(on_the_way > 1000, "only {on_the_way} places between start and goal");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn vertibirds_land_with_what_the_file_says() {
    let game = &mut *game();
    let behaviors = game.behaviors();
    let mut found = Vec::new();
    for path in graphs(behaviors).into_iter().filter(|path| path.contains("vertibird")) {
        let data = read(behaviors, path).unwrap();
        let file = Packfile::read(&data).unwrap();
        let tweens = file.objects().filter(|object| object.class_name() == "BSTweenerModifier");
        found.extend(tweens.map(|object| Tween::read(object).unwrap()));
    }
    let stays_as_it_is = Some(Quat::IDENTITY);
    assert_eq!(
        found,
        [
            Tween { translation: None, rotation: stays_as_it_is, duration: Some(0.5) },
            Tween { translation: Some(Vec3::ZERO), rotation: stays_as_it_is, duration: None },
        ]
    );
}
