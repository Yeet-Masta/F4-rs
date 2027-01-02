//! Areas that fighters stay in.

use f4_ai::{
    combat::{
        area::{
            Area, AreaNews, AreaSettings, Areas, Bounds, Grounds, HeldArea, HoldFacts, HoldSettings, Kind,
            StandardFacts, TargetFacts,
        },
        controller::Fighter,
        events::HoldArea,
        group::Scene,
        shapes::{Member, OrientedBox, Solid},
        state::Place,
    },
    packages::places::{self, Fixed, Presence, Space, Spot, Surroundings},
};
use f4_core::{
    maths::{AngleOrder, Sphere, rotation},
    random::Random,
};
use f4_forms::{
    Any, FormId, Link,
    cell::Cell,
    keyword::Keyword,
    placed::{self, ShapeKind},
    quest::Quest,
    world::World as Land,
};
use f4_oracle::game::{Game, game};
use f4_world::ReferenceKey;
use glam::{Vec3, Vec4};
use proptest::prelude::*;

use super::{
    buffers::{Loading, Saving},
    fight::{FIGHTER, Fight, Judge, Told, facts, fight},
    names::{NEWEST, bits, cases, handle, position, read, reference, space, written},
    original::{at, play},
    stage::{Actor, Object, Shared, replaced},
    world::{PEOPLE, PLAYER, Store, actor, who},
};

/// A shape as the game has it in memory.
type Memory = [u128; 10];

fn shape(game: &Game, kind: usize, start: usize, numbers: &[f32]) -> Memory {
    let mut memory = Object::new(0xa0);
    // SAFETY: a number in the image, which the game has given to this kind of shape.
    memory.set(2, unsafe { *game.global::<u8>(kind) });
    for (index, &number) in numbers.iter().enumerate() {
        memory.set(start + index * 4, number);
    }
    memory.get(0)
}

pub fn ball(game: &Game, ball: &Sphere) -> Memory {
    shape(game, 0x1_45a5_cfb4, 4, &ball.center.extend(ball.radius).to_array())
}

fn solid(game: &Game, solid: &Solid) -> Memory {
    match solid {
        Solid::Ball(it) => ball(game, it),
        Solid::Box(OrientedBox { axes, center, half_size }) => {
            let axes = axes.map(|axis| axis.extend(0.0).to_array()).concat();
            shape(
                game,
                0x1_45a5_cfcc,
                0x10,
                &[axes, center.to_array().to_vec(), half_size.to_array().to_vec()].concat(),
            )
        }
        _ => unreachable!("areas are balls or boxes"),
    }
}

fn some_solid(random: &mut Random, size: f32) -> Solid {
    let center = position(random, size);
    if random.below(2) == 0 {
        Solid::Ball(Sphere { center, radius: random.between(1.0, size) })
    } else {
        let angles = Vec3::new(0.0, random.signed_unit() * 0.2, random.angle());
        Solid::Box(OrientedBox {
            axes: rotation::from_angles(AngleOrder::Xyz, angles).to_cols_array_2d().map(Vec3::from),
            center,
            half_size: Vec3::from_array([(); 3].map(|()| random.between(1.0, size))),
        })
    }
}

/// Calls a virtual function of an object of the game.
///
/// # Safety
///
/// The function at this offset is an `F`.
unsafe fn function<F: Copy>(game: &Game, object: usize, offset: usize) -> F {
    // SAFETY: the caller vouches for it.
    unsafe { game.function(*at::<usize>(*at::<usize>(object) + offset)) }
}

type Move<T> = unsafe extern "win64" fn(usize, &mut T);
type One = unsafe extern "win64" fn(usize);

