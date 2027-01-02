//! What the player looks at while building.

use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::FormId;
use f4_gameplay::settlement::placing::{
    Kind, Surroundings,
    looking::{Choice, Glance, Met, look},
};
use f4_physics::{Filter, Near, Pose, Shape, Sought};
use glam::{Quat, Vec3};

use crate::{
    original::{self, Object, call, extra, room, write},
    place::{BASE, Place, replace_all, view_at},
    stage::prepare,
    world::{PARTS, load, set_dirt},
};

/// What a thing is for the player, in the words of the game.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Facts {
    is_marker: bool,
    is_area: bool,
    is_untouchable: bool,
    is_wanted: bool,
    /// The plant of which it is the part that moves.
    plant: Object,
}

/// What the stand-ins know, and what the game found.
#[derive(Default)]
struct Scene {
    facts: HashMap<Object, Facts>,
    found: Option<(u32, Vec3)>,
}

fn scene() -> MutexGuard<'static, Scene> {
    static SCENE: OnceLock<Mutex<Scene>> = OnceLock::new();
    SCENE.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

fn of(thing: Object) -> Facts {
    scene().facts.get(&thing).copied().unwrap_or_default()
}

extern "win64" fn is_marker(thing: Object) -> bool {
    of(thing).is_marker
}

extern "win64" fn area(list: Object) -> Object {
    let scene = scene();
    let is_area = scene.facts.iter().any(|(&thing, facts)| facts.is_area && extra(thing) == list);
    usize::from(is_area)
}

extern "win64" fn plant_of(thing: Object, _: Object) -> Object {
    of(thing).plant
}

extern "win64" fn is_untouchable(thing: Object) -> bool {
    of(thing).is_untouchable
}

extern "win64" fn is_wanted(_: Object, thing: Object) -> bool {
    of(thing).is_wanted
}

extern "win64" fn found(_: Object, handle: &u32, place: &[f32; 3]) {
    scene().found = Some((*handle, Vec3::from_array(*place)));
}

const STAND_INS: [(usize, *const c_void); 9] = [
    (0x1_4040_ee40, is_marker as _),
    (0x1_4009_3a10, area as _),
    (0x1_4048_1000, plant_of as _),
    (0x1_4021_0160, is_untouchable as _),
    (0x1_4024_4aa0, is_wanted as _),
    (0x1_4024_4c30, is_wanted as _),
    (0x1_4024_4ce0, is_wanted as _),
    (0x1_4023_c8e0, found as _),
    (0x1_4023_c9f0, found as _),
];

/// Where a form has its type, and the types of a thing that can move and of a plant.
const TYPE: usize = 0x1a;
const CAN_MOVE: u8 = 0x26;
const PLANT: u8 = 0x29;

/// What the game says that the player looks at. Beside which thing one lies has no place.
fn in_game(place: &Place, glance: Glance) -> (u32, Option<Vec3>) {
    let game = place.stage.game;
    let (address, is_hidden) = match glance {
        Glance::Choose => (0x1_4022_c550, true),
        Glance::Connect => (0x1_4022_b970, false),
        Glance::Beside => (0x1_4022_bfd0, true),
    };
    let finder = room(0x20);
    scene().found = None;
    call!(game, address, fn(Object, Object, bool), finder, place.stage.view, is_hidden);
    match glance {
        Glance::Beside => (original::read(finder, 0), None),
        Glance::Choose | Glance::Connect => {
            let (handle, spot) = scene().found.expect("the game says what it found");
            (handle, Some(spot))
        }
    }
}

/// Whether the look begins inside of something, or where it touches something. The game then meets that at any place.
fn starts_inside(place: &Place) -> bool {
    /// A little more than how large the ball is that flies there.
    const RADIUS: f32 = 7.1;
    let shape = Shape::Sphere { center: Vec3::ZERO, radius: RADIUS };
    let pose = Pose { position: place.ours.view.place, rotation: Quat::IDENTITY };
    let sought = Sought { filter: Filter { group: 6, ..Filter::default() }, layers: Some(u64::MAX) };
    let mut hits = Vec::new();
    place.physics().closest(&Near { shape: &shape, pose, distance: 0.0, sought }, &mut hits);
    !hits.is_empty()
}

/// The layer of what people cannot walk through. The game looks it up by its name, which nobody has told it here.
const NAVIGATION_CUT: u32 = 49;
const LAYERS: [usize; 3] = [0x1_458e_0db4, 0x1_458e_0f44, 0x1_458e_0f58];

