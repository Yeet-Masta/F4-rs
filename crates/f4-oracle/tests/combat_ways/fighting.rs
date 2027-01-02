//! Searches for a place to fight from: one to shoot from, and cover. What the game would ask the world, weapons and other
//! actors for is made up here, and the same for both programs.

use std::{
    ffi::c_void,
    sync::{
        LazyLock, Mutex, PoisonError,
        atomic::{AtomicU32, AtomicUsize, Ordering},
    },
};

use f4_ai::combat::{
    questions::ground::RoomSettings,
    ways::{Aim, Covered, Covers, FightingPlaceSettings, Range, Shoot, Shooter, Spot, TakeCover, Usual},
};
use f4_core::random::Random;
use f4_forms::{Link, form::FormId};
use f4_navigation::{Location, Moves};
use f4_oracle::{game::Game, records::GameForm};
use glam::Vec3;

use crate::{
    ground::Ground,
    looking::{any_dangers, compare_kind, compare_one},
    room,
    world::{GameSpot, Maps},
};

/// A different number for each search, so that not all of them get the same answers.
static SEARCH: AtomicU32 = AtomicU32::new(0);

/// Where the eyes of the shooter are, as seen from their feet.
static EYES: Mutex<Vec3> = Mutex::new(Vec3::ZERO);

/// What [`find_room`] needs: where somebody in the game has enough room.
struct Room<'a> {
    ground: &'a Ground,
    shooter: Shooter<'a>,
}

/// The address of a [`Room`] while there is one.
static ROOM: AtomicUsize = AtomicUsize::new(0);

