//! What the wishes of the menu change about the thing in the player's hands.

use std::{
    collections::HashSet,
    ffi::c_void,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_core::random::Random;
use f4_gameplay::settlement::{
    placement::WireLimits,
    placing::{
        Price,
        hands::{Creation, Hands, Request},
        looking::Glance,
        steps::{Handled, Step},
        wire::Fixed,
    },
    snapping::Side,
};
use glam::Vec3;

use crate::{
    original::{self, Object, call, extra, read, room, write},
    place::{BASE, Place, replace_all, view},
    stage::prepare,
    wires::{self, Power, at, begin, make_wire},
    world::{PARTS, load},
};

/// The things: three that stand there, a wire between the first two, and what is made.
const WIRE: usize = 3;
const NEW_THING: usize = 4;
const NEW_WIRE: usize = 5;

/// What the game and we do alike.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Deed {
    Create(Creation),
    Delete(u32),
    Grabbed,
    Moved,
    /// The settlement is larger now.
    Grown,
    Placed,
    Begun,
    Refused,
    /// The player looks for something to choose, or for an end of a wire. The latter also behind other things.
    Look(Glance),
}

/// What the stand-ins know, and what the game did.
#[derive(Default)]
struct Scene {
    deeds: Vec<Deed>,
    /// The handles of what is made: a thing and a wire.
    made: [u32; 2],
    /// The base of wires.
    wire: Object,
    can_make: bool,
}

fn scene() -> MutexGuard<'static, Scene> {
    static SCENE: OnceLock<Mutex<Scene>> = OnceLock::new();
    SCENE.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

extern "win64" fn nothing() -> usize {
    0
}

/// Nothing of the kind is stored.
extern "win64" fn no_place() -> u32 {
    u32::MAX
}

extern "win64" fn grabbed() {
    scene().deeds.push(Deed::Grabbed);
}

extern "win64" fn moved() {
    scene().deeds.push(Deed::Moved);
}

extern "win64" fn grown() {
    scene().deeds.push(Deed::Grown);
}

extern "win64" fn placed() {
    scene().deeds.push(Deed::Placed);
}

extern "win64" fn look_to_choose(_: Object, _: Object, is_hidden_by_others: bool) {
    assert!(is_hidden_by_others);
    scene().deeds.push(Deed::Look(Glance::Choose));
}

extern "win64" fn look_to_connect(_: Object, _: Object, is_hidden_by_others: bool) {
    assert!(!is_hidden_by_others);
    scene().deeds.push(Deed::Look(Glance::Connect));
}

/// The sounds of wires and of what does not work.
extern "win64" fn play(sound: Object, _: Object) {
    match sound {
        BEGIN => scene().deeds.push(Deed::Begun),
        FAIL => scene().deeds.push(Deed::Refused),
        _ => {}
    }
}

/// Where the tree of the menu has the place for wires, which is in no row.
const WIRES_OF_MENU: Object = 0x1_458e_08a0;

/// Where the game has whether the player is in a workshop.
const IS_OPEN: Object = 0x1_458d_f5e5;

const BEGIN: Object = 0x11;
const FAIL: Object = 0x22;
/// Where the game has these sounds.
const SOUNDS: [(usize, Object); 2] = [(0x1_458d_f9c8, BEGIN), (0x1_458e_0410, FAIL)];

/// `Workshop::InitializePlacementReference`: makes a reference and holds it.
extern "win64" fn make(_: Object, base: Object) {
    let mut scene = scene();
    let is_wire = base == scene.wire;
    scene.deeds.push(Deed::Create(if is_wire { Creation::Wire } else { Creation::Chosen }));
    write(at::HELD, 0, scene.made[usize::from(is_wire)]);
}

/// `Workshop::DestroyItem`. With a wire, the game forgets where that began.
extern "win64" fn destroy(_: Object, thing: &Object) {
    let id = original::id_of(*thing).0;
    scene().deeds.push(Deed::Delete(id));
    if read::<Object>(*thing, BASE) == scene().wire && read::<u32>(at::LAST_END, 0) != 0 {
        for place in [at::LAST_END, at::FIRST_END, at::CURRENT_END, at::LAST_SIDE, at::FIRST_SIDE, at::CURRENT_SIDE] {
            write(place, 0, 0_u32);
        }
    }
}

extern "win64" fn can_make() -> bool {
    scene().can_make
}

/// What is chosen in the menu: a recipe and what it makes.
extern "win64" fn chosen() -> Object {
    static CHOSEN: OnceLock<Object> = OnceLock::new();
    *CHOSEN.get_or_init(|| node(room(0x100), room(0x200)))
}

