//! The borders of a world, and the last place where all was well.

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_gameplay::player::travel::{BorderSettings, Edge, SafePlace, Space};
use f4_oracle::game::{Game, game};
use f4_world::cells::Place;
use glam::{Vec2, Vec3};

use crate::{
    original::{Address, Choices, MANY_USERS, begin, get, is_complete, memory, put, set_functions},
    scene::{Question, Scene, any_space},
    stand_ins::{self, Restored, cell_object, get_request, global, make, place, reference, world_object},
};

/// What the original did with the player, or with what they ride.
#[derive(Clone, Debug, Default, PartialEq)]
struct Did {
    moved_to: Option<[f32; 3]>,
    /// The cells that somebody was put into: how many were.
    entered: Vec<Address>,
    was_told: bool,
}

thread_local! {
    static DID: RefCell<Did> = RefCell::default();
    static SCENE: RefCell<Scene> = RefCell::default();
    static SPOT: RefCell<Option<[f32; 3]>> = const { RefCell::new(None) };
}

/// Whether a point is inside of a border, which here is so for strips of land.
fn is_inside(point: Vec2) -> bool {
    !(point.x / 2000.0).floor().rem_euclid(3.0).eq(&0.0)
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn is_within(_: Address, point: *const [f32; 3]) -> bool {
        // SAFETY: the game passes a point.
        let [x, y, _] = unsafe { *point };
        is_inside(Vec2::new(x, y))
    }

    pub unsafe extern "win64" fn has_borders(world: Address) -> bool {
        !world.is_null() && SCENE.with_borrow(|scene| !scene.one_in(4, Question::IsOutside, get::<u32>(world, 0x14)))
    }

    pub unsafe extern "win64" fn stand_at(_: Address, position: *const [f32; 3], _: bool) {
        // SAFETY: the game passes a position.
        DID.with_borrow_mut(|did| did.moved_to = Some(unsafe { *position }));
    }

    pub unsafe extern "win64" fn enter(cell: Address) {
        DID.with_borrow_mut(|did| did.entered.push(cell));
    }

    pub unsafe extern "win64" fn cell(_: Address, east: i16, north: i16, world: Address) -> Address {
        let world = crate::scene::world(get(world, 0x14));
        cell_object(Place::Square(world, [east, north]))
    }

    pub unsafe extern "win64" fn controller(who: Address) -> Address {
        get(who, 0x208)
    }

    pub unsafe extern "win64" fn model(who: Address, _: bool) -> Address {
        get(who, 0x210)
    }

    pub unsafe extern "win64" fn tell() {
        DID.with_borrow_mut(|did| did.was_told = true);
    }

    /// Where somebody is on the navigation mesh, if they are on it.
    pub unsafe extern "win64" fn spot(_: Address, _: Address, spot: Address) {
        let at = SPOT.with_borrow(|spot| *spot);
        put(spot, 0, at.unwrap_or_default());
        put(spot, 0x28, if at.is_some() { 7 } else { u16::MAX });
    }
}

fn prepare(game: &mut Game) -> Restored {
    Restored::replace(
        game,
        &[
            (0x1_40e0_f2c0, stand_ins::mount as *const c_void),
            (0x1_4040_f290, stand_ins::world_of as *const c_void),
            (0x1_4002_4370, stand_ins::nothing as *const c_void),
            (0x1_40f0_1c70, answers::is_within as *const c_void),
            (0x1_4049_3200, answers::has_borders as *const c_void),
            (0x1_403d_f920, answers::enter as *const c_void),
            (0x1_4011_3480, answers::cell as *const c_void),
            (0x1_40d7_3a00, answers::controller as *const c_void),
            (0x1_41d8_1150, stand_ins::nothing as *const c_void),
            (0x1_41ba_3be0, stand_ins::nothing as *const c_void),
            (0x1_40ae_1e90, answers::tell as *const c_void),
            (0x1_40e4_8eb0, answers::spot as *const c_void),
        ],
    )
}

/// Everybody who can be moved has a body, a model, and physics that hold them up or not.
fn give_body(who: Address, is_held_up: Option<bool>) {
    set_functions(
        who,
        0,
        &[
            (0x458 / 8, answers::model as *const c_void),
            (0x460 / 8, answers::model as *const c_void),
            (0x650 / 8, answers::stand_at as *const c_void),
        ],
    );
    let controller = is_held_up.map_or(ptr::null_mut(), |is_held_up| {
        let controller = memory(0x400);
        put(controller, 0x300, u32::from(is_held_up) << 8);
        controller
    });
    put(who, 0x208, controller);
    put(who, 0x210, memory(0x200));
    put(who, 0x28, MANY_USERS);
}

fn safe_place(me: Address) -> (Address, [f32; 3]) {
    (get(me, place::LAST_SPACE), get(me, place::LAST_SAFE))
}

fn space_object(space: Space) -> Address {
    match space {
        Space::World(world) => world_object(world.id.0),
        Space::Room(room) => cell_object(Place::Room(room)),
    }
}

