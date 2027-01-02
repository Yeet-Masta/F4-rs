//! Who fights whom, who can, and how much room they take up.

use std::ffi::c_void;

use f4_ai::{
    combat::questions::people::{self, Fighter, Front, Trouble},
    packages::places::{Space, Spot},
};
use f4_core::random::Random;
use f4_forms::{Link, form::FormId, zone::EncounterZone};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    stage::{Actor, Object, replaced, set_player},
    world::{IS_ACTOR, answer, at, depth, key, vector},
};

/// Where stand-ins find what they answer about somebody.
mod about {
    pub const GROUP: usize = 0xd80;
    pub const IS_ENEMY: usize = 0xd88;
    pub const TURN: usize = 0xd8c;
    pub const IS_FIGHTING: usize = 0xd90;
    pub const SEES: usize = 0xd94;
    pub const IS_ENGAGED: usize = 0xd98;
    pub const FOLLOWS_ANIMATION: usize = 0xd9c;
    pub const IS_MOBILE: usize = 0xda0;
    pub const IS_PERSISTENT: usize = 0xda4;
    pub const SCALE: usize = 0xda8;
    pub const WALLS: usize = 0xdb0;
    pub const AREAS: usize = 0xdb8;
    pub const SPACE: usize = 0xdc8;
    pub const HIGHEST: usize = 0xdd0;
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
    group: usize = GROUP;
    turn: f32 = TURN;
    sees: bool = SEES;
    follows_animation: bool = FOLLOWS_ANIMATION;
    is_mobile: bool = IS_MOBILE;
    is_persistent: bool = IS_PERSISTENT;
    scale: f32 = SCALE;
    walls: usize = WALLS;
    area_of_place: usize = AREAS;
}

/// What belongs to somebody is somebody here, and so is the state of their fight.
unsafe extern "win64" fn is_enemy(group: usize, _: usize) -> bool {
    // SAFETY: as above.
    unsafe { at(group, about::IS_ENEMY) }
}
unsafe extern "win64" fn is_fighting(controller: usize) -> bool {
    // SAFETY: a controller has somebody at 8.
    unsafe { at(at(controller, 8), about::IS_FIGHTING) }
}
unsafe extern "win64" fn is_engaged(person: usize) -> bool {
    // SAFETY: as above.
    unsafe { at(person, about::IS_ENGAGED) }
}
unsafe extern "win64" fn own_area(person: usize) -> usize {
    // SAFETY: as above.
    unsafe { at(person, about::AREAS + 8) }
}
unsafe extern "win64" fn is_loaded(place: *const bool) -> bool {
    // SAFETY: a place of the test.
    unsafe { *place }
}
unsafe extern "win64" fn highest(thing: usize, corner: *mut [f32; 4]) -> *mut [f32; 4] {
    // SAFETY: as above, and room for the result.
    unsafe { corner.write(at(thing, about::HIGHEST)) };
    corner
}
#[repr(C)]
#[derive(Clone, Copy)]
struct GameSpot {
    place: [f32; 3],
    space: usize,
}
unsafe extern "win64" fn spot(thing: usize, spot: *mut GameSpot) -> *mut GameSpot {
    // SAFETY: as above.
    unsafe { spot.write(GameSpot { place: at(thing, 0xd0), space: at(thing, about::SPACE) }) };
    spot
}

const FUNCTIONS: [(usize, *const c_void); 15] = [
    (0x1_4102_5f90, is_enemy as *const c_void),
    (0x1_40da_b8b0, turn as *const c_void),
    (0x1_4089_e230, is_fighting as *const c_void),
    (0x1_40da_a4c0, sees as *const c_void),
    (0x1_4108_d8d0, is_engaged as *const c_void),
    (0x1_40d8_9f00, follows_animation as *const c_void),
    (0x1_40d8_9ba0, is_mobile as *const c_void),
    (0x1_403f_4da0, is_persistent as *const c_void),
    (0x1_4039_0d40, is_loaded as *const c_void),
    (0x1_403f_8540, scale as *const c_void),
    (0x1_40d7_3a00, walls as *const c_void),
    (0x1_40d8_6660, depth as *const c_void),
    (0x1_4047_f500, area_of_place as *const c_void),
    (0x1_4047_f420, own_area as *const c_void),
    (0x1_4040_bcb0, spot as *const c_void),
];

