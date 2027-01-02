//! Searches for a place: to flee, to keep away, to get out of danger, to draw back, and to get behind somebody.

use std::{
    ffi::c_void,
    sync::{Mutex, PoisonError},
};

use f4_ai::combat::ways::{
    Danger, DrawBack, EscapeSettings, Flee, GetBehind, KeepAway, KeepHeading, LeaveDanger, Manner, Purpose, Request,
    Usual, WayFinder,
};
use f4_core::{maths::Sphere, random::Random};
use f4_navigation::Walker;
use f4_oracle::game::Game;
use glam::Vec3;

use crate::{
    fighter::{GameWay, build, fill, take_up},
    known::{Case, Counts, any_request, on_meshes},
};

/// What is dangerous in both programs: some balls, of which each is only there for a while.
#[derive(Clone, Debug, Default)]
pub struct Dangers(Vec<(Sphere, f32)>);

impl Danger for Dangers {
    fn threatens(&self, place: Sphere, seconds: f32) -> bool {
        let reaches = |ball: &Sphere| ball.center.distance(place.center) < ball.radius + place.radius;
        self.0.iter().any(|(ball, end)| seconds < *end && reaches(ball))
    }

    fn score(&self, place: Sphere, seconds: f32) -> f32 {
        let worst =
            |(ball, _): &(Sphere, f32)| (1.0 - ball.center.distance(place.center) / (ball.radius * 2.0)).max(0.0);
        self.0.iter().map(worst).sum::<f32>() * (1.0 + seconds)
    }
}

static DANGERS: Mutex<Dangers> = Mutex::new(Dangers(Vec::new()));

/// Stands in for `CombatThreatMap::CheckLocationForThreats`.
unsafe extern "win64" fn threatens(_: usize, _: *const u32, place: *const [f32; 3], radius: f32, seconds: f32) -> bool {
    // SAFETY: the game gives a place.
    let center = Vec3::from(unsafe { *place });
    DANGERS.lock().unwrap_or_else(PoisonError::into_inner).threatens(Sphere { center, radius }, seconds)
}

/// The health of everybody here.
const HEALTH: f32 = 120.0;

/// Stands in for `CombatThreatMap::CalculateThreatScore`.
unsafe extern "win64" fn score(
    _: usize,
    _: *const u32,
    place: *const [f32; 3],
    radius: f32,
    health: f32,
    start: f32,
    end: f32,
) -> f32 {
    assert_eq!((health, start), (HEALTH, 0.0));
    // SAFETY: the game gives a place.
    let center = Vec3::from(unsafe { *place });
    DANGERS.lock().unwrap_or_else(PoisonError::into_inner).score(Sphere { center, radius }, end)
}

/// Lets the game ask here what is dangerous.
pub unsafe fn prepare(game: &mut Game) {
    // SAFETY: the signatures are those of the original.
    unsafe {
        game.replace(0x1_410a_90d0, threatens as *const c_void);
        game.replace(0x1_410a_8f90, score as *const c_void);
    }
}

/// Lets the game make a request with what it looks for, and go through with it.
fn game_way(
    case: &Case<'_>,
    create: usize,
    words: &[(usize, u32)],
    request: &Request,
    walker: &Walker,
    old: Option<&GameWay>,
) -> GameWay {
    /// Where a request has what it looks for.
    const GOAL: usize = 0x168;
    let game = &case.ground.game;
    // SAFETY: the signature is that of `BSTDerivedCreator::Create`, which does not look at itself. The request has its own
    // fields behind those that all have.
    unsafe {
        let place = game.function::<unsafe extern "win64" fn(usize) -> *mut u8>(create)(0);
        fill(game, place, request, walker);
        if let Some(old) = old {
            take_up(place, old);
        }
        for &(offset, word) in words {
            place.add(GOAL + offset).cast::<u32>().write(word);
        }
        build(case.ground, place)
    }
}

/// The three words of a vector from some place on.
fn vector(offset: usize, vector: Vec3) -> [(usize, u32); 3] {
    std::array::from_fn(|axis| (offset + axis * 4, vector[axis].to_bits()))
}