/// Stands in for `CombatUtilities::FindValidNavmeshLocation`. `combat_threats` holds the port of that against the game, but
/// not to the last bit, and here everything else is.
unsafe extern "win64" fn find_room(from: *const GameSpot, radius: f32, moves: u8, to: *mut GameSpot) -> bool {
    // SAFETY: the game gives two places, and only asks while the test has a room.
    let (spot, Room { ground, shooter }) =
        unsafe { (*from, &*std::ptr::with_exposed_provenance::<Room<'_>>(ROOM.load(Ordering::Relaxed))) };
    let mesh = Link::new(FormId(Maps::id(spot.mesh)));
    let at = ground.meshes.key(mesh).and_then(|mesh| ground.meshes.triangle_at(mesh, spot.triangle)).unwrap();
    let place = Location { at, position: spot.position.into() };
    let found = shooter.room.find(shooter, place, radius, Moves::from_bits_retain(moves));
    if let Some(found) = found {
        // SAFETY: as above. Nobody asks on which triangle it is.
        unsafe { (*to).position = found.position.into() };
    }
    found.is_some()
}

/// The questions that get made-up answers.
#[derive(Clone, Copy, Debug)]
enum Question {
    IsFree = 1,
    Reaches,
    Sees,
    HasCover,
    Places,
    Rank,
    IsGood,
}

/// A number below `end` that only depends on the search, the question and a place, to the last bit.
fn made_up(question: Question, place: Vec3, end: u32) -> u32 {
    let mix = |sum: u32, word: u32| (sum ^ word).wrapping_mul(0x0100_0193).rotate_left(13);
    let words = [SEARCH.load(Ordering::Relaxed), question as u32];
    let sum = words.into_iter().chain(place.to_array().map(f32::to_bits)).fold(0x811c_9dc5, mix);
    Random::new(sum).below(end)
}

#[derive(Clone, Copy, Debug)]
struct MadeUp;

impl Aim for MadeUp {
    fn is_free(&self, place: Vec3) -> bool {
        made_up(Question::IsFree, place, 3) != 0
    }

    fn reaches(&self, place: Vec3) -> bool {
        made_up(Question::Reaches, place, 3) != 0
    }

    fn sees(&self, eyes: Vec3) -> bool {
        made_up(Question::Sees, eyes, 3) == 0
    }
}

impl Covers for MadeUp {
    fn has_cover(&self, spot: &Spot) -> bool {
        made_up(Question::HasCover, spot.place.position, 4) == 0
    }

    fn places(&mut self, spot: &Spot) -> Vec<Covered> {
        covered(spot.place.position)
    }

    fn is_good(&mut self, number: usize, spot: &Spot) -> bool {
        made_up(Question::IsGood, spot.place.position + Vec3::splat(number as f32), 4) == 0
    }
}

fn covered(middle: Vec3) -> Vec<Covered> {
    let place = |number| {
        let offset = Vec3::new(number as f32 * 9.0 - 10.0, 7.0, 1.0);
        Covered { place: middle + offset, rank: made_up(Question::Rank, middle + offset, 7) }
    };
    (0..made_up(Question::Places, middle, 4)).map(place).collect()
}

/// The place that an argument points to.
unsafe fn at(place: *const [f32; 3]) -> Vec3 {
    // SAFETY: the game gives a place.
    unsafe { *place }.into()
}

/// Stands in for `CombatPathingGoalPolicyFindAttackLocation::Setup`, which asks the shooter for their eyes.
unsafe extern "win64" fn set_up(policy: *mut u8, search: usize) {
    /// Where a search has its request, and that its goal.
    const REQUEST: usize = 0x170;
    const GOAL: usize = 0x58;
    /// The place of the target in a policy, and that of the eyes.
    const TARGET: usize = 0x18;
    const EYES_AT: usize = 0x50;
    let eyes = *EYES.lock().unwrap_or_else(PoisonError::into_inner);
    // SAFETY: the game gives objects of these classes.
    unsafe {
        let request = GameForm { address: GameForm { address: search }.get(REQUEST) };
        policy.cast::<usize>().write(search);
        policy.add(TARGET).cast::<[f32; 3]>().write(request.get(GOAL));
        policy.add(EYES_AT).cast::<[f32; 3]>().write(eyes.into());
    }
}

/// Stands in for `CombatPositionMap::CheckLOF`.
unsafe extern "win64" fn is_free(_: usize, _: usize, place: *const [f32; 3]) -> bool {
    // SAFETY: the game gives a place.
    MadeUp.is_free(unsafe { at(place) })
}

/// Stands in for `CombatAimController::CheckLocation`.
unsafe extern "win64" fn reaches(_: usize, _: usize, place: *const [f32; 3]) -> bool {
    // SAFETY: as above.
    MadeUp.reaches(unsafe { at(place) })
}

/// Stands in for the function of an aim controller that gives the place to look at.
extern "win64" fn target_of(_: usize) -> usize {
    0
}

/// Stands in for `CombatUtilities::CalculateExactLOS`.
unsafe extern "win64" fn sees(_: usize, _: usize, eyes: *const [f32; 3], _: usize, _: i32) -> bool {
    // SAFETY: as above.
    MadeUp.sees(unsafe { at(eyes) })
}

/// Where a search for cover has its edges, its places at these, and their number.
const EDGES: usize = 0x88;
const PLACES: usize = 0xb8;
const COUNT: usize = 0xc8;
/// How large an edge is, and where it has its start.
const EDGE: usize = 0x58;
const START: usize = 0x18;
/// As many places as their labels can number.
const MOST: usize = 1 << 16;

/// Where the node of a search has its place and its label.
unsafe fn spot_of(node: usize) -> (Vec3, u16) {
    let node = GameForm { address: node };
    // SAFETY: the game gives a node.
    unsafe { (node.get::<[f32; 3]>(0x10).into(), node.get(0x24)) }
}

/// Stands in for `CombatCoverUtilities::CheckCover`.
unsafe extern "win64" fn has_cover(node: usize, _: usize) -> bool {
    // SAFETY: the game gives a node.
    made_up(Question::HasCover, unsafe { spot_of(node) }.0, 4) == 0
}

/// Stands in for `CombatCoverUtilities::CheckCoverEdges`, which adds places to the search for cover.
unsafe extern "win64" fn find_places(node: usize, search: *mut u8) -> bool {
    // SAFETY: the game gives a node, and the search of this test has room for the places.
    unsafe {
        for Covered { place, .. } in covered(spot_of(node).0) {
            let count = search.add(COUNT).cast::<u32>();
            let number = count.read() as usize;
            assert!(number < MOST);
            let edge = search.add(EDGES).cast::<*mut u8>().read().add(number * EDGE);
            edge.add(START).cast::<[f32; 3]>().write(place.into());
            search.add(PLACES).cast::<*mut [u16; 4]>().read().add(number).write([number as u16, 0, 0, 0]);
            count.write(number as u32 + 1);
        }
    }
    true
}

/// Stands in for `CombatCoverSearch::CalculateCoverRank`.
unsafe extern "win64" fn rank(search: usize, place: *const u16) -> u32 {
    // SAFETY: the game gives the search of this test, and one of the places there.
    let start = unsafe {
        let edges = GameForm { address: search }.get::<usize>(EDGES);
        GameForm { address: edges + usize::from(*place) * EDGE }.get::<[f32; 3]>(START)
    };
    made_up(Question::Rank, start.into(), 7)
}

/// Stands in for `CombatCoverUtilities::CheckCoverLocation`.
unsafe extern "win64" fn is_good(node: usize, _: usize) -> bool {
    // SAFETY: the game gives a node.
    let (place, number) = unsafe { spot_of(node) };
    made_up(Question::IsGood, place + Vec3::splat(f32::from(number)), 4) == 0
}

/// Lets the game ask here.
pub unsafe fn prepare(game: &mut Game) {
    // SAFETY: the signatures are those of the original.
    unsafe {
        game.replace(0x1_4110_8260, set_up as *const c_void);
        game.replace(0x1_410b_32f0, find_room as *const c_void);
        game.replace(0x1_408b_fe00, is_free as *const c_void);
        game.replace(0x1_410b_1af0, sees as *const c_void);
        game.replace(0x1_4100_c2f0, has_cover as *const c_void);
        game.replace(0x1_4100_c370, find_places as *const c_void);
        game.replace(0x1_4100_b060, rank as *const c_void);
        game.replace(0x1_4100_c490, is_good as *const c_void);
    }
}

/// The two words of an address.
fn address(offset: usize, address: usize) -> [(usize, u32); 2] {
    [(offset, address as u32), (offset + 4, (address >> 32) as u32)]
}

/// Objects count those that use them at 8. With so many, the game never frees one.
const MANY_USERS: u32 = 1 << 20;

/// An object in the place of a `CombatAimController`, whose functions only know this module.
fn aim_controller(aims_at: Vec3) -> usize {
    const AIMS_AT: usize = 0x18;
    const CHECK_LOCATION: usize = 7;
    const TARGET: usize = 12;
    let mut functions = [0_usize; 32];
    functions[CHECK_LOCATION] = reaches as *const () as usize;
    functions[TARGET] = target_of as *const () as usize;
    let controller = Box::leak(room(0x200)).as_mut_ptr().cast::<u8>();
    // SAFETY: there is room for all of this.
    unsafe {
        controller.cast::<usize>().write(Box::leak(Box::new(functions)).as_ptr().expose_provenance());
        controller.add(8).cast::<u32>().write(MANY_USERS);
        controller.add(AIMS_AT).cast::<[f32; 3]>().write(aims_at.into());
    }
    controller.expose_provenance()
}

/// An object in the place of a `CombatCoverSearch`, without any places yet.
fn cover_search(range: &Range) -> usize {
    /// Room for edges and places, which one search uses after the other.
    static LISTS: LazyLock<[usize; 2]> =
        LazyLock::new(|| [EDGE, 8].map(|size| Box::leak(room(size * MOST)).as_ptr().expose_provenance()));
    const LEAST: usize = 0x18;
    const THREAT: usize = 0x4c;
    let search = Box::leak(room(0x200)).as_mut_ptr().cast::<u8>();
    // SAFETY: there is room for all of this.
    unsafe {
        search.add(8).cast::<u32>().write(MANY_USERS);
        search.add(LEAST).cast::<[f32; 2]>().write([range.least, range.most]);
        search.add(THREAT).cast::<[f32; 3]>().write(range.target.into());
        search.add(EDGES).cast::<usize>().write(LISTS[0]);
        search.add(PLACES).cast::<usize>().write(LISTS[1]);
    }
    search.expose_provenance()
}

fn any_range(target: Vec3, random: &mut Random) -> Range {
    let least = [0.0, 100.0, 400.0][random.below(3) as usize];
    Range { target, least, most: least + [200.0, 600.0, 2000.0][random.below(3) as usize] }
}

fn any_offset(random: &mut Random, far: f32) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| random.signed_unit() * far))
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn who_wants_to_shoot_goes_the_same_way() {
    const AIM: usize = 0x28;
    const RANGE: usize = 0x30;
    const POSSIBLE_RANGE: usize = 0x38;
    compare_kind(|case, counts, request, walker, random| {
        SEARCH.store(random.below(u32::MAX), Ordering::Relaxed);
        let settings: FightingPlaceSettings = case.ground.game.settings(0);
        let room: RoomSettings = case.ground.game.settings(0);
        let dangers = any_dangers(request, random);
        let target = request.path.goal.position;
        let (range, possible_range) = (any_range(target, random), any_range(target, random));
        let aims_at = if random.below(2) == 0 { target } else { target + any_offset(random, 100.0) };
        let eyes = Vec3::new(0.0, 10.0, 100.0) + any_offset(random, 10.0);
        *EYES.lock().unwrap_or_else(PoisonError::into_inner) = eyes;
        let ground = case.finder(walker).ground;
        let shooter = Shooter {
            range,
            possible_range,
            aims_at,
            aim: &MadeUp,
            danger: &dangers,
            ground,
            start: request.path.start.position,
            space: request.path.start.place,
            // Without a path to follow, the game counts with a speed of 1.
            speed: 1.0,
            eyes,
            settings: &settings,
            room: &room,
        };
        let here = Room { ground: case.ground, shooter };
        ROOM.store((&raw const here).expose_provenance(), Ordering::Relaxed);
        let mut shoot = Shoot::new(shooter);
        let words: Vec<_> = (address(AIM, aim_controller(aims_at)).into_iter())
            .chain(
                [(RANGE, range), (POSSIBLE_RANGE, possible_range)]
                    .into_iter()
                    .flat_map(|(offset, range)| [(offset, range.least.to_bits()), (offset + 4, range.most.to_bits())]),
            )
            .collect();
        compare_one(case, counts, request, walker, &mut shoot, &Usual, 0x1_4111_1390, &words);
    });
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn who_takes_cover_goes_the_same_way() {
    const SEARCH_FOR_COVER: usize = 8;
    compare_kind(|case, counts, request, walker, random| {
        SEARCH.store(random.below(u32::MAX), Ordering::Relaxed);
        let settings: FightingPlaceSettings = case.ground.game.settings(0);
        let range = any_range(request.path.goal.position, random);
        let mut made_up = MadeUp;
        let mut cover = TakeCover::new(range, &mut made_up, &settings);
        let words = address(SEARCH_FOR_COVER, cover_search(&range));
        compare_one(case, counts, request, walker, &mut cover, &Usual, 0x1_4101_cf70, &words);
    });
}
