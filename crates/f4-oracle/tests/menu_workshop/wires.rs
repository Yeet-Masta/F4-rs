//! A wire from picture to picture, as the game's own update of the workshop lays it.

use std::{
    collections::HashSet,
    ffi::c_void,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_core::{maths::Transform, random::Random};
use f4_forms::FormId;
use f4_gameplay::settlement::{
    placement::{Problem, WireLimits},
    placing::{
        Hold, Kind, Rules, Surroundings,
        looking::Seen,
        wire::{Connections, Fixed, Fixing, Laying, Picture, Sparks, goes_through_things},
    },
    snapping::Side,
};
use f4_oracle::game::Game;
use f4_physics::{Filter, Pose, Sought, Sweep};
use glam::{Quat, Vec3};

use crate::{
    original::{self, Object, call, extra, read, room, write},
    place::{BASE, Place, handle, replace_all, view_at},
    stage::{Placed, prepare},
    world::{Description, PARTS, load, set_dirt},
};

/// Where the game keeps what it knows about a wire.
pub mod at {
    pub const ITEM: usize = 0x1_458d_fe60;
    pub const HELD: usize = 0x1_458d_f96c;
    pub const WORKBENCH: usize = 0x1_458d_fdbc;
    pub const OFFSET: usize = 0x1_458d_fe40;
    pub const MIDDLE: usize = 0x1_458d_fe50;
    pub const STATUS: usize = 0x1_458d_f5ee;
    pub const SHOWN_STATUS: usize = 0x1_458d_f5ef;
    pub const IS_BLOCKED: usize = 0x1_458d_f5ea;
    pub const IS_MOVED: usize = 0x1_458d_f5f0;
    pub const EDITS: usize = 0x1_436d_ba81;
    /// The first end of a wire twice, and the one that the player looks at.
    pub const LAST_END: usize = 0x1_458d_fdac;
    pub const TAKEN_END: usize = 0x1_458d_fdb0;
    pub const CURRENT_END: usize = 0x1_458d_fdb4;
    pub const FIRST_END: usize = 0x1_458d_fdb8;
    pub const LAST_SIDE: usize = 0x1_458d_f5f4;
    pub const TAKEN_SIDE: usize = 0x1_458d_f5f8;
    pub const CURRENT_SIDE: usize = 0x1_458d_f5fc;
    pub const FIRST_SIDE: usize = 0x1_458d_f600;
    /// Numbers that are 0 when the player begins.
    pub const NUMBERS: [usize; 7] =
        [0x1_458d_f604, 0x1_458d_f608, 0x1_458d_f60c, 0x1_458d_f628, 0x1_458d_f62c, 0x1_458d_fe5c, 0x1_458d_fda8];
    /// And what is not so then.
    pub const FLAGS: [usize; 5] = [0x1_458d_f5e6, 0x1_458d_f5f1, 0x1_458d_f616, 0x1_458d_f5eb, 0x1_436d_c320];
}

/// Names of points for wires, by the side.
const NAMES: [usize; 3] = [0x1_458d_5470, 0x1_458d_5478, 0x1_458d_5480];

/// What the stand-ins know, and what the game did.
#[derive(Default)]
struct Scene {
    powered: HashSet<u32>,
    /// Wires that are there: from, to, and the side where the first has it.
    wired: HashSet<(u32, u32, u32)>,
    sparks: Vec<Sparked>,
    told: usize,
}

/// What the game did with the sparks.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Sparked {
    Shown(bool),
    Moved(Vec3, f32),
}

fn scene() -> MutexGuard<'static, Scene> {
    static SCENE: OnceLock<Mutex<Scene>> = OnceLock::new();
    SCENE.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn something() -> Object {
    static ROOM: OnceLock<Object> = OnceLock::new();
    *ROOM.get_or_init(|| room(0x200))
}

extern "win64" fn is_powered(thing: Object) -> bool {
    scene().powered.contains(&original::id_of(thing).0)
}