proptest! {
    #![proptest_config(cases(3_000))]

    /// What is in an area, and how far away it is.
    #[test]
    #[ignore = "needs the game's executable"]
    fn what_is_in_an_area(seed: u32) {
        type Make = unsafe extern "win64" fn(usize, usize, usize, &Memory);
        type Contains = unsafe extern "win64" fn(usize, &([f32; 4], usize), f32) -> bool;
        type Cut = unsafe extern "win64" fn(usize, &[f32; 3], &mut [f32; 3]) -> bool;
        type Distance = unsafe extern "win64" fn(usize, &[f32; 3]) -> f32;
        type PlaceOf = unsafe extern "win64" fn(usize, &mut ([f32; 4], usize)) -> usize;

        let mut game = game();
        super::buffers::prepare(&mut game);
        let mut random = Random::new(seed);
        let solid_here = some_solid(&mut random, 300.0);
        let bounds = Bounds { shape: Some(solid_here.into()), space: Some(space(0)) };
        // Any two addresses are two spaces.
        let spaces = [0x1000, 0x2000];
        let object = Object::new(0xe0);
        let (place, other) = (position(&mut random, 500.0), position(&mut random, 500.0));
        let (index, margin) = (random.below(2) as usize, [0.0, random.between(0.0, 200.0)][random.below(2) as usize]);
        let mut end = other.to_array();
        let mut middle = ([0.0; 4], 0);
        let address = object.address();
        // SAFETY: the constructor of `CombatAreaShape`, CheckLocation for a position and for a place, CheckStraightLine,
        // CalculateDistance and GetWorldLocation.
        let (contains, is_inside, distance) = unsafe {
            game.function::<Make>(0x1_408a_70f0)(address, 0, spaces[0], &solid(&game, &solid_here));
            let there = (place.extend(0.0).to_array(), spaces[index]);
            let contains = [0x38, 0x30].map(|offset| function::<Contains>(&game, address, offset)(address, &there, margin));
            let is_inside = function::<Cut>(&game, address, 0x40)(address, &place.to_array(), &mut end);
            let distance = function::<Distance>(&game, address, 0x58)(address, &place.to_array());
            function::<PlaceOf>(&game, address, 0x48)(address, &mut middle);
            (contains, is_inside, distance)
        };
        let there = Place { position: place, space: Some(space(index)) };
        prop_assert_eq!([bounds.contains_position(place, margin), bounds.contains(&there, margin)], contains);
        let cut = bounds.cut_way(place, other);
        prop_assert_eq!(cut.is_none(), is_inside);
        prop_assert_eq!(bits(cut.unwrap_or(other).to_array()), bits(end));
        prop_assert_eq!(bits([bounds.distance(place)]), bits([distance]));
        prop_assert_eq!((bits(bounds.place().position.to_array()), spaces[0]), (bits(&middle.0[..3]), middle.1));
    }

    /// Ways are searched for in the area in which they begin.
    #[test]
    #[ignore = "needs the game's executable"]
    fn areas_limit_the_search_for_ways(seed: u32) {
        type Make = unsafe extern "win64" fn(usize, usize, usize, &Memory);

        let mut game = game();
        super::buffers::prepare(&mut game);
        let mut random = Random::new(seed);
        let here = some_solid(&mut random, 300.0);
        let person = super::places::Person::new(&mut random);
        let fighter = super::places::Original::person(&game, 1, &super::places::Person { is_there: true, ..person.clone() });
        let (object, mut controller, mut request) = (Object::new(0xe0), Object::new(0x190), Object::new(0x168));
        controller.set(0x68, 1_u32);
        let start = position(&mut random, 500.0);
        request.set(0x10, start.to_array());
        // SAFETY: the constructor, and `SetupPathingRequest` for a request without any area.
        unsafe {
            game.function::<Make>(0x1_408a_70f0)(object.address(), controller.address(), 0x1000, &solid(&game, &here));
            super::places::with_people(&mut game, |game| {
                function::<unsafe extern "win64" fn(usize, usize)>(game, object.address(), 0x50)(
                    object.address(), request.address(),
                );
            });
        }
        let _ = fighter.address();
        let limit = Bounds { shape: Some(here.into()), space: Some(space(0)) }.search_limit(start, person.radius);
        let area: usize = request.get(0x158);
        prop_assert_eq!(limit.is_some(), area != 0);
        if let Some(Member { id, shape, is_forbidden }) = limit {
            // SAFETY: a list with one shape, which is so short that it stands in the object itself.
            let theirs = unsafe { *at::<[u32; 4]>(area + 0x18) };
            let mut ours = solid(&game, &shape.solid);
            ours[0] |= u128::from(id);
            prop_assert_eq!((ours[0] as u32, is_forbidden), (theirs[0], false));
        }
    }
}

