//! Doors near the player, doors that they walk out of, and furniture that they want to use.

use std::{cell::RefCell, ffi::c_void};

use f4_forms::{Link, cell::Cell};
use f4_gameplay::player::{
    resting::sitting::{Seat, SeatUser, SitDown},
    travel::{AheadSettings, DoorStep, NearDoor, Space, areas_behind, walk_out_of},
};
use f4_oracle::game::{Game, game};
use f4_world::cells::Place;

use crate::{
    original::{Address, Choices, MANY_USERS, begin, get, memory, put, set_functions},
    scene::{Scene, key, number},
    stand_ins::{self, Restored, cell_object, flag, global, handle, make, nothing, place, set_flag, world_object},
};

/// What the original does, by names and numbers.
#[derive(Clone, Debug, PartialEq)]
enum Did {
    Square(Place),
    ForgetsSquare,
    Room(Address),
    Forgets(Address),
}

thread_local! {
    static DID: RefCell<Vec<Did>> = const { RefCell::new(Vec::new()) };
    static SAID: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    static SEAT: RefCell<(Seat, bool)> = RefCell::default();
    static WORLD: RefCell<Address> = const { RefCell::new(std::ptr::null_mut()) };
}

fn note(did: Did) {
    DID.with_borrow_mut(|all| all.push(did));
}

fn say(what: &'static str) {
    SAID.with_borrow_mut(|all| all.push(what));
}

/// Where in a door the test has how far away it is, and where it leads to.
const DISTANCE: usize = 0x300;
const WORLD_BEHIND: usize = 0x310;
const CELL_BEHIND: usize = 0x318;
/// What is loaded has the room of the player and a list of all rooms there.
const ROOM: usize = 0x58;
const ROOMS: usize = 0x60;
const MOST_ROOMS: u32 = 3;

mod answers {
    use super::*;

    pub unsafe extern "win64" fn itself(door: Address) -> Address {
        door
    }

    pub unsafe extern "win64" fn distance(door: Address) -> f32 {
        let distance: f32 = get(door, DISTANCE);
        distance * distance
    }

    pub unsafe extern "win64" fn world_behind(door: Address) -> Address {
        get(door, WORLD_BEHIND)
    }

    pub unsafe extern "win64" fn cell_behind(door: Address) -> Address {
        get(door, CELL_BEHIND)
    }

    pub unsafe extern "win64" fn position_behind(door: Address) -> Address {
        door.wrapping_byte_add(0xd0)
    }

    pub unsafe extern "win64" fn world(_: Address) -> Address {
        WORLD.with_borrow(|world| *world)
    }

    pub unsafe extern "win64" fn square(_: Address, world: Address, east: i32, north: i32) {
        let world = crate::scene::world(get(world, 0x14));
        note(Did::Square(Place::Square(world, [east as i16, north as i16])));
    }

    pub unsafe extern "win64" fn forget_square(_: Address) {
        note(Did::ForgetsSquare);
    }

    pub unsafe extern "win64" fn room(_: Address, cell: Address) {
        note(Did::Room(cell));
    }

    pub unsafe extern "win64" fn is_there(loaded: Address, cell: Address) -> bool {
        let rooms: Address = get(loaded, ROOMS);
        (0..MOST_ROOMS as usize).any(|place| get::<Address>(rooms, 8 * place) == cell)
    }

    pub unsafe extern "win64" fn most_rooms() -> u32 {
        MOST_ROOMS
    }

    pub unsafe extern "win64" fn forget(loaded: Address, cell: Address) {
        let rooms: Address = get(loaded, ROOMS);
        let count = MOST_ROOMS as usize + 1;
        let left: Vec<Address> = (0..count).map(|place| get(rooms, 8 * place)).filter(|&room| room != cell).collect();
        for place in 0..count {
            put(rooms, 8 * place, left.get(place).copied().unwrap_or(std::ptr::null_mut()));
        }
        note(Did::Forgets(cell));
    }

    // For sitting down.

