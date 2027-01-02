//! Requests and paths in saves: the game reads ours and writes the same, and we read the game's and write the same.

use std::{
    cell::Cell,
    collections::BTreeSet,
    ffi::c_void,
    ptr,
    sync::{Mutex, Once},
};

use f4_ai::movement::{
    agents::warp::Search,
    controller::{Errand, Papers, Terms},
    travel::papers::{Idles, Originals, Paperwork, RequestKind},
};
use f4_core::{maths::Sphere, random::Random};
use f4_forms::{Link, form::FormId, navmesh::Place};
use f4_navigation::{
    Action, Allowance, ClosedDoors, Destination, Facing, Footing, Hazard, HazardKind, Map, Meshes, Moves, Outcome,
    PathSettings, Preference, Request, Start, Walker,
    avoid::others::{self, Courtesy},
    follow::{Course, Manner, Task},
    walk::steering::Usual,
};
use f4_oracle::game::{Game, game};
use f4_save::Text;
use glam::Vec3;

use crate::{
    ground::Ground,
    original::{Address, Choices, begin, bits, get, memory, object, part, put, replace, set_functions},
    some_meshes,
    streams::{self, Loading, Saving, any_place, cell_of},
};

/// Nobody has an animation here.
struct NoIdles;

impl Idles<u32> for NoIdles {
    fn name(&self, _: u32) -> (Text, u32) {
        unreachable!("nobody has animations here")
    }

    fn find(&self, _: &Text, _: u32) -> Option<u32> {
        None
    }

    fn form(&self, _: u32) -> FormId {
        unreachable!("nobody has animations here")
    }

    fn find_form(&self, _: FormId) -> Option<u32> {
        None
    }
}

/// Lets the game know all kinds of requests, paths and what belongs to them, as it does when it starts.
fn register(game: &Game) {
    const ALL: [usize; 14] = [
        0x1_429b_f540,
        0x1_42a6_56f0,
        0x1_42a6_5930,
        0x1_42a6_5a80,
        0x1_42a6_6550,
        0x1_42a6_65a0,
        0x1_42a6_65f0,
        0x1_42aa_e0c0,
        0x1_42aa_e110,
        0x1_42b3_8bc0,
        0x1_42b3_9030,
        0x1_42b3_c400,
        0x1_42b3_c790,
        0x1_42a6_54c0,
    ];
    static DONE: Once = Once::new();
    // SAFETY: these take and give nothing.
    DONE.call_once(|| ALL.into_iter().for_each(|one| unsafe { game.function::<unsafe extern "win64" fn()>(one)() }));
}

/// Who opens doors here.
const OPENER: FormId = FormId(0x14);
/// Worlds whose meshes are loaded. All other forms are cells.
static WORLDS: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());

/// What the game asks others while it reads and writes.
mod answers {
    use super::*;

    /// Where an actor has the part that knows their number.
    const NUMBERED: usize = 0x128;

    /// Somebody, for any number but 0.
    pub unsafe extern "win64" fn actor(number: u32) -> Address {
        const ACTOR: u8 = 0x41;
        if number == 0 {
            return ptr::null_mut();
        }
        let actor = memory(0x400);
        put(actor, 0x1a, ACTOR);
        set_functions(actor, 0x20, &[]);
        // Nobody ever lets go of the last reference.
        put(actor, 0x28, 0x200_u32);
        set_functions(actor, NUMBERED, &[(1, self::number as *const c_void)]);
        put(actor, NUMBERED + 8, number);
        actor
    }

    pub unsafe extern "win64" fn number(numbered: Address) -> u32 {
        get(numbered, 8)
    }

    /// Their handle is their number.
    pub unsafe extern "win64" fn handle(actor: Address, handle: Address) -> Address {
        put(handle, 0, get::<u32>(actor, NUMBERED + 8));
        handle
    }

    pub unsafe extern "win64" fn of_handle(handle: Address, found: Address) -> bool {
        // SAFETY: as above.
        let actor = unsafe { actor(get(handle, 0)) };
        put(found, 0, actor);
        !actor.is_null()
    }

    /// Copies of their keys, which are nothing here.
    pub unsafe extern "win64" fn keys(list: Address, _: Address) -> Address {
        list
    }

