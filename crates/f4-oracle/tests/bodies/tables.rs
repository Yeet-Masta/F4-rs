//! What all bodies of a world share: the cells of the solver, how much care contacts get, and how triggers are counted.

use std::{array, ffi::c_void};

use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{
    BodyKey, Bounds, Event,
    engine::{
        cells::{self, Cells},
        properties::Properties,
        quality::{Care, Quality},
        touches::Touches,
    },
};
use glam::{Vec3, Vec4};
use slotmap::{Key, SlotMap};

use super::original::{World, list};

/// A `hknpDynamicSpaceSplitter`.
struct Splitter<'a> {
    game: &'a Game,
    memory: Box<Memory>,
}

impl<'a> Splitter<'a> {
    const LINKS: usize = 0x08;
    const TOTAL: usize = 0x28;
    const POPULATIONS: usize = 0x2c;
    const CENTERS: usize = 0x70;
    const COUNT: i32 = Cells::COUNT as i32;

    fn new(game: &'a Game) -> Self {
        game.havok();
        let mut memory = Memory::new();
        // SAFETY: the signature of its constructor.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut Memory, i32)>(0x1_4177_7900)(&raw mut *memory, Self::COUNT);
        }
        Self { game, memory }
    }

    fn populations(&self) -> [i32; Cells::COUNT] {
        self.memory.get(Self::POPULATIONS)
    }

    fn center(&self, cell: usize) -> Vec3 {
        Vec3::from_slice(&self.memory.get::<[f32; 4]>(Self::CENTERS + cell * 16))
    }

    fn nearest(&self, point: Vec3) -> i32 {
        #[repr(C, align(16))]
        struct Aligned([f32; 4]);
        let (point, mut cell) = (Aligned(point.extend(0.0).to_array()), -1);
        // SAFETY: the signature of `getCellIdxImpl`.
        unsafe {
            let find: unsafe extern "win64" fn(*const Memory, *const Aligned, *mut i32) =
                self.game.function(0x1_4177_79c0);
            find(&raw const *self.memory, &raw const point, &raw mut cell);
        }
        cell
    }

    fn woke(&mut self, count: i32, bounds: &Bounds) {
        #[repr(C, align(16))]
        struct Aligned([Vec4; 2]);
        let bounds = Aligned([bounds.min, bounds.max].map(|corner| corner.extend(0.0)));
        // SAFETY: the signature of `islandActivatedImpl`.
        unsafe {
            let woke: unsafe extern "win64" fn(*mut Memory, i32, *const Aligned) = self.game.function(0x1_4177_7b90);
            woke(&raw mut *self.memory, count, &raw const bounds);
        }
    }

    /// Takes the middles and populations of some motions, as `applyThreadDataImpl` works them out from what the threads
    /// have counted, and calls what that goes on with.
    fn recount(&mut self, motions: &[(u8, Vec3)]) {
        let mut total = 0;
        for cell in 0..Cells::COUNT {
            let inside: Vec<_> = motions.iter().filter(|(own, _)| usize::from(*own) == cell).collect();
            let sum: Vec3 = inside.iter().map(|(_, center)| *center).sum();
            let center = if inside.is_empty() { Vec3::ZERO } else { sum / inside.len() as f32 };
            self.memory.set(Self::POPULATIONS + cell * 4, inside.len() as i32);
            self.memory.set(Self::CENTERS + cell * 16, center.extend(0.0).to_array());
            total += inside.len() as i32;
        }
        self.memory.set(Self::TOTAL, total);
        // SAFETY: the signature of `updateCenters`.
        unsafe {
            let update: unsafe extern "win64" fn(*mut Memory, i32) = self.game.function(0x1_4177_8230);
            update(&raw mut *self.memory, Self::COUNT);
        }
    }

    #[track_caller]
    fn compare(&self, ours: &Cells) {
        let populations = ours.all().iter().map(|cell| cell.population as i32).collect::<Vec<_>>();
        assert_eq!(populations, self.populations());
        for (index, cell) in ours.all().iter().enumerate() {
            let theirs = self.center(index);
            assert!(cell.center.abs_diff_eq(theirs, 1e-4 * theirs.length().max(1.0)), "{index}: {cell:?}, {theirs}");
        }
    }
}