    pub unsafe extern "win64" fn has_free_place(_: Address, _: bool) -> bool {
        SEAT.with_borrow(|(seat, _)| seat.has_free_place)
    }

    pub unsafe extern "win64" fn is_bench(_: Address, _: Address) -> bool {
        SEAT.with_borrow(|(seat, _)| seat.is_for_work)
    }

    pub unsafe extern "win64" fn user(_: Address, user: *mut u32) -> *mut u32 {
        let is_there = SEAT.with_borrow(|(seat, _)| seat.user.is_some());
        // SAFETY: the game passes a place for a handle.
        unsafe { user.write(handle(is_there.then_some(2))) };
        user
    }

    pub unsafe extern "win64" fn person(handle: *const u32, found: *mut Address) -> bool {
        // SAFETY: the game passes a handle and a place for a person.
        let is_there = unsafe { *handle == stand_ins::handle(Some(2)) };
        let person = if is_there {
            let person = memory(0x200);
            set_functions(person, 0, &[(0x2e0 / 8, package as *const c_void), (0x7c8 / 8, get_up as *const c_void)]);
            put(person, 0x28, MANY_USERS);
            person
        } else {
            std::ptr::null_mut()
        };
        // SAFETY: as above.
        unsafe { found.write(person) };
        is_there
    }

    unsafe extern "win64" fn package(_: Address) -> Address {
        let (seat, has_package) = SEAT.with_borrow(|seat| *seat);
        let can_be_sent_away = seat.user.is_some_and(|user| user.can_be_sent_away);
        if !has_package && can_be_sent_away {
            return std::ptr::null_mut();
        }
        let package = memory(0x100);
        put(package, 0xb8, u32::from(can_be_sent_away) << 4);
        package
    }

    unsafe extern "win64" fn get_up(_: Address) {
        say("sent away");
    }

    pub unsafe extern "win64" fn tell(message: *const u8) {
        // SAFETY: the game passes a text.
        let message = unsafe { f4_oracle::game::text(message) };
        say(if message.contains("in use") { "in use" } else { "cannot" });
    }

    pub unsafe extern "win64" fn steer(_: Address, can: bool) {
        say(if can { "steers" } else { "is led" });
    }

    pub unsafe extern "win64" fn put_package() {
        say("package");
    }

    pub unsafe extern "win64" fn made() -> Address {
        memory(0x100)
    }

    pub unsafe extern "win64" fn empty_hands(_: Address, kind: u8) -> u32 {
        assert_eq!(kind, 0x22);
        say("empty hands");
        1
    }

    // For walking out of a door.

    pub unsafe extern "win64" fn mover(me: Address) -> Address {
        me
    }

    macro_rules! says {
        ($($function:ident => $what:literal,)*) => {
            $(pub unsafe extern "win64" fn $function() {
                say($what);
            })*
        };
    }
    says! {
        lead => "lead",
        stop_sprinting => "stop sprinting",
        pass_through => "pass through",
        open => "open",
        end_package => "end package",
        look_ahead => "look ahead",
    }
}

