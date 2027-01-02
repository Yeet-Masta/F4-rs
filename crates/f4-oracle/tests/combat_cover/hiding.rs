//! Places behind cover: which there are, how good they are, where one hides and attacks, and who has them.

use std::sync::atomic::Ordering;

use f4_ai::combat::{
    cover::{CoverGround, CoverSearch, CoverSettings, Edge, Seeker, Side, height_in_steps},
    ways::{Areas, Covers, Spot},
};
use f4_core::random::Random;
use f4_navigation::{Location, PathBuilder, Walker};
use f4_oracle::game::game;

use crate::{
    case::{any_request, on_meshes},
    fighting::{MadeUp, SEARCH},
    ground::Ground,
    looking::any_dangers,
    room,
    seekers::{
        GameCandidate, GameEdge, GameSearch, GameStretch, any_seeker, is_same_but_for_triangle, is_same_edge,
        is_same_stretch, place_with_cover, threat_to,
    },
    taken::{Found, new_map},
    world::place_at,
};

/// `CombatNavmeshSearchNode`.
#[repr(C)]
struct GameSpot {
    mesh: usize,
    triangle: u16,
    _a: [u16; 3],
    position: [f32; 3],
    walked: f32,
    label: u16,
    stage: u8,
    flags: u8,
    _b: u32,
}

fn game_spot(ground: &Ground, place: Location) -> GameSpot {
    GameSpot {
        mesh: ground.address(place.at.mesh()),
        triangle: place.at.triangle(),
        _a: [0; 3],
        position: place.position.into(),
        walked: 0.0,
        label: 0,
        stage: 1,
        flags: 0,
        _b: 0,
    }
}

/// How much was compared.
#[derive(Debug, Default)]
pub struct Counts {
    triangles: usize,
    candidates: usize,
    at_end: usize,
    tried: usize,
    found: usize,
    released: usize,
    connected: usize,
    elsewhere: usize,
    kinds: [usize; 7],
}

/// What is around somebody in the tests.
pub fn around<'a>(
    ground: &'a Ground,
    walker: &'a Walker,
    place: Location,
    dangers: &'a crate::looking::Dangers,
    areas: &'a Areas,
    settings: &'a CoverSettings,
) -> CoverGround<'a> {
    let Ground { maps, meshes, world, settings: paths, .. } = ground;
    let info = maps.map.info(f4_forms::Link::new(meshes.id(place.at.mesh()))).unwrap();
    CoverGround {
        ground: PathBuilder { map: &maps.map, meshes, surroundings: world, settings: paths, walker },
        space: place_at(info.place.unwrap(), place.position),
        areas,
        only_in: None,
        danger: dangers,
        world: &MadeUp,
        settings,
    }
}

fn compare_candidates(ours: &CoverSearch<'_>, theirs: &[GameCandidate], known: usize, seeker: &Seeker) {
    let ours = ours.candidates();
    for (number, (ours, theirs)) in ours.iter().zip(theirs).enumerate().skip(known) {
        let is_same = is_same_edge(&ours.edge, &theirs.edge)
            && is_same_stretch(&ours.stretch, &theirs.stretch)
            && ours.offset.along().to_bits() == theirs.offset.to_bits();
        assert!(is_same, "{number}: {ours:#?} and not {theirs:#?} for {seeker:#?}");
    }
    assert_eq!(ours.len(), theirs.len(), "{:#?}\n{:#?}\n{seeker:#?}", ours.last(), theirs.last());
}

