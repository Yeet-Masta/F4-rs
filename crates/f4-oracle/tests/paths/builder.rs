//! Whole paths, from a request to curves.

use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
    time::{Duration, Instant},
};

use f4_core::{maths::Sphere, random::Random};
use f4_forms::{Link, form::FormId, navigation::Navigation};
use f4_navigation::{
    Action, Allowance, ClosedDoors, Destination, Facing, Footing, Moves, Outcome, Path, PathBuilder, PathPoint,
    PathSettings, Preference, Presence, Request, Start, Walker,
};
use f4_oracle::{game::game, records::GameForm};
use glam::Vec3;

use crate::{
    Both, GamePoint, bits,
    hazards::{self, any_hazards, any_things},
    remarks, room, same_footing, some_places,
    world::{GameSpot, Maps, World, cell_of, locks, place_at, show_meshes, show_things, spot},
};

/// `BSPathingStart`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct GameStart {
    spot: GameSpot,
    heading: f32,
    _a: u32,
}

impl GameStart {
    fn new(start: &Start) -> Self {
        const HAS_HEADING: u8 = 1;
        let mut spot = spot(start.position, start.place);
        spot.client_flags = if start.heading.is_some() { HAS_HEADING } else { 0 };
        Self { spot, heading: start.heading.unwrap_or(f32::MAX), _a: 0 }
    }
}

/// `BSVirtualPathingNode`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct GameStop {
    spot: GameSpot,
    action: usize,
}

const _: () = {
    assert!(size_of::<GameStart>() == 0x38);
    assert!(size_of::<GameStop>() == 0x38);
};

/// Makes a `BSPathingRequest`.
fn game_request(both: &Both, request: &Request, walker: &Walker) -> Box<[u128]> {
    const CREATE: usize = 0x1_424c_1f50;
    let mut memory = room(0x140);
    let place = memory.as_mut_ptr().cast::<u8>();
    let goal = &request.goal;
    let mut goal_spot = spot(goal.position, goal.place);
    let target: [f32; 3] = match goal.facing {
        None => [0.0; 3],
        Some(Facing::Heading(heading)) => [heading, 0.0, 0.0],
        Some(Facing::Toward(point)) => point.into(),
    };
    goal_spot.client_flags = match goal.facing {
        None => 0,
        Some(Facing::Heading(_)) => 1 << 2,
        Some(Facing::Toward(_)) => 3 << 2,
    };
    let area = request.area.unwrap_or(Sphere { center: Vec3::ZERO, radius: f32::MAX });
    let doors: u32 = match walker.closed_doors {
        ClosedDoors::Avoid => 2 << 2,
        ClosedDoors::Open => 1 << 2,
        ClosedDoors::IfAllowed => 3 << 2,
    };
    let flags = [
        (Allowance::INCOMPLETE, 1 << 0),
        (Allowance::GAPS, 1 << 1),
        (Allowance::MIDDLES, 1 << 2),
        (Allowance::LOADED, 1 << 8),
        (Allowance::MOVE_GOAL, 1 << 10),
    ];
    let allowed = flags.iter().filter(|(flag, _)| request.allowance.contains(*flag)).map(|(_, bit)| bit).sum::<u16>();
    let avoids: u16 = if request.preference == Preference::Avoid { 1 << 5 } else { 0 };
    let starts: Vec<_> = request.other_starts.iter().map(GameStart::new).collect();
    let count = starts.len();
    // SAFETY: the signature and the places are those of the original's class, which is this large.
    unsafe {
        both.game.function::<unsafe extern "win64" fn(*mut u8) -> *mut u8>(CREATE)(place);
        place.add(8).cast::<u32>().write(1 << 20);
        place.add(0x10).cast::<GameStart>().write_unaligned(GameStart::new(&request.start));
        place.add(0x48).cast::<[f32; 3]>().write(target);
        place.add(0x58).cast::<GameSpot>().write(goal_spot);
        place.add(0x88).cast::<[f32; 2]>().write([goal.height_difference, goal.radius]);
        place.add(0x90).cast::<f32>().write(if goal.is_halt { 0.0 } else { 1.0 });
        place.add(hazards::PLACE).cast::<usize>().write(hazards::list(&request.hazards));
        place.add(0xa0).cast::<[f32; 3]>().write(area.center.into());
        place.add(0xac).cast::<f32>().write(area.radius);
        place.add(0xb8).cast::<[u16; 2]>().write([request.tries, allowed | avoids | 1 << 3]);
        place.add(0xc0).cast::<[f32; 2]>().write([walker.radius, walker.height]);
        place.add(0xd0).cast::<usize>().write(if walker.closed_doors == ClosedDoors::IfAllowed { locks() } else { 0 });
        place.add(0xd8).cast::<u32>().write(doors);
        place.add(0xdc).write(walker.moves.bits());
        place.add(0x120).cast::<[usize; 3]>().write([starts.leak().as_ptr().expose_provenance(), count, count]);
    }
    memory
}