/// Doors around the player in any order, and what is loaded for them.
#[test]
#[ignore = "needs the game in private/"]
fn the_same_is_loaded_behind_doors() {
    const LOAD: usize = 0x1_40eb_e2a0;
    const IS_ON: usize = 0x1_4379_5c18;
    const COLLECTION: usize = 0x1_459d_64c8;
    const DOORS: usize = 0x150;
    let mut game = game();
    let _replaced = Restored::replace(
        &mut game,
        &[
            (0x1_4000_ab60, stand_ins::resolve as *const c_void),
            (0x1_4047_fc20, answers::itself as *const c_void),
            (0x1_4040_f6f0, answers::distance as *const c_void),
            (0x1_400e_00d0, answers::world_behind as *const c_void),
            (0x1_400d_ffb0, answers::cell_behind as *const c_void),
            (0x1_400d_ff90, answers::position_behind as *const c_void),
            (0x1_400f_7a80, answers::world as *const c_void),
            (0x1_400f_69f0, answers::forget_square as *const c_void),
            (0x1_400f_c0d0, answers::square as *const c_void),
            (0x1_400f_c340, answers::room as *const c_void),
            (0x1_400f_73d0, answers::room as *const c_void),
            (0x1_400f_73a0, answers::is_there as *const c_void),
            (0x1_400f_cf10, answers::most_rooms as *const c_void),
            (0x1_4039_2290, nothing as *const c_void),
            (0x1_4039_2ed0, nothing as *const c_void),
            (0x1_400f_bd00, answers::forget as *const c_void),
        ],
    );
    let mut choices = Choices::new(31);
    let settings = AheadSettings::default();
    let mut counts = [0; 3];
    for round in 0..5_000 {
        begin();
        let scene = Scene::any(&mut choices);
        let me = make(&game, &scene, 0);
        let Some(here) = scene.place.filter(|&place| !scene.is_transition(place)) else { continue };
        let room = match here {
            Place::Room(room) => Some(room),
            Place::Square(..) => None,
        };
        let world = match here {
            Place::Square(world, _) => Some(world),
            Place::Room(_) => choices.one_in(2).then(|| crate::scene::world(0x200 + choices.0.below(2))),
        };
        WORLD.replace(world.map_or(std::ptr::null_mut(), |world| world_object(world.id.0)));

        // A table of doors by their cells, with a hole.
        let count = choices.0.below(6) as usize;
        let (collection, table) = (memory(0x400), memory(0x10 * 8));
        put(collection, DOORS + 0x14, 8_u32);
        put(collection, DOORS + 0x18, 8 - count as u32);
        put(collection, DOORS + 0x30, table);
        let mut doors = Vec::new();
        for place in 0..count {
            let who = (3..).filter(|&who| scene.is_there(who)).nth(place).unwrap();
            let door = stand_ins::reference(who);
            let space = crate::scene::any_space(&mut choices);
            let position = choices.vector(60_000.0);
            let distance = 100.0 + choices.0.below(600) as f32 * 10.0 + place as f32;
            let is_disabled = choices.one_in(6);
            put(door, 0x10, u32::from(is_disabled) << 11);
            put(door, DISTANCE, distance);
            put(door, place::POSITION, position.to_array());
            let null = std::ptr::null_mut();
            let (world, cell) = match space {
                Space::World(world) => (world_object(world.id.0), null),
                Space::Room(room) => (null, cell_object(Place::Room(room))),
            };
            put(door, WORLD_BEHIND, world);
            put(door, CELL_BEHIND, cell);
            let entry = if place == 0 { 0 } else { place + 1 };
            put(table, 0x10 * entry, [who, handle(Some(who))]);
            put(table, 0x10 * entry + 8, 1_usize);
            if !is_disabled {
                doors.push(NearDoor { distance, leads_to: space.cell_at(position) });
            }
        }
        // The rooms that are there, with the one of the player.
        let mut there: Vec<Link<Cell>> = room.into_iter().collect();
        for number in 0..choices.0.below(3) {
            let other = crate::scene::room(0x100 + (number * 2 + choices.0.below(2)));
            if !there.contains(&other) {
                there.push(other);
            }
        }
        let rooms = memory(8 * (MOST_ROOMS as usize + 2));
        for (place, &room) in there.iter().enumerate() {
            put(rooms, 8 * place, cell_object(Place::Room(room)));
        }
        // SAFETY: variables of the game with these types, and the signature is that of the original.
        unsafe {
            let cells: Address = game.global::<Address>(global::CELLS).read();
            put(cells, ROOM, room.map_or(std::ptr::null_mut(), |room| cell_object(Place::Room(room))));
            put(cells, ROOMS, rooms);
            game.global::<bool>(IS_ON).write(true);
            game.global::<Address>(COLLECTION).write(collection);
            DID.take();
            game.function::<unsafe extern "win64" fn(Address)>(LOAD)(me);
            game.global::<bool>(IS_ON).write(false);
        }
        let theirs = DID.take();

        let ours = areas_behind(&doors, room, world, MOST_ROOMS as usize, &settings);
        let squares: Vec<_> = theirs.iter().filter(|did| matches!(did, Did::Square(_) | Did::ForgetsSquare)).collect();
        let expected = ours.square.map(Did::Square).or(ours.forgets_square.then_some(Did::ForgetsSquare));
        assert_eq!(squares, expected.iter().collect::<Vec<_>>(), "{round}: {doors:?} from {here:?} with {world:?}");
        let wanted: Vec<_> = ours.rooms.iter().map(|&room| cell_object(Place::Room(room))).collect();
        let chosen: Vec<_> =
            theirs.iter().filter_map(|did| if let Did::Room(room) = did { Some(*room) } else { None }).collect();
        let is_near = doors.iter().any(|door| door.distance < settings.distance);
        // Without doors, only others go.
        assert_eq!(chosen, if is_near { wanted.clone() } else { Vec::new() }, "{round}: {doors:?} from {here:?}");
        let left: Vec<Address> = (0..=MOST_ROOMS as usize).map(|place| get(rooms, 8 * place)).collect();
        // If there is no place left, new ones push others out.
        if wanted.len() < MOST_ROOMS as usize {
            assert!(left.iter().all(|room| room.is_null() || wanted.contains(room)), "{round}");
        }
        counts[0] += u32::from(ours.square.is_some());
        counts[1] += u32::from(ours.forgets_square);
        counts[2] += u32::from(ours.rooms.len() == MOST_ROOMS as usize);
    }
    assert!(counts.iter().all(|&count| count > 100), "{counts:?}");
}