fn any_point(random: &mut Random) -> Vec3 {
    Vec3::from_array(array::from_fn(|_| random.signed_unit())) * 40.0
}

#[test]
#[ignore = "needs the game's executable"]
fn motions_come_into_the_same_cells() {
    let game = game();
    let mut random = Random::new(3);
    let (mut ours, mut theirs) = (Cells::new(), Splitter::new(&game));
    let [mut joined, mut divided] = [0; 2];
    for round in 0..3000 {
        theirs.compare(&ours);
        for _ in 0..5 {
            let point = any_point(&mut random);
            assert_eq!(i32::from(ours.nearest(point)), theirs.nearest(point), "{point}");
        }
        if round % 3 == 0 {
            let (first, second) = (any_point(&mut random), any_point(&mut random));
            let (count, bounds) = (random.below(100), Bounds::around([first, second]));
            ours.woke(count as usize, &bounds);
            theirs.woke(count as i32, &bounds);
        } else {
            let (used, count) = (1 + random.below(16), random.below(200));
            let motions = (0..count).map(|_| (random.below(used) as u8, any_point(&mut random))).collect::<Vec<_>>();
            let cells = |cells: &Cells| cells.all().iter().filter(|cell| cell.population > 0).count();
            let before = (0..16).filter(|cell| motions.iter().any(|(own, _)| own == cell)).count();
            ours.recount(motions.iter().copied());
            theirs.recount(&motions);
            joined += usize::from(cells(&ours) < before);
            divided += usize::from(cells(&ours) > before);
        }
    }
    assert!(joined > 100 && divided > 20, "{joined} times cells were joined, and {divided} times divided");
}

#[test]
#[ignore = "needs the game's executable"]
fn cells_are_solved_in_the_same_order() {
    let game = game();
    let splitter = Splitter::new(&game);
    // SAFETY: it has a list of pairs of bytes here.
    let theirs: &[[u8; 2]] = unsafe { list((&raw const *splitter.memory).cast(), Splitter::LINKS) };
    let ours: Vec<_> = cells::rounds(16).into_iter().flatten().map(|(first, second)| [first, second]).collect();
    assert_eq!(ours, theirs);
}