/// What the game's `BSPathBuilder` makes of it.
struct GamePath {
    is_complete: bool,
    ends_early: bool,
    stops: Vec<GameStop>,
    loaded: [i32; 2],
    points: Vec<GamePoint>,
}

fn game_path(both: &Both, request: &[u128]) -> GamePath {
    const CREATE_SOLUTION: usize = 0x1_4249_c410;
    const CREATE: usize = 0x1_4252_05c0;
    const BUILD: usize = 0x1_4252_0750;
    let (mut builder, mut solution) = (room(0x80), room(0x100));
    // SAFETY: the signatures, sizes and places are those of the original. The builder gets smart pointers.
    unsafe {
        both.game.function::<unsafe extern "win64" fn(*mut u128)>(CREATE_SOLUTION)(solution.as_mut_ptr());
        solution.as_mut_ptr().cast::<u32>().write(1 << 20);
        let create: unsafe extern "win64" fn(*mut u128, *const *const u128, *const *const u128) =
            both.game.function(CREATE);
        create(builder.as_mut_ptr(), &request.as_ptr(), &solution.as_ptr());
        let is_complete =
            both.game.function::<unsafe extern "win64" fn(*mut u128) -> bool>(BUILD)(builder.as_mut_ptr());
        let solution = GameForm { address: solution.as_ptr().expose_provenance() };
        // The list of stops has room for two in itself.
        let is_inside = solution.get::<u32>(8) >> 31 == 1;
        let stops = if is_inside { solution.address + 0x10 } else { solution.get(0x10) };
        let stops = std::ptr::with_exposed_provenance::<GameStop>(stops);
        GamePath {
            is_complete,
            ends_early: solution.get(0xac),
            stops: (0..solution.get::<u32>(0x80) as usize).map(|stop| stops.add(stop).read()).collect(),
            loaded: solution.get(0x88),
            points: solution.array(0x90),
        }
    }
}

