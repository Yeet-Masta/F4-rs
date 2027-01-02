//! What the game does when something is taken up, put back or built, in which order.
//!
//! Stand-ins write down that they were called. Nothing has a place here; the other tests of placing look at that.

use std::{
    ffi::c_void,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::FormId;
use f4_gameplay::settlement::placing::{
    Price,
    steps::{Handled, Step, build, end_that_stays, put_back, put_down, settle_carried, take_along, take_up},
};
use f4_oracle::game::Game;
use glam::Vec3;

#[expect(dead_code, reason = "the tests of settlements use the rest")]
#[path = "settlements/original.rs"]
mod original;

use original::{Object, call, extra, known_form, read, room, write};

/// Where the game keeps what the player has taken up.
mod at {
    pub const HELD: usize = 0x1_458d_f96c;
    pub const WORKBENCH: usize = 0x1_458d_fdbc;
    pub const IS_TAKEN: usize = 0x1_458d_f5f0;
    pub const EDITS: usize = 0x1_436d_ba81;
    pub const IS_GROUP: usize = 0x1_458d_f5f1;
    pub const PLACE: usize = 0x1_458d_fe20;
    pub const CHECKS_BEDS: usize = 0x1_458d_f615;
    pub const SHOWN_STATUS: usize = 0x1_458d_f5ef;
    pub const KEEPS_COMPONENTS: usize = 0x1_436d_bf78;
    pub const COMPONENTS: usize = 0x1_458d_fe3c;
    /// Whether there is a box around what was taken up, and the box.
    pub const HAS_BOX: usize = 0x1_458d_f5f3;
    pub const BOX: usize = 0x1_458d_fe00;
    /// The ends of a wire: the one that stays, the one that is chosen now, and the one that came along.
    pub const LAST_END: usize = 0x1_458d_fdac;
    pub const TAKEN_END: usize = 0x1_458d_fdb0;
    pub const CURRENT_END: usize = 0x1_458d_fdb4;
    pub const FIRST_END: usize = 0x1_458d_fdb8;
}

/// Forms that the game knows by name.
mod known {
    pub const STANDS_ON: usize = 0x1_458d_f790;
    pub const IS_SOUND_ROOM: usize = 0x1_458d_f6e8;
}

const PLACE: usize = 0xd0;
const FLAGS: usize = 0x10;
const IS_HIDDEN: u32 = 1 << 11;
const KIND: usize = 0x1a;

/// What the stand-ins know, and what they saw.
#[derive(Default)]
struct Scene {
    steps: Vec<Step>,
    main: Object,
    things: Vec<(Object, Handled)>,
    price: Option<Price>,
    /// The ends of the wire.
    ends: [u32; 2],
}

fn scene() -> MutexGuard<'static, Scene> {
    static SCENE: OnceLock<Mutex<Scene>> = OnceLock::new();
    SCENE.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

fn note(step: Step) {
    scene().steps.push(step);
}

fn of(thing: Object) -> Handled {
    scene().things.iter().find(|(object, _)| *object == thing).map_or_else(Handled::default, |(_, handled)| *handled)
}

/// Makes functions that only write down a step.
macro_rules! notes {
    ($($name:ident $step:ident),+ $(,)?) => {
        $(extern "win64" fn $name() -> usize {
            note(Step::$step);
            0
        })+
    };
}

notes! {
    open_way OpenWay, close_way CloseWay, adopt_wires AdoptWires, disconnect Disconnect,
    show_connections ShowConnections, remove_sound_room RemoveSoundRoom, add_sound_room AddSoundRoom,
    add_bodies AddBodies, wake_neighbors WakeNeighbors, straighten Straighten, allow_moves AllowMoves,
    forget_centering ForgetCentering, remove_decals RemoveDecals, stop_sharing StopSharingPower,
    share_power SharePower, wait Wait, grow Grow, reward Reward, pay Pay, start_scripts StartScripts,
    show_power ShowPower, change_support ChangeSupport, move_navigation MoveNavigation, add_navigation AddNavigation,
    free_old_place FreeOldPlace, add_to_power AddToPower, connect Connect, link_terminals LinkTerminals,
    add_up AddUpResources, add_obstacle AddObstacle, hide_rest RemoveHidden, tell_grabbed TellGrabbed,
    tell_moved TellMoved, tell_placed TellPlaced, remove_bodies RemoveBodies, move_wires MoveWires,
}

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn yes() -> usize {
    1
}

extern "win64" fn something() -> Object {
    static ROOM: OnceLock<Object> = OnceLock::new();
    *ROOM.get_or_init(|| room(0x1000))
}

/// A physics world that has something in the place where the game has its own.
extern "win64" fn physics_world() -> Object {
    static ROOM: OnceLock<Object> = OnceLock::new();
    *ROOM.get_or_init(|| {
        let world = room(0x1000);
        (0..0x40).for_each(|word| write(world, word * 8, something()));
        world
    })
}

extern "win64" fn use_seats(_: Object, is_used: bool) {
    note(if is_used { Step::CloseSeats } else { Step::OpenSeats });
}

extern "win64" fn let_act(_: Object, acts: bool, _: bool) {
    note(if acts { Step::Thaw { is_awake: false } } else { Step::Freeze });
}

extern "win64" fn make_unconscious(_: Object, is_unconscious: bool) {
    if !is_unconscious {
        assert_eq!(scene().steps.pop(), Some(Step::Thaw { is_awake: false }));
        note(Step::Thaw { is_awake: true });
    }
}

extern "win64" fn find_power(thing: Object) {
    if scene().things.iter().any(|(object, _)| *object == thing) {
        note(Step::FindPower);
    }
}

extern "win64" fn link(thing: Object, _: Object, keyword: Object) {
    if thing == scene().main && keyword == known_form(original::known::ITEM) {
        note(Step::JoinSettlement);
    }
}

extern "win64" fn show(_: Object, _: bool) {
    note(Step::ShowHidden);
}

extern "win64" fn find_ends(_: Object, _: Object, first: &mut u32, second: &mut u32) {
    note(Step::AdoptWires);
    [*first, *second] = scene().ends;
}

extern "win64" fn take_stored() -> bool {
    let is_stored = scene().price == Some(Price::Stored);
    if is_stored {
        note(Step::TakeStored);
    }
    is_stored
}

extern "win64" fn is_free() -> bool {
    scene().price == Some(Price::Nothing)
}

extern "win64" fn chosen() -> Object {
    const RECIPE: usize = 0x28;
    let chosen = room(0x100);
    write(chosen, RECIPE, room(0x200));
    chosen
}

/// Makes functions that answer what a thing is like.
macro_rules! answers {
    ($($name:ident $field:ident),+ $(,)?) => {
        $(extern "win64" fn $name(thing: Object) -> bool {
            of(thing).$field
        })+
    };
}

answers! {
    takes_wires takes_wires, knows_wires knows_wires, is_member is_member, can_move can_move,
    is_centered is_centered, is_removable is_removable, gives_power gives_power, is_powered is_powered,
}

extern "win64" fn has_grid(_: Object, thing: Object) -> Object {
    if of(thing).lacks_connection { 0 } else { something() }
}

extern "win64" fn obstacle(thing: Object) -> Object {
    if of(thing).is_obstacle { something() } else { 0 }
}

extern "win64" fn corner(_: Object, corner: Object) -> Object {
    write(corner, 0, [0.0_f32; 3]);
    corner
}

#[expect(clippy::too_many_lines, reason = "one line for each function of the game that is called")]
fn prepare() -> MutexGuard<'static, Game> {
    let mut game = original::alone();
    let stand_ins: &[(usize, *const c_void)] = &[
        (0x1_4075_7710, open_way as _),
        (0x1_4075_75b0, close_way as _),
        (0x1_4020_da30, adopt_wires as _),
        (0x1_4021_9120, find_ends as _),
        (0x1_401f_69c0, disconnect as _),
        (0x1_4020_0f50, nothing as _),
        (0x1_401f_7440, nothing as _),
        (0x1_4020_8b30, show_connections as _),
        (0x1_4020_d930, move_wires as _),
        (0x1_4020_3f90, remove_sound_room as _),
        (0x1_4020_40e0, add_sound_room as _),
        (0x1_41d7_0d60, remove_bodies as _),
        (0x1_41d7_0a50, add_bodies as _),
        (0x1_414c_0960, wake_neighbors as _),
        (0x1_4040_be70, straighten as _),
        (0x1_4040_bf00, nothing as _),
        (0x1_4015_47a0, allow_moves as _),
        (0x1_4020_d990, use_seats as _),
        (0x1_40d8_c870, let_act as _),
        (0x1_40d8_9f50, make_unconscious as _),
        (0x1_403f_3900, forget_centering as _),
        (0x1_4018_1c20, remove_decals as _),
        (0x1_4021_8320, stop_sharing as _),
        (0x1_4021_8740, share_power as _),
        (0x1_4020_4d90, wait as _),
        (0x1_4020_50f0, grow as _),
        (0x1_401f_c400, reward as _),
        (0x1_401f_5900, pay as _),
        (0x1_403f_da00, start_scripts as _),
        (0x1_4020_10c0, show_power as _),
        (0x1_4020_1b10, find_power as _),
        (0x1_4020_fb20, change_support as _),
        (0x1_424d_75d0, move_navigation as _),
        (0x1_424d_6c20, add_navigation as _),
        (0x1_424d_7f60, free_old_place as _),
        (0x1_401f_6890, add_to_power as _),
        (0x1_4020_0e50, connect as _),
        (0x1_4020_4610, link_terminals as _),
        (0x1_401f_5d40, add_up as _),
        (0x1_4075_71c0, add_obstacle as _),
        (0x1_4020_7a30, hide_rest as _),
        (0x1_4040_da90, show as _),
        (0x1_4024_5dc0, tell_grabbed as _),
        (0x1_4024_60c0, tell_moved as _),
        (0x1_4024_63c0, tell_placed as _),
        (0x1_4048_1020, link as _),
        // What the things are like.
        (0x1_4020_11b0, takes_wires as _),
        (0x1_4015_3cc0, knows_wires as _),
        (0x1_401f_2e00, is_member as _),
        (0x1_403f_8980, can_move as _),
        (0x1_403f_38d0, is_centered as _),
        (0x1_401f_4a60, is_removable as _),
        (0x1_4020_1210, gives_power as _),
        (0x1_401f_2f60, is_powered as _),
        (0x1_401f_7950, has_grid as _),
        (0x1_401f_7e50, take_stored as _),
        (0x1_40ea_3ba0, is_free as _),
        (0x1_401f_8cd0, chosen as _),
        (0x1_402e_8400, yes as _),
        (0x1_4020_8cc0, yes as _),
        (0x1_401f_bf00, yes as _),
        (0x1_4165_5110, yes as _),
        (0x1_4020_e260, yes as _),
        (0x1_403b_49a0, physics_world as _),
        // Drawing, sounds, locks, other lists, and what the steps do not mention.
        (0x1_401f_c140, nothing as _),
        (0x1_401f_3c00, nothing as _),
        (0x1_4020_1250, nothing as _),
        (0x1_401f_4c00, nothing as _),
        (0x1_401f_3100, nothing as _),
        (0x1_401f_6170, nothing as _),
        (0x1_401f_6e20, nothing as _),
        (0x1_4020_0b50, nothing as _),
        (0x1_4020_13c0, nothing as _),
        (0x1_4020_3ec0, nothing as _),
        (0x1_401e_82a0, nothing as _),
        (0x1_401f_c580, nothing as _),
        (0x1_401f_c6f0, nothing as _),
        (0x1_401f_e530, nothing as _),
        (0x1_4020_a7d0, nothing as _),
        (0x1_4022_b600, nothing as _),
        (0x1_41d6_d890, nothing as _),
        (0x1_41d6_d8b0, nothing as _),
        (0x1_41d6_d8d0, nothing as _),
        (0x1_41d6_d8f0, nothing as _),
        (0x1_4040_f290, nothing as _),
        (0x1_403b_30f0, nothing as _),
        (0x1_4024_d650, nothing as _),
        (0x1_403e_1000, nothing as _),
        (0x1_40d5_b500, nothing as _),
        (0x1_40d5_9fc0, nothing as _),
        (0x1_4043_6aa0, nothing as _),
        (0x1_4037_a1d0, nothing as _),
        (0x1_40d7_4000, nothing as _),
        (0x1_40df_cab0, nothing as _),
        (0x1_40d7_f980, nothing as _),
        (0x1_40e2_9f80, nothing as _),
        (0x1_40b2_5af0, nothing as _),
        (0x1_4040_1640, nothing as _),
        (0x1_4048_2a30, nothing as _),
        (0x1_402f_7880, nothing as _),
        (0x1_4040_bd70, nothing as _),
        (0x1_4040_bf90, nothing as _),
        (0x1_4040_c060, nothing as _),
        (0x1_4048_0c40, nothing as _),
        (0x1_4283_40f0, nothing as _),
        (0x1_4283_4180, nothing as _),
        (0x1_4022_9f80, nothing as _),
        (0x1_4022_a020, nothing as _),
        (0x1_4022_a0c0, nothing as _),
    ];
    for &(address, function) in stand_ins {
        // SAFETY: each has the signature of the original, or looks at no argument.
        unsafe { game.replace(address, function) };
    }
    static READY: OnceLock<()> = OnceLock::new();
    READY.get_or_init(|| {
        write(known::STANDS_ON, 0, game.create_form(Tag(*b"KYWD")).unwrap().address);
        write(known::IS_SOUND_ROOM, 0, game.create_form(Tag(*b"AVIF")).unwrap().address);
        const THE_PLAYER: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];
        THE_PLAYER.iter().for_each(|&place| write(place, 0, room(0x2000)));
        // The filter of the game's physics, which numbers the groups of bodies.
        let filter: usize = 0x1_458e_0ad8;
        if read::<Object>(filter, 0) == 0 {
            write(filter, 0, room(0x1000));
        }
    });
    game
}

