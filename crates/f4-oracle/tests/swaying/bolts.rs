use std::{
    collections::HashMap,
    env,
    ffi::{CStr, c_void},
    sync::{
        Once,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_core::random::Random;
use f4_formats::nif::{Block, Nif};
use f4_oracle::{
    data::{archives, path_of},
    game::{Game, game},
    scenes::SceneObject,
    shading::{Memory, nothing},
};
use f4_scene::{
    lightning::{Bolt, Division, Happened, Lightning, Numbers},
    moving::{Moving, Start},
};
use proptest::prelude::*;

use super::{bits, of_sphere, seed_game};

const CREATE: usize = 0x1_41cd_ae80;
const PROCESS: usize = 0x1_41cd_b2d0;

/// `Lightning::ProcessParams`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Params {
    length: f32,
    length_variation: f32,
    width: f32,
    branch_width: f32,
    bend: f32,
    bend_factor: f32,
    fades: bool,
    branches_fade: bool,
    bend_moves: bool,
    is_new: bool,
}

impl Params {
    fn new(numbers: &Numbers, is_new: bool, bend_factor: f32) -> Self {
        Self {
            length: numbers.length,
            length_variation: numbers.length_variation,
            width: numbers.width,
            branch_width: numbers.branch_width,
            bend: numbers.bend,
            bend_factor,
            fades: numbers.fades,
            branches_fade: numbers.branches_fade,
            bend_moves: numbers.bend_moves,
            is_new,
        }
    }
}

/// A bolt as numbers: the bits of position, texture and color of each corner, the corners of each triangle, and the
/// bits of the sphere around it.
#[derive(Debug, PartialEq)]
struct Shape {
    corners: Vec<Vec<u32>>,
    triangles: Vec<[u16; 3]>,
    bound: Vec<u32>,
}

impl Shape {
    fn of(bolt: &Bolt) -> Self {
        let corner = |corner: &f4_scene::lightning::Corner| {
            let color = [1.0, 1.0, 1.0, corner.alpha];
            bits(corner.position.to_array().into_iter().chain(corner.texture.to_array()).chain(color))
        };
        let corners = bolt.corners().iter().map(corner).collect();
        Self { corners, triangles: bolt.triangles().to_vec(), bound: bits(of_sphere(bolt.bound())) }
    }

    /// Whether another is the same but for the last bits. Keys can give numbers that differ by one, and what
    /// bends in each frame adds that up.
    fn is_close(&self, other: &Self) -> bool {
        const MOST: f32 = 1e-5;
        let numbers = |shape: &Self| -> Vec<f32> {
            shape.corners.iter().flatten().chain(&shape.bound).map(|&bits| f32::from_bits(bits)).collect()
        };
        let (ours, theirs) = (numbers(self), numbers(other));
        self.triangles == other.triangles
            && ours.len() == theirs.len()
            && ours.iter().zip(&theirs).all(|(ours, theirs)| (ours - theirs).abs() <= MOST * theirs.abs().max(1.0))
    }

    /// The shape of a `Lightning::Instance` at an address.
    ///
    /// # Safety
    ///
    /// There must be one that has been made.
    unsafe fn original(instance: *const u8) -> Self {
        // SAFETY: the fields of the instance and its lists, whose lengths are the first two fields.
        unsafe {
            let [corners, triangles] = instance.cast::<[u16; 2]>().read().map(usize::from);
            let list = |offset: usize| instance.add(offset).cast::<usize>().read();
            let (places, texture, indices, colors) = (
                list(0x08) as *const [f32; 3],
                list(0x10) as *const [f32; 2],
                list(0x18) as *const [u16; 3],
                list(0x20) as *const [f32; 4],
            );
            let corner = |index: usize| {
                let place = places.add(index).read().into_iter().chain(texture.add(index).read());
                bits(place.chain(colors.add(index).read()))
            };
            Self {
                corners: (0..corners).map(corner).collect(),
                triangles: (0..triangles).map(|index| indices.add(index).read()).collect(),
                bound: bits(instance.add(0x30).cast::<[f32; 4]>().read()),
            }
        }
    }
}

/// An empty `Lightning::Instance`. The flag says that its lists are its own.
fn instance() -> Box<Memory> {
    let mut instance = Memory::new();
    instance.set(0x40, true);
    instance
}

fn create(game: &Game, division: Division, instance: *const u8) -> bool {
    let Division { halvings, branches, branches_variation } = division;
    let params = [halvings, branches, branches_variation];
    // SAFETY: the signature of `Lightning::CreateInstance`, and the caller's instance is empty.
    unsafe {
        let create: unsafe extern "win64" fn(*const [u16; 3], *const u8) -> bool = game.function(CREATE);
        create(&raw const params, instance)
    }
}

fn process(game: &Game, params: Params, instance: &Memory) {
    // SAFETY: the signature of `Lightning::Process`, for an instance that the game has made.
    unsafe {
        game.function::<unsafe extern "win64" fn(*const Params, *const Memory)>(PROCESS)(&raw const params, instance);
    }
}

fn numbers() -> impl Strategy<Value = Numbers> {
    let division = (1_u16..7, 0_u16..5, 0_u16..3);
    let division = division.prop_map(|(halvings, branches, branches_variation)| Division {
        halvings,
        branches,
        branches_variation,
    });
    let sizes = (0.0_f32..2000.0, 0.0_f32..200.0, 0.0_f32..50.0, 0.0_f32..1.5, 0.0_f32..200.0);
    (division, sizes, any::<[bool; 3]>()).prop_map(
        |(division, (length, length_variation, width, branch_width, bend), [fades, branches_fade, bend_moves])| {
            Numbers { division, length, length_variation, width, branch_width, bend, fades, branches_fade, bend_moves }
        },
    )
}

/// Whether something grows from a branch without points between its ends. The original then begins at a random place in
/// memory.
fn has_lost_branches(bolt: &Bolt) -> bool {
    let branches = bolt.branches();
    branches.iter().filter_map(|branch| branch.parent).any(|parent| branches[parent].pieces() == 1)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(600))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn bolts_have_the_same_corners(numbers in numbers(), seed in 1_u32.., bends in prop::array::uniform3(0.0_f32..300.0)) {
        let ours = Bolt::new(numbers.division, &mut Random::new(seed));
        prop_assume!(ours.as_ref().is_some_and(|bolt| bolt.corners().len() < 30_000 && !has_lost_branches(bolt)));
        let mut dice = Random::new(seed);
        let mut ours = Bolt::new(numbers.division, &mut dice).expect("made before");
        let (game, theirs) = (game(), instance());
        seed_game(&game, seed);
        prop_assert!(create(&game, numbers.division, (&raw const *theirs).cast()));
        for _ in 0..2 {
            ours.strike(&numbers, &mut dice);
            process(&game, Params::new(&numbers, true, 1.0), &theirs);
            // SAFETY: the game has just made it.
            prop_assert_eq!(Shape::of(&ours), unsafe { Shape::original((&raw const *theirs).cast()) });
        }
        let mut before = numbers.bend;
        for bend in bends {
            if ours.bend_to(bend) {
                let moving = Numbers { bend, bend_moves: true, ..numbers };
                process(&game, Params::new(&moving, false, bend / before), &theirs);
            }
            before = bend;
            // SAFETY: as above.
            prop_assert_eq!(Shape::of(&ours), unsafe { Shape::original((&raw const *theirs).cast()) });
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_bolts_cannot_be_made(halvings in prop::sample::select(vec![0_u16, 1, 11, 12, 13, 14, 300])) {
        let division = Division { halvings, branches: 0, branches_variation: 0 };
        let ours = Bolt::new(division, &mut Random::new(1)).is_some();
        prop_assert_eq!(ours, create(&game(), division, (&raw const *instance()).cast()));
    }
}

/// Whether the game needs a class for lightning, and for what moves it.
fn is_needed(class: &str) -> bool {
    const NODES: [&str; 6] =
        ["NiNode", "BSFadeNode", "NiBillboardNode", "BSOrderedNode", "BSValueNode", "BSProceduralLightningController"];
    const MOVERS: [&str; 7] = [
        "NiControllerManager",
        "NiControllerSequence",
        "NiDefaultAVObjectPalette",
        "NiFloatData",
        "NiBoolData",
        "NiPosData",
        "NiTransformData",
    ];
    NODES.contains(&class) || MOVERS.contains(&class) || class.ends_with("Interpolator")
}

/// Where a `BSProceduralLightningTasklet` has its two sets of numbers, its bolt, its shape, and that it is ready.
const DIVISION: usize = 0x98;
const INSTANCE: usize = 0x20;
const SHAPE: usize = 0x90;
const IS_READY: usize = 0xc0;

/// Stands for `BSTaskJobber::AttachTask`, whose tasks other threads do. This makes the bolt at once, but gives it no form
/// yet: it gets one when it is shown.
unsafe extern "win64" fn do_task(_: usize, task: *mut u8) -> bool {
    static FUNCTIONS: [unsafe extern "win64" fn() -> usize; 128] = {
        extern "win64" fn nothing() -> usize {
            0
        }
        [nothing; 128]
    };
    // SAFETY: the signature of `Lightning::CreateInstance`, and the fields of the task.
    unsafe {
        let create: unsafe extern "win64" fn(*const u8, *const u8) -> bool = std::mem::transmute(CREATE);
        if create(task.add(DIVISION), task.add(INSTANCE)) {
            let shape = Box::leak(Memory::new());
            shape.set(0, FUNCTIONS.as_ptr());
            task.add(SHAPE).cast::<usize>().write(shape.address());
        }
        task.add(IS_READY).write(1);
    }
    true
}

/// How often the game has given the corners of a bolt to the graphics card.
static UPLOADS: AtomicUsize = AtomicUsize::new(0);

/// Stands for `BSDynamicTriShape::UpdateDynamicPositions`.
unsafe extern "win64" fn upload(_: usize, _: usize, _: bool) {
    UPLOADS.fetch_add(1, Ordering::Relaxed);
}

fn prepare(game: &mut Game, mesh: &[u8]) {
    const LOADER: (&CStr, usize) = (c"BSProceduralLightningController", 0x1_41cf_5670);
    static READY: Once = Once::new();
    READY.call_once(|| {
        // This prepares the list of classes.
        game.load_scene(mesh.to_vec(), |class| class == "NiNode" || class == "BSFadeNode");
        // SAFETY: the signatures of `NiStream::RegisterLoader` and of what is replaced. No other test here needs these.
        unsafe {
            game.function::<unsafe extern "win64" fn(*const i8, usize)>(0x1_41bb_a390)(LOADER.0.as_ptr(), LOADER.1);
            game.replace(0x1_41b6_0e90, do_task as *const c_void);
            game.replace(0x1_41bc_3540, upload as *const c_void);
            // The shader of the bolt, and those who want to know about it.
            game.replace(0x1_41cf_64c0, nothing as *const c_void);
            game.replace(0x1_41cf_7200, nothing as *const c_void);
            // What puts the shape into the scene.
            game.global::<*const c_void>(0x1_4609_bd40).write(nothing as *const c_void);
        }
    });
}

/// The controllers of a class below an object, in the order of their objects.
fn controllers<'a>(root: SceneObject<'a>, class: &str) -> Vec<SceneObject<'a>> {
    const FIRST: usize = 0x18;
    const NEXT: usize = 0x40;
    /// The next controller, if there is one.
    fn link(object: SceneObject<'_>, offset: usize) -> Option<SceneObject<'_>> {
        // SAFETY: both offsets are those of an address or 0.
        unsafe { (object.get::<usize>(offset) != 0).then(|| object.at(offset)) }
    }
    let of = |object| std::iter::successors(link(object, FIRST), |&controller| link(controller, NEXT));
    root.all().into_iter().flat_map(of).filter(|controller| controller.is(class)).collect()
}

/// Lets a controller of the game go on.
fn update(controller: SceneObject<'_>, now: f32) {
    // SAFETY: the signature of `NiTimeController::Update`.
    unsafe {
        controller.virtual_function::<unsafe extern "win64" fn(usize, *const f32)>(UPDATE)(
            controller.address(),
            &raw const now,
        );
    }
}

/// Starts a sequence of a manager from its beginning.
fn start(game: &Game, manager: SceneObject<'_>, sequence: usize) {
    const ACTIVE: u16 = 8;
    type Activate = unsafe extern "win64" fn(usize, i8, bool, f32, f32, usize, bool) -> bool;
    // SAFETY: the flags and the list of sequences of a manager, and the signature of `NiControllerSequence::Activate`.
    unsafe {
        manager.set(0x10, manager.get::<u16>(0x10) | ACTIVE);
        let sequence = manager.at(0x50).get::<usize>(sequence * 8);
        game.function::<Activate>(0x1_41c1_5670)(sequence, 0, true, 1.0, 0.0, 0, false);
    }
}

/// Lets a sequence of a mesh with lightning run in both for a few seconds, and says how often bolts got a new form and how
/// often they were only bent.
fn run(game: &Game, file: &[u8], mesh: &Nif, sequence: usize) -> Result<[usize; 2], String> {
    const NUMBERS: usize = 0xb0;
    const IS_SHOWN: usize = 0x1a0;
    const STEP: f32 = 0.035;
    let root = game.load_scene(file.to_vec(), is_needed);
    let theirs = controllers(root, "BSProceduralLightningController");
    let [manager] = controllers(root, "NiControllerManager")[..] else { return Err("no manager".to_owned()) };
    let of_block = |block: &Block| match block {
        Block::BSProceduralLightningController(lightning) => {
            lightning.controller.target.0.map(|target| (target, lightning.clone()))
        }
        _ => None,
    };
    let ours: HashMap<_, _> = mesh.blocks.iter().filter_map(of_block).collect();
    // By name, as the order of the blocks can be another one.
    let name = |block: usize| mesh.blocks[block].placed().map(|placed| placed.object.name.to_string().to_lowercase());
    let mut pairs = Vec::new();
    for &controller in &theirs {
        // SAFETY: a controller has its object here.
        let target = unsafe { controller.at(0x38) }.name().to_lowercase();
        let ours = ours.iter().find(|&(&block, _)| name(block).is_some_and(|name| name == target));
        let (&block, numbers) = ours.ok_or_else(|| format!("no lightning at {target}"))?;
        pairs.push((block, Lightning::new(numbers), controller));
    }
    if pairs.len() != ours.len() {
        return Err(format!("{} bolts instead of {}", ours.len(), pairs.len()));
    }
    let mut moving = Moving::new(mesh);
    moving.start(sequence, &Start { from_beginning: true, ..Start::default() });
    start(game, manager, sequence);
    let mut counts = [0; 2];
    for step in 1..80_u16 {
        let now = f32::from(step) * STEP;
        let changes = moving.update(now);
        update(manager, now);
        // Each bolt begins with new random numbers, as the order of bolts can be another one.
        for (block, lightning, theirs) in &mut pairs {
            changes.iter().filter(|change| change.block == *block).for_each(|change| lightning.change(&change.value));
            let uploads = UPLOADS.load(Ordering::Relaxed);
            seed_game(game, step.into());
            let happened = lightning.update(&mut Random::new(step.into()));
            update(*theirs, now);
            // SAFETY: the fields of the controller.
            let is_shown = unsafe { theirs.get::<bool>(IS_SHOWN) };
            if is_shown != lightning.bolt().is_some() {
                return Err(format!("at {now}: shown in the game: {is_shown}"));
            }
            if (UPLOADS.load(Ordering::Relaxed) != uploads) != (happened != Happened::Nothing) {
                return Err(format!("at {now}: {happened:?}, but not in the game"));
            }
            counts[0] += usize::from(happened == Happened::Struck);
            counts[1] += usize::from(happened == Happened::Bent);
            let Some(bolt) = lightning.bolt() else { continue };
            // SAFETY: the controller has a bolt now.
            let theirs = unsafe { Shape::original((theirs.address() + NUMBERS) as *const u8) };
            if !Shape::of(bolt).is_close(&theirs) {
                return Err(format!("at {now}: another form"));
            }
        }
        moving.events();
    }
    Ok(counts)
}

/// The number of `NiTimeController::Update` among the virtual functions.
const UPDATE: usize = 42;

#[test]
#[ignore = "needs the game's files"]
fn meshes_have_the_same_lightning() {
    const ARCHIVE: &str = "Fallout4 - Meshes.ba2";
    /// The names of classes are in this part of a file.
    const HEADER: usize = 4096;
    const CONTROLLER: &[u8] = b"BSProceduralLightningController";
    let mut game = game();
    let takes_all = env::var_os("F4_ALL_MESHES").is_some();
    let (mut meshes, mut counts, mut failures) = (0, [0; 2], Vec::new());
    for (path, archive) in archives().into_iter().filter(|(path, _)| path.ends_with(ARCHIVE)) {
        for entry in archive.entries() {
            let name = path_of(entry).to_ascii_lowercase();
            if !name.ends_with(".nif") || !(takes_all || name.starts_with("meshes\\effects\\")) {
                continue;
            }
            let file = archive.read(entry).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            if !file.windows(CONTROLLER.len()).take(HEADER).any(|window| window == CONTROLLER) {
                continue;
            }
            meshes += 1;
            prepare(&mut game, &file);
            let mesh = Nif::read(&file).unwrap_or_else(|error| panic!("{name}: {error}"));
            for sequence in 0..Moving::new(&mesh).sequences().len() {
                match run(&game, &file, &mesh, sequence) {
                    Ok(more) => (0..2).for_each(|kind| counts[kind] += more[kind]),
                    Err(error) => failures.push(format!("{name}, sequence {sequence}: {error}")),
                }
            }
        }
    }
    assert!(failures.is_empty(), "{} of {meshes}: {failures:#?}", failures.len());
    println!("{meshes} meshes, {counts:?}");
    assert!(meshes >= 10 && counts[0] > 100, "{meshes} meshes, {counts:?}");
}