impl Grounds for Judge {
    fn place(&self, reference: ReferenceKey) -> Option<Place> {
        let person = &self.people[handle(reference) as usize - 1];
        person.is_there.then(|| person.place())
    }
    fn standard_facts(&self, fighter: &Fighter) -> StandardFacts {
        let target = fighter.target().map(|target| {
            let (view_angle, extents) =
                facts(|facts| (facts.relations[who(target)].view_angle, facts.relations[who(target)].extents));
            TargetFacts { place: Scene::place(self, target), view_angle, extents }
        });
        StandardFacts {
            is_near: self.is_near(fighter.actor),
            is_flying: facts(|facts| facts.own.is_flying),
            fighter: Scene::place(self, fighter.actor),
            target,
        }
    }
    fn hold_facts(&self, fighter: &Fighter) -> HoldFacts {
        let own = facts(|facts| facts.own);
        HoldFacts {
            target: fighter.target().map(|target| Scene::place(self, target)),
            target_range: fighter
                .target()
                .map_or(0.0, |target| facts(|facts| facts.relations[who(target)].attack_range)),
            own_range: own.accurate_range,
            offensive_range: own.offensive_range,
            max_range: own.max_range,
            detection_range: own.detection_range,
            health: own.health,
            is_searching: IS_SEARCHING.with(std::cell::Cell::get),
        }
    }
}

