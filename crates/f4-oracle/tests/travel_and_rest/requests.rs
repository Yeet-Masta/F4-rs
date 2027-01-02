//! Who asks for the player to be put elsewhere, and smaller things on the way.

use std::{cell::RefCell, ffi::c_void};

use f4_ai::life::Flight;
use f4_forms::{FormId, Link};
use f4_gameplay::player::travel::{FastFlight, FlightChange, LastRooms, Request, Travel, TravelSettings};
use f4_oracle::game::{Game, game};
use f4_world::cells::Place;
use glam::Vec3;

use crate::{
    original::{Address, Choices, begin, get, memory, part, put},
    scene::{Scene, key},
    stand_ins::{self, Restored, cell_object, flag, get_request, global, handle, make, nothing, place},
};

thread_local! {
    /// Where visitors of a cell stand, and what the sky is told.
    static ENTRANCE: RefCell<[[f32; 3]; 2]> = RefCell::default();
    static SKY: RefCell<Vec<FlightChange>> = const { RefCell::new(Vec::new()) };
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn entrance(_: Address, position: *mut [f32; 3], angle: *mut [f32; 3]) {
        // SAFETY: the game passes two places for vectors.
        ENTRANCE.with_borrow(|[at, turned]| unsafe {
            position.write(*at);
            angle.write(*turned);
        });
    }

    pub unsafe extern "win64" fn is_in_room(me: Address) -> bool {
        let cell: Address = get(me, place::CELL);
        !cell.is_null() && get::<u16>(cell, 0x40) & 1 != 0
    }

    pub unsafe extern "win64" fn begin_weather() {
        SKY.with_borrow_mut(|sky| sky.push(FlightChange::Begins));
    }

    pub unsafe extern "win64" fn end_weather() {
        SKY.with_borrow_mut(|sky| sky.push(FlightChange::Ends));
    }
}

fn queued(me: Address) -> Option<Request> {
    get_request(part(me, place::QUEUED))
}

/// By the map, by a cell's name, and by anybody who says all of it.
#[test]
#[ignore = "needs the game in private/"]
fn requests_are_the_same() {
    const TO_MARKER: usize = 0x1_40e9_d2c0;
    const TO_CELL: usize = 0x1_40e9_a990;
    const REQUEST: usize = 0x1_40e9_c100;
    const IS_REQUESTED: usize = 0x1_40e9_c1d0;
    let mut game = game();
    let _replaced = Restored::replace(
        &mut game,
        &[
            (0x1_4000_ab60, stand_ins::resolve as *const c_void),
            (0x1_4040_f290, stand_ins::world_of as *const c_void),
            (0x1_40d3_c220, nothing as *const c_void),
            (0x1_400f_9310, nothing as *const c_void),
            (0x1_400f_9340, nothing as *const c_void),
            (0x1_4049_3450, nothing as *const c_void),
            (0x1_403b_3400, nothing as *const c_void),
            (0x1_40ec_4e50, nothing as *const c_void),
            (0x1_403b_1080, nothing as *const c_void),
            (0x1_4049_2560, nothing as *const c_void),
            (0x1_403b_afb0, answers::entrance as *const c_void),
        ],
    );
    let mut choices = Choices::new(21);
    for round in 0..3_000 {
        begin();
        let mut scene = Scene::any(&mut choices);
        let wish = scene.queued.take();
        scene.after_start = None;
        let me = make(&game, &scene, 0);
        let mut travel = Travel::default();
        match choices.0.below(3) {
            0 => {
                let (marker, may_save) = (3 + choices.0.below(30), choices.one_in(2));
                let handle = handle(Some(marker));
                // SAFETY: the signature is that of the original.
                unsafe {
                    game.function::<unsafe extern "win64" fn(Address, *const u32, bool)>(TO_MARKER)(
                        me,
                        &raw const handle,
                        may_save,
                    );
                }
                if scene.is_there(marker) {
                    travel.request(Request::to_marker(key(marker), &scene.stand(marker), may_save));
                }
            }
            1 => {
                let space = crate::scene::any_space(&mut choices);
                let [position, angle] = [0; 2].map(|_| choices.vector(5000.0));
                ENTRANCE.replace([position, angle].map(Vec3::into));
                let cell = cell_object(space.cell_at(position));
                // SAFETY: as above.
                let is_found = unsafe {
                    game.function::<unsafe extern "win64" fn(Address, usize, Address) -> bool>(TO_CELL)(me, 0, cell)
                };
                assert!(is_found);
                travel.request(Request::to(space, position, angle));
            }
            _ => {
                let Some(wish) = wish else { continue };
                let given = memory(0x60);
                stand_ins::put_request(given, Some(&wish));
                // SAFETY: as above.
                unsafe { game.function::<unsafe extern "win64" fn(Address, Address)>(REQUEST)(me, given) };
                travel.request(wish);
            }
        }
        assert_eq!(travel.requested(), queued(me).as_ref(), "{round}");
        // SAFETY: as above.
        let is_requested = unsafe { game.function::<unsafe extern "win64" fn(Address) -> bool>(IS_REQUESTED)(me) };
        assert_eq!(travel.requested().is_some(), is_requested);
    }
}

fn set<T>(game: &Game, address: usize, value: T) {
    // SAFETY: the tests only write variables of this type.
    unsafe { game.global::<T>(address).write(value) };
}