fn sitting(game: &mut Game) -> Restored {
    Restored::replace(
        game,
        &[
            (0x1_4047_c3f0, answers::has_free_place as *const c_void),
            (0x1_40da_f7c0, nothing as *const c_void),
            (0x1_40ec_fa80, answers::empty_hands as *const c_void),
            (0x1_40ec_e0b0, nothing as *const c_void),
            (0x1_40e7_5350, nothing as *const c_void),
            (0x1_4071_7660, answers::made as *const c_void),
            (0x1_4071_8190, nothing as *const c_void),
            (0x1_4072_64f0, nothing as *const c_void),
            (0x1_4072_6850, nothing as *const c_void),
            (0x1_4071_86e0, nothing as *const c_void),
            (0x1_403f_7520, nothing as *const c_void),
            (0x1_4041_1410, answers::user as *const c_void),
            (0x1_40e7_7e90, nothing as *const c_void),
            (0x1_4072_65f0, nothing as *const c_void),
            (0x1_4000_ab60, stand_ins::resolve as *const c_void),
            (0x1_4031_51f0, answers::is_bench as *const c_void),
            (0x1_4047_bd90, answers::user as *const c_void),
            (0x1_4002_3740, answers::person as *const c_void),
            (0x1_40ae_1e90, answers::tell as *const c_void),
        ],
    )
}

/// Every seat that there can be.
#[test]
#[ignore = "needs the game in private/"]
fn the_player_sits_down_in_the_same_way() {
    const SIT: usize = 0x1_40ea_1400;
    const LAST_ASKED: usize = 0xd68;
    const IS_LED: (usize, u8) = (0xdfd, 1 << 7);
    let mut game = game();
    let _replaced = sitting(&mut game);
    for case in 0..32_u32 {
        begin();
        let is = |bit: u32| case >> bit & 1 != 0;
        let seat = Seat {
            has_free_place: is(0),
            is_for_work: is(1),
            user: is(2).then_some(SeatUser { can_be_sent_away: is(3) }),
        };
        for (has_package, is_led) in [(false, false), (true, false), (true, true)] {
            SEAT.replace((seat, has_package));
            let (me, furniture, base) = (memory(0x1000), memory(0x200), memory(0x40));
            set_functions(
                me,
                0,
                &[(0x640 / 8, answers::steer as *const c_void), (0x7d0 / 8, answers::put_package as *const c_void)],
            );
            set_flag(me, IS_LED, is_led);
            put(me, LAST_ASKED, handle(None));
            put(me, 0x300, memory(0x40));
            put(furniture, 0xe0, base);
            // SAFETY: a variable of the game, and the signature is that of the original.
            let goes = unsafe {
                game.global::<Address>(global::PLAYER).write(me);
                game.function::<unsafe extern "win64" fn(Address, Address) -> bool>(SIT)(me, furniture)
            };
            let ours = seat.sit_down(is_led);
            let expected: &[&str] = match ours {
                None => &[],
                Some(SitDown::Goes) => &["is led", "empty hands", "package"],
                Some(SitDown::InUse { sends_away: true }) => &["sent away", "in use"],
                Some(SitDown::InUse { sends_away: false }) => &["in use"],
                Some(SitDown::Impossible) => &["cannot"],
            };
            assert_eq!(SAID.take(), expected, "{seat:?}");
            assert_eq!(goes, ours == Some(SitDown::Goes));
            assert_eq!(flag(me, IS_LED), goes || is_led);
        }
    }
}