thread_local! {
    static IS_SEARCHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn settings(game: &Game, seed: u32) -> AreaSettings {
    let mut shared = Shared::default();
    AreaSettings { standard: shared.vary(game, seed), hold: shared.vary(game, seed), ranged: shared.vary(game, seed) }
}

pub const PURPOSES: [HoldArea; 3] = [HoldArea::Hold, HoldArea::Preferred, HoldArea::UntilEngaged];

/// The size of an area for the constructor of `CombatAreaHoldPosition`.
pub const HELD_SIZE: usize = 0xb0;

/// Where the game has the handle of the player.
pub const PLAYER_HANDLE: usize = 0x1_45aa_4390;

/// Notes on both sides whether the group searches.
pub fn note_search(group: usize, is_searching: bool) {
    IS_SEARCHING.with(|it| it.set(is_searching));
    // SAFETY: a group of the game.
    unsafe { *at::<u32>(group + 0x98) = u32::from(is_searching) };
}

/// Areas to hold, on both sides.
pub fn held(sides: &Fight, game: &Game, random: &mut Random) -> ([Option<HeldArea>; 3], Object) {
    const SIZE: usize = HELD_SIZE;

    let mut theirs = Object::new(3 * SIZE);
    let areas = [0, 1, 2].map(|index| {
        theirs.set(index * SIZE + 2, 0xff_u8);
        if random.below(4) == 0 {
            return None;
        }
        // Around somebody who is there, or around nothing.
        let middle = Some(random.below(PEOPLE as u32) as usize);
        let middle = middle.filter(|&who| random.below(4) != 0 && sides.world.people[who].is_there);
        let place = Place { position: position(random, 600.0), space: Some(space(random.below(2) as usize)) };
        let solid_here = some_solid(random, 700.0);
        let bounds = Bounds { shape: Some(solid_here.into()), space: place.space };
        theirs.set(index * SIZE, solid(game, &solid_here));
        theirs.set(index * SIZE + 0xa0, sides.theirs.place(&place).1);
        theirs.set(index * SIZE + 0xa8, middle.map_or(0, |who| who as u32 + 1));
        Some(HeldArea { purpose: PURPOSES[index], bounds, reference: middle.map(|who| reference(who as u32 + 1)) })
    });
    (areas, theirs)
}

fn told(news: Vec<AreaNews>) -> Vec<Told> {
    news.into_iter()
        .map(|news| match news {
            AreaNews::Moved => Told::Changed,
            AreaNews::GivenUp { area, purpose } => {
                Told::GivenUp { area: area.map_or(0, handle), purpose: purpose as u32 }
            }
        })
        .collect()
}

/// The references of areas that the group of the game has lost.
pub fn lost_by_group(game: &Game, group: usize) -> Vec<u32> {
    const KEY: usize = 0x1_45ad_7328;
    // SAFETY: the board of a group, `Get` for the set of areas, and a question to it.
    unsafe {
        let board = *at::<usize>(group + 0x78);
        let set = game.function::<unsafe extern "win64" fn(usize, usize) -> usize>(0x1_40ff_e990)(board, KEY);
        let has = game.function::<unsafe extern "win64" fn(usize, &u32) -> bool>(0x1_40c2_e650);
        (1..=PEOPLE as u32).filter(|handle| set != 0 && has(set, handle)).collect()
    }
}

proptest! {
    #![proptest_config(cases(2_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn areas_change_the_same_way(seed: u32, rounds in 1_usize..8) {
        type MakeStandard = unsafe extern "win64" fn(usize, usize, &([f32; 4], usize));
        type MakeAround = unsafe extern "win64" fn(usize, usize, usize, &Memory);
        type MakeHold = unsafe extern "win64" fn(usize, usize, usize);

        let mut game = game();
        let mut random = Random::new(!seed);
        let settings = settings(&game, if seed % 3 == 0 { random.number() } else { 0 });
        let mut sides = Fight::new(&mut game, seed);
        let controller = sides.theirs.controller(FIGHTER);
        let object = Object::new(0x110);
        let address = object.address();
        let kind = random.below(4);
        let mut lost: Vec<ReferenceKey> = Vec::new();
        let clock = sides.world.clock;
        let player = reference(PLAYER as u32 + 1);
        // SAFETY: the constructors of the classes of areas, and a handle in the image.
        let mut area = unsafe {
            *game.global::<u32>(PLAYER_HANDLE) = PLAYER as u32 + 1;
            *at::<usize>(controller + 0xf8) = 0;
            match kind {
                0 => {
                    let place = Scene::place(&sides.world, actor(FIGHTER));
                    let theirs = sides.theirs.place(&place);
                    game.function::<MakeStandard>(0x1_40ff_c0d0)(address, controller, &theirs);
                    Area::standard(place, &settings.standard)
                }
                1 => {
                    let middle = random.below(PEOPLE as u32) as usize;
                    if !sides.world.people[middle].is_there {
                        return Ok(());
                    }
                    let solid_here = some_solid(&mut random, 500.0);
                    let person = sides.theirs.person(middle);
                    let cast = self::cast as *const std::ffi::c_void;
                    *at::<*const std::ffi::c_void>(*at::<usize>(person) + 0x198) = cast;
                    fight(&mut game, |game| {
                        game.function::<MakeAround>(0x1_40ff_bcf0)(address, controller, person, &solid(game, &solid_here));
                    });
                    let bounds = Bounds { shape: Some(solid_here.into()), space: sides.world.people[middle].place().space };
                    Area::following(reference(middle as u32 + 1), bounds, clock)
                }
                _ => {
                    let (ours, theirs) = held(&sides, &game, &mut random);
                    fight(&mut game, |game| {
                        game.function::<MakeHold>(0x1_40ff_ca60)(address, controller, theirs.address());
                    });
                    let Some(area) = Area::hold(ours, &lost, player, clock) else { return Ok(()) };
                    area
                }
            }
        };
        // From now on it counts.
        // SAFETY: a controller of the test.
        unsafe { *at::<usize>(controller + 0xf8) = address };

        for round in 0..rounds {
            facts(|facts| facts.told.clear());
            note_search(sides.group, random.below(3) == 0);
            let clock = sides.world.clock;
            let events = [random.below(4), random.below(PEOPLE as u32)];
            // SAFETY: a group, a controller and an area of the game, with the events that the area listens to.
            unsafe {
                // Without a target the game would look at nobody.
                let has_target = sides.fighter.target().is_some();
                let news = if !has_target {
                    Vec::new()
                } else {
                    let target = sides.fighter.target().and_then(|target| sides.squad.target(target));
                    area.update(&sides.fighter, target, &sides.world, &settings, clock)
                };
                let mut all = news;
                if has_target {
                    fight(&mut game, |game| {
                        let [start, length] = object.get::<[f32; 2]>(0x20);
                        if sides.now - start >= length && object.get::<bool>(0x2c) {
                            function::<One>(game, address, 0x60)(address);
                        }
                    });
                }
                if matches!(area.kind, Kind::Hold(_)) {
                    all.extend(hear(&mut area, events, &sides, &lost, &mut game, address));
                }
                for &news in &all {
                    if let AreaNews::GivenUp { area: Some(area), purpose: HoldArea::UntilEngaged } = news {
                        lost.push(area);
                    }
                }
                prop_assert_eq!(told(all), facts(|facts| facts.told.clone()), "round {} {:?} {:?} {:?} {:?}", round, events, area, object.get::<[f32; 2]>(0x20), (object.get::<[f32; 4]>(0x34), object.get::<[u8; 2]>(0x2c), object.get::<f32>(0xd8), sides.now));
            }
            let mut ours: Vec<_> = lost.iter().map(|&area| handle(area)).collect();
            ours.sort_unstable();
            ours.dedup();
            prop_assert_eq!(ours, lost_by_group(&game, sides.group));

            let store = Store { gone: sides.world.gone(), ..Store::default() };
            let data = written(|writer| area.save(&store, clock, writer));
            let mut saving = Saving::new();
            // SAFETY: `SaveGame`.
            unsafe { play(&mut game, |game| function::<Move<Saving>>(game, address, 0x18)(address, &mut saving)) };
            prop_assert_eq!(saving.written(), &*data, "round {} {:?}", round, area);

            let mut copies = Areas::default();
            let copy = copies.create(area.class()).unwrap();
            read(&data, |reader| copies.get_mut(copy).unwrap().load(&store, clock, reader));
            prop_assert_eq!(&written(|writer| copies.get(copy).unwrap().save(&store, clock, writer)), &data);
            let (mut loading, mut again) = (Loading::new(&data, NEWEST), Saving::new());
            let other = Object::new(0x110);
            // SAFETY: an area of the same class with nothing in it, `LoadGame` and `SaveGame`.
            unsafe {
                *at::<usize>(other.address()) = *at::<usize>(address);
                play(&mut game, |game| {
                    function::<Move<Loading<'_>>>(game, address, 0x20)(other.address(), &mut loading);
                    function::<Move<Saving>>(game, address, 0x18)(other.address(), &mut again);
                });
            }
            prop_assert_eq!(loading.position as usize, data.len());
            prop_assert_eq!(again.written(), &*data);
            sides.go_on(&game, &mut random);
        }
    }
}