    pub unsafe extern "win64" fn no_keys(_: Address) {}

    /// A world or a cell.
    pub unsafe extern "win64" fn form(_: Address, number: u32) -> Address {
        const WORLD: u8 = 0x4a;
        const CELL: u8 = 0x3f;
        let form = memory(0x20);
        put(form, 0x1a, if WORLDS.lock().unwrap().contains(&number) { WORLD } else { CELL });
        put(form, 0x14, number);
        form
    }

    /// Any mesh is there.
    pub unsafe extern "win64" fn mesh(_: Address, number: u32) -> Address {
        let info = memory(0x80);
        put(info, 0, number);
        info
    }
}

/// Lets the game find those who open doors.
fn replace_openers(game: &mut Game) {
    replace! { game,
        0x1_4015_2c90 => answers::actor,
        0x1_40d8_9690 => answers::handle,
        0x1_4002_3870 => answers::of_handle,
        0x1_4030_acc0 => answers::keys,
        0x1_4030_b020 => answers::keys,
        0x1_4030_afc0 => answers::no_keys,
    }
}

/// Remembers which forms are worlds, of all those with meshes.
fn find_worlds(ground: &Ground) {
    let map = &ground.maps.map;
    let places = ground.maps.infos.keys().filter_map(|&number| map.info(Link::new(FormId(number)))?.place);
    let worlds =
        places.filter_map(|place| if let Place::World { world, .. } = place { Some(world.id.0) } else { None });
    *WORLDS.lock().unwrap() = worlds.collect();
}

/// Lets the game find all meshes of the owner.
fn replace_meshes(ground: &mut Ground) {
    const MESH_MAP: usize = 0x1_45a0_5f90;
    if WORLDS.lock().unwrap().is_empty() {
        find_worlds(ground);
    }
    let game = &mut *ground.game;
    replace! { game, 0x1_4076_c940 => answers::form, }
    // SAFETY: the game has a pointer there.
    unsafe { *game.global::<Address>(MESH_MAP) = object(&[(2, answers::mesh as *const c_void)]) };
}

/// The functions of the game that read and write something with its kind before it.
#[derive(Clone, Copy)]
struct Format {
    read: usize,
    write: usize,
}

const REQUEST: Format = Format { read: 0x1_40f4_14f0, write: 0x1_40f4_1d60 };
const PATH: Format = Format { read: 0x1_40f4_1610, write: 0x1_40f4_1dc0 };

type Visit = unsafe extern "win64" fn(Address, *mut Address) -> bool;

impl Format {
    /// Lets the game read something, all of it.
    fn read(self, game: &Game, data: &[u8]) -> Address {
        let loading = Loading::new(game, data, 68);
        let mut thing = ptr::null_mut();
        // SAFETY: the signature is that of the original, which gets a stream and an empty smart pointer.
        assert!(unsafe { game.function::<Visit>(self.read)(loading.stream, &mut thing) });
        assert_eq!(loading.place(), data.len());
        thing
    }

    /// Lets the game write it.
    fn write(self, game: &Game, mut thing: Address) -> Vec<u8> {
        let saving = Saving::new(game);
        // SAFETY: as above.
        assert!(unsafe { game.function::<Visit>(self.write)(saving.stream, &mut thing) });
        saving.written()
    }
}

fn any_hazard(choices: &mut Choices) -> Hazard {
    let position = choices.vector(4000.0);
    let kind = match choices.0.below(3) {
        0 => HazardKind::Sphere,
        1 => HazardKind::Line(choices.vector(900.0)),
        _ => HazardKind::Blocked,
    };
    Hazard { position, radius: choices.between(1.0, 900.0), cost: choices.between(0.0, 50.0), kind }
}

fn any_start(choices: &mut Choices) -> Start {
    let heading = choices.one_in(2).then(|| choices.between(-3.0, 3.0));
    Start { position: choices.vector(9000.0), place: any_place(choices), heading }
}