#[test]
#[ignore = "needs the game's executable and files"]
fn the_player_looks_at_the_same_things() {
    let parts = load(&PARTS);
    let mut game = prepare();
    let _own = replace_all(&mut game, &STAND_INS);
    LAYERS.iter().for_each(|&layer| write(layer, 0, NAVIGATION_CUT));
    set_dirt(false);
    // How often something is found and not, for each way to look.
    let mut seen = [[0; 2]; 3];
    let (mut total, mut known, mut edges, mut wrong) = (0, 0, 0, Vec::new());
    for case in 0..300 {
        let mut random = Random::new(900 + case);
        let mut place = Place::new(&game);
        for number in 0..9 {
            let mut what = parts[random.below(parts.len() as u32) as usize].clone();
            what.kind = Kind::Solid { is_stackable: true };
            let at = Vec3::from_array(std::array::from_fn(|_| random.signed_unit() * 300.0));
            let is_joined = number > 0 && random.below(2) == 0;
            place.add(&what, at, random.between(0.0, 6.0), is_joined);
            if random.below(3) == 0 {
                // Something that is not seen, the ground, areas, and things without a reference that are no joined mesh.
                let layer = [1, 2, 12, 13, 15, 15, 17][random.below(7) as usize];
                let group = (is_joined && random.below(2) == 0).then_some(30);
                place.change_layer(layer, group);
            }
        }
        let mut facts = Vec::new();
        for placed in &place.placed {
            let mut is = |times: u32| random.below(times) == 0;
            let [is_marker, is_area, is_untouchable] = [is(8), is(8), is(8)];
            let mut own = Facts { is_marker, is_area, is_untouchable, is_wanted: is(2), plant: 0 };
            if is(6) {
                let base = |kind: u8| {
                    let base = game.create_form(Tag(*b"STAT")).unwrap().address;
                    write(base, TYPE, kind);
                    base
                };
                write(placed.reference, BASE, base(CAN_MOVE));
                own.plant = original::make_thing(&game, FormId(0x900), base(if is(3) { CAN_MOVE } else { PLANT }));
            }
            facts.push(own);
        }
        // What the plants are, and which one a thing stands for: numbers from 100 on are plants.
        let mut judged = Vec::new();
        {
            let mut scene = scene();
            *scene = Scene::default();
            for (placed, own) in place.placed.iter().zip(&facts) {
                let is_plant = own.plant != 0 && original::read::<u8>(original::read(own.plant, BASE), TYPE) == PLANT;
                let plant = Facts { is_wanted: random.below(2) == 0, ..Facts::default() };
                if is_plant {
                    scene.facts.insert(own.plant, plant);
                }
                scene.facts.insert(placed.reference, *own);
                judged.push((*own, is_plant.then_some(plant)));
            }
        }
        let judge = |thing: usize| {
            let (own, plant) = judged[thing];
            if own.is_marker || own.is_area {
                return Met::Nothing;
            }
            let (sought, number) = plant.map_or((own, thing), |plant| (plant, 100 + thing));
            if sought.is_untouchable || !sought.is_wanted { Met::Other } else { Met::Sought(number) }
        };
        for _ in 0..8 {
            let goal = place.spot(&mut random);
            let view = view_at(&mut random, goal, 560.0);
            place.look(view);
            for (way, glance) in [Glance::Choose, Glance::Connect, Glance::Beside].into_iter().enumerate() {
                let (handle, spot) = in_game(&place, glance);
                let theirs = (0..place.placed.len()).find_map(|thing| {
                    let plant = facts[thing].plant;
                    if place.handle(Some(thing)) == handle {
                        Some(thing)
                    } else {
                        (plant != 0 && crate::place::handle(&game, plant) == handle).then_some(100 + thing)
                    }
                });
                let ours = look(&place, &view, glance, judge);
                total += 1;
                seen[way][usize::from(theirs.is_some())] += 1;
                let is_same = ours.map(|ours| ours.thing) == theirs;
                let away = ours.zip(spot).filter(|_| is_same).map_or(0.0, |(ours, spot)| ours.place.distance(spot));
                if is_same && away < 1.0 {
                    continue;
                }
                if starts_inside(&place) {
                    known += 1;
                } else if is_same && away < 8.0 {
                    edges += 1;
                } else {
                    wrong.push(format!("{case} {glance:?}: ours {ours:?}, theirs {theirs:?} {spot:?}"));
                }
            }
        }
    }
    println!("{total} looks, {seen:?}, {known} begin inside of something, {edges} at edges, {} differ", wrong.len());
    wrong.iter().take(20).for_each(|wrong| println!("{wrong}"));
    assert!(seen.iter().flatten().all(|&count| count > 100), "{seen:?}");
    // Where the ball meets an edge, the game sometimes says another place on the same thing, by less than the size of the
    // ball.
    assert!(wrong.is_empty() && edges * 100 <= total, "{} of {total} differ, {edges} at edges", wrong.len());
}

/// What the game asks before something can be chosen.
static ANSWERS: Mutex<[bool; 9]> = Mutex::new([false; 9]);

extern "win64" fn answer<const QUESTION: usize>() -> bool {
    ANSWERS.lock().unwrap_or_else(PoisonError::into_inner)[QUESTION]
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_things_can_be_chosen() {
    /// Where the functions of a reference have whether it is dead.
    const IS_DEAD: usize = 0x600 / 8;
    let mut game = prepare();
    let functions: [(usize, *const c_void); 8] = [
        (0x1_401f_2e00, answer::<0> as _),
        (0x1_403f_6d40, answer::<1> as _),
        (0x1_401f_4a60, answer::<2> as _),
        (0x1_401f_4c00, answer::<3> as _),
        (0x1_4021_3720, answer::<4> as _),
        (0x1_401f_2e80, answer::<5> as _),
        (0x1_401f_4960, answer::<6> as _),
        (0x1_4047_bbd0, answer::<7> as _),
    ];
    let _others = replace_all(&mut game, &functions);
    let thing = original::make_thing(&game, FormId(0x100), 0);
    original::change_functions(thing, 0, &[(IS_DEAD, answer::<8> as _)]);
    for case in 0..1_u32 << 9 {
        let is: [bool; 9] = std::array::from_fn(|bit| case >> bit & 1 != 0);
        *ANSWERS.lock().unwrap_or_else(PoisonError::into_inner) = is;
        let theirs = call!(&game, 0x1_4024_4ce0, fn(Object, Object) -> bool, room(0x20), thing);
        let [is_member, works, scraps, builds, stores, carries, is_inside, is_used, is_dead] = is;
        let ours = Choice {
            is_member,
            is_worker: works && !is_dead,
            can_be_handled: scraps || builds || stores || carries,
            is_inside,
            is_used,
        };
        assert_eq!(ours.is_open(), theirs, "{is:?}");
    }
}