/// Where somebody has the controller of their fight, whom they fight, and what they do.
const CONTROLLER: usize = 0x328;
const TARGET: usize = 0x380;
const ACTS: usize = 0x134;
/// Where an area has its flags.
const AREA_FLAGS: usize = 0x32;

/// Two people, or a person and a thing, with what belongs to them.
struct Pair {
    people: [Actor; 2],
    /// The first area is the one for what is in none.
    areas: [Object; 3],
    /// A world.
    space: Object,
    /// Controllers, and what stops people at walls.
    others: Vec<Object>,
    is_player: bool,
}

impl Pair {
    fn new(game: &Game, random: &mut Random) -> Self {
        let areas: [Object; 3] = [(); 3].map(|()| {
            let mut area = Object::new(0x60);
            (0x20..0x60).for_each(|offset| area.set(offset, 0xfb_u8));
            area.set(AREA_FLAGS, [0xfb_u8, 4][random.below(4) as usize / 3]);
            area
        });
        let space = Object::new(0x10);
        let mut others = Vec::new();
        let mut people = [1, 2].map(|index| {
            let mut person = Actor::new(game, index);
            let address = person.address();
            let object = &mut person.actor;
            for flag in [
                about::IS_ENEMY,
                about::IS_FIGHTING,
                about::SEES,
                about::IS_ENGAGED,
                about::FOLLOWS_ANIMATION,
                about::IS_MOBILE,
                about::IS_PERSISTENT,
            ] {
                object.set(flag, u32::from(random.below(3) > 0));
            }
            object.set(0x1a, if random.below(4) > 0 { IS_ACTOR } else { 0x40 });
            object.set(about::GROUP, if random.below(4) > 0 { address } else { 0 });
            object.set(about::TURN, random.between(0.0, 1.2));
            object.set(about::SCALE, random.between(0.3, 2.0));
            object.set(answer::DEPTH, random.between(10.0, 60.0));
            object.set(about::HIGHEST, vector(random, 90.0).extend(0.0).to_array());
            object.set(about::SPACE, [0, space.address()][random.below(2) as usize]);
            object.set(ACTS, [0, 1 << 9, 1 << 6, 2 << 6, !(1 << 9 | 3 << 6)][random.below(5) as usize]);
            let mut area = || [0, areas[1].address(), areas[2].address()][random.below(3) as usize];
            object.set(about::AREAS, [area(), area()]);

            let mut controller = Object::new(0x50);
            controller.set(0x48, address);
            controller.set(8, address);
            object.set(CONTROLLER, if random.below(4) > 0 { controller.address() } else { 0 });
            object.set(TARGET, random.below(4));
            // What stops somebody at walls has two of its sizes, and uses one.
            let mut walls = Object::new(0x450);
            walls.set(0x440, random.below(2) as u8);
            for offset in [0x1f0, 0x220] {
                walls.set(offset + 0x1c, random.between(1.0, 50.0));
                walls.set(offset + 0x28, random.between(1.0, 50.0));
            }
            object.set(about::WALLS, if random.below(3) > 0 { walls.address() } else { 0 });
            others.extend([controller, walls]);
            person.place(vector(random, 500.0));
            person.functions[0x790 / 8] = group as *const c_void;
            person.functions[0x4a0 / 8] = highest as *const c_void;
            person
        });
        let is_player = random.below(2) == 0;
        set_player(game, if is_player { people[0].address() } else { 8 });
        people[1].actor.set(0x1a, if random.below(2) == 0 { IS_ACTOR } else { 0x40 });
        Self { people, areas, space, others, is_player }
    }

    fn addresses(&self) -> [usize; 2] {
        self.people.each_ref().map(Actor::address)
    }

    fn is(&self, flag: usize) -> bool {
        self.people[0].actor.get::<u32>(flag) != 0
    }

