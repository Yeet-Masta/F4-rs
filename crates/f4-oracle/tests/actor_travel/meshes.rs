//! Walking on meshes far away, and the tilt that slopes give.

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_ai::movement::{
    body::{angles::Tilt, place::way_in_world},
    travel::on_mesh::{Distant, Follows, MeshWalkSettings, ease, step, velocity},
};
use f4_core::maths::{AngleOrder, rotation::from_angles};
use f4_oracle::game::{Game, game};
use glam::{Mat3, Vec3};

use super::{
    original::{Address, Choices, MANY_USERS, begin, call, get, is_complete, memory, object, put},
    stage::{self, Actor, Restored, functions, made, place, stand_in},
};

#[derive(Clone, Debug)]
struct Scene {
    distant: Distant,
    camera: Vec3,
    /// How high the mesh is there, and how high the path is for who stays on meshes.
    mesh_height: Option<f32>,
    path_height: Option<f32>,
    normal: Vec3,
    rotation: Mat3,
    is_solid: bool,
}

thread_local! {
    static SCENE: RefCell<Option<Scene>> = const { RefCell::new(None) };
    /// Where the game puts somebody, in its own units, and in those of the physics.
    static PUT: RefCell<Option<(bool, Vec3)>> = const { RefCell::new(None) };
}

fn scene<R>(ask: impl FnOnce(&Scene) -> R) -> R {
    SCENE.with_borrow(|scene| ask(scene.as_ref().unwrap_or_else(|| std::process::abort())))
}

/// Where the game has the length of a unit in meters, how many steps the physics made, and how long each took.
const METERS: usize = 0x1_45ac_66f4;
const STEPS: usize = 0x1_4654_2c34;
const SECONDS: usize = 0x1_4654_2c1c;

mod answers {
    use super::*;

    pub unsafe extern "win64" fn body(process: Address) -> Address {
        get(process, 0xf0)
    }

    pub unsafe extern "win64" fn nothing() -> usize {
        0
    }

    pub unsafe extern "win64" fn world(_: Address) -> Address {
        ptr::dangling_mut()
    }

    pub unsafe extern "win64" fn camera() -> Address {
        let camera = memory(0x100);
        put(camera, 0xa0, scene(|scene| scene.camera).to_array());
        camera
    }

    pub unsafe extern "win64" fn state(_: Address) -> u32 {
        // In the air, if not on the ground.
        if scene(|scene| scene.distant.is_on_ground) { 0 } else { 2 }
    }

    pub unsafe extern "win64" fn is_on_moving_thing(_: Address, _: bool) -> bool {
        scene(|scene| scene.distant.is_on_moving_thing)
    }

    pub unsafe extern "win64" fn has_mesh() -> bool {
        scene(|scene| scene.mesh_height.is_some())
    }

    pub unsafe extern "win64" fn mesh(_: Address, mesh: *mut Address, triangle: *mut u16) -> bool {
        // SAFETY: the game passes an empty smart pointer and a place for a number.
        unsafe {
            mesh.write(object(&[]));
            triangle.write(3);
        }
        true
    }

    pub unsafe extern "win64" fn height(_: Address, _: u16, _: Address, height: *mut f32) -> bool {
        if let Some(found) = scene(|scene| scene.mesh_height) {
            // SAFETY: the game passes a place for a number.
            unsafe { height.write(found) };
        }
        true
    }

    pub unsafe extern "win64" fn normal(_: Address, normal: Address, _: u16) -> Address {
        put(normal, 0, scene(|scene| scene.normal).to_array());
        normal
    }

    pub unsafe extern "win64" fn normal_for(_: Address, _: Address, normal: Address) -> bool {
        put(normal, 0, scene(|scene| scene.normal).to_array());
        scene(|scene| scene.mesh_height.is_some())
    }

    /// The place on the path.
    pub unsafe extern "win64" fn on_path(_: Address, _: f32, place: Address) -> bool {
        let Some(height) = scene(|scene| scene.path_height) else { return false };
        put(place, 0, [0.0, 0.0, height]);
        true
    }

