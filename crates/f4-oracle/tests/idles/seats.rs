//! Places at furniture: where somebody gets in and out, and with which idle they get up.

use std::{
    f32::consts::{PI, TAU},
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_core::{maths::Transform, random::Random};
use f4_forms::{FormId, Link, activator::Marker, keyword::Keyword};
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_world::furniture::{Met, Passage, Place, Site, Steps, Sweep, Use, Way, nearest_exit};
use glam::{Mat3, Quat, Vec3};

use crate::{
    original::{Address, Replaced, Scrap, Text, field, functions, object},
    plugins::{Seat, plugins},
};

/// The smallest way of the game to say "none" for a time.
const NEVER: f32 = f32::MAX;

/// A made-up animation into furniture or out of it.
#[derive(Clone, Copy, Debug)]
struct Made {
    /// Its number, which is the address of its idle for the game.
    idle: Address,
    /// Where it leads and how it turns, if anybody knows.
    end: Option<(Vec3, Quat)>,
    steps: Steps,
}

impl Made {
    fn way(&self) -> Option<Way<Address>> {
        let (end, turn) = self.end?;
        Some(Way { idle: self.idle, end, turn, steps: self.steps })
    }
}

/// What the stand-ins look at.
#[derive(Default)]
struct Scene {
    seed: u32,
    /// Labels of who uses it.
    labels: Vec<FormId>,
    /// Whether the furniture has the label that nothing can be in the way.
    passes_through: bool,
    furniture: Address,
    /// How often ways were asked for. Each time there are others.
    asked: u32,
    /// For which entries, and for which action.
    filters: Vec<(u32, u32)>,
    passages: Vec<Passage>,
    /// How often somebody looked for ground.
    looked: u32,
    width: f32,
    height: f32,
    /// What the ball has met, and what physics was asked for.
    met: Vec<Met>,
    sweep: Option<Sweep>,
    objects: Vec<(Met, Address)>,
}

static SCENE: Mutex<Option<Scene>> = Mutex::new(None);

fn with_scene<R>(action: impl FnOnce(&mut Scene) -> R) -> R {
    let mut scene: MutexGuard<'_, Option<Scene>> = SCENE.lock().unwrap_or_else(PoisonError::into_inner);
    action(scene.get_or_insert_default())
}

/// The ways for the `asked`th question.
fn ways(seed: u32, asked: u32) -> Vec<Made> {
    let random = &mut Random::new(seed.wrapping_mul(64) + asked);
    let count = random.below(8);
    let number = |random: &mut Random, most: f32| (random.below(2001) as f32 / 1000.0 - 1.0) * most;
    (0..count)
        .map(|index| {
            let turn = [number(random, PI), number(random, PI), number(random, PI)];
            // Most only turn about the vertical axis.
            let turn = match random.below(4) {
                0 => Quat::from_euler(glam::EulerRot::XYZ, turn[0], turn[1] * 0.45, turn[2]),
                _ => Quat::from_rotation_z(turn[2]),
            };
            let end = Vec3::new(number(random, 120.0), number(random, 120.0), number(random, 20.0));
            let mut step = || (random.below(3) == 0).then(|| index as f32 * 0.1);
            let steps = Steps { left: step(), right: step() };
            Made {
                idle: 0x10_0000 + (asked * 16 + index) as usize,
                end: (random.below(6) > 0).then_some((end, turn)),
                steps,
            }
        })
        .collect()
}

/// Whether something is in the way the `index`th time that somebody looks.
fn is_blocked(seed: u32, index: usize) -> bool {
    Random::new(seed ^ (index as u32 + 1).wrapping_mul(0x9e37_79b9)).below(4) == 0
}

/// Stands for `HasKeyword` of who uses it.
extern "win64" fn user_has(_: Address, label: Address, _: Address) -> bool {
    with_scene(|scene| scene.labels.iter().any(|known| known.0 as usize == label))
}

/// Stands for `HasKeyword` of furniture, which is only asked for labels that the test does not have: they are 0.
extern "win64" fn furniture_has(_: Address, _: Address, _: Address) -> bool {
    with_scene(|scene| scene.passes_through)
}

extern "win64" fn width(_: Address) -> f32 {
    with_scene(|scene| scene.width)
}

extern "win64" fn height(_: Address) -> f32 {
    with_scene(|scene| scene.height)
}

/// An `InteractionData`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Interaction {
    /// The heap of its list of clips, which is empty. So here is which way it is.
    way: u32,
    _a: [u32; 7],
    graph: u64,
    name: Address,
    idle: Address,
}