/// Looks for places of one kind in both programs.
pub fn compare_kind(kind: impl Fn(&Case<'_>, &mut Counts, &Request, &Walker, &mut Random)) {
    let mut counts = Counts::default();
    on_meshes(700, |case, random| {
        for _ in 0..8 {
            let (mut request, walker) = any_request(case.ground, random);
            request.has_goal = random.below(2) == 0;
            kind(case, &mut counts, &request, &walker, random);
        }
    });
    println!("{counts:?}");
    assert!(counts.ways > 50 && counts.done * 5 > counts.ways, "{counts:?}");
}

/// Finds the way here, and compares.
#[expect(clippy::too_many_arguments, reason = "what both programs get")]
pub fn compare_one(
    case: &Case<'_>,
    counts: &mut Counts,
    request: &Request,
    walker: &Walker,
    purpose: &mut dyn Purpose,
    manner: &dyn Manner,
    create: usize,
    words: &[(usize, u32)],
) {
    let ours = case.finder(walker).look_for(request, purpose, manner);
    let theirs = game_way(case, create, words, request, walker, None);
    case.check(counts, request, &ours, &theirs, false);
    if ours.path.points.len() < 2 {
        return;
    }
    // Somebody who is on this way looks again.
    let finder = WayFinder { old: Some(&ours), ..case.finder(walker) };
    let ours = finder.look_for(request, purpose, manner);
    let theirs = game_way(case, create, words, request, walker, Some(&theirs));
    case.check(counts, request, &ours, &theirs, false);
}

/// Somebody to keep away from, and how far.
fn any_enemy(request: &Request, random: &mut Random) -> KeepAway {
    let start = request.path.start.position;
    let offset = Vec3::from_array(std::array::from_fn(|_| random.signed_unit())) * Vec3::new(400.0, 400.0, 50.0);
    KeepAway { from: start + offset, distance: [200.0, 600.0, 1500.0][random.below(3) as usize] }
}

pub fn any_dangers(request: &Request, random: &mut Random) -> Dangers {
    let count = random.below(4);
    let ball = |_| {
        let offset = Vec3::from_array(std::array::from_fn(|_| random.signed_unit())) * 800.0;
        let center = request.path.start.position + offset;
        (Sphere { center, radius: random.between(50.0, 600.0) }, random.between(0.0, 3000.0))
    };
    let dangers = Dangers((0..count).map(ball).collect());
    DANGERS.lock().unwrap_or_else(PoisonError::into_inner).clone_from(&dangers);
    dangers
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn who_keeps_away_goes_the_same_way() {
    compare_kind(|case, counts, request, walker, random| {
        let mut away = any_enemy(request, random);
        let mut words = vector(8, away.from).to_vec();
        words.push((0x14, away.distance.to_bits()));
        compare_one(case, counts, request, walker, &mut away, &Usual, 0x1_4121_f840, &words);
    });
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn who_flees_goes_the_same_way() {
    compare_kind(|case, counts, request, walker, random| {
        let (away, dangers) = (any_enemy(request, random), any_dangers(request, random));
        let Walker { moves, radius, .. } = *walker;
        let mut words = vector(8, away.from).to_vec();
        words.push((0x14, away.distance.to_bits()));
        // Without a path to follow, the game counts with a speed of 1.
        let mut flee = Flee { away, danger: &dangers, meshes: &case.ground.meshes, moves, radius, speed: 1.0 };
        compare_one(case, counts, request, walker, &mut flee, &Usual, 0x1_4114_8350, &words);
    });
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn who_leaves_danger_goes_the_same_way() {
    compare_kind(|case, counts, request, walker, random| {
        let settings: EscapeSettings = case.ground.game.settings(0);
        let dangers = any_dangers(request, random);
        let Walker { radius, .. } = *walker;
        let here = Sphere { center: request.path.start.position, radius };
        let score_now = dangers.score(here, settings.seconds).max(0.1);
        let words = [(8, score_now.to_bits()), (0xc, HEALTH.to_bits())];
        let mut leave = LeaveDanger { danger: &dangers, score_now, radius, settings: &settings };
        compare_one(case, counts, request, walker, &mut leave, &Usual, 0x1_410e_bcc0, &words);
    });
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn who_draws_back_goes_the_same_way() {
    compare_kind(|case, counts, request, walker, random| {
        let settings: EscapeSettings = case.ground.game.settings(0);
        let heading = random.unit() * std::f32::consts::TAU;
        let KeepAway { distance, .. } = any_enemy(request, random);
        let away = KeepAway { from: request.path.goal.position, distance };
        let mut back = DrawBack { start: request.path.start.position, away, settings: &settings };
        let words = [(0x20, distance.to_bits()), (0x28 + 0x18, heading.to_bits())];
        let manner = KeepHeading { heading, settings: &settings };
        compare_one(case, counts, request, walker, &mut back, &manner, 0x1_4086_d350, &words);
    });
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn who_gets_behind_somebody_goes_the_same_way() {
    compare_kind(|case, counts, request, walker, random| {
        let KeepAway { distance, .. } = any_enemy(request, random);
        let away = KeepAway { from: request.path.goal.position, distance };
        let mut behind = GetBehind { start: request.path.start.position, away };
        let words = [(0x20, distance.to_bits())];
        compare_one(case, counts, request, walker, &mut behind, &Usual, 0x1_4112_c380, &words);
    });
}
