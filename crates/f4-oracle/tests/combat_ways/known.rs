//! Ways to goals that are known.

use f4_ai::combat::ways::{PossibleGoal, Request, WayFinder};
use f4_navigation::{Start, Walker};

use crate::{
    case::{Counts, any_end, any_offset, any_request, on_meshes},
    fighter::{GameWay, build, fill, take_up},
    room,
    world::{GameSpot, place_at, spot},
};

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