fn any_errand(choices: &mut Choices) -> Errand {
    let start = any_start(choices);
    let facing = match choices.0.below(3) {
        0 => None,
        1 => Some(Facing::Heading(choices.between(-3.0, 3.0))),
        _ => Some(Facing::Toward(choices.vector(900.0))),
    };
    let end_pace = choices.one_of(&[0.0, 0.0, 1.0, 2.0]);
    let goal = Destination {
        position: choices.vector(9000.0),
        place: any_place(choices),
        radius: choices.between(0.0, 300.0),
        height_difference: choices.between(10.0, 300.0),
        facing,
        is_halt: end_pace == 0.0,
    };
    let floats = choices.one_in(3);
    let moves = Moves::from_bits_truncate(choices.0.below(32) as u8) - Moves::FLOAT;
    let moves = if floats { moves | Moves::FLOAT } else { moves };
    let radius = choices.between(5.0, 200.0);
    let forms: Vec<_> = (0..choices.0.below(4)).map(|_| FormId(choices.0.below(0x1000) + 0x800)).collect();
    let is_halt = choices.one_in(5);
    let mut terms = Terms::from_bits_truncate(choices.0.below(32) as u8);
    terms.set(Terms::IS_HALT, is_halt);
    let pace = choices.between(0.0, 3.0);
    let request = Request {
        start,
        other_starts: (0..choices.0.below(3)).map(|_| any_start(choices)).collect(),
        goal,
        preference: choices.one_of(&[Preference::Seek, Preference::Avoid]),
        area: choices.one_in(3).then(|| Sphere { center: choices.vector(900.0), radius: choices.between(1.0, 900.0) }),
        hazards: (0..choices.0.below(4)).map(|_| any_hazard(choices)).collect(),
        tries: choices.0.below(6) as u16,
        allowance: Allowance::from_bits_truncate(choices.0.below(32) as u8),
    };
    let closed_doors = choices.one_of(&[ClosedDoors::Avoid, ClosedDoors::Open, ClosedDoors::IfAllowed]);
    let task = Task {
        start: start.position,
        goal,
        is_open: choices.one_in(4),
        // A halt does not say that.
        is_soft: !is_halt && choices.one_in(3),
        facing_tolerance: choices.between(0.0, 3.0),
        end_pace,
        usual: Usual { pace, acceleration: choices.between(0.1, 4.0) },
        deceleration: choices.between(0.1, 4.0),
        radius,
        float_height: floats.then(|| choices.between(1.0, 200.0)),
        cuts_corners: choices.one_in(3),
        manner: Manner {
            needs_start: choices.one_in(2),
            corrects_start: choices.one_in(2),
            skips_end: choices.one_in(2),
        },
    };
    Errand {
        search: Search {
            request,
            walker: Walker { radius, height: choices.between(50.0, 300.0), moves, closed_doors },
        },
        task,
        others: others::Errand {
            courtesy: match choices.0.below(4) {
                0 => Courtesy::Usual,
                1 => Courtesy::None,
                2 => Courtesy::Also(forms),
                _ => Courtesy::Except(forms),
            },
            pace: Some(pace),
        },
        turn: Vec3::new(choices.0.unit(), choices.0.unit(), 1.0),
        turn_acceleration: choices.between(0.1, 4.0),
        terms,
    }
}

/// Writes something of ours as a save has it: its kind, and then the thing.
fn write_errand(paperwork: &mut Paperwork<'_, NoIdles>, errand: &Errand) -> Vec<u8> {
    let kind = Papers::<u32>::errand_kind(paperwork, errand);
    let mut body = streams::write(|output| {
        Papers::<u32>::errand(paperwork, kind, &mut Some(errand.clone()), output);
    });
    let mut all = kind.to_le_bytes().to_vec();
    all.append(&mut body);
    all
}

fn read_errand(paperwork: &mut Paperwork<'_, NoIdles>, data: &[u8]) -> Errand {
    let kind = u32::from_le_bytes(*data[..4].as_array().unwrap());
    let mut errand = None;
    streams::read(&data[4..], 68, |input| Papers::<u32>::errand(paperwork, kind, &mut errand, input));
    errand.expect("the game has such requests")
}

fn write_course(paperwork: &mut Paperwork<'_, NoIdles>, course: &Course) -> Vec<u8> {
    let kind = Papers::<u32>::course_kind(paperwork, course);
    let mut body = streams::write(|output| {
        Papers::<u32>::course(paperwork, kind, &mut Some(course.clone()), output);
    });
    let mut all = kind.to_le_bytes().to_vec();
    all.append(&mut body);
    all
}