const _: () = assert!(size_of::<Interaction>() == 0x38);

/// Stands for `CollectInteractionData`.
unsafe extern "win64" fn collect(
    _race: Address,
    _sex: i32,
    _is_first_person: bool,
    role: u32,
    action: u32,
    _user: Address,
    _furniture: Address,
    entries: *const u32,
    found: *mut Scrap<Interaction>,
) -> bool {
    /// `FurnitureRole`.
    const FURNITURE: u32 = 2;
    assert_eq!(role, FURNITURE);
    with_scene(|scene| {
        // SAFETY: the game passes its filter, which begins with the bits for entries.
        scene.filters.push((unsafe { entries.read() }, action));
        let asked = scene.asked;
        scene.asked += 1;
        let ways = ways(scene.seed, asked);
        let list: Vec<_> = (0..)
            .zip(&ways)
            .map(|(index, way)| Interaction {
                way: asked << 8 | index,
                _a: [0; 7],
                graph: u64::from(index),
                name: 0,
                idle: way.idle,
            })
            .collect();
        // SAFETY: the game has made room for 9.
        unsafe { (*found).fill(&list) };
        !list.is_empty()
    })
}

fn way_of(clips: Address) -> Made {
    // SAFETY: the game passes the list of clips of an `Interaction`.
    let way: u32 = unsafe { field(clips, 0) };
    with_scene(|scene| ways(scene.seed, way >> 8)[(way & 0xff) as usize])
}

extern "win64" fn end_time(_: Address) -> f32 {
    1.0
}

/// Stands for `SumAnimationDataToTime`.
unsafe extern "win64" fn end_of_way(clips: Address, _: f32, place: *mut Vec3, turn: *mut [f32; 4]) -> bool {
    let Some((end, rotation)) = way_of(clips).end else { return false };
    // SAFETY: the game passes places for both.
    unsafe {
        place.write(end);
        let [x, y, z, w] = rotation.to_array();
        turn.write(quaternion([w, x, y, z]));
    }
    true
}

/// A `NiQuaternion`, from its parts beginning with the real one.
fn quaternion([w, x, y, z]: [f32; 4]) -> [f32; 4] {
    [w, x, y, z]
}

/// Stands for `GetEventTimeFromClipData`.
unsafe extern "win64" fn event_time(clips: Address, event: *const Text, time: *mut f32, _: bool) -> bool {
    /// Where the game has the name of the event for the left foot.
    const LEFT: Address = 0x1_458d_5310;
    let steps = way_of(clips).steps;
    let found = if event.addr() == LEFT { steps.left } else { steps.right };
    if let Some(found) = found {
        // SAFETY: the game passes a place for it.
        unsafe { time.write(found) };
    }
    found.is_some()
}

/// Stands for `SphereCast`.
unsafe extern "win64" fn is_in_the_way(from: *const Vec3, to: *const Vec3, is_entry: bool, furniture: Address) -> bool {
    // SAFETY: the game passes two points.
    let passage = unsafe { Passage { from: *from, to: *to, is_entry } };
    with_scene(|scene| {
        assert_eq!(furniture, scene.furniture);
        scene.passages.push(passage);
        is_blocked(scene.seed, scene.passages.len())
    })
}

extern "win64" fn yes() -> bool {
    true
}

extern "win64" fn nothing() -> usize {
    0
}