/// The steps in their order, and to which door.
#[test]
#[ignore = "needs the game in private/"]
fn the_player_walks_out_of_doors_in_the_same_way() {
    const WALK: usize = 0x1_40e9_9d90;
    const CONTROLS: usize = 0x1_459d_a218;
    const WALKS_ON: usize = 0x88;
    const DOOR: usize = 0xd30;
    let mut game = game();
    begin();
    let _replaced = Restored::replace(
        &mut game,
        &[
            (0x1_40da_dbf0, answers::mover as *const c_void),
            (0x1_40f2_8c40, answers::lead as *const c_void),
            (0x1_40d7_2540, answers::stop_sprinting as *const c_void),
            (0x1_403e_dee0, answers::pass_through as *const c_void),
            (0x1_4014_3720, answers::open as *const c_void),
            (0x1_40e7_2bd0, answers::end_package as *const c_void),
            (0x1_40e4_54a0, answers::look_ahead as *const c_void),
            (0x1_4071_7660, answers::made as *const c_void),
            (0x1_4072_64f0, nothing as *const c_void),
            (0x1_4072_6620, nothing as *const c_void),
            (0x1_4072_6850, nothing as *const c_void),
            (0x1_4071_86e0, nothing as *const c_void),
            (0x1_4072_9200, nothing as *const c_void),
            (0x1_4071_8a60, nothing as *const c_void),
            (0x1_40e2_9120, nothing as *const c_void),
            (0x1_4072_93e0, nothing as *const c_void),
            (0x1_4072_65f0, nothing as *const c_void),
        ],
    );
    let (me, door, controls) = (memory(0x1000), memory(0x200), memory(0x100));
    set_functions(me, 0, &[(0x7d0 / 8, answers::put_package as *const c_void)]);
    put(controls, WALKS_ON, true);
    put(door, 0x14, 9_u32);
    // SAFETY: a variable of the game, and the signature is that of the original.
    unsafe {
        game.global::<Address>(CONTROLS).write(controls);
        game.function::<unsafe extern "win64" fn(Address, Address)>(WALK)(me, door);
    }
    let steps = walk_out_of(key(9)).into_iter().filter_map(|step| match step {
        DoorStep::Lead => Some("lead"),
        DoorStep::StopSprinting => Some("stop sprinting"),
        // That shows only in memory.
        DoorStep::StopWalkingOn => None,
        DoorStep::PassThrough => Some("pass through"),
        DoorStep::Open(at) => Some(at).filter(|&at| number(at) == 9).map(|_| "open"),
        DoorStep::EndPackage => Some("end package"),
        DoorStep::LookAhead => Some("look ahead"),
        DoorStep::GoTo(at) => Some(at).filter(|&at| number(at) == 9).map(|_| "package"),
    });
    assert_eq!(SAID.take(), steps.collect::<Vec<_>>());
    assert_eq!((get::<bool>(controls, WALKS_ON), get::<Address>(me, DOOR)), (false, door));
}