extern "win64" fn cast(object: usize) -> usize {
    object
}

/// Lets an area hear of something, on both sides.
///
/// # Safety
///
/// `address` is an area of the game to hold.
unsafe fn hear(
    area: &mut Area,
    [kind, who]: [u32; 2],
    sides: &Fight,
    lost: &[ReferenceKey],
    game: &mut Game,
    address: usize,
) -> Vec<AreaNews> {
    type Hear = unsafe extern "win64" fn(&[usize; 2], *const u8);

    // What is meant is the object itself, and not something at a distance from it.
    let delegate = [address, u32::MAX as usize];
    let person = sides.theirs.person(who as usize);
    // SAFETY: what the game calls for the three kinds of events. Each begins with what the area looks at.
    unsafe {
        match kind {
            0 => {
                let event = [person, 0];
                fight(game, |game| game.function::<Hear>(0x1_40ff_e4a0)(&delegate, event.as_ptr().cast()));
                area.hear_death(sides.world.people[who as usize].position)
            }
            1 => {
                let event = [sides.group, 0];
                fight(game, |game| game.function::<Hear>(0x1_40ff_e510)(&delegate, event.as_ptr().cast()));
                area.hear_merge(lost)
            }
            2 => {
                let handle = who % 4;
                let purpose = PURPOSES[(who / 3) as usize % 3];
                let event = [0, 0, handle, purpose as u32];
                fight(game, |game| game.function::<Hear>(0x1_40ff_e590)(&delegate, event.as_ptr().cast()));
                area.hear_given_up((handle != 0).then(|| reference(handle)), purpose)
            }
            _ => Vec::new(),
        }
    }
}