fn read_course(paperwork: &mut Paperwork<'_, NoIdles>, data: &[u8]) -> Course {
    let kind = u32::from_le_bytes(*data[..4].as_array().unwrap());
    let mut course = None;
    streams::read(&data[4..], 68, |input| Papers::<u32>::course(paperwork, kind, &mut course, input));
    course.expect("the game has such paths")
}

/// Where two saves differ first, and what is around it.
fn assert_same(ours: &[u8], theirs: &[u8], when: &str) {
    let Some(at) = (0..ours.len().max(theirs.len())).find(|&at| ours.get(at) != theirs.get(at)) else { return };
    let around = |data: &[u8]| data[at.saturating_sub(24).min(data.len())..(at + 24).min(data.len())].to_vec();
    panic!("{when}: byte {at} of {} and {}:\n{:02x?}\n{:02x?}", ours.len(), theirs.len(), around(ours), around(theirs));
}

/// Whether a request of the game means what an errand of ours says. The places are those of the original's classes.
fn compare_meaning(request: Address, errand: &Errand) {
    let Errand { search: Search { request: ours, walker }, task, others, turn, turn_acceleration, terms } = errand;
    let position = |offset: usize| bits(Vec3::from(get::<[f32; 3]>(request, offset)));
    let cell = |offset: usize| get::<[u32; 2]>(get(request, offset + 0x20), 0x10);
    assert_eq!((position(0x10), cell(0x10)), (bits(ours.start.position), cell_of(ours.start.place)));
    let has_heading = get::<u8>(request, 0x3b) & 1 != 0;
    assert_eq!(has_heading.then(|| get::<f32>(request, 0x40)), ours.start.heading);
    assert_eq!((position(0x58), cell(0x58)), (bits(ours.goal.position), cell_of(ours.goal.place)));
    let facing = match get::<u8>(request, 0x83) >> 2 & 3 {
        0 => None,
        1 => Some(Facing::Heading(get(request, 0x48))),
        3 => Some(Facing::Toward(get::<[f32; 3]>(request, 0x48).into())),
        other => panic!("{other}"),
    };
    assert_eq!(facing, ours.goal.facing);
    let goal: [f32; 3] = get(request, 0x88);
    assert_eq!(goal, [ours.goal.height_difference, ours.goal.radius, task.end_pace]);
    assert_eq!(get::<f32>(request, 0x54), task.facing_tolerance);
    assert_eq!([get::<u8>(request, 0x82) & 2 != 0, get::<u8>(request, 0x83) & 1 != 0], [task.is_open, task.is_soft]);
    assert_eq!(get::<u8>(request, 0x83) & 2 != 0, terms.contains(Terms::IS_HALT));
    let area: [f32; 4] = get(request, 0xa0);
    let wanted = ours.area.map_or([f32::MAX; 4], |area| area.center.extend(area.radius).to_array());
    assert_eq!(area, wanted);
    let flags: u16 = get(request, 0xba);
    let allowed = [0, 1, 2, 8, 10].map(|bit| flags >> bit & 1 != 0);
    let all = [Allowance::INCOMPLETE, Allowance::GAPS, Allowance::MIDDLES, Allowance::LOADED, Allowance::MOVE_GOAL];
    assert_eq!(allowed, all.map(|one| ours.allowance.contains(one)));
    assert_eq!(flags >> 5 & 1 != 0, ours.preference == Preference::Avoid);
    assert_eq!(flags >> 7 & 1 != 0, task.cuts_corners);
    assert_eq!(get::<u16>(request, 0xb8), ours.tries);
    assert_eq!(get::<[f32; 2]>(request, 0xc0), [walker.radius, walker.height]);
    assert_eq!(get::<u8>(request, 0xdc), walker.moves.bits());
    let float_height = walker.moves.contains(Moves::FLOAT).then(|| get::<f32>(request, 0xc8));
    assert_eq!(float_height, task.float_height);
    let who: u32 = get(request, 0xd8);
    let terms_there = [8, 9, 10, 11].map(|bit| who >> bit & 1 != 0);
    let all = [Terms::GIVES_UP_AT_ONCE, Terms::STAYS_AS_IT_IS, Terms::MAY_WARP, Terms::IS_GIVEN];
    assert_eq!(terms_there, all.map(|term| terms.contains(term)));
    let doors = match who >> 2 & 3 {
        2 => ClosedDoors::Avoid,
        3 if !get::<Address>(request, 0xd0).is_null() => ClosedDoors::IfAllowed,
        _ => ClosedDoors::Open,
    };
    assert_eq!(doors, walker.closed_doors);
    // Short lists are in the request itself.
    let count = get::<u32>(request, 0xf0) as usize;
    let list = if get::<u32>(request, 0xe0) >> 31 == 1 { part(request, 0xe8) } else { get(request, 0xe8) };
    let list = || (0..count).map(|number| get::<u32>(list, 4 * number)).collect::<Vec<_>>();
    let wanted = match &others.courtesy {
        Courtesy::Usual => (0, 0),
        Courtesy::None => (1, 0),
        Courtesy::Also(list) => (2, list.len()),
        Courtesy::Except(list) => (3, list.len()),
    };
    assert_eq!((get::<u32>(request, 0xf8) & 3, list().len()), wanted);
    compare_speeds(request, errand, *turn, *turn_acceleration);
}

