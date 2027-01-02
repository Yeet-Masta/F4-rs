//! Ways to goals that are known.

use f4_ai::combat::{
    questions::distances::HeightSettings,
    shapes::{Member, Solid},
    ways::{Area, Areas, Digging, PossibleGoal, Request, SearchSettings, Way, WayFinder},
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
    fighter::{GameWay, build, fill, prepare, take_up},
    ground::{Ground, records},
    room,
    world::{GameSpot, Maps, place_at, spot},
};

fn any_offset(random: &mut Random, far: f32) -> Vec3 {
    Vec3::new(random.signed_unit(), random.signed_unit(), random.signed_unit() * 0.2) * far
}

/// The start or the goal of somebody, sometimes beside the meshes, and always in a cell.
fn any_end(ground: &Ground, random: &mut Random) -> Start {
    let Location { at, position } = ground.any_place(random);
    let info = ground.maps.map.info(Link::new(FormId(ground.number(at.mesh())))).unwrap();
    let far = [0.0, 0.0, 0.0, 0.0, 0.0, 30.0, 300.0][random.below(7) as usize];
    let space = info.place.unwrap();
    let beside = position + any_offset(random, far);
    // The cells here are those with a mesh. In the game, there is one everywhere.
    let position = if spot(beside, place_at(space, beside)).cell == 0 { position } else { beside };
    let heading = (random.below(2) == 0).then(|| random.signed_unit() * 3.0);
    Start { position, place: place_at(space, position), heading }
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
        digging: [Digging::Gladly, Digging::Again, Digging::InTheGround, Digging::Never]
            [random.below(12).min(3) as usize],
        ..Request::new(path)
    };
    (request, walker)
}

/// How many ways were compared, and what became of them.
#[derive(Debug, Default)]
pub struct Counts {
    pub ways: usize,
    pub done: usize,
    pub searches: usize,
    pub steps: usize,
    pub points: usize,
    pub again: usize,
    pub dug: usize,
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

/// Runs a test on many meshes, each time with a few that lead to each other, and with the settings of the game.
pub fn on_meshes(usual: usize, mut test: impl FnMut(&Case<'_>, &mut Random)) {
    for number in some_places(usual) {
        let mut random = Random::new(number);
        let mut game = game();
        Maps::new(&mut game);
        prepare(&mut game);
        let most = 1 + random.below(5) as usize;
        let Some(ground) = Ground::load(game, number, most, &mut random) else { continue };
        let (settings, heights) = (ground.game.settings(0), ground.game.settings(0));
        test(&Case { number, ground: &ground, settings: &settings, heights: &heights }, &mut random);
    }
}

/// The meshes around one of them, and what both programs need to look for ways there.
#[derive(Clone, Copy)]
pub struct Case<'a> {
    pub number: u32,
    pub ground: &'a Ground,
    settings: &'a SearchSettings,
    heights: &'a HeightSettings,
}

impl Case<'_> {
    pub fn finder<'a>(&'a self, walker: &'a Walker) -> WayFinder<'a> {
        let Ground { maps, meshes, world, settings, .. } = self.ground;
        WayFinder {
            ground: PathBuilder { map: &maps.map, meshes, surroundings: world, settings, walker },
            off_meshes: Some(&Beside),
            settings: self.settings,
            heights: self.heights,
            old: None,
            keeps_steps: true,
        }
    }

    /// Makes sure that two ways are the same, and counts them.
    pub fn check(&self, counts: &mut Counts, request: &Request, ours: &Way, theirs: &GameWay, is_goal_known: bool) {
        if let Err(problem) = compare(self.ground, ours, theirs, is_goal_known) {
            let problem: String = problem.chars().take(3000).collect();
            let (number, path) = (self.number, &ours.path);
            panic!(
                "mesh {number:x}, way {}: {problem}\n{:?}, {} points, loaded {:?}, game {} {:?}\n{request:?}",
                counts.ways,
                path.outcome,
                path.points.len(),
                path.loaded,
                theirs.is_done,
                theirs.loaded,
            );
        }
        counts.ways += 1;
        counts.done += usize::from(theirs.is_done);
        counts.searches += theirs.searches.len();
        counts.steps += theirs.searches.iter().map(Vec::len).sum::<usize>();
        counts.points += theirs.points.len();
        counts.again += usize::from(theirs.searches.len() > 1);
        counts.dug += usize::from(theirs.is_done && !ours.digs_in.is_empty());
    }
}

/// Lets both programs look for ways to known goals around many meshes.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn ways_to_known_goals_are_the_same() {
    const CREATE: usize = 0x1_411f_2320;
    let mut counts = Counts::default();
    on_meshes(300, |case, random| {
        for _ in 0..10 {
            let (request, walker) = any_request(case.ground, random);
            let ours = case.finder(&walker).go_to(&request);
            let mut memory = room(0x168);
            // SAFETY: the signature is that of the constructor of `CombatPathingRequestStandard`, which is this large.
            let theirs = unsafe {
                let place = memory.as_mut_ptr().cast::<u8>();
                case.ground.game.function::<unsafe extern "win64" fn(*mut u8)>(CREATE)(place);
                fill(&case.ground.game, place, &request, &walker);
                build(case.ground, place)
            };
            case.check(&mut counts, &request, &ours, &theirs, true);
        }
    });
    println!("{counts:?}");
    assert!(counts.ways > 100 && counts.done * 4 > counts.ways && counts.again > 3, "{counts:?}");
}