    /// A transform of Havok, which has its columns one after the other.
    pub unsafe extern "win64" fn transform(_: Address, transform: Address) -> Address {
        let columns = scene(|scene| scene.rotation).to_cols_array_2d();
        columns.into_iter().enumerate().for_each(|(number, [x, y, z])| put(transform, 16 * number, [x, y, z, 0.0]));
        transform
    }

    pub unsafe extern "win64" fn is_solid(_: Address) -> bool {
        scene(|scene| scene.is_solid)
    }

    pub unsafe extern "win64" fn put_solid(_: Address, place: Address, _: bool, _: bool) {
        PUT.replace(Some((true, get::<[f32; 3]>(place, 0).into())));
    }

    pub unsafe extern "win64" fn put_shape(_: Address, place: Address) {
        PUT.replace(Some((false, get::<[f32; 3]>(place, 0).into())));
    }

    pub unsafe extern "win64" fn filter(_: Address, filter: Address) -> Address {
        put(filter, 0, 0_u32);
        filter
    }
}

/// What the original gives back: they are there at once, not at all, or with the next step of the physics.
const MOVED: u32 = 0;
const NOT_MOVED: u32 = 1;
const MOVES_LATER: u32 = 2;

fn prepare(game: &mut Game) -> [Restored; 2] {
    let body = stage::prepare(game);
    let physics = stand_in! { *game,
        0x1_40e7_2d50 => answers::body,
        0x1_40d3_c6b0 => answers::camera,
        0x1_416a_60d0 => answers::state,
        0x1_40d7_2ae0 => answers::is_on_moving_thing,
        0x1_4248_9ab0 => answers::has_mesh,
        0x1_4248_9a60 => answers::has_mesh,
        0x1_4248_98f0 => answers::mesh,
        0x1_424b_3360 => answers::height,
        0x1_424b_1d30 => answers::normal,
        0x1_4248_f360 => answers::normal_for,
        0x1_41d7_f860 => answers::nothing,
        0x1_4169_a0a0 => answers::nothing,
        0x1_41d9_a9d0 => answers::nothing,
        0x1_41d9_93a0 => answers::is_solid,
        0x1_41d9_85d0 => answers::put_solid,
        0x1_41d9_85e0 => answers::put_shape,
        0x1_41d8_0640 => answers::filter,
        0x1_40dc_84f0 => answers::nothing,
        0x1_41d7_22a0 => answers::nothing,
    };
    [body, physics]
}