extern "win64" fn is_wired(from: &u32, to: &u32, side: u32) -> bool {
    scene().wired.contains(&(*from, *to, side))
}

extern "win64" fn show_sparks(is_shown: bool, _: Object) {
    scene().sparks.push(Sparked::Shown(is_shown));
}

extern "win64" fn move_sparks(place: &[f32; 3], heading: f32) {
    scene().sparks.push(Sparked::Moved(Vec3::from_array(*place), heading));
}

extern "win64" fn tell_side(_: Object, _: Object) {
    scene().told += 1;
}

pub const STAND_INS: [(usize, *const c_void); 20] = [
    (0x1_401f_2f60, is_powered as _),
    (0x1_4020_09a0, is_wired as _),
    (0x1_4020_13c0, show_sparks as _),
    (0x1_4020_1570, move_sparks as _),
    (0x1_4022_a2a0, something as _),
    (0x1_4024_6cc0, tell_side as _),
    // Drawing, sounds, links, sums, and what a wire is a part of.
    (0x1_40d5_f120, nothing as _),
    (0x1_4020_8b30, nothing as _),
    (0x1_4020_3ec0, nothing as _),
    (0x1_4020_0e50, nothing as _),
    (0x1_401f_6e20, nothing as _),
    (0x1_401f_6170, nothing as _),
    (0x1_401f_5d40, nothing as _),
    (0x1_4020_fb20, nothing as _),
    (0x1_4021_8740, nothing as _),
    (0x1_4075_71c0, nothing as _),
    (0x1_402f_7880, nothing as _),
    (0x1_4048_1020, nothing as _),
    (0x1_403a_f4d0, nothing as _),
    (0x1_4048_0c40, nothing as _),
];

/// Our answers to what the stand-ins answer, by our numbers.
pub struct Power {
    pub powered: Vec<bool>,
    pub wired: HashSet<(usize, usize, u32)>,
}

impl Connections<usize> for Power {
    fn is_powered(&self, thing: usize) -> bool {
        self.powered[thing]
    }

    fn are_wired(&self, from: usize, to: usize, side: Side) -> bool {
        self.wired.contains(&(from, to, side as u32))
    }

    fn are_connected(&self, first: usize, second: usize) -> bool {
        self.wired.contains(&(first, second, 0))
    }
}

fn side(number: u32) -> Side {
    match number {
        0 => Side::Any,
        1 => Side::Input,
        2 => Side::Output,
        _ => panic!("no side has the number {number}"),
    }
}

/// The number that the game has for what is wrong.
fn status(problem: Option<Problem>) -> u8 {
    match problem {
        None => 1,
        Some(Problem::NoSecondEnd) => 2,
        Some(Problem::GoesThroughThings) => 3,
        Some(Problem::TooLong) => 6,
        Some(Problem::AlreadyWired) => 8,
        Some(problem @ (Problem::NeedsDirt | Problem::Water | Problem::Outside)) => panic!("no wire has {problem:?}"),
    }
}

/// Calls some points of a thing as those for wires are called: one for most things, two for gates, in the mesh of the
/// game and in ours.
fn add_wire_points(place: &mut Place, random: &mut Random) {
    const TAG: usize = 0x1_4654_2bc0;
    const POINTS: usize = 0x18;
    const NAME: usize = 0x10;
    const OURS: [&str; 3] = ["P-WS-Snap", "P-WS-Input", "P-WS-Output"];
    let thing = place.placed.len() - 1;
    let root = place.placed[thing].mesh.root.address();
    let list = call!(place.stage.game, 0x1_41b9_7a10, fn(Object, Object) -> Object, root, TAG);
    if list == 0 {
        return;
    }
    let points: Vec<Object> = original::array(list, POINTS);
    let choices: [&[usize]; 5] = [&[0], &[0], &[1, 2], &[1], &[2]];
    let names = choices[random.below(5) as usize];
    for (&name, &point) in names.iter().zip(&points) {
        write(point, NAME, read::<Object>(NAMES[name], 0));
    }
    let names: Vec<_> = names.iter().map(|&name| OURS[name]).collect();
    place.rename_points(&names);
}