/// A thing of which the game asks what it is like.
fn make(game: &Game, id: u32, what: Handled) -> Object {
    /// The types of bases, and of references that are actors.
    const STATIC: u8 = 0x24;
    const DOOR: u8 = 0x20;
    const WIRE: u8 = 0x35;
    const LOADED: usize = 0xf0;
    let base = game.create_form(Tag(*b"STAT")).unwrap().address;
    write(
        base,
        KIND,
        if what.is_door {
            DOOR
        } else if what.is_wire {
            WIRE
        } else {
            STATIC
        },
    );
    let thing = if what.is_person {
        let actor = game.create_form(Tag(*b"ACHR")).unwrap().address;
        original::prepare_thing(actor, FormId(id), base);
        actor
    } else {
        original::make_thing(game, FormId(id), base)
    };
    const CELL: usize = 0xb8;
    write(thing, CELL, room(0x200));
    write(thing, LOADED, something());
    const MODEL: usize = 0x460 / 8;
    const LOW: usize = 0x498 / 8;
    const HIGH: usize = 0x4a0 / 8;
    const HIDE: usize = 0x580 / 8;
    const OBSTACLE: usize = 0x110 / 8;
    let functions: [(usize, *const c_void); 5] = [
        (MODEL, something as _),
        (LOW, corner as _),
        (HIGH, corner as _),
        (HIDE, nothing as _),
        (OBSTACLE, obstacle as _),
    ];
    original::change_functions(thing, 0, &functions);
    let number = |is_set: bool| f32::from(u8::from(is_set));
    let values = [
        (known_form(original::known::USES_POWER_VALUE), number(what.uses_power)),
        (known_form(known::IS_SOUND_ROOM), number(what.is_sound_room)),
        (original::actor_value(game, original::value::REQUIRED), number(what.uses_power)),
    ];
    for (value, base) in values {
        original::world().values.insert((thing, value), original::Value { base, ..original::Value::default() });
    }
    scene().things.push((thing, what));
    thing
}