/// Where somebody can walk near a point, the `index`th time that somebody looks: right there, somewhere else or nowhere.
fn ground(seed: u32, index: u32, point: Vec3) -> Option<Vec3> {
    let random = &mut Random::new(seed ^ index.wrapping_mul(0x5851_f42d));
    match random.below(5) {
        0 => None,
        1 | 2 => Some(point + Vec3::new(random.below(60) as f32, 5.5, -40.0)),
        _ => Some(point + Vec3::new(1.0, 2.0, 9.0)),
    }
}

/// Stands for `FindClosestPointOnNavmesh`.
unsafe extern "win64" fn nearest_ground(_: Address, _: Address, point: *const Vec3, found: *mut Vec3) -> bool {
    // SAFETY: the game passes a point and a place for another one.
    unsafe {
        let Some(ground) = with_scene(|scene| {
            scene.looked += 1;
            ground(scene.seed, scene.looked, *point)
        }) else {
            return false;
        };
        found.write(ground);
    }
    true
}

/// Stands for `GetOrientation`: whoever uses it stands upright.
unsafe extern "win64" fn orientation(user: Address, rotation: *mut [[f32; 4]; 3]) -> *mut [[f32; 4]; 3] {
    // SAFETY: the game passes our user and a place for a matrix.
    unsafe {
        let turned = upright(field(user, HEADING));
        rotation.write([turned.x_axis, turned.y_axis, turned.z_axis].map(|axis| axis.extend(0.0).to_array()));
    }
    rotation
}

fn upright(heading: f32) -> Mat3 {
    Mat3::from_rotation_z(-heading)
}

/// Where something in the world has its heading, its position and its base.
const HEADING: usize = 0xc8;
const POSITION: usize = 0xd0;
const BASE: usize = 0xe0;
/// Where it has its size, in hundredths.
const SCALE: usize = 0x108;
/// Where it has the table of functions for labels.
const LABELS: usize = 0x50;

struct Stage {
    _replaced: Replaced,
    user: Box<Memory>,
    furniture: Box<Memory>,
}

impl Stage {
    fn new(game: &mut Game) -> Self {
        // SAFETY: these stand for functions with the same signatures, which are named there.
        let _replaced = unsafe {
            Replaced::new(
                game,
                &[
                    (0x1_4019_9140, collect as *const _),
                    (0x1_4080_0140, end_time as *const _),
                    (0x1_407f_fe10, end_of_way as *const _),
                    (0x1_4080_0120, event_time as *const _),
                    (0x1_4047_c9a0, yes as *const _),     // IsFurniture
                    (0x1_4040_f290, nothing as *const _), // GetWorldspace
                    (0x1_4076_c2b0, yes as *const _),     // GetPathingCell
                    (0x1_4076_8b20, nearest_ground as *const _),
                    (0x1_4040_8790, orientation as *const _),
                ],
            )
        };
        let mut user = object(0x40, functions(&[(0x338, width as *const _), (0x340, height as *const _)]));
        user.set(LABELS, functions(&[(8, user_has as *const _)]));
        let mut furniture = object(0x40, functions(&[]));
        furniture.set(LABELS, functions(&[(8, furniture_has as *const _)]));
        Self { _replaced, user, furniture }
    }