    /// Whom the first one fights, and whether they can.
    fn fighter(&self) -> (Fighter, Trouble) {
        let first = &self.people[0].actor;
        let has_controller = first.get::<usize>(CONTROLLER) != 0;
        let fighter = if self.is_player {
            let is_enemy = first.get::<usize>(about::GROUP) != 0 && self.is(about::IS_ENEMY);
            Fighter::Player { is_enemy, turn: first.get(about::TURN) }
        } else {
            let target = first.get::<u32>(TARGET);
            let target = (target != 0).then(|| key(target));
            Fighter::Other { is_fighting: has_controller && self.is(about::IS_FIGHTING), target }
        };
        let acts = first.get::<u32>(ACTS);
        let trouble = Trouble {
            staggers: acts & 1 << 9 != 0,
            follows_animation: self.is_player || self.is(about::FOLLOWS_ANIMATION),
            recoils: acts & 3 << 6 != 0,
            is_immobile: !self.is(about::IS_MOBILE),
        };
        (fighter, trouble)
    }

    /// How much room each of them takes.
    fn fronts(&self) -> [Front; 2] {
        let front = |object: &Object| {
            if object.get::<u8>(0x1a) != IS_ACTOR {
                let [_, model, ..] = object.get::<[f32; 4]>(about::HIGHEST);
                return Front::Thing { model, scale: object.get(about::SCALE) };
            }
            let walls =
                self.others.iter().find(|walls| walls.address() == object.get::<usize>(about::WALLS)).map(|walls| {
                    let used = if walls.get::<u8>(0x440) != 0 { 0x220 } else { 0x1f0 };
                    walls.get::<f32>(used + 0x28) + walls.get::<f32>(used + 0x1c)
                });
            Front::Person { body: object.get(answer::DEPTH), walls }
        };
        self.people.each_ref().map(|person| front(&person.actor))
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_fight_in_the_same_way() {
    /// Where the game has the area for what is in none.
    const NO_AREA: usize = 0x1_459d_6470;
    type OfTwo = unsafe extern "win64" fn(usize, usize) -> bool;
    type OfOne = unsafe extern "win64" fn(usize) -> bool;

    let mut game = game();
    let mut random = Random::new(8);
    let mut counts = [0; 5];
    for _ in 0..3000 {
        let pair = Pair::new(&game, &mut random);
        let [one, other] = pair.addresses();
        let areas = &pair.areas;
        let destination = random.below(3) as usize;
        let is_loaded = random.below(2) == 0;
        // SAFETY: the signatures of the originals, people who have what they look at, and a pointer in the image.
        let answers = unsafe {
            *game.global::<usize>(NO_AREA) = areas[0].address();
            let (fights, engages): (OfTwo, OfTwo) = (game.function(0x1_410b_20d0), game.function(0x1_410b_21b0));
            let (exists, zone): (OfTwo, OfTwo) = (game.function(0x1_410b_23b0), game.function(0x1_410b_7960));
            let helpless: OfOne = game.function(0x1_410b_74a0);
            replaced(&mut game, &FUNCTIONS, || {
                let area = if destination == 0 { 0 } else { areas[destination].address() };
                [
                    fights(one, other),
                    engages(one, other),
                    exists(one, (&raw const is_loaded).expose_provenance()),
                    zone(one, area),
                    helpless(one),
                ]
            })
        };

        let (fighter, trouble) = pair.fighter();
        let number = |address: usize| areas.iter().position(|area| area.address() == address).unwrap_or(0);
        let link = |index: usize| Link::<EncounterZone>::new(FormId(index as u32 + 1));
        let own = pair.people[0].actor.get::<[usize; 2]>(about::AREAS).map(|area| link(number(area)));
        let flags = |area: Link<EncounterZone>| areas[area.id.0 as usize - 1].get::<u8>(AREA_FLAGS);
        let ours = [
            fighter.fights(key(2)),
            fighter.engages(
                key(2),
                || pair.is(about::SEES),
                || pair.people[0].actor.get::<usize>(CONTROLLER) != 0 && pair.is(about::IS_ENGAGED),
            ),
            people::can_be_there(pair.is(about::IS_PERSISTENT), || is_loaded),
            people::can_fight_in(link(destination), own, flags),
            trouble.is_helpless(),
        ];
        assert_eq!(ours, answers, "{fighter:?} {trouble:?} {own:?} {destination}");
        for (count, is_so) in counts.iter_mut().zip(answers) {
            *count += usize::from(is_so);
        }
    }
    assert!(counts.iter().all(|count| (100..2900).contains(count)), "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn people_take_up_as_much_room() {
    type Size = unsafe extern "win64" fn(usize) -> f32;
    type Sizes = unsafe extern "win64" fn(usize, usize) -> f32;

    let mut game = game();
    let mut random = Random::new(14);
    for _ in 0..3000 {
        let pair = Pair::new(&game, &mut random);
        let [one, other] = pair.addresses();
        // SAFETY: the signatures of the originals, for people who have what they look at.
        let sizes = unsafe {
            let reach: Size = game.function(0x1_410a_e890);
            let (extents, actors, walls): (Sizes, Sizes, Sizes) =
                (game.function(0x1_410a_e940), game.function(0x1_410a_ea20), game.function(0x1_410a_ea60));
            replaced(&mut game, &FUNCTIONS, || {
                [reach(one), extents(one, other), extents(0, other), actors(one, other), walls(one, other)]
            })
        };
        let [first, second] = pair.fronts();
        let bodies: [f32; 2] = pair.people.each_ref().map(|person| person.actor.get(answer::DEPTH));
        let ours = [
            first.reach_to_walls(),
            first.reach() + second.reach(),
            second.reach(),
            bodies[0] + bodies[1],
            first.reach_to_walls() + second.reach_to_walls(),
        ];
        assert_eq!(ours, sizes, "{first:?} {second:?}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn worlds_are_infinitely_far_apart() {
    type Between = unsafe extern "win64" fn(usize, usize) -> f32;
    type ToSpot = unsafe extern "win64" fn(usize, *const GameSpot) -> f32;
    type BetweenSpots = unsafe extern "win64" fn(*const GameSpot, *const GameSpot) -> f32;
    type ToPlace = unsafe extern "win64" fn(usize, *const [f32; 3]) -> f32;

    let mut game = game();
    let mut random = Random::new(15);
    for _ in 0..3000 {
        let pair = Pair::new(&game, &mut random);
        let [one, other] = pair.addresses();
        let goal = vector(&mut random, 500.0).to_array();
        let game_spot = GameSpot { place: goal, space: [0, pair.space.address()][random.below(2) as usize] };
        // SAFETY: as above.
        let distances = unsafe {
            let between: Between = game.function(0x1_410b_6a90);
            let to_spot: ToSpot = game.function(0x1_410b_6ad0);
            let between_spots: BetweenSpots = game.function(0x1_410b_6b00);
            let to_place: ToPlace = game.function(0x1_410b_6b10);
            replaced(&mut game, &FUNCTIONS, || {
                let mut first = GameSpot { place: [0.0; 3], space: 0 };
                spot(one, &mut first);
                [between(one, other), to_spot(one, &game_spot), between_spots(&first, &game_spot), to_place(one, &goal)]
            })
        };

        let spot_of = |place: [f32; 3], space: usize| {
            let space = (space != 0).then(|| Space::World(Link::new(FormId(1))));
            Spot { position: Vec3::from_array(place), heading: 0.0, space }
        };
        let [first, second] = pair.people.each_ref().map(|it| spot_of(it.actor.get(0xd0), it.actor.get(about::SPACE)));
        let third = spot_of(goal, game_spot.space);
        let plain = first.position.distance_squared(third.position);
        let between = |one, other| people::distance_squared(one, other).unwrap_or(f32::MAX);
        let ours = [between(&first, &second), between(&first, &third), between(&first, &third), plain];
        for (ours, theirs) in ours.into_iter().zip(distances) {
            assert!((ours - theirs).abs() <= theirs * 1e-6, "{first:?} {second:?} {third:?}: {ours} {theirs}");
        }
    }
}