#[test]
#[ignore = "needs the game's executable"]
fn contacts_get_the_same_care() {
    const LIBRARY: usize = 0x5d8;
    const FIRST: usize = 0x20;
    const SIZE: usize = 0x10;
    /// What `bhkWorld::Init` asks for on top of the ninth quality, for the forms of people and creatures.
    const OF_CHARACTERS: u32 = 0x180;

    let game = game();
    let world = World::new(&game);
    let library: *const c_void = world.memory.get(LIBRARY);
    // SAFETY: a `hknpBodyQualityLibrary` has 32 `hknpBodyQuality` here, with a priority, two sets of bits, and a distance.
    let quality = |index: usize| unsafe { library.byte_add(FIRST + index * SIZE).cast::<[u32; 4]>().read() };
    let wanted = [
        (Quality::Fixed, quality(0)[2]),
        (Quality::Moving, quality(3)[2]),
        (Quality::Thrown, quality(10)[2]),
        (Quality::Character, quality(9)[2] | OF_CHARACTERS),
    ];
    for (ours, bits) in wanted {
        let has = |bit: u32| bits & bit != 0;
        let theirs = Care {
            interior_triangles: has(0x8),
            welds_neighbors: has(0x80),
            welds_motion: has(0x100),
            caches: has(0x400),
            linear_only: has(0x800),
            limits_turns: has(0x1_0000),
            looks_at_next_place: has(0x2_0000),
        };
        assert_eq!(ours.care(), theirs, "{ours:?}");
        assert_eq!(bits & !0x3_0d88, 0, "{ours:?} asks for something else");
    }
    // That of characters is made from the ninth one as a whole, so that it has its priority too.
    for (index, ours) in [(0, Quality::Fixed), (3, Quality::Moving), (10, Quality::Thrown), (9, Quality::Character)] {
        assert_eq!(ours.priority(), quality(index)[0]);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn motions_have_the_same_properties() {
    const LIBRARY: usize = 0x5d0;
    const ITEMS: usize = 0x28;
    let game = game();
    let world = World::new(&game);
    // SAFETY: a `hknpMotionPropertiesLibrary` has a list of `hknpMotionProperties` here.
    let all: &[[f32; 16]] = unsafe { list(world.memory.get(LIBRARY), ITEMS) };
    for (index, ours) in [(1, Properties::MOVING), (2, Properties::KEYFRAMED), (3, Properties::FROZEN)] {
        let [_, _, gravity, time, fastest, fastest_turn, linear, angular, calm_speed, calming, ..] = all[index];
        assert_eq!(time, 1.0);
        let theirs = [gravity, fastest, fastest_turn, linear, angular, calm_speed, calming];
        let Properties { gravity, top_speed, damping, calm_speed, calming } = ours;
        let ours = [gravity, top_speed.linear, top_speed.angular, damping.linear, damping.angular, calm_speed, calming];
        assert_eq!(ours, theirs, "{index}");
    }
}

/// What is said about a piece of a body and a piece of a trigger, and whether it comes in.
type Told = ([u32; 2], [u32; 2], bool);

#[test]
#[ignore = "needs the game's executable"]
fn triggers_count_what_comes_and_goes() {
    const TOUCHES: usize = 0x58;
    let game = game();
    let mut world = World::new(&game);
    let mut random = Random::new(4);
    let mut keys = SlotMap::<BodyKey, ()>::with_key();
    let bodies: [BodyKey; 4] = array::from_fn(|_| keys.insert(()));
    for _ in 0..200 {
        let said: Vec<Told> = (0..random.below(20))
            .map(|_| {
                let [trigger, body, piece, other] = [2, 2, 2, 2].map(|count| random.below(count));
                ([trigger, 2 + body], [piece, other], random.below(2) == 0)
            })
            .collect();
        let mut dispatcher = Memory::new();
        // SAFETY: the signatures of the constructor of `hknpEventMergeAndDispatcher` and of its `exec`, which reads these
        // fields of a `hknpTriggerEvent`. Nobody listens.
        let theirs: &[[i32; 8]] = unsafe {
            let create: unsafe extern "win64" fn(*mut Memory, *mut Memory) = game.function(0x1_4177_45b0);
            create(&raw mut *dispatcher, &raw mut *world.memory);
            let tell: unsafe extern "win64" fn(*mut Memory, *const [u32; 8]) = game.function(0x1_4177_45f0);
            for &([trigger, body], [piece, other], enters) in &said {
                let status = u32::from(!enters) << 8;
                let numbers = [trigger, body].map(|index| bodies[index as usize].data().as_ffi() as u32);
                let event = [0, 0, numbers[0], numbers[1], status, piece, other, 0];
                tell(&raw mut *dispatcher, &raw const event);
            }
            list((&raw const *dispatcher).cast(), TOUCHES)
        };
        let mut touches = Touches::default();
        for &([trigger, body], pieces, enters) in &said {
            let (trigger, body) = (bodies[trigger as usize], bodies[body as usize]);
            if enters { touches.enter(trigger, body, pieces) } else { touches.leave(trigger, body, pieces) }
        }
        let mut ours = Vec::new();
        touches.tell(&mut ours);
        let key = |number: i32| bodies[number as usize - 1];
        let theirs = theirs.iter().filter_map(|touch| {
            let (trigger, body) = (key(touch[2]), key(touch[3]));
            match touch[7] {
                0 => None,
                1.. => Some(Event::Entered { trigger, body }),
                ..0 => Some(Event::Left { trigger, body }),
            }
        });
        assert_eq!(ours, theirs.collect::<Vec<_>>(), "{said:?}");
    }
}