/// Fills a place in the tree of the menu.
fn node(node: Object, form: Object) -> Object {
    const RECIPE: usize = 0x28;
    /// Where a recipe has what it makes.
    const MADE: usize = 0x60;
    const FORM: usize = 0x38;
    let recipe = room(0x200);
    write(recipe, MADE, form);
    write(node, RECIPE, recipe);
    write(node, FORM, form);
    node
}

fn prepare_deeds() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_4022_c550, look_to_choose as _),
        (0x1_4022_b970, look_to_connect as _),
        (0x1_4024_5dc0, grabbed as _),
        (0x1_4024_60c0, moved as _),
        (0x1_4024_63c0, placed as _),
        (0x1_4020_50f0, grown as _),
        (0x1_4020_3ec0, play as _),
        (0x1_4021_5050, make as _),
        (0x1_4020_7b10, destroy as _),
        (0x1_4021_2fb0, nothing as _),
        (0x1_401f_8cd0, chosen as _),
        (0x1_40ea_3ba0, can_make as _),
        (0x1_402e_8400, can_make as _),
        (0x1_401f_7e50, nothing as _),
        (0x1_401f_7d70, no_place as _),
        (0x1_403f_b4e0, nothing as _),
        (0x1_40d8_c870, nothing as _),
        (0x1_40d8_9f50, nothing as _),
        (0x1_40d7_4000, nothing as _),
        // The power of the settlement.
        (0x1_401f_69c0, nothing as _),
        (0x1_401f_7440, nothing as _),
        (0x1_4020_da30, nothing as _),
        (0x1_4021_8320, nothing as _),
    ]
}

/// Our requests as the deeds of the game. What is made in our hands is held at once.
fn deeds(hands: &mut Hands<usize>, requests: Vec<Request<usize>>, can_make: bool) -> Vec<Deed> {
    let mut deeds = Vec::new();
    for request in requests {
        match request {
            Request::Do(_, Step::TellGrabbed) => deeds.push(Deed::Grabbed),
            Request::Do(_, Step::TellMoved) => deeds.push(Deed::Moved),
            Request::Do(_, Step::Grow) => deeds.push(Deed::Grown),
            Request::Do(_, Step::TellPlaced) => deeds.push(Deed::Placed),
            Request::Do(..) | Request::Return(_) => {}
            Request::Create(creation) => {
                let is_wire = creation == Creation::Wire;
                if can_make || is_wire {
                    hands.hold(if is_wire { NEW_WIRE } else { NEW_THING });
                    deeds.push(Deed::Create(creation));
                }
            }
            Request::Delete(thing) => deeds.push(Deed::Delete(0x200 + thing as u32)),
            Request::BeginWire(_) => deeds.push(Deed::Begun),
            Request::Refuse => deeds.push(Deed::Refused),
        }
    }
    deeds
}

fn about(thing: usize) -> Handled {
    Handled { is_wire: matches!(thing, WIRE | NEW_WIRE), knows_wires: true, is_member: true, ..Handled::default() }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::too_many_lines, reason = "one branch for each wish")]
