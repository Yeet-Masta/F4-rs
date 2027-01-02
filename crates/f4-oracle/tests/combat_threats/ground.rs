//! The ground around fighters, on meshes of the game's own plugin: room, straight lines, and straight ways.

use std::{cell::Cell, ffi::c_void};

use f4_ai::combat::questions::{
    ground::{self, Floor, Line, RoomSettings},
    straight::{Care, Passerby, Walker, Way, WaySettings},
};
use f4_core::{maths::Sphere, random::Random};
use f4_navigation::{Location, Moves, Reach};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    meshes::{GameEdge, GameLocation, Ground, STAND_INS, can_cross, records, with_map},
    stage::{Actor, Object, replaced, set_player},
    world::{IS_ACTOR, answer, at, depth, float_height, radius, vector},
};

/// What stand-ins answer about a walker, beside what is in [`answer`].
mod about {
    pub const WIDTH: usize = 0xda0;
    pub const MOVES: usize = 0xda4;
    pub const FIGHTS_IN_WATER: usize = 0xda8;
    pub const GOES_OVER_WATER: usize = 0xdac;
    pub const FLIES: usize = 0xdb0;
    pub const IS_DEAD: usize = 0xdb4;
    pub const SIZE: usize = 0xdb8;
}

macro_rules! answers {
    ($($name:ident: $type:ty = $offset:ident;)*) => {$(
        unsafe extern "win64" fn $name(object: usize) -> $type {
            // SAFETY: the game gives back an object of the test.
            unsafe { at(object, about::$offset) }
        }
    )*};
}
answers! {
    width: f32 = WIDTH;
    moves: u8 = MOVES;
    fights_in_water: bool = FIGHTS_IN_WATER;
    goes_over_water: bool = GOES_OVER_WATER;
    flies: bool = FLIES;
    is_dead: bool = IS_DEAD;
    size: f32 = SIZE;
}

/// Where somebody will be, if they go on as they do.
unsafe extern "win64" fn place_later(object: usize, seconds: f32, place: *mut [f32; 3]) {
    // SAFETY: an object of the test, and room for the result.
    unsafe {
        let [now, way] = [at::<[f32; 3]>(object, 0xd0), at(object, answer::WAY)];
        place.write((Vec3::from(now) + Vec3::from(way) * seconds).to_array());
    }
}

extern "win64" fn no() -> bool {
    false
}

const FUNCTIONS: [(usize, *const c_void); 11] = [
    (0x1_40d8_6590, width as *const c_void),
    (0x1_40d8_6660, depth as *const c_void),
    (0x1_40d8_6820, float_height as *const c_void),
    (0x1_40d8_64d0, radius as *const c_void),
    (0x1_4040_8390, size as *const c_void),
    (0x1_40d7_1b70, moves as *const c_void),
    (0x1_40d7_1ad0, fights_in_water as *const c_void),
    (0x1_40d7_1b00, goes_over_water as *const c_void),
    (0x1_40d7_1b50, no as *const c_void),
    (0x1_40d7_1a00, no as *const c_void),
    (0x1_410b_2710, place_later as *const c_void),
];

/// Runs a test on many meshes, each time with a few that lead to each other.
fn on_meshes(every: usize, mut test: impl FnMut(&Game, &Ground, &mut Random)) {
    let mut game = game();
    let numbers: Vec<_> = records().keys().copied().skip(5).step_by(every).collect();
    for number in numbers {
        let Some(ground) = Ground::load(&mut game, number, 4) else { continue };
        let mut random = Random::new(number);
        let game: *mut Game = &raw mut *game;
        let functions: Vec<_> = STAND_INS.into_iter().chain(FUNCTIONS).collect();
        // SAFETY: the signatures are those of the originals. `replaced` only needs the game to itself while it puts
        // the functions there and takes them away.
        unsafe { replaced(&mut *game, &functions, || with_map(&*game, || test(&*game, &ground, &mut random))) };
    }
}

fn any_moves(random: &mut Random) -> Moves {
    [Moves::WALK, Moves::WALK | Moves::SWIM, Moves::WALK | Moves::LARGE, Moves::FLOAT][random.below(4) as usize]
}