/// Asks the game how fast somebody goes with a request.
fn compare_speeds(request: Address, errand: &Errand, turn: Vec3, turn_acceleration: f32) {
    let speeds: Address = get(request, 0x100);
    type Ask = unsafe extern "win64" fn(Address) -> f32;
    type AskAll = unsafe extern "win64" fn(Address, Address) -> Address;
    // SAFETY: the functions of `IMovementParameters` are in this order, and one gives a vector.
    unsafe {
        let functions: Address = get(speeds, 0);
        let ask = |number: usize| get::<Ask>(functions, 8 * number)(speeds);
        let all = memory(0x10);
        get::<AskAll>(functions, 8 * 5)(speeds, all);
        let task = &errand.task;
        let expected = [task.usual.pace, task.usual.acceleration, task.deceleration, turn_acceleration];
        assert_eq!([1, 2, 3, 4].map(ask), expected);
        assert_eq!(Vec3::from(get::<[f32; 3]>(all, 0)), turn);
    }
    let manner: [bool; 3] = get(request, 0x138);
    let Manner { needs_start, corrects_start, skips_end } = errand.task.manner;
    assert_eq!(manner, [corrects_start, needs_start, skips_end]);
}

/// Something in a request that nobody here knows, or that an errand has no place for, gets other values.
fn change_unknown(request: Address, choices: &mut Choices) {
    let mut change = |offset: usize, mask: u8| {
        let byte: u8 = get(request, offset);
        put(request, offset, byte ^ (choices.0.below(256) as u8 & mask));
    };
    // What is known of the places, and notes about them.
    change(0x3a, 0xff);
    change(0x3b, 0xfe);
    change(0x82, 0xfd);
    change(0x83, 0xf0);
    // Flags of the search, and of who walks.
    change(0xba, 0x58);
    change(0xbb, 0xfa);
    change(0xd8, 0xf3);
    change(0xda, 0xff);
    change(0xf8, 0xfc);
    put(request, 0xb0, [choices.between(0.0, 3.0), choices.between(0.0, 3.0)]);
}

