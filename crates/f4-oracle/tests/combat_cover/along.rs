//! Ways from cover to cover, along paths that both programs have found before.

use std::sync::atomic::Ordering;

use f4_ai::combat::{
    cover::{CoverSearch, CoverSettings, Seeker, Wishes},
    formulas::Range,
    ways::{AlongPath, Areas, CoveredWaySettings, FightingPlaceSettings, Request, Way},
};
use f4_core::random::Random;
use f4_navigation::{Location, Start, Walker};

use crate::{
    case::{Case, Counts, any_offset, any_request, on_meshes},
    edges::is_broken,
    fighter::{GameWay, build, fill},
    fighting::SEARCH,
    hiding::around,
    looking::any_dangers,
    room,
    seekers::{GameSearch, any_seeker, place_with_cover, threat_to},
    taken::{Found, new_map},
    ways::GameResult,
    world::place_at,
};

/// Finds a path in both programs.
fn any_path(case: &Case<'_>, request: &Request, walker: &Walker) -> (Way, GameWay) {
    const CREATE: usize = 0x1_411f_2320;
    let game = &case.ground.game;
    let memory = Box::leak(room(0x168)).as_mut_ptr().cast::<u8>();
    // SAFETY: the signature is that of the constructor of `CombatPathingRequestStandard`, which is this large.
    let theirs = unsafe {
        game.function::<unsafe extern "win64" fn(*mut u8)>(CREATE)(memory);
        fill(game, memory, request, walker);
        build(case.ground, memory)
    };
    (case.finder(walker).go_to(request), theirs)
}

/// What somebody wants who goes along a path.
#[derive(Clone, Copy, Debug)]
struct Wanted {
    advance: f32,
    stop: f32,
    heading: Option<f32>,
    skipped: u32,
}

/// Lets the game look for cover along a path.
fn game_way(
    case: &Case<'_>,
    (search, result): (&GameSearch, &GameResult),
    (request, walker): (&Request, &Walker),
    path: &GameWay,
    wanted: Wanted,
) -> (GameWay, u32) {
    const CREATE: usize = 0x1_408b_7580;
    /// Where a request has the search for cover, the path, and what the fighter wants.
    const SEARCH_FOR_COVER: usize = 0x168;
    const PATH: usize = 0x170;
    const WANTED: usize = 0x178;
    const SKIPPED: usize = 0x184;
    const NEXT: usize = 0x188;
    /// Where the search has the request and its result.
    const REQUEST: usize = 0x138;
    const RESULT: usize = 0x130;
    let game = &case.ground.game;
    // SAFETY: the signature is that of `BSTDerivedCreator::Create`, which does not look at itself. The places are those of
    // `CombatPathingRequestCovered`.
    unsafe {
        let place = game.function::<unsafe extern "win64" fn(usize) -> *mut u8>(CREATE)(0);
        fill(game, place, request, walker);
        let Wanted { advance, stop, heading, skipped } = wanted;
        place.add(SEARCH_FOR_COVER).cast::<usize>().write(search.address);
        place.add(PATH).cast::<usize>().write(path.address);
        place.add(WANTED).cast::<[f32; 3]>().write([advance, stop, heading.unwrap_or(f32::MAX)]);
        place.add(SKIPPED).cast::<u32>().write(skipped);
        let search = std::ptr::with_exposed_provenance_mut::<u8>(search.address);
        search.add(REQUEST).cast::<usize>().write(place.expose_provenance());
        search.add(RESULT).cast::<usize>().write(result.0);
        let way = build(case.ground, place);
        (way, place.add(NEXT).cast::<u32>().read())
    }
}

#[derive(Debug, Default)]
struct Stops {
    /// How many ways lead to cover, by the part of the path that it is at.
    parts: [usize; 4],
    lost: usize,
    going: usize,
    skipped: usize,
}