/// Makes a wire of a thing, as the type of its base says what is one.
pub fn make_wire(thing: &Placed) {
    const TYPE: usize = 0x1a;
    const WIRE: u8 = 0x35;
    write(read::<Object>(thing.reference, BASE), TYPE, WIRE);
}

/// Lets the game hold a new wire, without anything that it leads to.
pub fn begin(place: &Place, wire: &Placed, workbench: Object) {
    let game = place.stage.game;
    call!(game, 0x1_4024_1160, fn(Object), at::ITEM);
    write(at::HELD, 0, handle(game, wire.reference));
    write(at::WORKBENCH, 0, handle(game, workbench));
    write(at::OFFSET, 0, [0.0_f32, 300.0, 0.0]);
    write(at::MIDDLE, 0, [0.0_f32; 3]);
    let ends = [at::LAST_END, at::TAKEN_END, at::CURRENT_END, at::FIRST_END];
    let sides = [at::LAST_SIDE, at::TAKEN_SIDE, at::CURRENT_SIDE, at::FIRST_SIDE];
    ends.into_iter().chain(sides).chain(at::NUMBERS).for_each(|number| write(number, 0, 0_u32));
    let flags = [at::STATUS, at::SHOWN_STATUS, at::IS_BLOCKED, at::IS_MOVED, at::EDITS];
    flags.into_iter().chain(at::FLAGS).for_each(|flag| write(flag, 0, 0_u8));
}

/// How long the game makes the wire, and how much it sags.
fn hangs(game: &Game, wire: Object) -> (Vec3, f32) {
    let (mut slack, mut half) = (0.0_f32, [0.0_f32; 3]);
    let get = 0x1_4009_a740;
    call!(
        game,
        get,
        fn(Object, Object, &mut f32, &mut [f32; 3], Object) -> bool,
        extra(wire),
        0,
        &mut slack,
        &mut half,
        0
    );
    (Vec3::from_array(half), slack)
}

/// What differs after a picture.
fn differences(game: &Game, ours: &Picture, before: Vec3, wire: &Placed) -> Vec<String> {
    let mut wrong = Vec::new();
    let theirs = read::<u8>(at::STATUS, 0);
    if status(ours.problem) != theirs {
        wrong.push(format!("status {:?}, theirs {theirs}", ours.problem));
    }
    match ours.hung {
        Some(hung) => {
            let (half, slack) = hangs(game, wire.reference);
            let is_same = hung.place.abs_diff_eq(wire.place(), 0.05)
                && hung.half_extents.abs_diff_eq(half, 0.05)
                && (hung.slack - slack).abs() < 1e-5;
            if !is_same {
                wrong.push(format!("hangs {hung:?}, theirs {} {half} {slack}", wire.place()));
            }
        }
        None if wire.place() != before => wrong.push(format!("moved to {}", wire.place())),
        None => {}
    }
    let theirs = std::mem::take(&mut scene().sparks);
    let is_same = match (ours.sparks, theirs.as_slice()) {
        (Sparks::Unchanged, []) | (Sparks::Off, [Sparked::Shown(false)]) => true,
        (Sparks::On { pose: None }, [Sparked::Shown(true)]) => true,
        (Sparks::On { pose: Some((place, heading)) }, [Sparked::Shown(true), Sparked::Moved(at, turned)]) => {
            place.abs_diff_eq(*at, 0.05) && (heading - turned).abs() < 1e-3
        }
        _ => false,
    };
    if !is_same {
        wrong.push(format!("sparks {:?}, theirs {theirs:?}", ours.sparks));
    }
    wrong
}