/// The player walks, rides and flies along borders, goes over them and is put back, 20,000 steps.
#[test]
#[ignore = "needs the game in private/"]
fn borders_keep_the_player_in() {
    const REGIONS: usize = 0x1_458d_3300;
    const CHECK: usize = 0x1_40eb_03d0;
    const DISTANCE: usize = 0x1_4379_5dc8;
    let mut game = game();
    let _replaced = prepare(&mut game);
    let mut choices = Choices::new(7);
    let (mut outside, mut warned, mut stepped_back) = (0, 0, 0);
    for round in 0..2_000 {
        begin();
        let mut scene = Scene::any(&mut choices);
        // Of the two mounts, each player has only one.
        scene.mount = scene.mount.map(|_| 1);
        let me = make(&game, &scene, 0);
        SCENE.replace(scene.clone());
        give_body(me, Some(true));
        let who = if scene.mount.is_some() { reference(1) } else { me };
        let mut safe = SafePlace::default();
        let regions = memory(0x100);
        let camera = memory(0x200);
        let view = memory(0x200);
        put(camera, 0x140, view);
        // SAFETY: variables of the game with these types.
        unsafe {
            game.global::<Address>(REGIONS).write(regions);
            game.global::<Address>(global::CAMERA).write(camera);
        }
        for step in 0..10 {
            DID.take();
            let space = any_space(&mut choices);
            let position = choices.vector(9000.0);
            let place = space.cell_at(position);
            let is_far = choices.one_in(8);
            let flight = choices.0.below(7);
            let is_held_up = if choices.one_in(8) { None } else { Some(choices.one_in(2)) };
            let (eyes, ahead) = (choices.vector(9000.0), choices.vector(1.0));
            give_body(who, is_held_up);
            put(who, 0x130, flight << 14);
            put(who, place::CELL, cell_object(place));
            put(me, place::CELL, cell_object(place));
            put(who, place::POSITION, position.to_array());
            put(regions, 0x60, is_far);
            put(view, 0xa0, eyes.to_array());
            put(view, 0x70, ahead.to_array());
            let settings = BorderSettings {
                are_on: true,
                // SAFETY: a number of the game.
                warning_distance: unsafe { game.global::<f32>(DISTANCE).read() },
            };
            // SAFETY: the signature is that of the original, and everything that it asks is there.
            unsafe { game.function::<unsafe extern "win64" fn(Address)>(CHECK)(me) };

            let has_borders = matches!(space, Space::World(world) if {
                !scene.one_in(4, Question::IsOutside, world.id.0)
            });
            let edge = if has_borders && !is_far {
                // Only what somebody rides can fly, and two of the numbers stand for being on the ground.
                let is_flying = scene.mount.is_some() && ![0, 5].contains(&flight);
                Edge::find(position, is_flying, eyes, ahead, &settings, is_inside)
            } else {
                Edge { is_within: true, is_near: false }
            };
            let mut ours = Did { was_told: edge.is_near, ..Did::default() };
            if edge.is_within {
                safe.remember(Some(place), position);
            } else if let Some(back) = safe.step_back(position.z, is_held_up != Some(false)) {
                ours.moved_to = Some(back.position.to_array());
                let cell = cell_object(back.place);
                if back.place != place {
                    // Who rides comes along.
                    ours.entered = vec![cell; if scene.mount.is_some() { 2 } else { 1 }];
                }
                stepped_back += 1;
            }
            assert_eq!(ours, DID.take(), "{round}, {step}: {position} in {place:?}");
            if let Some((space, position)) = safe.last {
                assert_eq!((space_object(space), position.to_array()), safe_place(me), "{round}, {step}");
            } else {
                assert!(get::<Address>(me, place::LAST_SPACE).is_null());
            }
            outside += u32::from(!edge.is_within);
            warned += u32::from(edge.is_near && edge.is_within);
        }
        assert!(is_complete());
    }
    assert!(outside > 1000 && warned > 500 && stepped_back > 500, "{outside}, {warned}, {stepped_back}");
}

/// Who fell out of the world asks to go back, and where they were on the ground is remembered.
#[test]
#[ignore = "needs the game in private/"]
fn the_player_goes_back_to_a_safe_place() {
    const GO_BACK: usize = 0x1_40ea_0740;
    const REMEMBER_MESH: usize = 0x1_40eb_ada0;
    let mut game = game();
    let _replaced = prepare(&mut game);
    let mut choices = Choices::new(8);
    for round in 0..2_000 {
        begin();
        let mut scene = Scene::any(&mut choices);
        scene.place = None;
        let me = make(&game, &scene, 0);
        let mut safe = SafePlace::default();
        if !choices.one_in(6) {
            let (space, position) = (any_space(&mut choices), choices.vector(60_000.0));
            safe.last = Some((space, position));
            put(me, place::LAST_SPACE, space_object(space));
            put(me, place::LAST_SAFE, position.to_array());
        }
        let angle = choices.vector(3.0);
        put(me, place::ANGLES, angle.to_array());
        put(me, place::QUEUED + 0x58, false);
        let spot = choices.one_in(2).then(|| choices.vector(5000.0));
        SPOT.replace(spot.map(Vec3::into));
        // SAFETY: the signatures are those of the originals.
        unsafe {
            game.function::<unsafe extern "win64" fn(Address, bool)>(GO_BACK)(me, true);
            game.function::<unsafe extern "win64" fn(Address)>(REMEMBER_MESH)(me);
        }
        let theirs = get_request(me.wrapping_byte_add(place::QUEUED));
        assert_eq!(safe.request(angle), theirs, "{round}");
        safe.on_mesh = spot.unwrap_or(safe.on_mesh);
        assert_eq!(safe.on_mesh.to_array(), get::<[f32; 3]>(me, place::LAST_ON_MESH), "{round}");
    }
}