fn same_place(ours: Vec3, theirs: [f32; 3]) -> bool {
    ours.abs_diff_eq(theirs.into(), 0.01)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn places_have_the_same_room() {
    const CAN_TRAVERSE: usize = 0x1_410b_2e20;
    const HAS_ROOM: usize = 0x1_410b_3290;
    const FIND: usize = 0x1_410b_32f0;
    type CanTraverse = unsafe extern "win64" fn(*const GameEdge, u8) -> bool;
    type HasRoom = unsafe extern "win64" fn(*const GameLocation, f32, u8) -> bool;
    type Find = unsafe extern "win64" fn(*mut GameLocation, f32, u8, *mut GameLocation) -> bool;

    let counts = [(); 4].map(|()| Cell::new(0));
    let count = |index: usize, is_so: bool| counts[index].set(counts[index].get() + usize::from(is_so));
    on_meshes(400, |game, ground, random| {
        let settings: RoomSettings = game.settings(random.below(3));
        for _ in 0..60 {
            let (place, moves) = (ground.any_place(random), any_moves(random));
            let radius = random.between(5.0, 120.0);
            for edge in place.at.edges() {
                let behind = ground::behind_edge(ground.meshes(), edge, moves);
                // SAFETY: the signature is that of the original.
                let theirs =
                    unsafe { game.function::<CanTraverse>(CAN_TRAVERSE)(&ground.edge_to_game(edge), moves.bits()) };
                assert_eq!(behind.is_some(), theirs, "{edge:?}");
                count(0, !theirs);
            }

            let position = place.position;
            let at = ground.triangle_at(position, &ground::standing(moves));
            let here = at.map(|at| Location { at, position });
            let ours = here.is_some_and(|here| ground::has_room(ground.meshes(), here, radius, moves));
            let game_place = GameLocation::unknown(position);
            // SAFETY: as above.
            let theirs = unsafe { game.function::<HasRoom>(HAS_ROOM)(&game_place, radius, moves.bits()) };
            assert_eq!(ours, theirs, "{place:?} {radius} {moves:?}");
            count(1, ours);

            let ours = here.and_then(|here| settings.find(ground, here, radius, moves));
            let (mut from, mut found) = (GameLocation::unknown(position), GameLocation::unknown(Vec3::ZERO));
            // SAFETY: as above.
            let theirs = unsafe { game.function::<Find>(FIND)(&mut from, radius, moves.bits(), &mut found) };
            let theirs = theirs.then(|| found.place(ground).unwrap());
            let is_same = match (ours, theirs) {
                (Some(ours), Some(theirs)) => ours.at == theirs.at && same_place(ours.position, theirs.position.into()),
                (None, None) => true,
                _ => false,
            };
            assert!(is_same, "{place:?} {radius} {moves:?}: {ours:?} {theirs:?}");
            count(2, ours.is_some_and(|ours| ours.position != position));
            count(3, here.is_some() && ours.is_none());
        }
    });
    let counts = counts.map(|count| count.get());
    assert!(counts.iter().all(|&count| count > 100), "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn straight_lines_end_in_the_same_place() {
    const WALK: usize = 0x1_410b_47f0;
    const WALK_OR_DROP: usize = 0x1_410b_48a0;
    const IS_OPEN: usize = 0x1_410b_4720;
    type Go = unsafe extern "win64" fn(*mut GameLocation, *const [f32; 3], *mut GameLocation) -> bool;
    type IsOpen = unsafe extern "win64" fn(*mut GameLocation, *const [f32; 3]) -> bool;

    let counts = [(); 3].map(|()| Cell::new(0));
    let count = |index: usize, is_so: bool| counts[index].set(counts[index].get() + usize::from(is_so));
    on_meshes(200, |game, ground, random| {
        for _ in 0..100 {
            let start = ground.any_place(random);
            let size = [100.0, 1000.0, 4000.0][random.below(3) as usize];
            let goal = start.position + vector(random, size);
            let mut ends = Vec::new();
            for (line, address) in [(Line::Walk, WALK), (Line::WalkOrDrop, WALK_OR_DROP)] {
                let ours = line.go(ground, start, goal);
                let (mut from, mut end) = (ground.to_game(start), GameLocation::unknown(Vec3::ZERO));
                // SAFETY: the signatures are those of the originals.
                let is_open = unsafe { game.function::<Go>(address)(&mut from, &goal.to_array(), &mut end) };
                let theirs = end.place(ground).unwrap();
                assert_eq!(ours.is_ok(), is_open, "{start:?} {goal}");
                let (Ok(ours) | Err(ours)) = ours;
                assert!(
                    ours.at == theirs.at && same_place(ours.position, theirs.position.into()),
                    "{line:?} {start:?} {goal}: {ours:?} {theirs:?}"
                );
                ends.push(ours);
                count(usize::from(is_open), true);
            }
            // SAFETY: as above.
            let is_open = unsafe { game.function::<IsOpen>(IS_OPEN)(&mut ground.to_game(start), &goal.to_array()) };
            assert_eq!(Line::Walk.go(ground, start, goal).is_ok(), is_open);
            count(2, ends[0] != ends[1]);
        }
    });
    let counts = counts.map(|count| count.get());
    assert!(counts.iter().all(|&count| count > 0), "{counts:?}");
}

/// Somebody who goes somewhere, or a thing that is moved.
fn walker(game: &Game, index: u32, random: &mut Random) -> Actor {
    let mut walker = Actor::new(game, index);
    walker.functions[0x2d0 / 8] = flies as *const c_void;
    walker.functions[0x600 / 8] = is_dead as *const c_void;
    let mut coin = |of: u32| u32::from(random.below(of) == 0);
    let coins = [coin(2), coin(3), coin(4), coin(4)];
    let moves = any_moves(random);
    let object = &mut walker.actor;
    for (offset, coin) in
        [about::FIGHTS_IN_WATER, about::GOES_OVER_WATER, about::FLIES, about::IS_DEAD].into_iter().zip(coins)
    {
        object.set(offset, coin);
    }
    object.set(0x1a, IS_ACTOR);
    object.set(about::MOVES, u32::from(moves.bits()));
    for (offset, [from, to]) in [
        (about::WIDTH, [5.0, 90.0]),
        (about::SIZE, [5.0, 90.0]),
        (answer::DEPTH, [2.0, 60.0]),
        (answer::RADIUS, [5.0, 60.0]),
        (answer::FLOAT_HEIGHT, [0.0, 20.0]),
    ] {
        object.set(offset, random.between(from, to));
    }
    walker
}

fn any_distance(random: &mut Random) -> f32 {
    [-1.0, 0.0, random.between(1.0, 100.0), random.between(100.0, 900.0)][random.below(4) as usize]
}

#[test]
#[ignore = "needs the game's executable and files"]
fn straight_ways_on_the_ground_are_the_same() {
    type Check = unsafe extern "win64" fn(usize, *const [f32; 3], *mut [f32; 3], f32) -> bool;

    let counts = [(); 4].map(|()| Cell::new(0));
    let count = |index: usize, is_so: bool| counts[index].set(counts[index].get() + usize::from(is_so));
    on_meshes(200, |game, ground, random| {
        let settings: WaySettings = game.settings(random.below(3));
        for _ in 0..100 {
            let mut person = walker(game, 1, random);
            let is_person = random.below(4) > 0;
            let mut start = ground.any_place(random).position;
            start.z += [0.0, 0.0, 170.0, 250.0][random.below(4) as usize];
            person.place(start);
            let size = [100.0, 400.0, 1500.0][random.below(3) as usize];
            let way = Way { start, end: start + vector(random, size), min_distance: any_distance(random) };
            let get = |offset| person.actor.get::<f32>(offset);
            let is = |offset| person.actor.get::<u32>(offset) != 0;
            let size = get(about::SIZE);
            let walker = if is_person {
                Walker {
                    depth: get(answer::DEPTH),
                    half_width: get(about::WIDTH) * 0.5,
                    float_height: get(answer::FLOAT_HEIGHT),
                    goes_in_water: is(about::FIGHTS_IN_WATER) || is(about::GOES_OVER_WATER),
                    flies: is(about::FLIES),
                    moves: Moves::from_bits(person.actor.get(about::MOVES)).unwrap(),
                }
            } else {
                Walker {
                    depth: size,
                    // Its size again, which counts at least as much as the smallest radius.
                    half_width: size,
                    float_height: 0.0,
                    goes_in_water: false,
                    flies: false,
                    moves: Moves::WALK | Moves::SWIM,
                }
            };
            if !is_person {
                person.actor.set(0x1a, 0x40_u8);
            }
            for (care, address) in [(Care::Sides, 0x1_410b_4a90), (Care::Middle, 0x1_410b_5890)] {
                let ours = settings.on_ground(&way, &walker, care, ground, |crossing| {
                    can_cross(crossing.to.triangle().triangle(), crossing.to.edge())
                });
                let mut end = way.end.to_array();
                // SAFETY: the signature is that of the originals.
                let is_open = unsafe {
                    let check = game.function::<Check>(address);
                    check(person.address(), &start.to_array(), &mut end, way.min_distance)
                };
                let is_same = ours.map_or(!is_open, |ours| is_open && same_place(ours, end));
                assert!(is_same, "{care:?} {way:?} {walker:?}: {ours:?} {is_open} {end:?}");
                count(0, !is_open);
                count(1, is_open && care == Care::Sides && !same_place(way.end, end));
                count(2, is_open && care == Care::Middle && !same_place(way.end, end));
                count(3, ground.triangle_at(start, &Reach::USUAL).is_none());
            }
        }
    });
    let counts = counts.map(|count| count.get());
    assert!(counts.iter().all(|&count| count > 100), "{counts:?}");
}

/// The places that everybody keeps away from, as the game has them: a table with lists of them.
struct Obstacles {
    nodes: Box<[[f32; 5]]>,
    _list: Box<[usize; 3]>,
    _buckets: Box<[[usize; 3]; 2]>,
    manager: Object,
}

impl Obstacles {
    fn new(nodes: Vec<[f32; 5]>) -> Self {
        let nodes = nodes.into_boxed_slice();
        let list = Box::new([nodes.as_ptr().expose_provenance(), nodes.len(), nodes.len()]);
        // The first place of the table is free.
        let buckets = Box::new([[0; 3], [1, list.as_ptr().expose_provenance(), 8]]);
        let mut manager = Object::new(0x60);
        manager.set(0x24, 2_u32);
        manager.set(0x28, 1_u32);
        manager.set(0x40, buckets.as_ptr());
        Self { nodes, _list: list, _buckets: buckets, manager }
    }

    /// Those that count.
    fn balls(&self) -> impl Iterator<Item = Sphere> {
        let counting = self.nodes.iter().filter(|node| node[4].to_bits() & 1 != 0);
        counting.map(|&[x, y, z, radius, _]| Sphere { center: Vec3::new(x, y, z), radius })
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn others_stop_one_in_the_same_place() {
    const PROCESS_LISTS: usize = 0x1_458c_ee98;
    const OBSTACLES: usize = 0x1_45a5_cd60;
    const CHECK: usize = 0x1_410b_6080;
    type Check = unsafe extern "win64" fn(usize, *const [f32; 3], *mut [f32; 3], f32, f32) -> bool;

    let mut game = game();
    let mut random = Random::new(7);
    let (mut stopped, mut failed, mut free) = (0, 0, 0);
    for _ in 0..3000 {
        let random = &mut random;
        let settings: WaySettings = game.settings(random.below(3));
        let mut people: Vec<_> = (1..=4).map(|index| walker(&game, index, random)).collect();
        for person in &mut people {
            person.place(vector(random, 400.0).with_z(random.between(-30.0, 30.0)));
            person.actor.set(answer::WAY, (vector(random, 100.0) * random.below(2) as f32).to_array());
        }
        if random.below(4) == 0 {
            people[0].actor.set(0x1a, 0x40_u8);
        }
        let nodes = (0..random.below(4)).map(|_| {
            let Vec3 { x, y, .. } = vector(random, 400.0);
            [x, y, random.between(-30.0, 30.0), random.between(5.0, 60.0), f32::from_bits(random.below(4))]
        });
        let obstacles = Obstacles::new(nodes.collect());
        let place = |person: &Actor| Vec3::from_array(person.actor.get(0xd0));
        // Most begin where they are.
        let start = place(&people[0]) + vector(random, 50.0) * f32::from(random.below(3) == 0);
        let end = start + vector(random, 700.0).with_z(random.between(-20.0, 20.0));
        let way = Way { start, end, min_distance: any_distance(random) };
        let speed = random.between(20.0, 400.0);

        // The player is not in the list.
        let handles: Vec<u32> = people[..3].iter().map(Actor::handle).collect();
        let mut lists = Object::new(0x60);
        lists.set(0x40, handles.as_ptr());
        lists.set(0x50, handles.len() as u32);
        set_player(&game, people[3].address());
        let mut their_end = end.to_array();
        // SAFETY: pointers in the image to objects as the function needs them, and its signature.
        let is_open = unsafe {
            *game.global::<usize>(PROCESS_LISTS) = lists.address();
            *game.global::<usize>(OBSTACLES) = obstacles.manager.address();
            let check = game.function::<Check>(CHECK);
            replaced(&mut game, &FUNCTIONS, || {
                check(people[0].address(), &start.to_array(), &mut their_end, speed, way.min_distance)
            })
        };

        let is_person = people[0].actor.get::<u8>(0x1a) == IS_ACTOR;
        let number = |person: &Actor, offset| person.actor.get::<f32>(offset);
        let half_width =
            if is_person { number(&people[0], about::WIDTH) * 0.5 } else { number(&people[0], about::SIZE) };
        let others = people[1..].iter().filter(|person| person.actor.get::<u32>(about::IS_DEAD) == 0).map(|person| {
            let body = Sphere { center: place(person), radius: number(person, answer::RADIUS) };
            let way = Vec3::from_array(person.actor.get(answer::WAY));
            Passerby { body, later: move |seconds| body.center + way * seconds }
        });
        let ours = settings.past_others(&way, half_width, speed, place(&people[0]), others, obstacles.balls());
        let is_same = ours.map_or(!is_open, |ours| is_open && same_place(ours, their_end));
        assert!(is_same, "{way:?} {speed}: {ours:?} {is_open} {their_end:?}");
        match ours {
            None => failed += 1,
            Some(ours) if ours == end => free += 1,
            Some(_) => stopped += 1,
        }
    }
    assert!(stopped > 100 && failed > 100 && free > 100, "{stopped} {failed} {free}");
}
