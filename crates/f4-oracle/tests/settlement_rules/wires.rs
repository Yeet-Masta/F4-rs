//! Where wires hang, and what they lead to.

use std::{
    collections::HashMap,
    ffi::{CString, c_void},
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_core::{
    maths::{
        rotation::{AngleOrder, from_angles},
        transform::Transform,
    },
    random::Random,
};
use f4_forms::{FormId, Link, placed::PowerLink};
use f4_gameplay::settlement::{
    placement::WireLimits,
    snapping::{Point, Side},
    wires::{End, Hung, Links, adopt_wires, are_wired, connect, disconnect, ends, find_ends, fixing_point, following},
};
use f4_oracle::game::Game;
use glam::{Quat, Vec3};

use crate::{
    loaded::nothing,
    original::{
        Object, array, call, change_functions, extra, id_of, known, known_form, make_thing, read, room, wire_base,
        world, write,
    },
    stage::{alone, note, pick, rarely, take_deeds, with_all, write_handle},
};

const FIRST: u32 = 0xff00_0800;
const FIRST_WIRE: u32 = 0xff00_0900;
/// What is not in the world, though something is linked to it.
const GONE: FormId = FormId(0xff00_0a00);
const THINGS: u32 = 5;
const WIRES: u32 = 7;

/// Things and wires with links, here and in the game.
struct Settlement {
    ours: HashMap<FormId, Vec<PowerLink>>,
    theirs: HashMap<FormId, Object>,
}

impl Links for Settlement {
    fn of(&self, id: FormId) -> Option<&[PowerLink]> {
        self.ours.get(&id).map(Vec::as_slice)
    }

    fn of_mut(&mut self, id: FormId) -> Option<&mut Vec<PowerLink>> {
        self.ours.get_mut(&id)
    }
}

fn thing(random: &mut Random) -> FormId {
    FormId(FIRST + random.below(THINGS))
}

fn is_wire(id: FormId) -> bool {
    (FIRST_WIRE..FIRST_WIRE + WIRES).contains(&id.0)
}

impl Settlement {
    fn new(game: &Game, random: &mut Random) -> Self {
        let base = wire_base(game);
        let plain = game.create_form(f4_formats::plugin::Tag(*b"ACTI")).unwrap().address;
        let all =
            (FIRST..FIRST + THINGS).map(|id| (id, plain)).chain((FIRST_WIRE..FIRST_WIRE + WIRES).map(|id| (id, base)));
        let theirs: HashMap<_, _> = all.map(|(id, base)| (FormId(id), make_thing(game, FormId(id), base))).collect();
        let ours = theirs.keys().map(|&id| (id, Vec::new())).collect();
        let mut this = Self { ours, theirs };
        for wire in (FIRST_WIRE..FIRST_WIRE + WIRES).map(FormId) {
            // Mostly two ends, and mostly both sides know of each other.
            for _ in 0..pick(random, &[0, 1, 2, 2, 2, 2, 3]) {
                let (end, side) = (if rarely(random, 12) { GONE } else { thing(random) }, random.below(3));
                let both = random.below(10);
                if both != 0 {
                    this.add(game, wire, end, side);
                }
                if both != 1 && end != GONE {
                    this.add(game, end, wire, side);
                }
            }
        }
        this
    }

    fn add(&mut self, game: &Game, to: FormId, object: FormId, kind: u32) {
        self.ours.get_mut(&to).unwrap().push(PowerLink { object: Some(Link::new(object)), kind });
        // `ExtraDataList::AddPowerLink` only asks for the number.
        let form = room(0x20);
        write(form, 0x14, object.0);
        call!(game, 0x1_4008_e4e0, fn(Object, Object, u32), extra(self.theirs[&to]), form, kind);
    }

    /// The links in the game must be the same as ours.
    #[track_caller]
    fn check(&self, game: &Game, what: &str) {
        for (id, thing) in &self.theirs {
            const POWER_LINKS: u8 = 0xd0;
            let data = call!(game, 0x1_4004_36a0, fn(Object, u8) -> Object, extra(*thing), POWER_LINKS);
            let theirs: Vec<[u32; 2]> = if data == 0 { Vec::new() } else { array(data, 0x18) };
            let ours: Vec<_> = self.ours[id].iter().map(|link| [link.object.unwrap().id.0, link.kind]).collect();
            assert_eq!(ours, theirs, "{what}: the links of {id}");
        }
    }

    /// Whom a handle of the game means.
    fn id_of_handle(&self, game: &Game, handle: u32) -> Option<FormId> {
        let found = self.theirs.iter().find(|(_, thing)| {
            let other = room(4);
            write_handle(game, **thing, other);
            read::<u32>(other, 0) == handle
        });
        found.map(|(id, _)| *id)
    }
}

/// What the world of physics finds, for each time that it is asked.
static TOUCHING: Mutex<Vec<Vec<Object>>> = Mutex::new(Vec::new());

fn touching() -> MutexGuard<'static, Vec<Vec<Object>>> {
    TOUCHING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `hknpWorld::getClosestPoints`: adds what was found to a list, by its place in the last answer.
extern "win64" fn find_touching(_: Object, _: Object, _: Object, collector: Object) {
    /// Where the list has its items and their number, how large one is, and where it has the body.
    const ITEMS: usize = 0x20;
    const COUNT: usize = 0x28;
    const SIZE: usize = 0x60;
    const BODY: usize = 0x40;
    let mut touching = touching();
    let found = if touching.is_empty() { Vec::new() } else { touching.remove(0) };
    let (items, count): (Object, u32) = (read(collector, ITEMS), read(collector, COUNT));
    for (place, thing) in (count..).zip(&found) {
        let bodies = bodies().len() as u32;
        write(items + place as usize * SIZE, BODY, bodies);
        bodies_mut().push(*thing);
    }
    write(collector, COUNT, count + found.len() as u32);
}

/// The references by the numbers of their bodies.
static BODIES: Mutex<Vec<Object>> = Mutex::new(Vec::new());

fn bodies() -> Vec<Object> {
    bodies_mut().clone()
}

fn bodies_mut() -> MutexGuard<'static, Vec<Object>> {
    BODIES.lock().unwrap_or_else(PoisonError::into_inner)
}