/// Knows a single reference, and its shape if it has one.
struct Somewhere(Presence);

impl Surroundings for Somewhere {
    fn reference(&self, _: FormId) -> Option<ReferenceKey> {
        None
    }
    fn id(&self, _: ReferenceKey) -> Option<FormId> {
        None
    }
    fn presence(&self, _: ReferenceKey) -> Option<Presence> {
        Some(self.0)
    }
    fn linked(&self, _: ReferenceKey, _: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        None
    }
    fn origin(&self, _: ReferenceKey) -> Option<Spot> {
        None
    }
    fn package_start(&self, _: ReferenceKey) -> Spot {
        unreachable!("nobody asks for it")
    }
    fn alias(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }
    fn alias_member(&self, _: Link<Quest>, _: u32, _: u32) -> Option<ReferenceKey> {
        None
    }
    fn alias_marker(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }
    fn space(&self, _: Link<Cell>) -> Option<Space> {
        None
    }
    fn entrance(&self, _: Link<Cell>) -> Vec3 {
        unreachable!("nobody asks for it")
    }
    fn land(&self, world: Link<Land>) -> Link<Land> {
        world
    }
    fn ground(&self, _: ReferenceKey, _: Vec3, _: f32, _: f32) -> Option<Vec3> {
        None
    }
    fn is_in_trigger(&self, _: ReferenceKey, _: ReferenceKey) -> Option<bool> {
        None
    }
}

/// What the game asks a place of a package, and what the stand-ins answer.
#[repr(C)]
struct PlaceOfPackage {
    functions: *const [*const std::ffi::c_void; 0x14],
    handle: u32,
    radius: f32,
    place: [f32; 4],
    space: usize,
    primitive: [u32; 8],
}

mod named {
    use super::PlaceOfPackage;

    pub extern "win64" fn radius(place: &PlaceOfPackage) -> f32 {
        place.radius
    }
    pub extern "win64" fn place(place: &PlaceOfPackage, to: &mut ([f32; 3], usize)) -> bool {
        (to.0, to.1) = ([place.place[0], place.place[1], place.place[2]], place.space);
        true
    }
    pub extern "win64" fn reference(place: &PlaceOfPackage) -> &u32 {
        &place.handle
    }
    /// What a reference has behind everything else is its shape, or nothing.
    pub extern "win64" fn shape(shape: usize) -> usize {
        shape
    }
}