#[test]
#[ignore = "needs the game"]
fn requests_are_saved_in_the_same_way() {
    let mut game = game();
    register(&game);
    let (map, meshes, settings) = (Map::default(), Meshes::default(), PathSettings::default());
    let count = if std::env::var_os("F4_ALL_WAYS").is_some() { 50_000 } else { 4_000 };
    let mut kinds = [0; 6];
    for seed in 0..count {
        begin();
        streams::prepare(&mut game);
        replace_openers(&mut game);
        let choices = &mut Choices::new(seed);
        let mut errand = any_errand(choices);
        let mut originals = Originals::default();
        let keys = (errand.search.walker.closed_doors == ClosedDoors::IfAllowed).then(|| (OPENER, seed % 2 == 0));
        let mut paperwork = Paperwork {
            originals: &mut originals,
            map: &map,
            meshes: &meshes,
            settings: &settings,
            keys,
            idles: &NoIdles,
        };
        let mut ours = write_errand(&mut paperwork, &errand);
        let all = [
            RequestKind::Way,
            RequestKind::Halt,
            RequestKind::Turn,
            RequestKind::StraightLine,
            RequestKind::Quest,
            RequestKind::Plain,
        ];
        if !errand.terms.contains(Terms::IS_HALT) {
            let kind = choices.0.below(5) as usize;
            let kind = if kind == 1 { 5 } else { kind };
            ours[..4].copy_from_slice(&all[kind].number().to_le_bytes());
            kinds[kind] += 1;
        } else {
            kinds[1] += 1;
        }

        // The game understands it in the same way, and writes the same.
        let theirs = REQUEST.read(&game, &ours);
        compare_meaning(theirs, &errand);
        assert_same(&ours, &REQUEST.write(&game, theirs), &format!("{seed}: {errand:?}"));

        // We understand what the game writes, and keep what we do not know.
        change_unknown(theirs, choices);
        let changed = REQUEST.write(&game, theirs);
        let read = read_errand(&mut paperwork, &changed);
        // What a float of the search is for does not matter to an errand.
        errand.search.request.start.heading = read.search.request.start.heading;
        assert_eq!(read, errand, "{seed}");
        assert_same(&write_errand(&mut paperwork, &read), &changed, &format!("{seed}: changed"));
        // Without the original, it is at least the same errand.
        let mut nothing = Originals::default();
        let mut fresh = Paperwork { originals: &mut nothing, ..paperwork };
        let again = write_errand(&mut fresh, &read);
        compare_meaning(REQUEST.read(&game, &again), &read);
    }
    println!("{kinds:?}");
    assert!(kinds.iter().all(|count| *count > 100), "{kinds:?}");
}

#[test]
#[ignore = "needs the game"]
fn early_speeds_mean_the_same() {
    /// The kind of speeds that only early versions of the game wrote, and where a request without lists has it.
    const FIXED: &str = "MovementParametersFixed";
    const USUAL: &str = "MovementParameters";
    let mut game = game();
    register(&game);
    let (map, meshes, settings) = (Map::default(), Meshes::default(), PathSettings::default());
    for seed in 0..500 {
        begin();
        streams::prepare(&mut game);
        replace_openers(&mut game);
        let choices = &mut Choices::new(seed);
        let errand = any_errand(choices);
        let mut originals = Originals::default();
        let keys = Some((OPENER, true));
        let mut paperwork = Paperwork {
            originals: &mut originals,
            map: &map,
            meshes: &meshes,
            settings: &settings,
            keys,
            idles: &NoIdles,
        };
        let mut data = write_errand(&mut paperwork, &errand);
        let [usual, fixed] = [USUAL, FIXED].map(|name| f4_ai::movement::agents::saved::kind(name).to_le_bytes());
        let at = (0..data.len() - 4).find(|&at| data[at..at + 4] == usual).unwrap();
        data[at..at + 4].copy_from_slice(&fixed);
        let theirs = REQUEST.read(&game, &data);
        let read = read_errand(&mut paperwork, &data);
        // Nobody knows whose speeds these are, so the game gives the same for all.
        compare_speeds(theirs, &read, read.turn, read.turn_acceleration);
        assert_eq!([read.task.usual.pace, read.task.usual.acceleration], [1.0, 2.0]);
        assert_same(&write_errand(&mut paperwork, &read), &data, &format!("{seed}"));
        assert_same(&data, &REQUEST.write(&game, theirs), &format!("{seed}"));
    }
}

