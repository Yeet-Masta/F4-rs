use std::{ffi::c_void, sync::MutexGuard};

use f4_core::maths::Sphere;
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_scene::{
    facing::bound_of_all_turns,
    fade::{Build, Detail, DetailSettings, FadeSettings, Fading, Kind, Look, Opacity, Range},
};
use glam::Vec3;
use proptest::{prelude::*, test_runner::TestCaseError};

/// All kinds, in the order of the game's numbers.
const KINDS: [Kind; 11] = [
    Kind::Other,
    Kind::Object,
    Kind::Item,
    Kind::Actor,
    Kind::Tree,
    Kind::Land,
    Kind::Distant,
    Kind::BodyPart,
    Kind::Menu,
    Kind::Invisible,
    Kind::Sky,
];

// Flags of a `NiAVObject`.
const HAS_DETAILS: u64 = 1 << 12;
const IS_ALWAYS_THERE: u64 = 1 << 15;
const DEPENDS_ON_SIZE: u64 = 1 << 32;
const IS_THERE: u64 = 1 << 37;
const VANISHES: u64 = 1 << 38;
/// It does not look for lamps.
const HAS_NO_LAMPS: u64 = 1 << 51;

// Fields of a `BSFadeNode`.
const PLACE: usize = 0xa0;
const BOUND: usize = 0xb0;
const FLAGS: usize = 0x108;
const OPACITY: usize = 0x118;
const KIND: usize = 0x11c;
const CHANGE: usize = 0x11d;
const GROUPS: usize = 0x11e;
const PART: usize = 0x13c;
const RANGE: usize = 0x198;
const SOLIDITY: usize = 0x1a0;
const DECAL_SOLIDITY: usize = 0x1a4;
const RADIUS: usize = 0x1a8;
const MATERIAL_DISTANCE: usize = 0x1b8;

// Globals.
const SECONDS: usize = 0x1_4672_1b9c;
const FRAME: usize = 0x1_438c_4e6c;
const IS_IN_ROOM: usize = 0x1_4672_1bc4;

/// The game with both groups of settings.
fn prepared(seed: u32) -> (MutexGuard<'static, Game>, FadeSettings, DetailSettings) {
    let game = game();
    let (mut fading, details) = (game.settings::<FadeSettings>(seed), game.settings::<DetailSettings>(seed));
    // A limit for what is from 0 to 1 has to be there too.
    for limit in [&mut fading.appears_above, &mut fading.stays_above] {
        *limit = limit.clamp(0.0, 1.0);
    }
    let objects = fading.objects;
    let factors =
        [objects, objects, fading.items, fading.actors, objects, objects, 0.0, -1.0, objects, 0.0, fading.sky];
    // SAFETY: what the constructor of `TES` does with the settings, and the signature of `BSFadeNode::SetupSettings`.
    unsafe {
        game.global::<[f32; 11]>(0x1_438c_4e18).write(factors);
        let numbers = [fading.appear_seconds, fading.vanish_seconds, fading.appears_above, fading.stays_above];
        game.global::<[f32; 4]>(0x1_438c_4e48).write(numbers);
        game.global::<f32>(0x1_438c_4e64).write(fading.distance);
        game.global::<f32>(0x1_4672_1a04).write(fading.opacity_seconds);
        // No distance that counts for all.
        game.global::<f32>(0x1_4672_1974).write(-1.0);
        game.function::<unsafe extern "win64" fn()>(0x1_427d_2240)();
    }
    (game, fading, details)
}

/// A `BSFadeNode` as the game makes it.
fn node(game: &Game, kind: Kind, range: Range, flags: u64, build: Option<Build>) -> Box<Memory> {
    let node = Memory::new();
    // SAFETY: the signature of its constructor, for memory that is large enough.
    unsafe { game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_427d_04c0)(&raw const *node) };
    let mut node = node;
    let is_tree = matches!(build, Some(Build::Tree { .. }));
    let set = node.get::<u64>(FLAGS) | HAS_NO_LAMPS | flags | if build.is_some() { HAS_DETAILS } else { 0 };
    node.set(FLAGS, if is_tree { set & !DEPENDS_ON_SIZE } else { set | DEPENDS_ON_SIZE });
    node.set(KIND, KINDS.iter().position(|&other| other == kind).expect("all are there") as u8);
    node.set(RANGE, [range.near, range.far]);
    if is_tree {
        // A tree says by its functions that it is one.
        node.set(0, TREE);
    }
    node
}

/// The functions of a `BSTreeNode`.
const TREE: usize = 0x1_4308_65c8;