fn wishes_change_the_same() {
    const STATUS_FINE: u8 = 1;
    let parts = load(&PARTS[..8]);
    let mut game = prepare();
    let _own = replace_all(&mut game, &wires::STAND_INS);
    let _others = replace_all(&mut game, &prepare_deeds());
    for (place, sound) in SOUNDS {
        write(place, 0, sound);
    }
    let limits = WireLimits::default();
    let mut counts = [0; 8];
    for case in 0..120 {
        let mut random = Random::new(7_000 + case);
        let mut place = Place::new(&game);
        for number in 0..=NEW_WIRE {
            let at = Vec3::new(number as f32 * 400.0, 0.0, 0.0);
            place.add(&parts[random.below(8) as usize], at, 0.0, false);
        }
        [WIRE, NEW_WIRE].into_iter().for_each(|wire| make_wire(&place.placed[wire]));
        let workbench = place.stage.open_workshop();
        begin(&place, &place.placed[0], workbench);
        write(at::HELD, 0, 0_u32);
        write(at::EDITS, 0, true);
        write(IS_OPEN, 0, true);
        *scene() = Scene {
            made: [NEW_THING, NEW_WIRE].map(|thing| place.handle(Some(thing))),
            wire: read(place.placed[NEW_WIRE].reference, BASE),
            ..Scene::default()
        };
        let wire_base = scene().wire;
        node(WIRES_OF_MENU, wire_base);
        let eyes = view(Vec3::new(random.signed_unit() * 900.0, 50.0, 100.0), 0.0, 0.0);
        place.look(eyes);
        let power = Power { powered: vec![false; 6], wired: HashSet::new() };
        let mut hands: Hands<usize> = Hands::default();
        let mut trace = Vec::new();
        for _ in 0..25 {
            let can_make = random.below(4) != 0;
            scene().can_make = can_make;
            let wish = random.below(8) as usize;
            let view = place.stage.view;
            let holds_wire = hands.thing().is_some_and(|thing| about(thing).is_wire);
            let requests = match wish {
                0 if !hands.is_building() && !hands.is_moving() => {
                    // The player looks around.
                    let seen = (random.below(4) != 0).then(|| random.below(4) as usize);
                    write(at::HELD, 0, place.handle(seen));
                    hands.look_at(seen);
                    Vec::new()
                }
                1 => {
                    call!(&game, 0x1_4020_b0a0, fn(Object), view);
                    hands.toggle_building(about, &power, &limits)
                }
                2 => {
                    call!(&game, 0x1_4020_b6e0, fn(Object), view);
                    hands.put_back(about, &power, &limits)
                }
                3 if !hands.is_building() => {
                    let ends = [0, 1].map(|thing| (Fixed { thing, side: Side::Any }, Vec3::X * (thing as f32 * 400.0)));
                    if hands.thing() == Some(WIRE) && !hands.is_moving() {
                        let wire = extra(place.placed[WIRE].reference);
                        for (end, _) in ends {
                            let end = place.placed[end.thing].reference;
                            call!(&game, 0x1_4008_e4e0, fn(Object, Object, u32), wire, end, 0);
                        }
                    }
                    call!(&game, 0x1_4020_b9e0, fn(Object, bool), view, false);
                    let requests = hands.take_or_put(false, false, about);
                    if hands.thing() == Some(WIRE) {
                        hands.take_wire(eyes.place, ends);
                    }
                    requests
                }
                4 if hands.is_building() => {
                    let is_wire = random.below(2) == 0;
                    call!(&game, 0x1_4020_71b0, fn(Object, bool), view, is_wire);
                    hands.hold_next(if is_wire { Creation::Wire } else { Creation::Chosen }, about)
                }
                5 if hands.is_building() || holds_wire && !hands.is_moving() => {
                    let fits = random.below(4) != 0;
                    write(at::SHOWN_STATUS, 0, if fits { STATUS_FINE } else { 0 });
                    call!(&game, 0x1_4020_cda0, fn(Object) -> bool, view);
                    let price = (fits && can_make).then_some(Price::Nothing);
                    hands.build(price, about, &power, &limits)
                }
                6 => {
                    // The player looks at something to which a wire can lead.
                    let goal = random.below(3) as usize;
                    write(at::CURRENT_END, 0, place.handle(Some(goal)));
                    hands.wire.begin_at(goal);
                    Vec::new()
                }
                7 if !hands.is_moving() => {
                    call!(&game, 0x1_4020_7a20, fn(&u32), &read::<u32>(at::HELD, 0));
                    if hands.thing().is_none() {
                        // The menu only begins wires at something.
                        write(at::CURRENT_END, 0, place.handle(hands.wire.goal().map(|goal| goal.thing)));
                    }
                    hands.begin_wire();
                    Vec::new()
                }
                _ => continue,
            };
            counts[wish] += 1;
            let ours = deeds(&mut hands, requests, can_make);
            trace.push((wish, ours.clone()));
            assert_eq!(ours, std::mem::take(&mut scene().deeds), "{case} {trace:?}");
            let theirs = (
                place.number(read(at::HELD, 0)),
                read::<bool>(at::IS_MOVED, 0),
                !read::<bool>(at::EDITS, 0),
                place.number(read(at::FIRST_END, 0)),
                place.number(read(at::CURRENT_END, 0)),
            );
            let wire = &hands.wire;
            let [start, goal] = [wire.start(), wire.goal()].map(|end| end.map(|end| end.thing));
            let ours = (hands.thing(), hands.is_moving(), hands.is_building(), start, goal);
            assert_eq!(ours, theirs, "{case} {trace:?}");

            call!(&game, 0x1_401f_2c20, fn(Object), view);
            let choose = hands.looks_to_choose().then_some(Deed::Look(Glance::Choose));
            let connect = hands.looks_to_connect(about).then_some(Deed::Look(Glance::Connect));
            let ours: Vec<_> = choose.into_iter().chain(connect).collect();
            assert_eq!(ours, std::mem::take(&mut scene().deeds), "{case} {trace:?}");
        }
    }
    println!("{counts:?}");
    assert!(counts.iter().all(|&count| count > 50), "{counts:?}");
}