proptest! {
    #![proptest_config(cases(1_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn positions_that_packages_name(seed: u32) {
        type Make = unsafe extern "win64" fn(usize, usize);

        let mut game = game();
        super::buffers::prepare(&mut game);
        let mut random = Random::new(seed);
        let settings: HoldSettings = game.settings(seed % 5);
        let (position, angle) = (position(&mut random, 900.0), Vec3::new(0.0, 0.1, random.angle()));
        let size = Vec3::from_array([(); 3].map(|()| random.between(1.0, 900.0)));
        let kind = [None, Some(ShapeKind::Box), Some(ShapeKind::Sphere)][random.below(3) as usize];
        let radius = random.between(0.0, 900.0);
        let mut room = Object::new(0x80);
        room.set(0x40, 1_u8);
        room.set(0x1a, 0x3f_u8);
        room.set(0x14, 0x201_u32);

        let mut thing = Actor::new(&game, 5);
        thing.place(position);
        thing.actor.set(0xc0, angle.to_array());
        thing.actor.set(0xb8, room.address());
        let mut functions = [std::ptr::null(); 0x14];
        functions[0x58 / 8] = named::radius as *const std::ffi::c_void;
        functions[0x80 / 8] = named::place as *const std::ffi::c_void;
        functions[0x90 / 8] = named::reference as *const std::ffi::c_void;
        let mut primitive = [0; 8];
        if let Some(kind) = kind {
            primitive[2] = if kind == ShapeKind::Box { 1 } else { 2 };
            primitive[3..6].copy_from_slice(&size.to_array().map(f32::to_bits));
        }
        let place = PlaceOfPackage {
            functions: &functions,
            handle: if kind.is_some() { 5 } else { 0 },
            radius,
            place: position.extend(0.0).to_array(),
            space: room.address(),
            primitive,
        };
        thing.actor.set(0x100, if kind.is_some() { std::ptr::from_ref(&place.primitive).expose_provenance() } else { 0 });
        let theirs = Object::new(0xb0);
        let stand_ins = [
            (0x1_4009_3a10, named::shape as *const std::ffi::c_void),
            (0x1_4040_f1d0, space_of_thing as _),
        ];
        let pointer = std::ptr::from_ref(&*game);
        ROOM.with(|it| it.set(room.address()));
        // SAFETY: GetPrimitive and GetSpace are replaced, and then the constructor of an area to hold.
        unsafe {
            replaced(&mut game, &stand_ins, || {
                (*pointer).function::<Make>(0x1_40ff_c6f0)(
                    theirs.address(), std::ptr::from_ref(&place).expose_provenance(),
                );
            });
        }

        let shape = kind.map(|kind| placed::Shape { kind, size, color: Vec4::ZERO });
        let world = Somewhere(Presence {
            position, angle, scale: 1.0, cell: None, space: Some(space(1)), is_cell_loaded: true, base: None::<Link<Any>>,
            kind: places::Kind::Object, shape, radius: 0.0, is_absent: false, can_move: false, floats: false,
        });
        let area = if kind.is_some() {
            places::Area::Trigger(places::Trigger::new(reference(5), &world))
        } else {
            places::Area::Fixed(Fixed { position, space: Some(space(1)), radius, heading: None, prefers_soft_path: false })
        };
        let ours = HeldArea::new(HoldArea::Hold, &area, &world, &settings).unwrap();
        let memory = solid(&game, &ours.bounds.shape.unwrap().solid);
        // Of a box, the game multiplies the sines and cosines for its axes in another order than `glam`.
        let (used, tolerance) = if kind == Some(ShapeKind::Box) { (0x16, 1.0e-6) } else { (5, 0.0) };
        let numbers = |memory: Memory| memory.map(u128::to_le_bytes).concat().as_chunks::<4>().0[..used].to_vec();
        let (ours_in_memory, theirs_in_memory) = (numbers(memory), numbers(theirs.get(0)));
        prop_assert_eq!(ours_in_memory[0], theirs_in_memory[0]);
        let axes = 4..16;
        // Nothing is between the kind of a box and its axes, and behind each axis. The game leaves there what was on its
        // stack.
        let is_unused = |index: usize| kind == Some(ShapeKind::Box) && [1, 2, 3, 7, 11, 15].contains(&index);
        let numbers = ours_in_memory.iter().zip(&theirs_in_memory).enumerate().skip(1);
        for (index, (one, other)) in numbers.filter(|&(index, _)| !is_unused(index)) {
            let (one, other) = (f32::from_le_bytes(*one), f32::from_le_bytes(*other));
            let tolerance = if axes.contains(&index) { tolerance } else { 0.0 };
            prop_assert!((one - other).abs() <= tolerance, "{} and {} at {}", one, other, index);
        }
        prop_assert_eq!(theirs.get::<usize>(0xa0), room.address());
        prop_assert_eq!(theirs.get::<u32>(0xa8), ours.reference.map_or(0, handle));
    }
}

thread_local! {
    static ROOM: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

extern "win64" fn space_of_thing(_: usize) -> usize {
    ROOM.with(std::cell::Cell::get)
}