    /// Puts furniture and somebody into the world.
    fn set(&mut self, random: &mut Random, seed: u32, seat: &Seat, form: Address) -> (Site<'static>, Transform)
    where
        Seat: 'static,
    {
        // SAFETY: the plugins stay for as long as the process.
        let record = unsafe { &*std::ptr::from_ref(&seat.record) };
        let mut number = |most: u32| random.below(most * 20) as f32 / 10.0 - most as f32;
        let position = Vec3::new(number(4000), number(4000), number(900));
        let heading = number(6);
        let user_at = position + Vec3::new(number(200), number(200), number(20));
        let user_heading = number(6);
        let user_scale = [1.0, 1.0, 0.5, 1.25][(seed % 4) as usize];
        self.furniture.set(BASE, form);
        self.furniture.set(HEADING, heading);
        self.furniture.set(POSITION, position);
        self.furniture.set(SCALE, 150_u16);
        self.user.set(HEADING, user_heading);
        self.user.set(POSITION, user_at);
        self.user.set(SCALE, (user_scale * 100.0) as u16);
        let markers = &record.markers;
        let labels = markers.iter().filter_map(|marker| marker.keyword).filter(|_| random.below(2) == 0);
        let labels: Vec<FormId> = labels.map(|label| label.id).collect();
        with_scene(|scene| {
            *scene = Scene {
                seed,
                labels,
                passes_through: seed % 5 == 0,
                furniture: self.furniture.address(),
                width: 40.0,
                height: 128.0,
                ..Scene::default()
            };
        });
        let user = Transform { rotation: upright(user_heading), translation: user_at, scale: user_scale };
        (Site { furniture: record, position, heading, user_scale }, user)
    }
}

/// Points of a place as the game has them: an `EntryPoint`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    position: [f32; 4],
    idle: Address,
    graph: u64,
    heading: f32,
    left: f32,
    right: f32,
    _a: u32,
}

/// A `MarkerData`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Points {
    marker: u32,
    _heap: u32,
    _a: [u32; 0],
    list: [Address; 4],
}

const _: () = assert!(size_of::<Point>() == 0x30 && size_of::<Points>() == 0x28);

impl Points {
    fn read(&self) -> Vec<Point> {
        // SAFETY: the game has made this list, with its items at 8 and their number at 0x18.
        unsafe {
            let list = std::ptr::from_ref(&self.list).addr();
            let (items, count): (Address, u32) = (field(list, 8), field(list, 0x18));
            (0..count as usize).map(|index| field(items, index * size_of::<Point>())).collect()
        }
    }
}

/// Whether two angles are nearly the same. The game has a fast stand-in for the arc tangent.
fn is_same_angle(one: f32, other: f32) -> bool {
    let between = (one - other).rem_euclid(TAU);
    between.min(TAU - between) < 0.002
}

fn is_near(one: Vec3, other: Vec3) -> bool {
    one.abs_diff_eq(other, 0.02)
}

fn check_places(ours: &[Place<Address>], theirs: &[Points]) {
    let places = |index: usize| theirs.get(index).map(|points| points.marker as usize);
    for (index, place) in ours.iter().enumerate() {
        assert_eq!(Some(place.marker), places(index));
        let points = theirs[index].read();
        assert_eq!(place.entries.len(), points.len());
        for (entry, point) in place.entries.iter().zip(points) {
            let position = Vec3::from_slice(&point.position);
            assert_eq!(entry.idle, point.idle);
            assert!(is_near(entry.position, position), "{entry:?} {position}");
            assert!(is_same_angle(entry.heading, point.heading), "{entry:?} {}", point.heading);
            let steps = [entry.steps.left, entry.steps.right].map(|time| time.unwrap_or(NEVER));
            assert_eq!(steps, [point.left, point.right]);
        }
    }
    assert_eq!(ours.len(), theirs.len());
}

fn has_label(label: Link<Keyword>) -> bool {
    with_scene(|scene| scene.labels.contains(&label.id))
}