/// Says what is different.
fn compare(both: &Both, ours: &Path, theirs: &GamePath) -> Result<(), String> {
    let outcome = match (theirs.is_complete, theirs.ends_early) {
        (true, _) => Outcome::Complete,
        (false, true) => Outcome::Incomplete,
        (false, false) => Outcome::Nowhere,
    };
    if ours.stops.len() != theirs.stops.len() {
        return Err(format!("{} stops and not {}: {:?}", ours.stops.len(), theirs.stops.len(), theirs.stops));
    }
    for (number, (ours, theirs)) in ours.stops.iter().zip(&theirs.stops).enumerate() {
        let mesh = (theirs.spot.mesh != 0).then(|| Link::<Navigation>::new(FormId(Maps::id(theirs.spot.mesh))));
        let is_same = bits(ours.position) == bits(theirs.spot.position)
            && ours.mesh == mesh
            && ours.triangle.unwrap_or(u16::MAX) == theirs.spot.triangle
            && ours.door.is_some() == (theirs.action != 0);
        if !is_same {
            return Err(format!("stop {number}: {ours:?} and not {theirs:?}"));
        }
    }
    let loaded = ours.loaded.as_ref().map_or([-1, -1], |loaded| [*loaded.start() as i32, *loaded.end() as i32]);
    if loaded != theirs.loaded {
        return Err(format!("loaded {loaded:?} and not {:?}", theirs.loaded));
    }
    if ours.outcome != outcome {
        return Err(format!("{:?} and not {outcome:?}", ours.outcome));
    }
    if ours.points.len() != theirs.points.len() {
        return Err(format!("{:#?} and not {:#?}", ours.points, theirs.points));
    }
    let count = ours.points.len();
    for (number, (ours, theirs)) in ours.points.iter().zip(&theirs.points).enumerate() {
        /// Flags of places in the original.
        const NOT_LOADED: u8 = 4;
        const IN_WATER: u8 = 0x10;
        let is_same = same_footing(both, ours, theirs)
            && bits(ours.position) == bits(theirs.position)
            && bits(ours.tangent) == bits(theirs.tangent)
            && ours.is_in_water == (theirs.flags[1] & IN_WATER != 0)
            && ours.is_not_loaded == (theirs.flags[1] & NOT_LOADED != 0)
            && ours.action.is_some() == (theirs.action != 0);
        if !is_same {
            return Err(format!("point {number} of {}: {ours:?} and not {theirs:?}", count));
        }
    }
    Ok(())
}

/// What was compared.
#[derive(Debug, Default)]
struct Counts {
    /// The mesh around which paths are compared.
    seed: u32,
    /// Whether the settings are others than usual.
    has_settings: bool,
    places: usize,
    compared: usize,
    complete: usize,
    incomplete: usize,
    nowhere: usize,
    with_doors: usize,
    not_loaded_to_the_end: usize,
    gaps: usize,
    points: usize,
    without_start: usize,
    most_stops: usize,
    /// The time of all paths and the longest one, here and in the game.
    times: [[Duration; 2]; 2],
    /// How often each thing was said, without its numbers.
    remarks: BTreeMap<String, usize>,
}

fn any_request(both: &Both, maps: &Maps, random: &mut Random) -> (Request, Walker) {
    let moves = [
        Moves::WALK | Moves::SWIM,
        Moves::WALK | Moves::SWIM,
        Moves::WALK | Moves::SWIM,
        Moves::WALK,
        Moves::WALK | Moves::SWIM | Moves::LARGE,
    ][random.below(5) as usize];
    let radius = [20.0, 35.0, 35.0, 50.0, 79.0, 100.0, 160.0][random.below(7) as usize];
    let closed_doors = [ClosedDoors::Avoid, ClosedDoors::Open, ClosedDoors::IfAllowed][random.below(3) as usize];
    let walker = Walker { radius, height: random.between(50.0, 250.0), moves, closed_doors };
    let position = |from: Option<u32>, random: &mut Random| {
        let far = [0.0, 0.0, 0.0, 30.0, 300.0][random.below(5) as usize];
        let offset = Vec3::from_array(std::array::from_fn(|_| random.signed_unit())) * far;
        let (position, space) = match from {
            // Any mesh of the plugin.
            Some(number) => {
                let number = *maps.infos.keys().nth(number as usize % maps.infos.len()).unwrap();
                let info = maps.map.info(Link::new(FormId(number))).unwrap();
                (Vec3::from_array(info.position), info.place.unwrap())
            }
            None => {
                let key = both.any_mesh(random);
                let info = maps.map.info(Link::new(FormId(Maps::id(both.info(key))))).unwrap();
                (both.any_place(key, random).position, info.place.unwrap())
            }
        };
        let position = position + offset;
        (position, place_at(space, position))
    };
    let heading = |random: &mut Random| (random.below(2) == 0).then(|| random.signed_unit() * 3.0);
    let start = |random: &mut Random| {
        let (position, place) = position(None, random);
        Start { position, place, heading: heading(random) }
    };
    let first = start(random);
    let other_starts = (0..if random.below(6) == 0 { 2 } else { 0 }).map(|_| start(random)).collect();
    let far = (random.below(4) == 0).then(|| random.below(u32::MAX));
    let (goal, place) = position(far, random);
    let facing = match random.below(4) {
        0 => Some(Facing::Heading(random.signed_unit() * 3.0)),
        1 => Some(Facing::Toward(goal + Vec3::from_array(std::array::from_fn(|_| random.signed_unit())) * 500.0)),
        _ => None,
    };
    let goal = Destination {
        radius: [35.0, 35.0, 5.0, 200.0][random.below(4) as usize],
        facing,
        is_halt: random.below(2) == 0,
        ..Destination::new(goal, place)
    };
    let area =
        (random.below(10) == 0).then(|| Sphere { center: first.position, radius: random.between(500.0, 5000.0) });
    let hazards = if random.below(4) == 0 { any_hazards([first.position, goal.position], random) } else { Vec::new() };
    let request = Request {
        hazards,
        other_starts,
        preference: if random.below(4) == 0 { Preference::Avoid } else { Preference::Seek },
        area,
        tries: random.below(7) as u16,
        allowance: Allowance::from_bits_truncate(random.below(32) as u8),
        ..Request::new(first, goal)
    };
    (request, walker)
}