/// The ends as the game has them: the first one, the one that the player looks at, and its side.
fn ends(place: &Place) -> (Option<Fixed<usize>>, Option<usize>, u32) {
    let [first, current] = [at::FIRST_END, at::CURRENT_END].map(|end| place.number(read(end, 0)));
    assert_eq!(read::<u32>(at::LAST_END, 0), read::<u32>(at::FIRST_END, 0));
    let first = first.map(|thing| Fixed { thing, side: side(read(at::FIRST_SIDE, 0)) });
    (first, current, read(at::CURRENT_SIDE, 0))
}

/// How many things surely are no joined meshes. Wires lead to these.
const SINGLE: u32 = 6;

/// Things with points for wires, some of which are wired and have power.
fn surround<'a>(game: &'a Game, parts: &[Description], random: &mut Random) -> (Place<'a>, Power) {
    let mut place = Place::new(game);
    let spread = if random.below(3) == 0 { 900.0 } else { 350.0 };
    for number in 0..8 {
        let mut what = parts[random.below(parts.len() as u32) as usize].clone();
        what.kind = [Kind::Solid { is_stackable: true }, Kind::Plant, Kind::Tree][random.below(3) as usize];
        let at = Vec3::from_array(std::array::from_fn(|_| random.signed_unit() * spread)) * Vec3::new(1.0, 1.0, 0.3);
        place.add(&what, at, random.between(0.0, 6.0), number >= SINGLE && random.below(2) == 0);
        add_wire_points(&mut place, random);
    }
    let count = place.placed.len();
    let powered: Vec<_> = (0..count).map(|_| random.below(2) == 0).collect();
    let mut wired = HashSet::new();
    for from in 0..count {
        for to in 0..count {
            (0..3).filter(|_| random.below(5) == 0).for_each(|side| {
                wired.insert((from, to, side));
            });
        }
    }
    *scene() = Scene {
        powered: (0..count).filter(|&thing| powered[thing]).map(|thing| 0x200 + thing as u32).collect(),
        wired: wired.iter().map(|&(from, to, side)| (place.handle(Some(from)), place.handle(Some(to)), side)).collect(),
        ..Scene::default()
    };
    (place, Power { powered, wired })
}

/// The player wants to fix an end of the wire.
fn click(
    laying: &mut Laying<usize>,
    place: &Place,
    power: &Power,
    limits: &WireLimits,
    wire: &Placed,
    fixings: &mut [u32; 3],
) {
    const SET_LENGTH: usize = 0x1_4009_a800;
    let game = place.stage.game;
    let ours = laying.fix(power, limits);
    let is_done = call!(game, 0x1_4020_cda0, fn(Object) -> bool, place.stage.view);
    assert_eq!(!matches!(ours, Fixing::Refused), is_done, "{ours:?}");
    scene().sparks.clear();
    fixings[match ours {
        Fixing::Begun(_) => 0,
        Fixing::Done(_) => {
            // The player holds the next wire, which has no length yet.
            write(at::HELD, 0, handle(game, wire.reference));
            let (list, half) = (extra(wire.reference), [0.0_f32; 3]);
            call!(game, SET_LENGTH, fn(Object, Object, Object, &[f32; 3], Object), list, 0, 0, &half, 0);
            1
        }
        Fixing::Refused => 2,
    }] += 1;
}