#[test]
#[ignore = "needs the game and its files"]
fn places_at_furniture_are_the_same() {
    type Places = unsafe extern "win64" fn(Address, Address, i32, bool, bool, Address, *mut Scrap<Points>) -> bool;
    type Nearest = unsafe extern "win64" fn(Address, Address, i32, bool, Address, i32, *mut Vec3) -> bool;
    const ENTRIES: usize = 0x1_4019_b1c0;
    const EXITS: usize = 0x1_4019_b2d0;
    const NEAREST: usize = 0x1_4019_b7b0;
    const SWEEP: usize = 0x1_4019_a200;

    let mut game = game();
    let mut stage = Stage::new(&mut game);
    let (mut points, mut markers, mut fallbacks) = (0, 0, 0);
    let random = &mut Random::new(5);
    let seats = &plugins().seats;
    // SAFETY: the signature of `SphereCast`.
    unsafe {
        game.with_replaced(SWEEP, is_in_the_way as *const _, |game| {
            for (index, seat) in seats.iter().enumerate() {
                let form = game.load_form(seat.tag, seat.version, &seat.data).address;
                for round in 0..4 {
                    let seed = index as u32 * 4 + round;
                    let (site, user) = stage.set(random, seed, seat, form);
                    let places = [stage.user.address(), stage.furniture.address()];
                    for (function, action) in [(ENTRIES, 138), (EXITS, 139)] {
                        with_scene(|scene| {
                            scene.asked = 0;
                            scene.filters.clear();
                            scene.passages.clear();
                        });
                        let mut theirs = Scrap::empty();
                        let any = game.function::<Places>(function)(
                            places[0],
                            0,
                            0,
                            false,
                            false,
                            places[1],
                            &raw mut theirs,
                        );
                        assert_eq!(any, !theirs.items().is_empty());
                        let (filters, theirs_passages, is_open) =
                            with_scene(|scene| (scene.filters.clone(), scene.passages.clone(), scene.passes_through));
                        let (mut asked, mut our_filters, mut passages) = (0, Vec::new(), Vec::new());
                        let ways = |_: usize, marker: &Marker| {
                            asked += 1;
                            our_filters.push((marker.entries, action));
                            ways(seed, asked - 1).iter().filter_map(Made::way).collect()
                        };
                        let blocked = |passage: &Passage| {
                            !is_open && {
                                passages.push(*passage);
                                is_blocked(seed, passages.len())
                            }
                        };
                        let ours = if function == ENTRIES {
                            site.entries(has_label, ways, blocked)
                        } else {
                            site.exits(has_label, ways, blocked)
                        };
                        check_places(&ours, theirs.items());
                        assert_eq!(our_filters, filters);
                        assert_eq!(passages.len(), theirs_passages.len());
                        for (ours, theirs) in passages.iter().zip(&theirs_passages) {
                            assert!(
                                is_near(ours.from, theirs.from) && is_near(ours.to, theirs.to),
                                "{ours:?} {theirs:?}"
                            );
                            assert_eq!(ours.is_entry, theirs.is_entry);
                        }
                        points += ours.iter().map(|place| place.entries.len()).sum::<usize>();
                        markers += ours.len();
                        if function == EXITS {
                            let marker =
                                (round % 2 == 0).then(|| random.below(seat.record.markers.len() as u32) as usize);
                            with_scene(|scene| {
                                scene.asked = 0;
                                scene.passages.clear();
                            });
                            let mut theirs = Vec3::ZERO;
                            let occupied = marker.map_or(-1, |marker| marker as i32);
                            let found = game.function::<Nearest>(NEAREST)(
                                places[0],
                                0,
                                0,
                                false,
                                places[1],
                                occupied,
                                &raw mut theirs,
                            );
                            let mut is_fallback = false;
                            let ours = nearest_exit(&ours, marker, &user, || {
                                is_fallback = true;
                                self::ways(seed, asked).first().and_then(Made::way)
                            });
                            fallbacks += usize::from(is_fallback);
                            assert_eq!(ours.is_some(), found);
                            assert!(ours.is_none_or(|ours| is_near(ours, theirs)), "{ours:?} {theirs}");
                        }
                    }
                }
            }
        });
    }
    println!("{} seats, {markers} places, {points} points, {fallbacks} times none near", seats.len());
    assert!(seats.len() > 500 && points > 10_000 && fallbacks > 500);
}