fn handle(game: &Game, thing: Object) -> u32 {
    let mut handle = 0_u32;
    call!(game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, thing, &mut handle);
    handle
}

/// What is asked about a thing, by chance.
fn any(random: &mut Random) -> Handled {
    let mut is = || random.below(2) == 0;
    let [is_door, is_person, is_wire] = [is() && is(), is() && is(), is() && is()];
    let uses_power = is();
    Handled {
        is_door: is_door && !is_person && !is_wire,
        is_wire: is_wire && !is_person,
        is_person,
        takes_wires: is(),
        knows_wires: is(),
        is_member: is(),
        can_move: is(),
        is_centered: is(),
        is_removable: is(),
        gives_power: is(),
        uses_power,
        is_powered: is(),
        lacks_connection: is() && uses_power,
        is_sound_room: is(),
        is_obstacle: is(),
    }
}

/// Opens a workshop, and lets the player look from the origin.
fn open_workshop(game: &Game) -> (Object, Object) {
    *scene() = Scene::default();
    let bench = original::make_thing(game, FormId(0x50), 0);
    let data = room(0x58);
    call!(game, 0x1_400a_9190, fn(Object) -> Object, data);
    call!(game, 0x1_4004_2fa0, fn(Object, Object), extra(bench), data);
    write(at::WORKBENCH, 0, handle(game, bench));
    call!(game, 0x1_4020_eb00, fn());
    (room(0x40), data)
}