#[test]
#[ignore = "needs the game's executable and files"]
fn wires_touch_the_same_things() {
    /// `Workshop::CheckSplineIntersections`.
    const TOUCHES: usize = 0x1_401f_b870;
    let parts = load(&PARTS);
    let mut game = prepare();
    let _own = replace_all(&mut game, &STAND_INS);
    // How often a wire touches and not: one that is hardly in something, and one that is deeper.
    let mut counts = [[0; 2]; 2];
    let (mut total, mut wrong) = (0, Vec::new());
    for case in 0..400 {
        let mut random = Random::new(20_000 + case);
        set_dirt(random.below(2) == 0);
        let mut place = Place::new(&game);
        let mut what = parts[random.below(parts.len() as u32) as usize].clone();
        let kind = [Kind::Solid { is_stackable: true }, Kind::Plant, Kind::Tree][random.below(3) as usize];
        let is_joined = random.below(2) == 0;
        what.kind = kind;
        place.add(&what, Vec3::ZERO, random.between(0.0, 6.0), is_joined);
        if random.below(2) == 0 {
            // Layers that are in the way of wires, and some that are not.
            place.change_layer([1, 2, 4, 9, 10, 29, 3, 8, 13, 17][random.below(10) as usize], None);
        }
        if !is_joined && random.below(6) == 0 {
            make_wire(&place.placed[0]);
            place.ours.things[0].kind = Kind::Wire;
        }
        let post = parts.iter().find(|part| part.name.ends_with("DeerFence_Post01.nif")).unwrap();
        let wire = place.stage.add(0x100, post, Vec3::Z * 1500.0, Vec3::ZERO, true);
        make_wire(&wire);
        place.look(view_at(&mut random, Vec3::ZERO, 500.0));
        write(at::CURRENT_END, 0, 0_u32);
        for _ in 0..12 {
            // Somewhere near, and then right at the surface.
            let way = f4_core::maths::direction(Vec3::from_array(std::array::from_fn(|_| random.signed_unit())));
            let depth = random.between(0.05, 3.0);
            let Some(at) = touching(&place, post, way, depth) else { continue };
            wire.set_pose(at, 0.0);
            wire.follow();
            place.stage.sync(&wire);
            let end = (!is_joined && random.below(4) == 0).then_some(0);
            let ends = [end.map_or(0, |end: usize| place.placed[end].reference), 0];
            let theirs = call!(
                &game,
                TOUCHES,
                fn(Object, Object, Object, Object) -> bool,
                place.stage.view,
                wire.reference,
                ends[0],
                ends[1]
            );
            let ours = goes_through_things(&place, &post.blocks, &wire.transform(), [end, None]);
            total += 1;
            counts[usize::from(depth > 1.4)][usize::from(theirs)] += 1;
            if ours != theirs {
                wrong.push(format!("{case} {} {kind:?} joined {is_joined} {depth}: ours {ours}", what.name));
            }
        }
    }
    println!("{total} places, {counts:?}, {} differ", wrong.len());
    wrong.iter().take(10).for_each(|wrong| println!("{wrong}"));
    assert!(counts.iter().flatten().all(|&count| count > 50), "{counts:?}");
    assert!(wrong.len() * 200 <= total, "{} of {total} differ", wrong.len());
}

/// Where something that comes from far away is so deep in the only thing there.
fn touching(place: &Place, what: &Description, way: Vec3, depth: f32) -> Option<Vec3> {
    const FAR: f32 = 1000.0;
    let sought = Sought { layers: Some(u64::MAX), filter: Filter { group: 6, ..Filter::default() } };
    let goal = place.ours.things[0].place.point(place.ours.things[0].bounds.center());
    let from = goal - way * FAR;
    let steps = what.blocks.iter().filter_map(|block| {
        let pose = Pose { position: from + block.place.translation, rotation: Quat::from_mat3(&block.place.rotation) };
        let to = pose.position + way * FAR * 1.5;
        place.physics().sweep(&Sweep { shape: &block.shape, from: pose, to, sought }).map(|hit| hit.distance)
    });
    steps.min_by(f32::total_cmp).map(|distance| from + way * (distance + depth))
}