extern "win64" fn reference_of_body(_: Object, body: u32) -> Object {
    bodies()[body as usize]
}

extern "win64" fn world_of_physics(_: Object) -> Object {
    let world = room(0x80);
    write(world, 0x60, room(0x10));
    world
}

const PHYSICS: [(usize, *const c_void); 6] = [
    (0x1_403b_49a0, world_of_physics as _),
    (0x1_4151_ff30, find_touching as _),
    (0x1_4063_baf0, reference_of_body as _),
    // `hknpBSWorld::markForRead` and what undoes that.
    (0x1_41d6_d8d0, nothing as _),
    (0x1_41d6_d8f0, nothing as _),
    (0x1_41d6_d8b0, nothing as _),
];

const ROUNDS: u32 = 2_000;

#[test]
#[ignore = "needs the game's executable"]
fn wires_lead_to_the_same_things() {
    /// `SplineUtils::UpdateSpline`, which hangs a wire anew.
    const HANG: usize = 0x1_4020_0b50;
    extern "win64" fn hang(_: Object, wire: Object, from: Object, from_side: u32, to: Object, to_side: u32) -> bool {
        note((id_of(wire), id_of(from), from_side, id_of(to), to_side));
        true
    }

    let mut game = alone();
    for seed in 1..=ROUNDS {
        let mut random = Random::new(seed);
        let mut settlement = Settlement::new(&game, &mut random);
        settlement.check(&game, "new");
        let wire = FormId(FIRST_WIRE + random.below(WIRES));

        let theirs = [(); 2].map(|()| (room(4), room(4)));
        let [(first, first_side), (second, second_side)] = theirs;
        let get_ends = 0x1_4020_0a90;
        call!(
            game,
            get_ends,
            fn(Object, Object, Object, Object, Object),
            settlement.theirs[&wire],
            first,
            first_side,
            second,
            second_side
        );
        let theirs = theirs.map(|(handle, side)| {
            settlement.id_of_handle(&game, read(handle, 0)).map(|thing| End { thing, side: read(side, 0) })
        });
        assert_eq!(ends(wire, &settlement), theirs, "{seed}: the ends of {wire}");

        let moved = thing(&mut random);
        take_deeds();
        with_all(&mut game, &[(HANG, hang as _)], |game| {
            call!(game, 0x1_4020_d930, fn(Object, Object) -> bool, room(0x30), settlement.theirs[&moved]);
        });
        let ours = following(moved, &settlement).into_iter();
        let ours = ours.map(|it| (it.wire, it.moved.thing, it.moved.side, it.other.thing, it.other.side));
        assert_eq!(crate::stage::named(ours), take_deeds(), "{seed}: what follows {moved}");

        let (from, to) = (thing(&mut random), thing(&mut random));
        let side = pick(&mut random, &[Side::Any, Side::Input, Side::Output]);
        let handles = [from, to].map(|id| {
            let handle = room(4);
            write_handle(&game, settlement.theirs[&id], handle);
            handle
        });
        let wired = call!(game, 0x1_4020_09a0, fn(Object, Object, u32) -> bool, handles[0], handles[1], side as u32);
        assert_eq!(are_wired(from, to, side, is_wire, &settlement), wired, "{seed}: whether {from} and {to} are wired");

        let theirs = |id: FormId| settlement.theirs[&id];
        if random.below(2) == 0 {
            call!(game, 0x1_4020_0f50, fn(Object), theirs(wire));
            disconnect(wire, &mut settlement);
            settlement.check(&game, "disconnected");
        }
        let theirs = |id: FormId| settlement.theirs[&id];
        let ends = [from, to].map(|thing| End { thing, side: random.below(3) });
        let [first, second] = ends;
        let connect_them = 0x1_4020_0e50;
        call!(
            game,
            connect_them,
            fn(Object, u32, Object, u32, Object),
            theirs(from),
            first.side,
            theirs(to),
            second.side,
            theirs(wire)
        );
        connect(wire, ends, &mut settlement);
        settlement.check(&game, "connected");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn things_of_plugins_get_the_same_wires() {
    /// Where a reference has its cell.
    const CELL: usize = 0xb8;
    extern "win64" fn connect_power(_: Object, thing: Object, other: Object, wire: Object) {
        note((id_of(thing), id_of(other), id_of(wire)));
    }

    let mut game = alone();
    let mut functions = PHYSICS.to_vec();
    functions.push((0x1_401f_6e20, connect_power as _));
    let mut count = 0;
    for seed in 1..=ROUNDS {
        let mut random = Random::new(seed);
        let mut settlement = Settlement::new(&game, &mut random);
        bodies_mut().clear();
        let adopting = thing(&mut random);
        // The game asks at each of the three points for wires, and other things can be there too.
        let found: Vec<Vec<FormId>> = (0..3)
            .map(|_| {
                let some = |random: &mut Random| match random.below(4) {
                    0 => thing(random),
                    _ => FormId(FIRST_WIRE + random.below(WIRES)),
                };
                (0..random.below(4)).map(|_| some(&mut random)).collect()
            })
            .collect();
        *touching() = found.iter().map(|found| found.iter().map(|id| settlement.theirs[id]).collect()).collect();
        let theirs = settlement.theirs[&adopting];
        write(theirs, CELL, room(0x10));
        take_deeds();
        with_all(&mut game, &functions, |game| {
            call!(game, 0x1_4020_da30, fn(Object, Object), room(0x58), theirs);
        });
        write(theirs, CELL, 0_usize);

        let wires: Vec<_> = found.into_iter().flatten().filter(|id| is_wire(*id)).collect();
        let ours = adopt_wires(adopting, &wires, &mut settlement);
        count += ours.len();
        let ours = ours.into_iter().map(|(other, wire)| (adopting, other, wire));
        assert_eq!(crate::stage::named(ours), take_deeds(), "{seed}: what {adopting} is connected with");
        settlement.check(&game, "adopted");
    }
    assert!(count > 500, "only {count} connections");
}

#[test]
#[ignore = "needs the game's executable"]
fn wires_of_plugins_get_the_same_ends() {
    const CELL: usize = 0xb8;
    const MODEL: usize = 0x460 / 8;
    extern "win64" fn model(_: Object) -> Object {
        room(0x200)
    }

    let mut game = alone();
    let mut functions = PHYSICS.to_vec();
    // `ExtraData::GetPowerGrid`, whose answer nobody uses.
    functions.push((0x1_401f_7950, nothing as _));
    for seed in 1..=ROUNDS {
        let mut random = Random::new(seed);
        let mut settlement = Settlement::new(&game, &mut random);
        bodies_mut().clear();
        let takes_wires: Vec<_> = (0..THINGS).map(|_| random.below(4) != 0).collect();
        world().keywords.clear();
        for (id, _) in (FIRST..).zip(&takes_wires).filter(|(_, takes)| **takes) {
            let keyword = known_form(known::TAKES_WIRES);
            world().keywords.insert((settlement.theirs[&FormId(id)], keyword));
        }
        let wire = FormId(FIRST_WIRE + random.below(WIRES));
        let found = [(); 2].map(|()| (0..random.below(4)).map(|_| thing(&mut random)).collect::<Vec<_>>());
        *touching() = found.iter().map(|found| found.iter().map(|id| settlement.theirs[id]).collect()).collect();
        let known = [(); 2].map(|()| rarely(&mut random, 3).then(|| thing(&mut random)));
        let none: u32 = read(0x1_438c_ce04, 0);
        let handles = known.map(|known| {
            let handle = room(4);
            match known {
                Some(id) => write_handle(&game, settlement.theirs[&id], handle),
                None => write(handle, 0, none),
            }
            handle
        });
        let theirs = settlement.theirs[&wire];
        write(theirs, CELL, room(0x10));
        change_functions(theirs, 0, &[(MODEL, model as _)]);
        with_all(&mut game, &functions, |game| {
            let fix = 0x1_4021_9120;
            call!(game, fix, fn(Object, Object, Object, Object), room(0x58), theirs, handles[0], handles[1]);
        });
        write(theirs, CELL, 0_usize);

        let usable =
            found.map(|found| found.into_iter().filter(|id| takes_wires[(id.0 - FIRST) as usize]).collect::<Vec<_>>());
        let ours = find_ends(wire, known, [&usable[0], &usable[1]], &mut settlement);
        let theirs = handles.map(|handle| settlement.id_of_handle(&game, read(handle, 0)));
        assert_eq!(ours, theirs, "{seed}: the ends of {wire}, with {known:?} and {usable:?}");
        settlement.check(&game, "found");
    }
}

/// Where the points of both ends are.
static POINTS: Mutex<[[f32; 3]; 2]> = Mutex::new([[0.0; 3]; 2]);

#[test]
#[ignore = "needs the game's executable"]
fn wires_hang_the_same() {
    extern "win64" fn point(_: Object, side: u32, to: &mut [f32; 3]) {
        *to = POINTS.lock().unwrap_or_else(PoisonError::into_inner)[side as usize];
    }
    extern "win64" fn move_to(thing: Object, place: &[f32; 3]) {
        write(thing, crate::original::POSITION, *place);
    }

    let mut game = alone();
    let base = wire_base(&game);
    let functions: [(usize, *const c_void); 3] =
        [(0x1_4020_0080, point as _), (0x1_4040_c060, move_to as _), (0x1_40d5_f120, nothing as _)];
    for seed in 0..ROUNDS {
        let limits: WireLimits = game.settings(seed % 4);
        let mut random = Random::new(seed + 1);
        let size = pick(&mut random, &[10.0, 500.0, 2_000.0]);
        let points = [(); 2].map(|()| [(); 3].map(|()| (random.below(20_001) as f32 / 10_000.0 - 1.0) * size));
        *POINTS.lock().unwrap_or_else(PoisonError::into_inner) = points;
        let wire = make_thing(&game, FormId(FIRST_WIRE), base);
        let mut is_valid = false;
        with_all(&mut game, &functions, |game| {
            let hang = 0x1_4020_0b50;
            is_valid = call!(game, hang, fn(Object, Object, Object, u32, Object, u32) -> bool, 0, wire, 0, 0, 0, 1);
        });
        let (mut slack, mut half_extents) = (0.0_f32, [0.0_f32; 3]);
        let get = 0x1_4009_a740;
        call!(
            game,
            get,
            fn(Object, Object, &mut f32, &mut [f32; 3], Object) -> bool,
            extra(wire),
            0,
            &mut slack,
            &mut half_extents,
            0
        );

        let [from, to] = points.map(Vec3::from_array);
        let ours = Hung::between(from, to, &limits);
        assert_eq!(ours.place.to_array(), read::<[f32; 3]>(wire, crate::original::POSITION));
        assert_eq!(ours.half_extents.to_array(), half_extents);
        // The compiler put the length together in another order here than in the function that `slack` is from.
        assert!((ours.slack - slack).abs() <= slack.abs() * 1e-5, "{} here, {slack} in the game", ours.slack);
        assert_eq!(limits.problem(ours.half_extents, false, None).is_none(), is_valid, "{points:?}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn wires_are_fixed_at_the_same_points() {
    const NAMES: [&str; 4] = ["P-WS-Snap", "P-WS-Input", "P-WS-Output", "P-WS-Origin"];
    let game = alone();
    for seed in 1..=ROUNDS {
        let mut random = Random::new(seed);
        let mut number = |most: f32| (random.below(2_001) as f32 / 1_000.0 - 1.0) * most;
        let mut vector = |most: f32| Vec3::new(number(most), number(most), number(most));
        let transform =
            Transform { rotation: from_angles(AngleOrder::Zxy, vector(1.4)), translation: vector(100.0), scale: 1.0 };
        let places = [(); 4].map(|()| vector(50.0));
        let count = random.below(5) as usize;
        let points: Vec<_> = places[..count].iter().map(|place| (pick(&mut random, &NAMES), *place)).collect();
        let side = pick(&mut random, &[Side::Any, Side::Input, Side::Output]);

        let thing = make_thing(&game, FormId(FIRST), 0);
        let (model, transform_there) = (room(0x10), room(0x50));
        write(model, 0, [nothing as *const c_void; 16].to_vec().leak().as_ptr().expose_provenance());
        for (place, axis) in transform.rotation.to_cols_array_2d().into_iter().enumerate() {
            write(transform_there, place * 0x10, axis);
        }
        write(transform_there, 0x30, transform.translation.to_array());
        write(transform_there, 0x3c, transform.scale);
        let (wanted, mut found) = (side as u32, transform.translation.to_array());
        let search: [Object; 5] = [
            (&raw const wanted).expose_provenance(),
            (&raw const model).expose_provenance(),
            thing,
            (&raw mut found).expose_provenance(),
            transform_there,
        ];
        for (name, place) in &points {
            let point = room(0x40);
            let text = CString::new(*name).unwrap();
            call!(game, 0x1_41b4_1d40, fn(Object, *const i8) -> Object, point + 0x10, text.as_ptr());
            write(point, 0x28, place.to_array());
            const STOP: u32 = 0;
            if call!(game, 0x1_4020_01f0, fn(&[Object; 5], &Object) -> u32, &search, &point) == STOP {
                break;
            }
        }
        let points: Vec<_> =
            points.iter().map(|&(name, place)| Point { node: "", name, place, rotation: Quat::IDENTITY }).collect();
        let ours = fixing_point(&points, &transform, side);
        // The original adds up in another order.
        assert!(ours.distance(Vec3::from_array(found)) < 1e-3, "{seed}: {ours} here, {found:?} in the game");
    }
}
