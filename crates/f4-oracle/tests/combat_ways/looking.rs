//! What is dangerous in both programs, and searches for places of any kind in both.

use std::{
    ffi::c_void,
    sync::{Mutex, PoisonError},
};

use f4_ai::combat::ways::{Danger, Manner, Purpose, Request, WayFinder};
use f4_core::{maths::Sphere, random::Random};
use f4_navigation::Walker;
use f4_oracle::game::Game;
use glam::Vec3;

use crate::{
    case::{Case, Counts, any_request, on_meshes},
    fighter::{GameWay, build, fill, take_up},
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
pub const HEALTH: f32 = 120.0;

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
pub fn vector(offset: usize, vector: Vec3) -> [(usize, u32); 3] {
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