#[test]
#[ignore = "needs the game's executable and files"]
fn wires_are_laid_the_same() {
    let parts = load(&PARTS);
    let mut game = prepare();
    let _own = replace_all(&mut game, &STAND_INS);
    set_dirt(false);
    let (rules, limits): (Rules, WireLimits) = (game.settings(0), game.settings(0));
    let (mut pictures, mut wrong) = (0, Vec::new());
    // How often there is each reason, and how often a wire is begun, done and refused.
    let (mut reasons, mut fixings) = ([0; 9], [0; 3]);
    let mut moved_sparks = 0;
    for case in 0..250 {
        let mut random = Random::new(4_000 + case);
        let (mut place, power) = surround(&game, &parts, &mut random);
        let workbench = place.stage.open_workshop();
        // Something long and thin stands for what the wire is made of.
        let mut what = parts.iter().find(|part| part.name.ends_with("DeerFence_Post01.nif")).unwrap().clone();
        what.kind = Kind::Wire;
        what.remove_points();
        let wire = place.stage.add(0x100, &what, Vec3::Z * 1500.0, Vec3::ZERO, true);
        make_wire(&wire);
        begin(&place, &wire, workbench);
        let (middle, radius) = what.ball;
        let mut hold = Hold { middle, ..Hold::default() };
        hold.push_away(radius, &rules);
        let mut laying: Laying<usize> = Laying::default();
        // Where the model of the wire is, which follows once a picture is done.
        let mut shown: Transform = wire.transform();
        for picture in 0..20 {
            let spot = place.spot(&mut random);
            let view = view_at(&mut random, spot, 500.0);
            place.look(view);
            if random.below(4) != 0 {
                let seen = (random.below(4) != 0).then(|| {
                    let thing = random.below(SINGLE) as usize;
                    let away = Vec3::from_array(std::array::from_fn(|_| random.signed_unit() * 80.0));
                    Seen { thing, place: place.ours.things[thing].place.translation + away }
                });
                let (thing, at) = seen.map_or((None, Vec3::ZERO), |seen| (Some(seen.thing), seen.place));
                let number = place.handle(thing);
                scene().told = 0;
                let point = at.to_array();
                call!(&game, 0x1_4023_c8e0, fn(Object, &u32, &[f32; 3]), room(8), &number, &point);
                let neighbor = seen.and_then(|seen| place.neighbor(seen.thing));
                let has_changed = laying.aim(seen.zip(neighbor.as_ref()));
                assert_eq!(usize::from(has_changed), scene().told, "{case} {picture}: whether the menu is told");
            }
            if random.below(8) == 0 {
                // The player is faster than the picture.
                click(&mut laying, &place, &power, &limits, &wire, &mut fixings);
                continue;
            }
            let before = wire.place();
            call!(&game, 0x1_401e_f4e0, fn(Object), place.stage.view);
            let (held, _) = hold.pose(&view);
            let ours = laying.frame(&place, &power, held, &what.blocks, &shown, &limits);
            pictures += 1;
            reasons[usize::from(read::<u8>(at::STATUS, 0))] += 1;
            moved_sparks += usize::from(matches!(ours.sparks, Sparks::On { pose: Some(_) }));
            let found = differences(&game, &ours, before, &wire);
            if !found.is_empty() {
                wrong.push(format!("{case} {picture}: {found:#?}"));
                // All that follows depends on this picture.
                break;
            }
            wire.follow();
            shown = wire.transform();
            place.stage.sync(&wire);
            if random.below(3) == 0 {
                click(&mut laying, &place, &power, &limits, &wire, &mut fixings);
            }
            let theirs = ends(&place);
            let goal = laying.goal();
            assert_eq!((laying.start(), goal.map(|goal| goal.thing)), (theirs.0, theirs.1), "{case} {picture}");
            if let Some(goal) = goal {
                assert_eq!(goal.side as u32, theirs.2, "{case} {picture}");
            }
        }
    }
    println!("{pictures} pictures, {reasons:?}, {fixings:?}, {moved_sparks} sparks, {} differ", wrong.len());
    wrong.iter().take(10).for_each(|wrong| println!("{wrong}"));
    assert!([1, 2, 3, 6, 8].into_iter().all(|reason| reasons[reason] > 20), "{reasons:?}");
    assert!(fixings.iter().all(|&count| count > 20) && moved_sparks > 20, "{fixings:?} {moved_sparks}");
    assert!(wrong.is_empty(), "{} of {pictures} differ", wrong.len());
}

