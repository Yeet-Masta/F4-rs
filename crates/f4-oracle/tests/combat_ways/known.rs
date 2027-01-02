//! Ways to goals that are known.

use f4_ai::combat::{
    questions::distances::HeightSettings,
    shapes::{Member, Solid},
    ways::{Area, Areas, Request, SearchSettings, WayFinder},
};
use f4_core::{maths::Sphere, random::Random};
use f4_forms::{Link, form::FormId};
use f4_navigation::{
    Allowance, ClosedDoors, Destination, Facing, Hazard, HazardKind, Location, Moves, PathBuilder, Preference, Start,
    Walker,
};
use f4_oracle::game::game;
use glam::Vec3;

use crate::{
    beside::Beside,
    compare::compare,
    fighter::{build, fill, prepare},
    ground::{Ground, records},
    room,
    world::place_at,
};

fn any_offset(random: &mut Random, far: f32) -> Vec3 {
    Vec3::new(random.signed_unit(), random.signed_unit(), random.signed_unit() * 0.2) * far
}

/// The start or the goal of somebody, sometimes beside the meshes, and always in a cell.
fn any_end(ground: &Ground, random: &mut Random) -> Start {
    let Location { at, position } = ground.any_place(random);
    let info = ground.maps.map.info(Link::new(FormId(ground.number(at.mesh())))).unwrap();
    let far = [0.0, 0.0, 0.0, 0.0, 0.0, 30.0, 300.0][random.below(7) as usize];
    let position = position + any_offset(random, far);
    let heading = (random.below(2) == 0).then(|| random.signed_unit() * 3.0);
    Start { position, place: place_at(info.place.unwrap(), position), heading }
}

fn any_hazard([start, goal]: [Vec3; 2], random: &mut Random) -> Hazard {
    let part = [0.0, 1.0, random.unit(), random.unit(), random.unit()][random.below(5) as usize];
    let far = [0.0, 20.0, 200.0, 200.0][random.below(4) as usize];
    let position = start.lerp(goal, part) + any_offset(random, far);
    let kind = match random.below(4) {
        0 => HazardKind::Blocked,
        1 => HazardKind::Line(position + any_offset(random, 300.0)),
        _ => HazardKind::Sphere,
    };
    let cost = [0.0, 0.5, 2.0, 20.0, f32::MAX][random.below(5) as usize];
    let radius = [0.0, 40.0, 150.0, 400.0][random.below(4) as usize] * (0.5 + random.unit());
    Hazard { position, radius, cost, kind }
}

fn any_area([start, goal]: [Vec3; 2], random: &mut Random) -> Area {
    let is_preferred = random.below(2) == 0;
    let is_forbidden = random.below(2) == 0;
    let center = start.lerp(goal, random.unit()) + any_offset(random, 100.0);
    // One that somebody has to stay in has to be large, or there is no way in most cases.
    let least = if is_forbidden || is_preferred { 50.0 } else { start.distance(goal) };
    let ball = Sphere { center, radius: least + random.unit() * 500.0 };
    Area { member: Member { id: random.below(3) as u16, shape: Solid::Ball(ball).into(), is_forbidden }, is_preferred }
}

/// What a fighter could ask for.
pub fn any_request(ground: &Ground, random: &mut Random) -> (Request, Walker) {
    let moves = [
        Moves::WALK | Moves::SWIM,
        Moves::WALK | Moves::SWIM,
        Moves::WALK | Moves::SWIM,
        Moves::WALK,
        Moves::WALK | Moves::SWIM | Moves::LARGE,
    ][random.below(5) as usize];
    let radius = [20.0, 35.0, 35.0, 50.0, 79.0, 100.0][random.below(6) as usize];
    let closed_doors = if random.below(4) == 0 { ClosedDoors::Avoid } else { ClosedDoors::IfAllowed };
    let walker = Walker { radius, height: random.between(50.0, 250.0), moves, closed_doors };
    let (start, goal) = (any_end(ground, random), any_end(ground, random));
    let ends = [start.position, goal.position];
    let facing = match random.below(4) {
        0 => Some(Facing::Heading(random.signed_unit() * 3.0)),
        1 => Some(Facing::Toward(goal.position + any_offset(random, 500.0))),
        _ => None,
    };
    let goal = Destination {
        radius: [35.0, 35.0, 5.0, 200.0][random.below(4) as usize],
        facing,
        is_halt: random.below(2) == 0,
        ..Destination::new(goal.position, goal.place)
    };
    let others = if random.below(6) == 0 { 2 } else { 0 };
    let hazards = if random.below(3) == 0 { random.below(4) } else { 0 };
    let areas = if random.below(3) == 0 { random.below(4) } else { 0 };
    let path = f4_navigation::Request {
        other_starts: (0..others).map(|_| any_end(ground, random)).collect(),
        hazards: (0..hazards).map(|_| any_hazard(ends, random)).collect(),
        preference: if random.below(4) == 0 { Preference::Avoid } else { Preference::Seek },
        tries: random.below(6) as u16,
        allowance: if random.below(2) == 0 { Allowance::INCOMPLETE } else { Allowance::empty() },
        ..f4_navigation::Request::new(start, goal)
    };
    let distance = ends[0].distance(ends[1]);
    let limit = |random: &mut Random| {
        if random.below(6) == 0 { distance * (0.5 + random.unit() * 2.0) } else { f32::MAX }
    };
    let request = Request {
        target_height: [0.0, 10.0, 128.0][random.below(3) as usize],
        farthest: limit(random),
        longest: limit(random),
        areas: Areas { all: (0..areas).map(|_| any_area(ends, random)).collect() },
        never_straight: random.below(3) == 0,
        keeps_to_triangles: random.below(5) == 0,
        looks_at_goal: random.below(5) == 0,
        ..Request::new(path)
    };
    (request, walker)
}