impl Counts {
    /// Compares paths between the meshes around one of them, of which so many are loaded. The requests have numbers.
    fn compare_around(&mut self, seed: u32, meshes: usize, requests: Range<usize>) {
        self.seed = seed;
        let mut random = Random::new(seed);
        let mut game = game();
        remarks::listen(&mut game);
        let maps = Maps::new(&mut game);
        if maps.map.info(Link::new(FormId(seed))).is_none() {
            return;
        }
        let mut both = Both::with_infos(game, maps.infos);
        if self.has_settings {
            change_settings(&mut both, &mut random);
        }
        both.deleted = if random.below(4) == 0 { 10 } else { 0 };
        both.load_around(seed, meshes);
        if both.places.is_empty() {
            return;
        }
        self.places += 1;
        let presence: HashMap<_, _> = (both.places.iter())
            .filter_map(|&(key, _)| {
                let place = maps.map.info(Link::new(FormId(Maps::id(both.info(key)))))?.place?;
                let presence = if random.below(5) == 0 { Presence::Loaded } else { Presence::Attached };
                Some((cell_of(place), presence))
            })
            .collect();
        let mut world = maps.show(presence);
        if random.below(4) == 0 {
            world = show_things(any_things(&both, &mut random));
        }
        for number in 0..requests.end {
            let (request, walker) = any_request(&both, &maps, &mut random);
            if number >= requests.start {
                self.compare_one(&both, &maps, &world, &request, &walker);
            }
        }
    }