/// Somebody looks at one triangle after the other in both programs, and tries what they find.
pub fn look_around(ground: &Ground, found: &mut Found, counts: &mut Counts, random: &mut Random) {
    const HAS_COVER: usize = 0x1_4100_c2f0;
    const FIND: usize = 0x1_4100_c370;
    const TRY: usize = 0x1_4100_c530;
    let settings: CoverSettings = ground.game.settings(0);
    let Some(place) = place_with_cover(ground, random) else { return };
    SEARCH.store(random.below(u32::MAX), Ordering::Relaxed);
    let threat = threat_to(ground, place, random);
    let seeker = any_seeker(place.position, threat, &settings, random);
    let (request, mut walker) = any_request(ground, random);
    // Without a request, the game takes somebody who only walks.
    walker.moves = f4_navigation::Moves::WALK;
    let (dangers, areas) = (any_dangers(&request, random), Areas::default());
    let around = around(ground, &walker, place, &dangers, &areas, &settings);
    let game = &ground.game;
    let theirs = GameSearch::new(game, &seeker);
    let mut tried = Vec::new();
    let mut search = CoverSearch::new(seeker.clone(), around, &mut found.ours);
    for step in 0..12 {
        let near = if step == 0 { Some(place) } else { place_with_cover(ground, random) };
        let Some(place) = near else { break };
        let node = game_spot(ground, place);
        let spot = Spot { place, walked: 0.0, label: 0, stage: 1, is_preferred: false, is_done: false };
        let known = search.candidates().len();
        // SAFETY: the signatures are those of the original.
        let (has_cover, has_found) = unsafe {
            let ask = |function| {
                game.function::<unsafe extern "win64" fn(*const GameSpot, usize) -> bool>(function)(
                    &node,
                    theirs.address,
                )
            };
            (ask(HAS_COVER), ask(FIND))
        };
        assert_eq!(search.has_cover(&spot), has_cover);
        let places = search.places(&spot);
        let candidates = theirs.candidates();
        compare_candidates(&search, &candidates, known, &seeker);
        assert_eq!((has_found, places.len()), (!places.is_empty(), candidates.len() - known));
        for (number, place) in places.iter().enumerate() {
            assert_eq!(place.rank, theirs.rank(game, known + number));
        }
        counts.triangles += 1;
        counts.candidates += places.len();
        for (number, candidate) in candidates.iter().enumerate().skip(known).take(6) {
            counts.kinds[candidate.stretch.kind as usize] += 1;
            counts.tried += 1;
            let walked = random.unit() * 3000.0;
            theirs.set_walked(walked);
            let ours = search.candidates()[number];
            counts.at_end += usize::from(ours.offset.is_at_end());
            let ours = search.try_place(&ours, walked / seeker.speed);
            // SAFETY: as above.
            let theirs =
                unsafe {
                    game.function::<unsafe extern "win64" fn(*const GameEdge, *const GameStretch, f32, usize) -> usize>(
                        TRY,
                    )(&candidate.edge, &candidate.stretch, candidate.offset, theirs.address)
                };
            tried.push((ours, theirs));
        }
    }
    drop(search);
    for (ours, theirs) in tried {
        counts.found += usize::from(theirs != 0);
        found.add(ours, theirs);
    }
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn people_hide_in_the_same_places() {
    let mut counts = Counts::default();
    on_meshes(150, |case, random| {
        let ground = case.ground;
        new_map(&ground.game);
        let mut found = Found::default();
        for _ in 0..50 {
            look_around(ground, &mut found, &mut counts, random);
            found.check(&ground.game);
            for number in 0..found.places.len() {
                if random.below(3) == 0 {
                    found.release(&ground.game, number);
                    counts.released += 1;
                }
            }
            found.check(&ground.game);
            for _ in 0..3 {
                compare_connected(ground, &mut found, &mut counts, random);
            }
        }
    });
    println!("{counts:?}");
    let is_varied = counts.kinds[1..].iter().all(|&count| count > 20);
    assert!(is_varied && counts.found > 300 && counts.at_end > 300 && counts.released > 300, "{counts:?}");
}

/// A place in cover as the game keeps those that are connected.
type GameConnected = ([u16; 2], f32, f32, u8);

/// The places to which one gets from another one without leaving cover.
fn compare_connected(ground: &Ground, found: &mut Found, counts: &mut Counts, random: &mut Random) {
    const FIND: usize = 0x1_4100_ce70;
    /// The list has room for 16 in itself, and says so.
    const IS_INSIDE: u32 = 1 << 31;
    const COUNT: usize = 0x108;
    if found.places.is_empty() {
        return;
    }
    let settings: CoverSettings = ground.game.settings(0);
    let (from, theirs_from) = found.places[random.below(found.places.len() as u32) as usize];
    let hides_at = found.ours.place(from).unwrap().hides_at;
    let Some(place) = place_with_cover(ground, random) else { return };
    let threat =
        if random.below(4) == 0 { threat_to(ground, place, random) } else { found.ours.place(from).unwrap().threat };
    let seeker = any_seeker(hides_at, threat, &settings, random);
    let (request, walker) = any_request(ground, random);
    let (dangers, areas) = (any_dangers(&request, random), Areas::default());
    let around = around(ground, &walker, place, &dangers, &areas, &settings);
    let farthest = [200.0, 600.0, 3000.0][random.below(3) as usize];
    let ours = CoverSearch::new(seeker.clone(), around, &mut found.ours).connected(from, farthest);
    let search = GameSearch::new(&ground.game, &seeker);
    let mut list = room(0x120);
    let list = list.as_mut_ptr().cast::<u8>();
    // SAFETY: the signature is that of the original, which gets an empty list.
    let theirs: Vec<GameConnected> = unsafe {
        list.cast::<u32>().write(IS_INSIDE | 16);
        ground.game.function::<unsafe extern "win64" fn(usize, usize, f32, *mut u8) -> bool>(FIND)(
            theirs_from,
            search.address,
            farthest,
            list,
        );
        let is_inside = list.cast::<u32>().read() & IS_INSIDE != 0;
        let items = if is_inside { list.add(8).cast() } else { list.add(8).cast::<*const GameConnected>().read() };
        (0..list.add(COUNT).cast::<u32>().read() as usize).map(|number| items.add(number).read()).collect()
    };
    let has_piece = |edge: &Edge, GameEdge { triangle, edge: edge_number, .. }: &GameEdge| {
        if edge.triangle.is_none() {
            return (*triangle, *edge_number) == (u16::MAX, -1);
        }
        let mesh = ground.meshes.get(ground.meshes.key(edge.mesh).unwrap()).unwrap();
        // The game forgets one bit of the edge.
        (0..3).any(|number| {
            number & 2 == *edge_number as u16
                && mesh.cover_places.get(&(triangle << 2 | number)) == Some(&edge.pieces[0])
        })
    };
    let candidates = search.candidates();
    for (number, (ours, theirs)) in ours.iter().zip(&theirs).enumerate() {
        let candidate = candidates[number];
        let is_same = is_same_but_for_triangle(&ours.place.edge, &candidate.edge)
            && has_piece(&ours.place.edge, &candidate.edge)
            && is_same_stretch(&ours.place.stretch, &candidate.stretch)
            && ours.place.offset.along().to_bits() == candidate.offset.to_bits()
            && ours.distance.to_bits() == theirs.2.to_bits()
            && u8::from(ours.side == Side::Right) == theirs.3;
        assert!(is_same, "{number}: {ours:#?} and not {candidate:#?} {theirs:?}");
    }
    assert_eq!(ours.len(), theirs.len(), "{ours:#?} {theirs:?} {seeker:#?}");
    counts.connected += ours.len();
    counts.elsewhere +=
        ours.iter().filter(|other| other.place.edge.key() != found.ours.place(from).unwrap().edge.key()).count();
}

/// The steps in which the heights of cover count.
#[test]
#[ignore = "needs the game's executable"]
fn heights_are_rounded_the_same() {
    const ROUND: usize = 0x1_424f_9d90;
    let game = game();
    // SAFETY: the signature is that of the original.
    let theirs = unsafe { game.function::<unsafe extern "win64" fn(f32, bool, bool) -> u8>(ROUND) };
    let special = [-1.0, -0.0, f32::MAX, f32::MIN, f32::INFINITY, f32::NAN, 1.0e9, 247.9, 248.0, 255.9, 256.0, 1.0e6];
    for height in (0..4000).map(|step| step as f32 * 0.0725).chain(special) {
        for is_needed in [false, true] {
            // SAFETY: as above.
            let theirs = unsafe { theirs(height, is_needed, false) };
            assert_eq!(height_in_steps(height, is_needed), theirs, "{height} {is_needed}");
        }
    }
}