/// Where the game has the numbers of a camera.
fn camera(look: &Look) -> Box<Memory> {
    let mut camera = Memory::new();
    camera.set(PLACE, look.position);
    camera.set(0x194, look.factor);
    camera
}

/// All that fading changes, but for the details.
fn check(ours: &Fading, theirs: &Memory, has_decals: bool) -> Result<(), TestCaseError> {
    let decals = |solidity: f32| if has_decals { solidity } else { 0.0 };
    prop_assert_eq!(
        (ours.solidity(), decals(ours.decal_solidity()), ours.material_distance()),
        (theirs.get(SOLIDITY), decals(theirs.get(DECAL_SOLIDITY)), theirs.get(MATERIAL_DISTANCE))
    );
    let part = match theirs.get::<u8>(CHANGE) {
        2 => None,
        _ => Some(theirs.get::<f32>(PART)),
    };
    prop_assert_eq!((ours.detail.groups(), ours.detail.next_group()), (theirs.get(GROUPS), part));
    Ok(())
}

/// A frame: where the thing is, how solid it has to be, whether it vanishes, how long the frame took, and how many frames
/// have passed without a look.
type Frame = (f32, Opacity, bool, f32, u32);

fn frame() -> impl Strategy<Value = Frame> {
    let opacity = prop_oneof![
        6 => Just(Opacity::Slowly(1.0)),
        2 => (0.0_f32..1.0).prop_map(Opacity::Slowly),
        // The game adds 2 to say so, which takes some of the last bits.
        1 => (0.0_f32..1.0).prop_map(|opacity| Opacity::Now(opacity + 2.0 - 2.0)),
    ];
    let passed = prop_oneof![8 => Just(1_u32), 1 => 2_u32..50];
    // No time in no time is not a number in the game.
    (0.0_f32..12_000.0, opacity, prop::bool::weighted(0.1), 0.001_953_125_f32..0.25, passed)
}