    fn compare_one(&mut self, both: &Both, maps: &Maps, world: &World, request: &Request, walker: &Walker) {
        let builder =
            PathBuilder { map: &maps.map, meshes: &both.meshes, surroundings: world, settings: &both.settings, walker };
        let before = Instant::now();
        let ours = builder.build(request);
        let our_time = before.elapsed();
        let (again, remarks) = builder.build_with_remarks(request);
        assert_eq!(again, ours, "who listens changes nothing");
        if ours.stops.first().is_some_and(|start| start.mesh.is_none()) {
            // The original looks for the edges of a mesh that it does not have, and crashes.
            self.without_start += 1;
            return;
        }
        show_meshes(both.places.iter().map(|&(_, place)| place).collect());
        let memory = game_request(both, request, walker);
        let before = Instant::now();
        remarks::take();
        let theirs = game_path(both, &memory);
        for (times, time) in self.times.iter_mut().zip([our_time, before.elapsed()]) {
            *times = [times[0] + time, times[1].max(time)];
        }
        if let Err(difference) = compare(both, &ours, &theirs) {
            let points = ours.points.iter().zip(&theirs.points);
            let points: Vec<_> = points
                .map(|(ours, theirs)| format!("{} {} | {:?}", ours.position, ours.tangent, theirs.tangent))
                .collect();
            panic!(
                "{difference}\naround {:08X} for {request:?}\n{walker:?}\n{:?}\n{}",
                self.seed,
                ours.stops,
                points.join("\n")
            );
        }
        for remark in &remarks {
            *self.remarks.entry(remarks::pattern(&remark.text)).or_default() += 1;
        }
        let mut theirs = remarks::take();
        // To look for a way over the ground beside the meshes needs the world around them, and is not there yet.
        theirs.retain(|remark| !remark.text.to_lowercase().contains("raycast search"));
        assert!(
            remarks == theirs,
            "around {:08X} for {request:?}\n{walker:?}\nours: {remarks:#?}\ntheirs: {theirs:#?}",
            self.seed
        );
        self.compared += 1;
        match ours.outcome {
            Outcome::Complete => self.complete += 1,
            Outcome::Incomplete => self.incomplete += 1,
            Outcome::Nowhere => self.nowhere += 1,
        }
        let has = |is: fn(&PathPoint) -> bool| usize::from(ours.points.iter().any(is));
        self.with_doors += has(|point| matches!(point.action, Some(Action::Door(_))));
        self.not_loaded_to_the_end += has(|point| point.is_not_loaded);
        self.gaps += has(|point| !matches!(point.footing, Footing::Triangle(_)));
        self.points += ours.points.len();
        self.most_stops = self.most_stops.max(ours.stops.len());
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn paths_are_the_same() {
    let mut counts = Counts::default();
    /// Around these meshes, the request with this number does something that is rare: a large walker finds no way over a
    /// short stretch, and a way in water crosses a triangle that stands upright.
    const RARE: [(u32, Range<usize>); 2] = [(0x0017_66E4, 7..8), (0x0023_82FD, 12..13)];
    let usual = some_places(2000).into_iter().map(|seed| (seed, 0..30));
    for (seed, requests) in usual.chain(RARE) {
        counts.compare_around(seed, 6, requests);
    }
    println!("{counts:?}");
    let Counts { complete, incomplete, nowhere, with_doors, not_loaded_to_the_end, gaps, .. } = counts;
    let seen = [complete, incomplete, nowhere, with_doors, not_loaded_to_the_end, gaps];
    assert!(counts.compared > 100 && seen.iter().all(|&count| count > 0), "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn long_paths_are_the_same() {
    let mut counts = Counts::default();
    for seed in some_places(4000) {
        counts.compare_around(seed, 60, 0..10);
    }
    println!("{counts:?}");
    assert!(counts.complete > 5 && counts.most_stops > 10, "{counts:?}");
}

/// Gives settings that only this part of the game has other values, in both programs.
fn change_settings(both: &mut Both, random: &mut Random) {
    // Where the game has the value of each.
    const STRAIGHT_FIRST: usize = 0x1_438a_6c20;
    const CLOSEST_EDGES: usize = 0x1_438a_3318;
    const SHORT_WAY: usize = 0x1_438a_6c80;
    const LAST_RESORT: usize = 0x1_438a_5738;
    let (settings, game) = (&mut both.settings, &both.game);
    settings.straight_first = random.below(3) == 0;
    settings.closest_edges = random.between(0.0, 1500.0);
    settings.short_way = random.below(8);
    settings.last_resort = random.between(0.0, 1000.0);
    // SAFETY: the values of the settings with the same names, which are of these types.
    unsafe {
        *game.global::<bool>(STRAIGHT_FIRST) = settings.straight_first;
        *game.global::<f32>(CLOSEST_EDGES) = settings.closest_edges;
        *game.global::<u32>(SHORT_WAY) = settings.short_way;
        *game.global::<f32>(LAST_RESORT) = settings.last_resort;
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn settings_change_paths_in_the_same_way() {
    let mut counts = Counts { has_settings: true, ..Counts::default() };
    for seed in some_places(3000) {
        counts.compare_around(seed, 6, 0..30);
    }
    // For the other tests of this program.
    let _: PathSettings = game().settings(0);
    println!("{counts:?}");
    assert!(counts.complete > 20, "{counts:?}");
}