/// How many ways were compared, and what became of them.
#[derive(Debug, Default)]
struct Counts {
    places: usize,
    ways: usize,
    done: usize,
    searches: usize,
    steps: usize,
    points: usize,
    again: usize,
}

/// The numbers of some meshes to begin with: one of this many, so that all tests together end within a minute.
///
/// `F4_WAYS=3/40` takes the third of each 40 instead, and `1/1` all. So several programs can share the work.
pub fn some_places(usual: usize) -> Vec<u32> {
    let part = std::env::var("F4_WAYS").unwrap_or_else(|_| format!("1/{usual}"));
    let (number, of) = part.split_once('/').unwrap();
    let (number, of): (usize, usize) = (number.parse().unwrap(), of.parse().unwrap());
    records().keys().copied().skip(number - 1).step_by(of).collect()
}

/// Lets both programs look for ways to known goals around many meshes.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn ways_to_known_goals_are_the_same() {
    const CREATE: usize = 0x1_411f_2320;
    let mut counts = Counts::default();
    for number in some_places(200) {
        let mut random = Random::new(number);
        let mut game = game();
        let most = 1 + random.below(5) as usize;
        let Some(ground) = Ground::load(
            {
                // The map has to be there before the rest.
                crate::world::Maps::new(&mut game);
                prepare(&mut game);
                game
            },
            number,
            most,
            &mut random,
        ) else {
            continue;
        };
        counts.places += 1;
        let (settings, heights): (SearchSettings, HeightSettings) = (ground.game.settings(0), ground.game.settings(0));
        for case in 0..10 {
            let (request, walker) = any_request(&ground, &mut random);
            let finder = WayFinder {
                ground: PathBuilder {
                    map: &ground.maps.map,
                    meshes: &ground.meshes,
                    surroundings: &ground.world,
                    settings: &ground.settings,
                    walker: &walker,
                },
                off_meshes: Some(&Beside),
                settings: &settings,
                heights: &heights,
                keeps_steps: true,
            };
            let ours = finder.go_to(&request);
            let mut memory = room(0x168);
            // SAFETY: the signature is that of the constructor of `CombatPathingRequestStandard`, which is this large.
            let theirs = unsafe {
                let place = memory.as_mut_ptr().cast::<u8>();
                ground.game.function::<unsafe extern "win64" fn(*mut u8)>(CREATE)(place);
                fill(&ground.game, place, &request, &walker);
                build(&ground, place)
            };
            if let Err(problem) = compare(&ground, &ours, &theirs, true) {
                let problem: String = problem.chars().take(3000).collect();
                panic!(
                    "mesh {number:x}, case {case}: {problem}\n{:?} {} points, {:?} {:?}, game {} {} stops {:?}\n{request:?}\n{walker:?} {counts:?}",
                    ours.path.outcome,
                    ours.path.points.len(),
                    ours.path.loaded,
                    ours.path.stops,
                    theirs.is_done,
                    theirs.stops.len(),
                    theirs.loaded
                );
            }
            counts.ways += 1;
            counts.done += usize::from(theirs.is_done);
            counts.searches += theirs.searches.len();
            counts.steps += theirs.searches.iter().map(Vec::len).sum::<usize>();
            counts.points += theirs.points.len();
            counts.again += usize::from(theirs.searches.len() > 1);
        }
    }
    println!("{counts:?}");
    assert!(counts.ways > 100 && counts.done * 4 > counts.ways && counts.again > 3, "{counts:?}");
}
