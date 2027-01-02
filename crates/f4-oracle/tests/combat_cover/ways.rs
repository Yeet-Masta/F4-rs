//! The whole way to cover: the search on the meshes, and the place that it finds and takes.

use std::sync::atomic::Ordering;

use f4_ai::combat::{
    cover::{CoverSearch, CoverSettings, Seeker},
    ways::{FightingPlaceSettings, Range, Request, TakeCover, Usual, WayFinder},
};
use f4_core::random::Random;
use f4_navigation::Walker;
use f4_oracle::records::GameForm;

use crate::{
    case::{Case, Counts, any_request, on_meshes},
    edges::is_broken,
    fighter::{GameWay, build, fill, take_up},
    fighting::SEARCH,
    hiding::around,
    looking::{Dangers, any_dangers},
    room,
    seekers::{GameSearch, MANY_USERS, any_seeker, place_with_cover, threat_to},
    taken::{Found, new_map},
};

/// Lets the game look for cover with a search that it has made.
fn game_way(
    case: &Case<'_>,
    (search, result): (&GameSearch, &GameResult),
    request: &Request,
    walker: &Walker,
    old: Option<&GameWay>,
) -> GameWay {
    const CREATE: usize = 0x1_4101_cf70;
    /// Where a request has the search for cover, and where that has the request and its result. It
    /// forgets both at the end of each way.
    const SEARCH_FOR_COVER: usize = 0x170;
    const REQUEST: usize = 0x138;
    const RESULT: usize = 0x130;
    let game = &case.ground.game;
    // SAFETY: the signature is that of `BSTDerivedCreator::Create`, which does not look at itself.
    unsafe {
        let place = game.function::<unsafe extern "win64" fn(usize) -> *mut u8>(CREATE)(0);
        fill(game, place, request, walker);
        if let Some(old) = old {
            take_up(place, old);
        }
        place.add(SEARCH_FOR_COVER).cast::<usize>().write(search.address);
        let search = std::ptr::with_exposed_provenance_mut::<u8>(search.address);
        search.add(REQUEST).cast::<usize>().write(place.expose_provenance());
        search.add(RESULT).cast::<usize>().write(result.0);
        build(case.ground, place)
    }
}

/// A `CombatCoverSearchResult`, which has the place once there is one.
pub struct GameResult(pub usize);

impl GameResult {
    pub fn new(case: &Case<'_>, search: &GameSearch) -> Self {
        const CREATE: usize = 0x1_4100_b510;
        let result = Box::leak(room(0x40)).as_mut_ptr();
        // SAFETY: the signature is that of the constructor.
        unsafe {
            let create = case.ground.game.function::<unsafe extern "win64" fn(*mut u128, usize) -> usize>(CREATE);
            create(result, search.address);
            result.cast::<u8>().add(8).cast::<u32>().write(MANY_USERS);
        }
        Self(result.expose_provenance())
    }

    /// Takes the place, so that the next search does not give it up.
    pub fn take(&self) -> usize {
        const PLACE: usize = 0x18;
        // SAFETY: the result is ours.
        unsafe {
            let place = GameForm { address: self.0 }.get(PLACE);
            std::ptr::with_exposed_provenance_mut::<u8>(self.0).add(PLACE).cast::<usize>().write(0);
            place
        }
    }
}

fn compare_way(case: &Case<'_>, found: &mut Found, counts: &mut Counts, covered: &mut usize, random: &mut Random) {
    let ground = case.ground;
    let (mut request, walker) = any_request(ground, random);
    request.has_goal = random.below(2) == 0;
    let Some(place) = place_with_cover(ground, random) else { return };
    if random.below(3) != 0 {
        request.path.start.position = place.position;
        request.path.start.place = crate::world::place_at(request.path.start.place, place.position);
    }
    SEARCH.store(random.below(u32::MAX), Ordering::Relaxed);
    let settings: CoverSettings = ground.game.settings(0);
    let fighting: FightingPlaceSettings = ground.game.settings(0);
    let threat = threat_to(ground, place, random);
    let seeker: Seeker = any_seeker(request.path.start.position, threat, &settings, random);
    let dangers: Dangers = any_dangers(&request, random);
    let around = around(ground, &walker, place, &dangers, &request.areas, &settings);
    let theirs = GameSearch::new(&ground.game, &seeker);
    let result = GameResult::new(case, &theirs);
    let range = Range { target: threat, least: seeker.liked.min, most: seeker.liked.max };
    let mut ours = CoverSearch::new(seeker, around, &mut found.ours);
    let mut cover = TakeCover::new(range, &mut ours, &fighting);
    let mut old = None;
    for _ in 0..2 {
        let old_way = old.as_ref();
        let finder = WayFinder { old: old_way.map(|(way, _)| way), ..case.finder(&walker) };
        let way = finder.look_for(&request, &mut cover, &Usual);
        let game = game_way(case, (&theirs, &result), &request, &walker, old_way.map(|(_, way)| way));
        case.check(counts, &request, &way, &game, false);
        let is_over = way.path.points.len() < 2;
        old = Some((way, game));
        if is_over {
            break;
        }
    }
    let key = ours.take_found();
    *covered += usize::from(key.is_some());
    found.add(key, result.take());
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn people_take_the_same_way_to_cover() {
    let (mut counts, mut covered, mut broken) = (Counts::default(), 0, 0);
    on_meshes(300, |case, random| {
        // Somebody could come to cover that is broken.
        let meshes = &case.ground.meshes;
        if meshes
            .all()
            .any(|(key, _)| meshes.triangles(key).any(|at| is_broken(meshes.get(key).unwrap(), at.triangle())))
        {
            broken += 1;
            return;
        }
        new_map(&case.ground.game);
        let mut found = Found::default();
        for _ in 0..12 {
            compare_way(case, &mut found, &mut counts, &mut covered, random);
            found.check(&case.ground.game);
        }
    });
    println!("{counts:?}, {covered} places, {broken} left out");
    assert!(counts.ways > 100 && covered > 50 && counts.again > 0, "{counts:?}, {covered} places");
}