/// The save at a door, for every difficulty and setting.
#[test]
#[ignore = "needs the game in private/"]
fn doors_let_the_game_save() {
    const ASK: usize = 0x1_40ea_cef0;
    let game = game();
    begin();
    for saves in [false, true] {
        let me = memory(0x1000);
        set(&game, global::SAVES_ON_TRAVEL, saves);
        // SAFETY: the signature is that of the original.
        unsafe { game.function::<unsafe extern "win64" fn(Address)>(ASK)(me) };
        let mut travel = Travel::default();
        // The difficulty of the game is the usual one here. Which one counts is compared in `progress.rs`.
        travel.save_at_door(&TravelSettings { saves, ..TravelSettings::default() }, false);
        assert_eq!(travel.will_save_at_door(), flag(me, place::SAVES_AT_DOOR));
        assert_eq!(travel.will_save_at_door(), saves);
    }
}

/// Weather and cells of somebody who flies, lands, and goes into rooms.
#[test]
#[ignore = "needs the game in private/"]
fn flying_fast_changes_the_weather() {
    const UPDATE: usize = 0x1_40eb_9030;
    const WEATHER: usize = 0x1_459d_b9d0;
    const IS_FAST: (usize, u8) = (0xe00, 1 << 4);
    let mut game = game();
    let _replaced = Restored::replace(
        &mut game,
        &[
            (0x1_4040_f230, answers::is_in_room as *const c_void),
            (0x1_40e0_f2c0, stand_ins::mount as *const c_void),
            (0x1_4012_8cb0, nothing as *const c_void),
            (0x1_4065_1a60, answers::begin_weather as *const c_void),
            (0x1_4065_1c80, answers::end_weather as *const c_void),
            (0x1_400f_5350, nothing as *const c_void),
        ],
    );
    begin();
    let weather = memory(0x40);
    set(&game, WEATHER, weather);
    let mut choices = Choices::new(5);
    let mut ours = FastFlight::default();
    let mut counts = [0; 2];
    let mut was_fast = false;
    for step in 0..5_000 {
        let mut scene = Scene::any(&mut choices);
        scene.mount = (!choices.one_in(3)).then_some(1);
        let me = make(&game, &scene, 0);
        // No cells are around, so nothing else has to be loaded.
        // SAFETY: what `make` has put there.
        let around: Address = unsafe { game.global::<Address>(global::CELLS).read() };
        put(around, 0x18, memory(0x40));
        stand_ins::set_flag(me, IS_FAST, was_fast);
        let flight = choices.one_of(&[2, 2, 2, 0, 1, 3, 4, 5]);
        put(stand_ins::reference(1), 0x130, flight << 14);
        // SAFETY: the signature is that of the original, and everything that it asks is there.
        unsafe { game.function::<unsafe extern "win64" fn(Address)>(UPDATE)(me) };
        let is_in_room = matches!(scene.place, Some(Place::Room(_)));
        let mount = scene.mount.map(|_| Flight::from_number(flight as u8));
        let change = ours.update(is_in_room, mount, scene.is_loading_save);
        assert_eq!(change.into_iter().collect::<Vec<_>>(), SKY.take(), "step {step}");
        was_fast = flag(me, IS_FAST);
        assert_eq!(ours.is_fast(), was_fast, "step {step}");
        if let Some(change) = change {
            counts[change as usize] += 1;
        }
    }
    assert!(counts.iter().all(|&count| count > 100), "{counts:?}");
}

/// Which room each door led to, in the game's own table.
#[test]
#[ignore = "needs the game in private/"]
fn doors_remember_their_last_room() {
    const GET: usize = 0x1_40eb_1c10;
    const SET: usize = 0x1_40eb_1cb0;
    const TABLE: usize = 0x890;
    const COUNT: u32 = 37;
    /// Functions of the table: where a number belongs, whether two are equal, and what an entry gets and is made of.
    const FUNCTIONS: [(usize, usize); 5] =
        [(1, 0x1_40ee_3d80), (2, 0x1_40ee_3d70), (3, 0x1_40ef_5b40), (5, 0x1_40ee_4640), (4, 0x1_40ee_2350)];
    let game = game();
    begin();
    let me = memory(0x1000);
    let functions: Vec<_> =
        FUNCTIONS.iter().map(|&(place, address)| (place, std::ptr::with_exposed_provenance(address))).collect();
    crate::original::set_functions(me, TABLE, &functions);
    put(me, TABLE + 8, COUNT);
    put(me, TABLE + 0x10, memory(8 * COUNT as usize));
    let mut choices = Choices::new(2);
    let mut ours = LastRooms::default();
    for _ in 0..2_000 {
        let door = choices.0.below(300);
        let theirs = memory(0x40);
        put(theirs, 0x14, door);
        let link = Link::new(FormId(door));
        if choices.one_in(2) {
            let room = choices.0.below(255) as u8;
            // SAFETY: the signature is that of the original.
            unsafe { game.function::<unsafe extern "win64" fn(Address, Address, u8)>(SET)(me, theirs, room) };
            ours.set(link, room);
        }
        // SAFETY: as above.
        let last = unsafe { game.function::<unsafe extern "win64" fn(Address, Address) -> u8>(GET)(me, theirs) };
        assert_eq!(ours.get(link).unwrap_or(u8::MAX), last);
    }
}