#[test]
#[ignore = "needs the game and its files"]
fn people_get_up_with_the_same_idle() {
    type GetUp = unsafe extern "win64" fn(Address, Address, i32, bool, Address, *const Memory) -> Address;
    const SWEEP: usize = 0x1_4019_a200;
    /// `SelectGetUpIdle`.
    const GET_UP: usize = 0x1_4019_a8e0;

    let mut game = game();
    let mut stage = Stage::new(&mut game);
    let random = &mut Random::new(8);
    let seats = &plugins().seats;
    let (mut with_steps, mut plain, mut none) = (0, 0, 0);
    // SAFETY: the signatures of `SphereCast` and `SelectGetUpIdle`.
    unsafe {
        game.with_replaced(SWEEP, is_in_the_way as *const _, |game| {
            for seed in 0..12_000 {
                let seat = &seats[random.below(seats.len() as u32) as usize];
                let (site, _) = stage.set(random, seed, seat, 0);
                let marker = &seat.record.markers[random.below(seat.record.markers.len() as u32) as usize];
                let mut original = Memory::new();
                original.set(0, marker.position);
                original.set(0x18, marker.heading);
                original.set(0x1c, marker.entries);
                let theirs = game.function::<GetUp>(GET_UP)(
                    stage.user.address(),
                    0,
                    0,
                    false,
                    stage.furniture.address(),
                    &raw const *original,
                );
                let made = ways(seed, 0);
                let is_open = with_scene(|scene| scene.passes_through);
                let (mut looked, mut passages) = (0, 0);
                let ours = site.way_up(
                    marker,
                    made.iter().filter_map(Made::way),
                    |point| {
                        looked += 1;
                        ground(seed, looked, point)
                    },
                    |_| {
                        passages += 1;
                        !is_open && is_blocked(seed, passages)
                    },
                );
                assert_eq!(ours.unwrap_or(0), theirs, "{seed} {made:?}");
                match made.iter().find(|way| Some(way.idle) == ours) {
                    Some(way) if way.steps == Steps::default() => plain += 1,
                    Some(_) => with_steps += 1,
                    None => none += 1,
                }
            }
        });
    }
    println!("{plain} without steps, {with_steps} with steps, {none} times none");
    assert!(plain > 2_000 && with_steps > 1_000 && none > 500);
}

/// Stands for `castShape`, and gives the made-up hits.
unsafe extern "win64" fn cast_shape(_: Address, query: Address, _: Address, hits: Address) {
    /// Meters in a unit of the game.
    const SCALE: f32 = 1.0 / 69.991_25;
    // SAFETY: the game passes its query, with a ball, and a place for ten hits.
    unsafe {
        let shape: Address = field(query, 0x20);
        let radius: f32 = field(shape, 0x14);
        let (from, way): (Vec3, Vec3) = (field(query, 0x30), field(query, 0x40));
        let sweep = Sweep { from: from / SCALE, to: (from + way) / SCALE, radius: radius / SCALE };
        let met = with_scene(|scene| {
            scene.sweep = Some(sweep);
            scene.met.len()
        });
        let list: Address = field(hits, 0x20);
        for index in 0..met {
            crate::original::set_field(list, index * 0x60 + 0x40, index as u32);
        }
        crate::original::set_field(hits, 0x28, met as u32);
    }
}

/// Stands for `GetAVObjectFromBodyID`: the number of the hit, from 1 on.
extern "win64" fn node_of_body(_: Address, body: u32) -> Address {
    body as usize + 1
}

/// Stands for `FindReferenceFor3D`.
extern "win64" fn thing_of_node(node: Address) -> Address {
    with_scene(|scene| {
        let met = scene.met[node - 1];
        scene.objects.iter().find(|object| object.0 == met).map_or(0, |object| object.1)
    })
}