/// Lets both programs look for a better way while somebody is on one.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn better_ways_are_the_same() {
    const CREATE: usize = 0x1_411f_2320;
    let mut counts = Counts::default();
    on_meshes(300, |case, random| {
        let in_game = |request: &Request, walker: &Walker, old: Option<&GameWay>| {
            let mut memory = room(0x168);
            // SAFETY: as above.
            unsafe {
                let place = memory.as_mut_ptr().cast::<u8>();
                case.ground.game.function::<unsafe extern "win64" fn(*mut u8)>(CREATE)(place);
                fill(&case.ground.game, place, request, walker);
                if let Some(old) = old {
                    take_up(place, old);
                }
                build(case.ground, place)
            }
        };
        for _ in 0..8 {
            let (mut request, walker) = any_request(case.ground, random);
            let mut old = (case.finder(&walker).go_to(&request), in_game(&request, &walker, None));
            case.check(&mut counts, &request, &old.0, &old.1, true);
            for _ in 0..3 {
                if old.0.path.points.len() < 2 {
                    break;
                }
                // Somewhere on the way, something has changed.
                let here = old.0.path.points[random.below(old.0.path.points.len() as u32 - 1) as usize].position;
                let far = [0.0, 5.0, 40.0][random.below(3) as usize];
                let here = here + any_offset(random, far);
                let start = Start { position: here, place: place_at(request.path.start.place, here), heading: None };
                let (other, _) = any_request(case.ground, random);
                let keeps_goal = random.below(3) != 0;
                let goal = if keeps_goal { request.path.goal } else { other.path.goal };
                request = Request {
                    path: f4_navigation::Request { start, goal, ..other.path },
                    digging: request.digging,
                    never_straight: true,
                    ..other
                };
                let finder = WayFinder { old: Some(&old.0), ..case.finder(&walker) };
                let (ours, theirs) = (finder.go_to(&request), in_game(&request, &walker, Some(&old.1)));
                case.check(&mut counts, &request, &ours, &theirs, true);
                old = (ours, theirs);
            }
        }
    });
    println!("{counts:?}");
    assert!(counts.ways > 100 && counts.done * 4 > counts.ways, "{counts:?}");
}

/// `CombatPathingLocationWeightedGoal`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct GameGoal {
    spot: GameSpot,
    radius: f32,
    _a: u32,
    cost: f32,
    _b: u32,
}

/// Lets both programs look for ways to the best of several goals.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn ways_to_one_of_several_goals_are_the_same() {
    const CREATE: usize = 0x1_411f_2280;
    /// Where the request has its goals, and the number of the one that it chose.
    const GOALS: usize = 0x168;
    const CHOSEN: usize = 0x198;
    const NONE: u32 = u32::MAX;
    let mut counts = Counts::default();
    let mut chosen_others = 0;
    on_meshes(300, |case, random| {
        for _ in 0..8 {
            let (mut request, walker) = any_request(case.ground, random);
            request.has_goal = false;
            let goals: Vec<_> = (0..random.below(5))
                .map(|_| {
                    let Start { position, place, .. } = any_end(case.ground, random);
                    let radius = [-1.0, 0.0, 35.0, 35.0, 300.0][random.below(5) as usize];
                    let cost = [0.0, 0.0, 200.0, 2000.0][random.below(4) as usize];
                    PossibleGoal { position, place, radius, cost }
                })
                .collect();
            let (ours, chosen) = case.finder(&walker).go_to_any(&request, &goals);
            let to_game = |goal: &PossibleGoal| GameGoal {
                spot: spot(goal.position, goal.place),
                radius: goal.radius,
                _a: 0,
                cost: goal.cost,
                _b: 0,
            };
            let in_game: Vec<_> = goals.iter().map(to_game).collect();
            let mut memory = room(0x1a0);
            // SAFETY: the signature is that of the constructor of `CombatPathingRequestMultiGoal`, which is this large.
            let (theirs, their_choice, goal) = unsafe {
                let place = memory.as_mut_ptr().cast::<u8>();
                case.ground.game.function::<unsafe extern "win64" fn(*mut u8)>(CREATE)(place);
                fill(&case.ground.game, place, &request, &walker);
                let count = in_game.len();
                place.add(GOALS).cast::<[usize; 3]>().write([
                    in_game.leak().as_ptr().expose_provenance(),
                    count,
                    count,
                ]);
                let theirs = build(case.ground, place);
                let goal: [f32; 3] = place.add(0x58).cast::<[f32; 3]>().read();
                (theirs, place.add(CHOSEN).cast::<u32>().read(), goal)
            };
            // The game first makes steps for the start, and then forgets them.
            let mut theirs = theirs;
            for (ours, theirs) in ours.tries.iter().zip(&mut theirs.searches) {
                theirs.drain(..theirs.len().saturating_sub(ours.len()));
            }
            case.check(&mut counts, &request, &ours, &theirs, false);
            assert_eq!(chosen.map_or(NONE, |chosen| chosen as u32), their_choice, "{goals:?} {request:?}");
            if theirs.is_done {
                assert_eq!(ours.goal.position.to_array(), goal, "{goals:?} {request:?}");
            }
            chosen_others += usize::from(chosen.is_some_and(|chosen| chosen > 0));
        }
    });
    println!("{counts:?}, {chosen_others} not to the first goal");
    assert!(counts.ways > 50 && counts.done * 6 > counts.ways && chosen_others > 10, "{counts:?}");
}