/// Reads and writes the paths that our search finds on real meshes, with the game between.
#[test]
#[ignore = "needs the game"]
fn paths_are_saved_in_the_same_way() {
    let seen = Cell::new([0; 4]);
    for number in some_meshes(25) {
        let game = game();
        register(&game);
        let mut random = Random::new(number);
        let Some(mut ground) = Ground::load(game, number, 5, &mut random) else { continue };
        let paths: Vec<_> = (0..4)
            .map(|_| {
                let [from, to] = [0; 2].map(|_| ground.any_place(&mut random));
                let place = |at: &f4_navigation::Location| {
                    let mesh = Link::new(FormId(ground.number(at.at.mesh())));
                    ground.maps.map.info(mesh).unwrap().place.unwrap()
                };
                let start = Start { position: from.position, place: place(&from), heading: None };
                let request = Request::new(start, Destination::new(to.position, place(&to)));
                let walker = Walker::default();
                ground.builder(&walker).build(&request)
            })
            .collect();
        begin();
        streams::prepare(&mut ground.game);
        replace_meshes(&mut ground);
        let game = &*ground.game;
        for mut path in paths {
            let mut count = seen.get();
            count[0] += usize::from(path.outcome == Outcome::Complete);
            count[1] += usize::from(path.outcome == Outcome::Incomplete);
            // A door, and a jump, as few of these paths have one.
            if path.points.len() > 2 && random.below(3) == 0 {
                let action = if random.below(2) == 0 { Action::Jump } else { Action::Door(Link::new(FormId(0x1234))) };
                path.points[1].action = Some(action);
                count[2] += 1;
            }
            count[3] += usize::from(path.stops.iter().any(|stop| stop.door.is_some()));
            seen.set(count);
            if path.outcome == Outcome::Nowhere {
                // Nobody gets such a path.
                continue;
            }
            // Whether a stop is exact only matters to the search.
            path.stops.iter_mut().for_each(|stop| stop.is_exact = true);
            let radius = (random.below(3) == 0).then(|| random.between(0.0, 90.0));
            let course = Course { path, radius, is_elsewhere: random.below(3) == 0 };
            let mut originals = Originals::default();
            let mut paperwork = Paperwork {
                originals: &mut originals,
                map: &ground.maps.map,
                meshes: &ground.meshes,
                settings: &ground.settings,
                keys: None,
                idles: &NoIdles,
            };
            let ours = write_course(&mut paperwork, &course);
            let theirs = PATH.read(game, &ours);
            compare_points(theirs, &course, &ground);
            assert_same(&ours, &PATH.write(game, theirs), &format!("{number:x}"));
            let read = read_course(&mut paperwork, &ours);
            assert_eq!(read, course, "{number:x}");
            assert_same(&write_course(&mut paperwork, &read), &ours, "again");
        }
    }
    let seen = seen.get();
    println!("{seen:?}");
    assert!(seen[0] > 50 && seen[1] > 20 && seen[2] > 20, "{seen:?}");
}

/// Whether a path of the game has the same points and stops as ours.
fn compare_points(path: Address, course: &Course, ground: &Ground) {
    const POINT: usize = 0x48;
    let path_of = &course.path;
    assert_eq!(get::<u32>(path, 0xa0) as usize, path_of.points.len());
    assert_eq!(get::<u32>(path, 0x80) as usize, path_of.stops.len());
    assert_eq!(get::<bool>(path, 0xac), path_of.outcome == Outcome::Incomplete);
    assert_eq!(get::<bool>(path, 0xad), course.is_elsewhere);
    let radius: f32 = get(path, 0xa8);
    assert_eq!((radius >= 0.0).then_some(radius), course.radius);
    let points: Address = get(path, 0x90);
    for (number, point) in path_of.points.iter().enumerate() {
        let theirs = part(points, POINT * number);
        assert_eq!(bits(point.position), bits(Vec3::from(get::<[f32; 3]>(theirs, 0))));
        assert_eq!(bits(point.tangent), bits(Vec3::from(get::<[f32; 3]>(theirs, 0x38))));
        let mesh: Address = get(theirs, 0x10);
        let mesh = if mesh.is_null() { 0 } else { get::<u32>(mesh, 0) };
        let (wanted, triangle) = match point.footing {
            Footing::Triangle(at) => (ground.number(at.mesh()), at.triangle()),
            Footing::Mesh(mesh) => (mesh.id.0, u16::MAX),
            Footing::Unknown => (0, u16::MAX),
        };
        assert_eq!((mesh, get::<u16>(theirs, 0x28)), (wanted, triangle));
        let notes: u8 = get(theirs, 0x2b);
        assert_eq!([notes & 0x10 != 0, notes & 4 != 0], [point.is_in_water, point.is_not_loaded]);
        assert_eq!(get::<*const c_void>(theirs, 0x30).is_null(), point.action.is_none());
    }
}