extern "win64" fn is_spline(thing: Address) -> bool {
    with_scene(|scene| scene.objects.contains(&(Met::Spline, thing)))
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_things_are_in_the_way() {
    type Cast =
        unsafe extern "win64" fn(*const Vec3, *const Vec3, bool, Address, f32, f32, bool, Address, bool) -> bool;
    const KINDS: [Met; 6] = [Met::Furniture, Met::Person, Met::Player, Met::Spline, Met::PowerArmor, Met::Other];
    /// Where the game has the player.
    const PLAYER: usize = 0x1_459d_6fd0;

    let mut game = game();
    let world = Memory::new();
    let mut havok = Memory::new();
    havok.set(0x60, world.address());
    static HAVOK: Mutex<Address> = Mutex::new(0);
    *HAVOK.lock().unwrap() = havok.address();
    extern "win64" fn havok_world() -> Address {
        *HAVOK.lock().unwrap()
    }
    // SAFETY: these stand for functions with the same signatures, which are named there.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            &[
                (0x1_403b_49a0, havok_world as *const _), // GetHavokWorld
                (0x1_41d6_d8d0, nothing as *const _),     // markForRead
                (0x1_41d6_d8f0, nothing as *const _),     // unmarkForRead
                (0x1_41d6_d8b0, nothing as *const _),     // unmarkForWrite
                (0x1_4151_fd40, cast_shape as *const _),
                (0x1_4151_ed50, nothing as *const _), // sortHits
                (0x1_41d8_c5f0, node_of_body as *const _),
                (0x1_4040_8580, thing_of_node as *const _),
                (0x1_403f_4070, is_spline as *const _),
            ],
        )
    };
    extern "win64" fn always(_: Address, _: Address, _: Address) -> bool {
        true
    }
    let objects = KINDS.map(|kind| {
        let mut thing = object(if matches!(kind, Met::Person | Met::Player) { 0x41 } else { 0x40 }, functions(&[]));
        let labels = if kind == Met::PowerArmor { functions(&[(8, always as *const _)]) } else { functions(&[]) };
        thing.set(LABELS, labels);
        thing.set(0xb8, 1_usize);
        // So many use it that the game never deletes it.
        thing.set(0x20, functions(&[]));
        thing.set(0x28, 0x1ff_u32);
        (kind, thing)
    });
    let furniture = objects[0].1.address();
    // SAFETY: the address of the player, which is put back below.
    let player = unsafe { game.global::<Address>(PLAYER).replace(objects[2].1.address()) };
    let random = &mut Random::new(12);
    let (mut free, mut blocked, mut short) = (0, 0, 0);
    for seed in 0..10_000 {
        let rules: Use = game.settings(seed);
        let mut number = |most: u32| random.below(most * 20) as f32 / 10.0 - most as f32;
        let from = Vec3::new(number(900), number(900), number(200));
        let to = from + Vec3::new(number(90), number(90), number(30));
        let (width, height) = (number(30).abs() + 10.0, number(80).abs() + 20.0);
        let (is_entry, minds_player) = (random.below(2) == 0, random.below(2) == 0);
        let met: Vec<Met> = (0..random.below(4)).map(|_| KINDS[random.below(6) as usize]).collect();
        with_scene(|scene| {
            *scene = Scene {
                objects: objects.iter().map(|(kind, thing)| (*kind, thing.address())).collect(),
                met: met.clone(),
                ..Scene::default()
            };
        });
        // SAFETY: the signature of `SphereCast`.
        let theirs = unsafe {
            game.function::<Cast>(0x1_4019_a200)(&from, &to, is_entry, furniture, width, height, minds_player, 0, false)
        };
        let their_sweep = with_scene(|scene| scene.sweep);
        let sweep = rules.sweep(&Passage { from, to, is_entry }, width, height);
        assert_eq!(sweep.is_some(), their_sweep.is_some());
        if let (Some(ours), Some(theirs)) = (sweep, their_sweep) {
            assert!(is_near(ours.from, theirs.from) && is_near(ours.to, theirs.to), "{ours:?} {theirs:?}");
            assert!((ours.radius - theirs.radius).abs() < 1e-3);
        }
        let ours = sweep.is_some() && met.iter().any(|met| met.is_in_the_way(minds_player));
        assert_eq!(ours, theirs, "{met:?} {minds_player}");
        *(if sweep.is_none() {
            &mut short
        } else if ours {
            &mut blocked
        } else {
            &mut free
        }) += 1;
    }
    // SAFETY: as above.
    unsafe { *game.global::<Address>(PLAYER) = player };
    println!("{free} free, {blocked} blocked, {short} too short");
    assert!(free > 1_000 && blocked > 1_000 && short > 200);
}