fn build() -> impl Strategy<Value = Option<Build>> {
    prop_oneof![Just(None), any::<bool>().prop_map(|is_in_room| Some(Build::Thing { is_in_room })),]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn things_fade_the_same(
        kind in prop::sample::select(&KINDS[..]), (near, more) in (0.0_f32..2000.0, 1.0_f32..3000.0),
        always in prop::bool::weighted(0.1),
        radius in prop_oneof![1.0_f32..600.0, 600.0_f32..3000.0], build in build(), factor in 0.25_f32..2.0,
        stretches in prop::collection::vec((frame(), 1_usize..12), 1..12), seed in 0_u32..30, draws: bool, is_mirrored: bool,
    ) {
        // What draws leaves out decals, and ours waits for these before it leaves something alone that is always there.
        let always = always && !draws;
        let (game, settings, details) = prepared(seed);
        let range = Range { near, far: near + more };
        let mut theirs = node(&game, kind, range, if always { IS_ALWAYS_THERE } else { 0 }, build);
        let mut ours = Fading::new(kind, range);
        ours.always = always;
        let mut look = Look { position: Vec3::ZERO, factor, frame: 100, seconds: 0.0 };
        let is_in_room = matches!(build, Some(Build::Thing { is_in_room: true } | Build::Tree { is_in_room: true }));
        // SAFETY: the types of both globals.
        unsafe {
            game.global::<bool>(IS_IN_ROOM).write(is_in_room);
            game.global::<u32>(FRAME).write(look.frame);
        }
        let start = Vec3::Y * stretches[0].0.0;
        theirs.set(PLACE, start);
        theirs.set(BOUND, start.extend(radius));
        if !always {
            // Without one, the game would look for what is in it.
            theirs.set(RADIUS, radius);
        }
        // SAFETY: the signature of `BSFadeNode::CheckFadeRadius`.
        let is_there = unsafe {
            let enter: unsafe extern "win64" fn(*const Memory, *const Memory) -> bool = game.function(0x1_427d_1d50);
            enter(&raw const *theirs, &raw const *camera(&look))
        };
        prop_assert_eq!(ours.enter(start, radius, &look, &settings), is_there);
        check(&ours, &theirs, true)?;
        for (distance, opacity, vanishes, seconds, passed) in
            stretches.into_iter().flat_map(|(frame, count)| std::iter::repeat_n(frame, count))
        {
            look.frame += passed;
            look.seconds = seconds;
            ours.vanishes = vanishes;
            let bound = Sphere { center: Vec3::Y * distance, radius };
            theirs.set(BOUND, bound.center.extend(radius));
            let flags = theirs.get::<u64>(FLAGS) & !VANISHES;
            theirs.set(FLAGS, if vanishes { flags | VANISHES } else { flags });
            theirs.set(OPACITY, match opacity {
                Opacity::Slowly(opacity) => opacity,
                Opacity::Now(opacity) => opacity + 2.0,
            });
            // SAFETY: the types of the globals.
            unsafe {
                game.global::<u32>(FRAME).write(look.frame);
                game.global::<f32>(SECONDS).write(seconds);
            }
            if is_mirrored {
                // SAFETY: the signature of `BSFadeNode::OnVisibleFadeInOnly`.
                unsafe { game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_427d_1310)(&raw const *theirs) };
                ours.show_if_forgotten(look.frame);
            }
            ours.update(&bound, opacity, build, &look, &settings, &details);
            if draws { draw(&game, &theirs, &look) } else { look_at(&game, &theirs, &look) }
            check(&ours, &theirs, !draws)?;
            prop_assert_eq!(ours.is_visible() || always, always || theirs.get::<f32>(SOLIDITY) > 0.0);
            // SAFETY: the signature of `BSFadeNode::IsFullyVisible`.
            let is_solid = unsafe {
                game.function::<unsafe extern "win64" fn(*const Memory) -> bool>(0x1_406c_9360)(&raw const *theirs)
            };
            prop_assert_eq!(ours.is_solid(), is_solid);
        }
        prop_assert!(theirs.get::<u64>(FLAGS) & IS_THERE != 0 || ours.solidity() < 1.0);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn things_are_found_again_the_same(
        kind in prop::sample::select(&KINDS[..]), passed in 0_u32..40, is_seen: bool, distance in 0.0_f32..60_000.0,
        weight in 0.0_f32..2.0, factor in 0.25_f32..2.0, far in 1.0_f32..10_000.0, always: bool,
    ) {
        // Nobody asks this for what has no factor.
        prop_assume!(!matches!(kind, Kind::Distant | Kind::Invisible));
        const LAST_FRAME: usize = 0x1b0;
        let (game, settings, _) = prepared(0);
        let range = Range { near: 0.0, far };
        let mut theirs = node(&game, kind, range, if always { IS_ALWAYS_THERE } else { 0 }, None);
        let mut ours = Fading::new(kind, range);
        ours.always = always;
        let look = Look { position: Vec3::ZERO, factor, frame: 100, seconds: 0.0 };
        theirs.set(PLACE, Vec3::X * distance);
        // SAFETY: the signatures of `OnVisibleFrameOnly`, `OnVisibleFadeInOnly` and `ShouldUpdate`, and the type of the
        // global.
        unsafe {
            game.global::<u32>(FRAME).write(look.frame);
            if is_seen {
                game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_427d_12f0)(&raw const *theirs);
                ours.note_seen(look.frame);
            }
            prop_assert_eq!(theirs.get::<u32>(LAST_FRAME), if is_seen { look.frame } else { 0 });
            game.global::<u32>(FRAME).write(look.frame + passed);
            game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_427d_1310)(&raw const *theirs);
            ours.show_if_forgotten(look.frame + passed);
            check(&ours, &theirs, true)?;
            let is_in_range: unsafe extern "win64" fn(*const Memory, *const Memory, f32) -> bool = game.function(0x1_427d_1c20);
            prop_assert_eq!(
                ours.is_in_range(Vec3::X * distance, weight, &look, &settings),
                is_in_range(&raw const *theirs, &raw const *camera(&look), weight)
            );
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn what_turns_has_the_same_sphere(
        place in prop::array::uniform3(-500.0_f32..500.0), middle in prop::array::uniform3(-500.0_f32..500.0),
        radius in 0.0_f32..500.0,
    ) {
        const CHILDREN: usize = 0x134;
        let (place, bound) = (Vec3::from(place), Sphere { center: middle.into(), radius });
        let mut theirs = Memory::new();
        theirs.set(PLACE, place);
        theirs.set(BOUND, bound.center.extend(radius));
        theirs.set(CHILDREN, 1_u16);
        // SAFETY: the signature of `NiBillboardNode::UpdateWorldBound`, for a node with one child.
        unsafe { game().function::<unsafe extern "win64" fn(*const Memory)>(0x1_41bb_7ba0)(&raw const *theirs) };
        let ours = bound_of_all_turns(place, bound);
        prop_assert!((ours.radius - theirs.get::<f32>(BOUND + 0xc)).abs() <= 1e-3, "{ours:?}");
        prop_assert_eq!(ours.center, theirs.get::<Vec3>(BOUND));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn distances_for_details_are_the_same(radius in 0.5_f32..4000.0, is_in_room: bool, is_tree: bool, seed in 0_u32..100) {
        let (game, _, details) = prepared(seed);
        let build = if is_tree { Build::Tree { is_in_room } } else { Build::Thing { is_in_room } };
        let mut theirs = node(&game, Kind::Tree, Range { near: 0.0, far: 1.0 }, 0, Some(build));
        theirs.set(BOUND + 0xc, radius);
        let mut distances = [0.0_f32; 2];
        // SAFETY: the type of the global, and the signature of `BSFadeNode::GetMeshLODFadeDistances`.
        unsafe {
            game.global::<bool>(IS_IN_ROOM).write(is_in_room);
            let [first, second] = &mut distances;
            let get: unsafe extern "win64" fn(*const Memory, *mut f32, *mut f32) = game.function(0x1_427d_1870);
            get(&raw const *theirs, first, second);
        }
        // Settings that make no sense give no number in both.
        let ours = details.distances(build, radius);
        let is_same = ours.iter().zip(&distances).all(|(a, b)| a == b || (a.is_nan() && b.is_nan()));
        prop_assert!(is_same, "{ours:?} and {distances:?}");
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn ranges_are_the_same(
        kind in prop::sample::select(&KINDS[..]), radius in 0.125_f32..4000.0, cells in 1_u8..12, all: bool, seed in 0_u32..100,
    ) {
        let (game, settings, _) = prepared(seed);
        let cells = f32::from(cells);
        let mut theirs = node(&game, kind, Range { near: 0.0, far: 0.0 }, 0, None);
        theirs.set(BOUND + 0xc, radius);
        // SAFETY: the signature of `ConfigureFadeNodeRange`.
        unsafe {
            let configure: unsafe extern "win64" fn(*const Memory, f32, bool) = game.function(0x1_401c_fac0);
            configure(&raw const *theirs, cells, all);
        }
        let ours = match kind {
            Kind::Sky => Range::for_size(kind, radius, cells, &settings),
            _ if all => Range::for_all_loaded(radius, cells, &settings),
            _ => Range::for_size(kind, radius, cells, &settings),
        };
        prop_assert_eq!([ours.near, ours.far], theirs.get::<[f32; 2]>(RANGE));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn groups_have_the_same_triangles(sizes in prop::array::uniform3(0_u32..5000), groups in 1_u8..4) {
        const SIZES: usize = 0x170;
        /// Asks for a single group, and not for all up to it.
        const SINGLE: u32 = 0x80;
        let game = game();
        let mut shape = Memory::new();
        shape.set(SIZES, sizes);
        // SAFETY: the signatures of `GetNumPrimitivesAtLodMode` and `GetStartIndex`.
        let (count, start) = unsafe {
            (
                game.function::<unsafe extern "win64" fn(*const Memory, u32) -> u32>(0x1_428b_d270),
                game.function::<unsafe extern "win64" fn(*const Memory, u32) -> u32>(0x1_428b_d160),
            )
        };
        let all = |groups| Detail::with_groups(groups).triangles(sizes).solid;
        // SAFETY: as above, for a shape with three groups.
        unsafe {
            prop_assert_eq!(all(groups), 0..count(&raw const *shape, groups.into()));
            prop_assert_eq!(start(&raw const *shape, groups.into()), 0);
            let group = u32::from(groups) - 1;
            let before = all(groups - 1).end;
            prop_assert_eq!(before * 3, start(&raw const *shape, group | SINGLE));
            prop_assert_eq!(all(groups).end - before, count(&raw const *shape, group | SINGLE));
        }
    }
}

/// Lets the game look at something, as it does once in each frame.
fn look_at(game: &Game, node: &Memory, look: &Look) {
    // SAFETY: the signature of `BSFadeNode::OnVisible` for a camera.
    unsafe {
        let look_at: unsafe extern "win64" fn(*const Memory, *const Memory, bool) = game.function(0x1_427d_1000);
        look_at(node, &raw const *camera(look), false);
    }
}

/// Lets the game draw something that has nothing in it.
fn draw(game: &Game, node: &Memory, look: &Look) {
    const FOLLOWS_CAMERA: usize = 0x11c;
    let camera = camera(look);
    let functions = [nothing as *const c_void; 128];
    let [mut culler, mut list] = [(); 2].map(|()| Memory::new());
    list.set(0, functions.as_ptr());
    culler.set(0, functions.as_ptr());
    culler.set(0x18, camera.address());
    culler.set(FOLLOWS_CAMERA, true);
    culler.set(0x190, list.address());
    // SAFETY: the signature of `BSFadeNode::OnVisible` for what draws.
    unsafe {
        let draw: unsafe extern "win64" fn(*const Memory, *const Memory) = game.function(0x1_427d_0ba0);
        draw(node, &raw const *culler);
    }
}