#[test]
#[ignore = "needs the game's executable"]
fn wires_can_lead_to_the_same_things() {
    static IS_CONNECTED: Mutex<bool> = Mutex::new(false);
    extern "win64" fn is_connected(_: Object, _: Object, _: Object) -> bool {
        *IS_CONNECTED.lock().unwrap_or_else(PoisonError::into_inner)
    }
    struct One(bool);
    impl Connections<u8> for One {
        fn is_powered(&self, _: u8) -> bool {
            false
        }
        fn are_wired(&self, _: u8, _: u8, _: Side) -> bool {
            false
        }
        fn are_connected(&self, _: u8, _: u8) -> bool {
            self.0
        }
    }
    let mut game = prepare();
    let _others = replace_all(&mut game, &[(0x1_401f_77d0, is_connected as _)]);
    let place = Place::new(&game);
    let workbench = place.stage.open_workshop();
    write(at::WORKBENCH, 0, handle(&game, workbench));
    let wire = original::make_thing(&game, FormId(0x100), original::wire_base(&game));
    write(at::HELD, 0, handle(&game, wire));
    let things = [0x200, 0x201].map(|id| original::make_thing(&game, FormId(id), 0));
    let takes_wires = original::actor_value(&game, original::value::TAKES_WIRES);
    for case in 0..16 {
        let [takes, is_near, has_start, is_start] = std::array::from_fn(|bit| case >> bit & 1 != 0);
        *IS_CONNECTED.lock().unwrap_or_else(PoisonError::into_inner) = is_near;
        let value = original::Value { base: f32::from(u8::from(takes)), ..original::Value::default() };
        original::world().values.insert((things[0], takes_wires), value);
        let start = usize::from(!is_start);
        write(at::FIRST_END, 0, if has_start { handle(&game, things[start]) } else { 0 });
        let theirs = call!(&game, 0x1_4024_4aa0, fn(Object, Object) -> bool, room(8), things[0]);
        let mut laying: Laying<u8> = Laying::default();
        if has_start {
            laying.begin_at(start as u8);
            laying.fix(&One(false), &WireLimits::default());
        }
        assert_eq!(laying.can_lead_to(0, takes, &One(is_near)), theirs, "{takes} {is_near} {has_start} {is_start}");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_look_finds_the_same_side() {
    let parts = load(&PARTS);
    let mut game = prepare();
    let _own = replace_all(&mut game, &STAND_INS);
    // `Workshop::SetSelectedEditItem`, which only notes the thing and shows it in a color.
    let _others = replace_all(&mut game, &[(0x1_4020_77d0, nothing as _)]);
    let mut sides = [0; 3];
    for case in 0..60 {
        let mut random = Random::new(9_000 + case);
        let (place, _) = surround(&game, &parts, &mut random);
        write(at::CURRENT_SIDE, 0, 0_u32);
        // Where a wire began does not matter here.
        write(at::LAST_SIDE, 0, random.below(3));
        let mut laying: Laying<usize> = Laying::default();
        for look in 0..20 {
            let thing = random.below(SINGLE) as usize;
            let away = Vec3::from_array(std::array::from_fn(|_| random.signed_unit() * 80.0));
            let spot = place.ours.things[thing].place.translation + away;
            scene().told = 0;
            let number = place.handle(Some(thing));
            call!(&game, 0x1_4023_c9f0, fn(Object, &u32, &[f32; 3]), room(8), &number, &spot.to_array());
            let has_changed = laying.glance(spot, &place.neighbor(thing).unwrap());
            assert_eq!(usize::from(has_changed), scene().told, "{case} {look}: whether the menu is told");
            laying.begin_at(thing);
            let theirs = side(read(at::CURRENT_SIDE, 0));
            assert_eq!(laying.goal().map(|goal| goal.side), Some(theirs), "{case} {look}");
            sides[theirs as usize] += 1;
        }
    }
    assert!(sides.iter().all(|&count| count > 50), "{sides:?}");
}