/// The steps with those of each thing that goes along in place of one for all.
fn flat(steps: Vec<Step>, carried: &[Handled], hidden: usize) -> Vec<Step> {
    let one = |step| match step {
        // The game does this for what goes along without the function that is asked here.
        Step::TakeAlong => carried.iter().flat_map(|thing| take_along(thing).into_iter().skip(1)).collect(),
        Step::SettleCarried => carried.iter().flat_map(settle_carried).collect(),
        Step::ReturnCarried => vec![Step::OpenSeats; carried.len()],
        Step::RemoveHidden | Step::ShowHidden => vec![step; hidden],
        // This is only a flag.
        Step::CheckBeds | Step::NoteUnpowered => Vec::new(),
        other => vec![other],
    };
    steps.into_iter().flat_map(one).collect()
}

fn take_steps() -> Vec<Step> {
    std::mem::take(&mut scene().steps)
}

#[test]
#[ignore = "needs the game's executable"]
fn things_are_taken_up_and_put_down_in_the_same_steps() {
    let mut random = Random::new(21);
    let game = prepare();
    for case in 0..600 {
        let (view, _) = open_workshop(&game);
        let what = any(&mut random);
        let main = make(&game, 0x100, what);
        scene().main = main;
        // The ends of a wire.
        let places = [0, 1].map(|_| Vec3::from_array(std::array::from_fn(|_| random.signed_unit() * 500.0)));
        let ends = [0, 1].map(|end: usize| {
            let object = original::make_thing(&game, FormId(0x200 + end as u32), 0);
            write(object, PLACE, places[end].to_array());
            object
        });
        scene().ends = ends.map(|end| handle(&game, end));
        if what.is_wire && what.knows_wires {
            let add_link = 0x1_4008_e4e0;
            ends.iter().for_each(|&end| call!(&game, add_link, fn(Object, Object, u32), extra(main), end, 0));
        }
        // What stands on it, and what was hidden on it.
        let count = if what.is_wire { 0 } else { random.below(3) };
        let hidden = if what.is_wire { 0 } else { random.below(2) };
        let mut carried = Vec::new();
        let mut rest = Vec::new();
        for number in 0..count + hidden {
            let is_hidden = number >= count;
            let other = Handled { is_wire: false, ..any(&mut random) };
            let object = make(&game, 0x300 + number, other);
            if is_hidden {
                rest.push(object);
            } else {
                carried.push(other);
                call!(
                    &game,
                    0x1_4008_dda0,
                    fn(Object, &u32, Object),
                    extra(main),
                    &handle(&game, object),
                    known_form(known::STANDS_ON)
                );
            }
        }
        write(at::HELD, 0, handle(&game, main));
        write(at::EDITS, 0, true);
        for flag in [at::IS_TAKEN, at::IS_GROUP, at::HAS_BOX] {
            write(flag, 0, false);
        }
        write(at::PLACE, 0, [0.0_f32; 8]);
        let is_group = count == 0 && hidden == 0 && random.below(3) == 0;
        take_steps();
        call!(&game, 0x1_4020_b9e0, fn(Object, bool), view, is_group);
        assert_eq!(flat(take_up(&what, is_group), &carried, 0), take_steps(), "{case} {what:?} {carried:?}");
        if what.is_wire {
            let stays = end_that_stays(Vec3::ZERO, places);
            let [last, taken, first]: [u32; 3] = [at::LAST_END, at::TAKEN_END, at::FIRST_END].map(|end| read(end, 0));
            assert_eq!([last, taken, first], [stays, 1 - stays, stays].map(|end| scene().ends[end]), "{case}");
        }

        for object in rest {
            write(object, FLAGS, read::<u32>(object, FLAGS) | IS_HIDDEN);
            call!(
                &game,
                0x1_4008_dda0,
                fn(Object, &u32, Object),
                extra(main),
                &handle(&game, object),
                known_form(known::STANDS_ON)
            );
        }
        let has_moved = random.below(2) == 0;
        write(main, PLACE, if has_moved { [50.0_f32, 0.0, 0.0] } else { [0.0; 3] });
        write(at::IS_GROUP, 0, is_group);
        write(at::HAS_BOX, 0, true);
        if random.below(3) == 0 {
            // The player thinks better of it.
            scene().price = Some(Price::Nothing);
            call!(&game, 0x1_4020_b6e0, fn(Object), view);
            let wire = if what.is_wire && !is_group { build(&what, Price::Nothing, false) } else { Vec::new() };
            let ours = wire.into_iter().chain(put_back(&what, is_group)).collect();
            assert_eq!(flat(ours, &carried, hidden as usize), take_steps(), "{case} {is_group} {what:?} {carried:?}");
            continue;
        }
        write(at::BOX, 0, [0.0_f32, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0]);
        write(at::CHECKS_BEDS, 0, false);
        call!(&game, 0x1_4020_b9e0, fn(Object, bool), view, false);
        let ours = put_down(&what, is_group, has_moved);
        assert_eq!(read::<bool>(at::CHECKS_BEDS, 0), ours.contains(&Step::CheckBeds), "{case} {what:?}");
        let ours = flat(ours, &carried, hidden as usize);
        assert_eq!(ours, take_steps(), "{case} {is_group} {has_moved} {what:?} {carried:?} {hidden}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn things_are_built_in_the_same_steps() {
    /// Where the data of a settlement says that something has no connection.
    const LACKS_CONNECTION: usize = 0x54;
    let mut random = Random::new(22);
    let game = prepare();
    for case in 0..600 {
        let (view, data) = open_workshop(&game);
        let what = any(&mut random);
        let main = make(&game, 0x100, what);
        // Only wires are put down by this after they were taken up.
        let is_new = !what.is_wire || random.below(2) == 0;
        let price = [Price::Nothing, Price::Stored, Price::Components][random.below(3) as usize];
        let price = if what.is_wire { Price::Nothing } else { price };
        {
            let mut scene = scene();
            scene.main = main;
            scene.price = Some(price);
        }
        let ends = [0, 1].map(|end| original::make_thing(&game, FormId(0x200 + end), 0));
        let [first, second] = ends.map(|end| if what.is_wire { handle(&game, end) } else { 0 });
        write(at::FIRST_END, 0, first);
        write(at::LAST_END, 0, first);
        write(at::CURRENT_END, 0, second);
        write(at::HELD, 0, handle(&game, main));
        write(at::COMPONENTS, 0, read::<u32>(at::WORKBENCH, 0));
        write(at::EDITS, 0, !is_new);
        write(at::KEEPS_COMPONENTS, 0, false);
        write(at::SHOWN_STATUS, 0, 1_u8);
        write(at::CHECKS_BEDS, 0, false);
        write(data, LACKS_CONNECTION, false);
        take_steps();
        assert!(call!(&game, 0x1_4020_cda0, fn(Object) -> bool, view), "{case}");
        let ours = build(&what, price, is_new);
        let flags: [bool; 2] = [read(at::CHECKS_BEDS, 0), read(data, LACKS_CONNECTION)];
        let own = [Step::CheckBeds, Step::NoteUnpowered].map(|step| ours.contains(&step));
        assert_eq!(own, flags, "{case} {what:?}");
        assert_eq!(flat(ours, &[], 0), take_steps(), "{case} {price:?} {is_new} {what:?}");
    }
}