/// Goes along one path in both programs.
fn compare_along(case: &Case<'_>, found: &mut Found, (counts, stops): (&mut Counts, &mut Stops), random: &mut Random) {
    let ground = case.ground;
    let (request, walker) = any_request(ground, random);
    let mut request = Request { areas: Areas::default(), ..request };
    let Some(place) = place_with_cover(ground, random) else { return };
    request.path.start = Start {
        position: place.position,
        place: place_at(request.path.start.place, place.position),
        ..request.path.start
    };
    let path = any_path(case, &request, &walker);
    let points = &path.0.path.points;
    if points.len() < 2 || path.1.points.len() != points.len() {
        return;
    }
    let (other, _) = any_request(ground, random);
    let mut request = Request { has_goal: random.below(2) == 0, ..other };
    let (settings, places, along): (CoverSettings, FightingPlaceSettings, CoveredWaySettings) =
        (ground.game.settings(0), ground.game.settings(0), ground.game.settings(0));
    let mut skipped = 0;
    for _ in 0..4 {
        SEARCH.store(random.below(u32::MAX), Ordering::Relaxed);
        let here = points[random.below(points.len().min(3) as u32) as usize].position;
        let far = [0.0, 20.0, 100.0][random.below(3) as usize];
        let position = here + any_offset(random, far);
        request.path.start = Start { position, place: place_at(request.path.start.place, position), heading: None };
        // The enemy is at the end of the path, or beside cover.
        let threat = match random.below(3) {
            0 => place_with_cover(ground, random).map(|place: Location| threat_to(ground, place, random)),
            _ => points.last().map(|last| last.position + any_offset(random, 600.0)),
        };
        let Some(threat) = threat else { return };
        let mut seeker: Seeker = any_seeker(position, threat, &settings, random);
        seeker.wishes.set(Wishes::ENEMY_IS_LOST, random.below(2) == 0);
        if random.below(4) != 0 {
            // Most are glad about any cover that they come to.
            let anywhere = Range { min: 0.0, max: f32::MAX };
            (seeker.liked, seeker.possible) = (anywhere, anywhere);
            seeker.radius = seeker.radius.min(20.0);
            seeker.wishes.remove(Wishes::SHOOT);
        }
        let wanted = Wanted {
            advance: [0.0, 64.0, 192.0, 256.0, 512.0][random.below(5) as usize],
            stop: [0.0, 64.0, 128.0, 256.0][random.below(4) as usize],
            heading: (random.below(2) == 0).then(|| random.unit() * std::f32::consts::TAU),
            skipped: if random.below(2) == 0 { skipped } else { 0 },
        };
        let is_lost = seeker.wishes.contains(Wishes::ENEMY_IS_LOST);
        let dangers = any_dangers(&request, random);
        let around = around(ground, &walker, place, &dangers, &request.areas, &settings);
        let theirs = GameSearch::new(&ground.game, &seeker);
        let result = GameResult::new(case, &theirs);
        let mut ours = CoverSearch::new(seeker, around, &mut found.ours);
        if wanted.skipped != 0 {
            ours.skip(wanted.skipped);
        }
        let Wanted { advance, stop, heading, .. } = wanted;
        let (way, next) = case.finder(&walker).go_to_next_cover(
            &request,
            &AlongPath { points, advance, stop, heading },
            &mut ours,
            (&places, &along),
        );
        let (game, their_next) = game_way(case, (&theirs, &result), (&request, &walker), &path.1, wanted);
        case.check(counts, &request, &way, &game, false);
        let key = ours.take_found();
        found.add(key, result.take());
        if let Some(next) = next {
            assert_eq!(next, their_next as usize);
            stops.parts[next.min(4) - 1] += 1;
            stops.lost += usize::from(is_lost);
            stops.going += usize::from(heading.is_some());
            stops.skipped += usize::from(wanted.skipped != 0);
            skipped = key.and_then(|key| found.ours.place(key)).map_or(0, |place| place.edge.key());
        }
    }
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn people_go_from_cover_to_cover_the_same_way() {
    let (mut counts, mut stops) = (Counts::default(), Stops::default());
    on_meshes(300, |case, random| {
        let meshes = &case.ground.meshes;
        let is_any_broken = meshes
            .all()
            .any(|(key, _)| meshes.triangles(key).any(|at| is_broken(meshes.get(key).unwrap(), at.triangle())));
        if is_any_broken {
            return;
        }
        new_map(&case.ground.game);
        let mut found = Found::default();
        for _ in 0..12 {
            compare_along(case, &mut found, (&mut counts, &mut stops), random);
            found.check(&case.ground.game);
        }
    });
    println!("{counts:?} {stops:?}");
    assert!(counts.ways > 100 && counts.done > 30 && stops.parts[1] > 3, "{counts:?} {stops:?}");
}