#[test]
#[ignore = "needs the game"]
fn people_far_away_walk_on_meshes_in_the_same_way() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let settings = MeshWalkSettings::default();
    let mut choices = Choices::new(51);
    let mut counts = [0; 2];
    // SAFETY: the game has numbers there.
    let meters = unsafe { *game.global::<f32>(METERS) };
    for _ in 0..40_000 {
        begin();
        let actor = Actor::any(&mut choices);
        let position = actor.position;
        let distance = choices.one_of(&[2040.0, 2050.0, 4090.0, 4100.0]);
        let camera = position + Vec3::Y * distance;
        let mut flag = |one_in| choices.one_in(one_in);
        let [is_in_air, is_on_moving_thing, stays_on_mesh, is_visible, is_lost, off_path, is_solid, is_seated] =
            [6, 6, 3, 2, 5, 3, 2, 3].map(&mut flag);
        let distant = Distant {
            is_on_ground: !is_in_air,
            is_on_moving_thing,
            stays_on_mesh,
            is_visible,
            distance_squared: position.distance_squared(camera),
        };
        let mesh_height = (!is_lost).then(|| position.z + choices.between(-60.0, 60.0));
        let path_height = (!off_path).then(|| position.z + choices.between(-60.0, 60.0));
        let normal = (Vec3::Z + choices.vector(1.5)).normalize();
        let rotation = from_angles(AngleOrder::Zxy, choices.vector(3.0));
        SCENE.replace(Some(Scene { distant, camera, mesh_height, path_height, normal, rotation, is_solid }));
        PUT.take();

        let follows = Follows { pitch: choices.one_in(2), roll: choices.one_in(2) };
        let now = Tilt { pitch: choices.between(-0.5, 0.5), roll: choices.between(-0.5, 0.5) };
        let on_path = object(&[(15, answers::on_path as *const c_void)]);
        let me = made(&actor, &[(0x460 / 8, answers::nothing as *const c_void)], &[(0x1_4659_48e0, on_path)]);
        put(me, 0xf0, memory(0x100));
        let body = memory(0x500);
        functions(
            body,
            0,
            &[
                (0x200 / 8, answers::world as *const c_void),
                (0x1b8 / 8, answers::transform as *const c_void),
                (0x180 / 8, answers::nothing as *const c_void),
            ],
        );
        let flags = u32::from(stays_on_mesh) << 17
            | u32::from(!is_visible) << 18
            | u32::from(follows.pitch) << 25
            | u32::from(follows.roll) << 26;
        let reset = |flags: u32| {
            put(body, 0x300, flags);
            put(body, 0x334, now.pitch);
            put(body, 0x338, now.roll);
        };
        reset(flags);
        put(stage::process(me), 0xf0, body);
        let way = choices.vector(30.0);
        let (steps, seconds) = (choices.0.below(3), choices.between(0.005, 0.03));
        // SAFETY: as above.
        unsafe {
            *game.global::<u32>(STEPS) = steps;
            *game.global::<f32>(SECONDS) = seconds;
        }
        let moved = call!(game, 0x1_40dc_85a0,
            (Address, *const [f32; 3], *const [f32; 3], u32) -> u32,
            me, &position.to_array(), &way.to_array(), u32::from(is_seated) * 3);

        let height = mesh_height.or(path_height.filter(|_| stays_on_mesh));
        let turned = way_in_world(way, actor.angles.z, 0.0);
        let end = step(position, turned, height, is_seated).filter(|_| distant.uses_mesh(&settings));
        counts[usize::from(end.is_some())] += 1;
        let about = format!("{:?} {actor:?} {way}", SCENE.with_borrow(Clone::clone));
        let Some(end) = end else {
            assert_eq!((moved, PUT.take()), (NOT_MOVED, None), "{about}");
            continue;
        };
        assert_eq!(moved, if is_solid { MOVES_LATER } else { MOVED });
        let (in_meters, theirs) = PUT.take().expect("the game moves them");
        assert_eq!(in_meters, is_solid);
        let theirs = if is_solid { theirs / meters } else { theirs };
        // Sines are others in the original, as `2-body-speeds` found.
        assert!(theirs.distance(end) < 0.002, "{theirs} and not {end}: {about}");
        let speed = velocity(position, theirs, steps as f32 * seconds);
        let original = Vec3::from(get::<[f32; 3]>(body, 0x250));
        assert!(original.distance(speed) <= 0.3 + speed.length() * 1e-4, "{original} and not {speed}");

        let tilt = || Tilt { pitch: get(body, 0x334), roll: get(body, 0x338) };
        let slope = follows.tilt(now, normal, rotation);
        let tilts = mesh_height.is_some() && !stays_on_mesh;
        assert_same_tilt(if tilts { ease(now, slope) } else { now }, tilt());

        // The same at once, without a step.
        reset(flags);
        call!(game, 0x1_40d7_7fd0, (Address), me);
        let can = mesh_height.is_some();
        assert_same_tilt(if can { slope } else { now }, tilt());
        assert_eq!(get::<u32>(body, 0x300), flags);
        assert!(is_complete());
        let _ = (MANY_USERS, place::CELL);
    }
    assert!(counts.iter().all(|count| *count > 1000), "{counts:?}");
}

/// The products of a matrix are added up in another order.
fn assert_same_tilt(ours: Tilt, theirs: Tilt) {
    let difference = (ours.pitch - theirs.pitch).abs().max((ours.roll - theirs.roll).abs());
    assert!(difference < 2e-7, "{ours:?} and not {theirs:?}");
}
