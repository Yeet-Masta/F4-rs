//! What missiles and arrows do after a hit, against the game's: they stay in what they hit and move with it, or fall
//! off and turn over.

use std::{collections::BTreeMap, ffi::c_void};

use f4_core::{
    maths::{AngleOrder, Transform, rotation},
    random::Random,
};
use f4_forms::projectile::Projectile as Record;
use f4_gameplay::projectile::{Event, Projectile, Rules, State, Wobble};
use f4_oracle::game::{Game, game};
use glam::{Mat3, Vec3};

use crate::{
    Class, FRAME_TIME, Precision, RESET_VELOCITY, UPDATE, assert_same_state, launch_data,
    ours::{Around, seen_by_ours},
    pair, place,
    stage::{self, Owner, Seen, Traits, Wall, at, bit, get, put},
};

/// The fields of the scene's nodes: how they are turned and where they are, for their parent and in the world.
const LOCAL: usize = 0x30;
const WORLD: usize = 0x70;
const PLACE: usize = 0x30;

/// How something is turned and where it is, with a scale of 1, as nodes have it.
fn set_transform(node: usize, offset: usize, transform: &Transform) {
    let rows = transform.rotation.to_cols_array_2d().map(|[x, y, z]| [x, y, z, 0.0]);
    put(node, offset, rows);
    put(node, offset + PLACE, transform.translation.extend(transform.scale).to_array());
}

fn local_rotation(node: usize) -> Mat3 {
    Mat3::from_cols_array_2d(&get::<[[f32; 4]; 3]>(node, LOCAL).map(|[x, y, z, _]| [x, y, z]))
}

/// Stands in for `UpdateWorldData` of a node without a parent.
extern "win64" fn place_in_world(node: usize) -> usize {
    put(node, WORLD, get::<[f32; 16]>(node, LOCAL));
    0
}

/// Stands in for `bhkWorld::SetMotion`. What falls off moves by itself, and that is seen by its velocity.
extern "win64" fn set_motion(_model: usize, motion: u32) -> bool {
    const DYNAMIC: u32 = 1;
    if motion != DYNAMIC {
        stage::note(Seen::Stuck);
    }
    true
}

/// Stands in for what makes the model a part of somebody's.
extern "win64" fn attach() {
    stage::note(Seen::Stuck);
}

extern "win64" fn nothing() -> usize {
    0
}

fn prepare(game: &mut Game) {
    /// What fills the table for fast square roots.
    const MAKE_TABLE: usize = 0x141bc5530;
    const LOADS_GAMES: usize = 0x145a73360;
    const ANSWERED: [(usize, *const c_void); 16] = [
        (0x141d70e90, set_motion as *const c_void),
        (0x141d8cee0, stage::throw as *const c_void), // bhkUtilFunctions::AddVelocity
        (0x141d8cf80, stage::twist as *const c_void), // AddAngularVelocity
        (0x140fceb40, nothing as *const c_void),      // Projectile::TurnOffParticles
        (0x140fc4390, nothing as *const c_void),      // MissileProjectile::DetachHavok
        (0x140fc4930, nothing as *const c_void),      // MissileProjectile::MakeClutter
        (0x140fc6a20, nothing as *const c_void),      // what sets the layer of all its parts
        (0x141ba3be0, place_in_world as *const c_void), // NiAVObject::Update
        (0x14005f600, nothing as *const c_void),      // NiAVObject::SetCollisionObject
        (0x141d80640, nothing as *const c_void),      // bhkNPCollisionObject::GetCollisionFilterInfo
        (0x141d70a50, nothing as *const c_void),      // bhkWorld::AddObjects
        (0x141d71220, nothing as *const c_void),      // bhkWorld::EnableCollision
        (0x140d71fa0, nothing as *const c_void),      // whether somebody cannot die
        (0x140d589f0, attach as *const c_void),       // TaskQueueInterface::QueueNodeAttach
        (0x140098140, nothing as *const c_void),      // ExtraDataList::AddAttachedArrow3D
        (0x140fcc010, nothing as *const c_void),      // Projectile::Set3D
    ];
    for (address, function) in ANSWERED {
        // SAFETY: each has as many arguments as it looks at, in the places of the original's.
        unsafe { game.replace(address, function) };
    }
    // What loads saved games, which would leave some things where they are. It does nothing here.
    put(LOADS_GAMES, 0, stage::zeros(0x400));
    // SAFETY: a function without arguments.
    unsafe { game.function::<unsafe extern "win64" fn()>(MAKE_TABLE)() };
}

/// A place and a rotation near another one.
fn moved(random: &mut Random, near: Vec3) -> Transform {
    let angles = Vec3::new(random.between(-1.5, 1.5), random.between(-3.0, 3.0), random.between(-3.0, 3.0));
    Transform {
        rotation: rotation::from_angles(AngleOrder::Zxy, angles),
        translation: near + place(random, 200.0),
        scale: 1.0,
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn they_stick_and_fall_off_the_same() {
    const SHOTS: u32 = if cfg!(debug_assertions) { 2_000 } else { 20_000 };
    const FRAMES: usize = 120;
    const MODEL_COLLISION: usize = 0x2b0;
    const LOADED: usize = 0xf0;
    const IS_INITIALIZED: u32 = 1 << 3;
    /// The place of `UpdateWorldData` among the functions of a node.
    const PLACE_IN_WORLD: usize = 0x1a0;
    const CLASSES: [(u32, usize, usize); 2] =
        [(Record::MISSILE, 0x140fc3220, 0x140fc46c0), (Record::ARROW, 0x140fa20c0, 0x140fa25c0)];

    let mut game = game();
    stage::prepare(&mut game);
    prepare(&mut game);
    let model = stage::model_node();
    put(get(model, 0), PLACE_IN_WORLD, place_in_world as *const c_void);
    let known = [false, true].map(|is_person| [(); 1].map(|()| stage::reference(&game, is_person)));
    let rules = Rules::default();
    let mut random = Random::new(7);
    let mut kinds = BTreeMap::<&str, usize>::new();
    let mut followed = 0;
    for number in 0..SHOTS {
        let (motion, construct, prepare) = CLASSES[random.below(2) as usize];
        let mut pair = pair(&game, &mut random, &[motion]);
        // Here it is about what comes after the hit. Everything gets there, and nothing explodes on the way.
        pair.set_flags(pair.record.flags & !(Record::EXPLODES | Record::HAS_OTHER_TRIGGER));
        for (offset, field) in [(0xc8, &mut pair.record.speed), (0xcc, &mut pair.record.range)] {
            *field = field.clamp(1_000.0, 20_000.0);
            put(pair.form.address, offset, *field);
        }
        let origin = place(&mut random, 5_000.0);
        let angles = [random.angle(), random.between(-1.2, 1.2)];
        let is_person = [random.below(4) == 0];
        let references = vec![known[usize::from(is_person[0])][0]];
        let theirs = stage::zeros(Class::SIZE);
        let data = launch_data(&pair, origin, angles, 0, 0);
        // SAFETY: the signature of the constructors.
        unsafe { game.function::<unsafe extern "win64" fn(usize, usize) -> usize>(construct)(theirs, data) };

        let mut around = Around::new(&game, &is_person, references.clone());
        let forward = Vec3::new(angles[0].sin() * angles[1].cos(), angles[0].cos() * angles[1].cos(), -angles[1].sin());
        let owner = if is_person[0] { Owner::Person(0) } else { Owner::Object(0) };
        around.walls = vec![Wall {
            point: origin + forward * random.between(50.0, 900.0),
            normal: (place(&mut random, 0.7) - forward).normalize(),
            layer: 1,
            owner,
            is_movable: random.below(2) == 0,
            material: random.below(3) as u8,
            ..Wall::default()
        }];
        around.traits = vec![Traits { is_child: random.below(2) == 0, ..Traits::default() }];
        let mut holder = moved(&mut random, around.walls[0].point);
        around.holder = Some(holder);
        let body = stage::set(&game, around.walls.clone(), references.clone(), false);
        stage::STAGE.with_borrow_mut(|stage| {
            stage.traits.clone_from(&around.traits);
            stage.with_model = theirs;
            stage.holds_on = true;
        });
        // For people, it sticks in a bone, which is the body itself here.
        let bone = stage::STAGE.with_borrow(|stage| stage.bodies[0]);
        let nodes: [usize; 2] = [get(bone, 0x10), bone];
        nodes.map(|node| set_transform(node, WORLD, &holder));
        stage::place_body(body, origin);
        // Its functions do nothing either.
        put(body, 0, get::<usize>(model, 0));
        let own = Vec3::new(angles[1], 0.0, angles[0]);
        let own = Transform { rotation: rotation::from_angles(AngleOrder::Zxy, own), translation: origin, scale: 1.0 };
        set_transform(model, LOCAL, &own);
        set_transform(model, WORLD, &own);
        put(theirs, at::CELL, stage::cell());
        put(theirs, at::BODY, body);
        put(theirs, at::POWER, 1.0_f32);
        put(theirs, MODEL_COLLISION, stage::node(99));
        put(theirs, LOADED, stage::zeros(0x40));
        // SAFETY: the signatures of these functions.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize)>(prepare)(theirs);
            game.function::<unsafe extern "win64" fn(usize)>(RESET_VELOCITY)(theirs);
        }
        put(theirs, at::FLAGS, get::<u64>(theirs, at::FLAGS) | bit::IS_LOADED);
        put(theirs, at::FLAGS_OF_FORM, get::<u32>(theirs, at::FLAGS_OF_FORM) | IS_INITIALIZED);
        put(theirs, at::TIMER, pair.record.explosion_time);

        let shot = around.shot(origin, angles, None, None, 0.0, State::empty());
        let mut events = Vec::<Event>::new();
        let mut own_random = game.random(number);
        let seconds = 1.0 / 60.0;
        // SAFETY: a number of the game.
        unsafe { *game.global(FRAME_TIME) = seconds };
        let design = around.design(&pair.record, false);
        let mut ours = Projectile::launch(design, &shot, &mut around.moment(0.0, &rules, &mut own_random, &mut events))
            .expect("a projectile");
        let mut frames_after_hit = 0;
        for frame in 0..FRAMES {
            let case = format!("shot {number}, frame {frame}, flags {:x}, {:?}", pair.record.flags, around.walls);
            // SAFETY: the signature of `Update`.
            unsafe { game.function::<unsafe extern "win64" fn(usize, usize)>(UPDATE)(theirs, stage::cell()) };
            ours.update(&mut around.moment(seconds, &rules, &mut own_random, &mut events));
            let ours_seen = seen_after_hit(&around, &events);
            if let Some(Event::Stuck { place, .. }) = events.first()
                && is_person[0]
            {
                let local = Vec3::from_array(get(model, LOCAL + PLACE));
                let local = Transform { rotation: local_rotation(model), translation: local, scale: 1.0 };
                let attached = holder * local;
                let near = Precision::Near(2e-3);
                let [turned, theirs] = [ours.rotation(), attached.rotation].map(|rotation| rotation.to_cols_array());
                near.assert_same("rotation in somebody", &turned, &theirs, &case);
                let place = place.to_array();
                Precision::Near(1e-4).assert_same("place in somebody", &place, &attached.translation.to_array(), &case);
            }
            events.clear();
            // The original takes square roots from a table to turn and throw what falls off. See grenades.
            let theirs_seen = stage::seen();
            let is_thrown = theirs_seen.iter().any(|seen| matches!(seen, Seen::Thrown { .. }));
            let precision = Precision::Near(if is_thrown { 0.02 } else { 1e-5 });
            precision.assert_same_events(&ours_seen, &theirs_seen, &case);
            for seen in &ours_seen {
                *kinds.entry(seen.kind().0).or_default() += 1;
            }
            let follows = ours.state.contains(State::FOLLOWS);
            let precision = if follows { Precision::Near(1e-4) } else { Precision::Exact };
            if follows {
                // Ours has the angles that one sees at once, and the original a frame later. Of what points up or down,
                // the heading hangs on the last bits. So it is the rotation below that has to be the same.
                put(theirs, at::ANGLE, ours.pitch);
                put(theirs, at::ANGLE + 8, ours.heading);
            }
            assert_same_state(&ours, theirs, precision, &case);
            if frame > 0 && !ours.is_finished() {
                let [ours, theirs] = [ours.rotation(), local_rotation(model)].map(|turned| turned.to_cols_array());
                // It is turned with fast sines there.
                Precision::Near(2e-3).assert_same("rotation", &ours, &theirs, &case);
            }
            if ours.is_finished() || is_thrown || frames_after_hit > 5 {
                break;
            }
            if !ours.impacts.is_empty() {
                frames_after_hit += 1;
                followed += usize::from(follows);
                holder = moved(&mut random, holder.translation);
                around.holder = Some(holder);
                nodes.map(|node| set_transform(node, WORLD, &holder));
            }
        }
    }
    println!("{kinds:?}, {followed} frames with something");
    assert!(followed > 100, "nothing moved with something");
    for kind in ["Stuck", "Thrown", "Spun", "Ended"] {
        assert!(kinds.get(kind).is_some_and(|&count| count > 50), "{kind} is not tested: {kinds:?}");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn they_wobble_the_same() {
    /// `Projectile::WobbleControl::CalcWobble`.
    const ANGLE: usize = 0x140fc8ed0;
    const ELAPSED: usize = 0x34;

    let game = game();
    let control = stage::zeros(0x40);
    let mut random = Random::new(8);
    for _ in 0..100_000 {
        let seconds = [0.0, random.between(0.0, 1.5)][random.below(2) as usize];
        let power = [0.0, 1.0, random.between(-0.1, 1.5)][random.below(3) as usize];
        put(control, ELAPSED, seconds);
        let mut angle = f32::NAN;
        // SAFETY: the signature of the function.
        let wobbles = unsafe {
            let function: unsafe extern "win64" fn(usize, f32, *mut f32) -> bool = game.function(ANGLE);
            function(control, power, &raw mut angle)
        };
        let ours = Wobble::default().angle(seconds, power);
        assert_eq!(ours.is_some(), wobbles, "after {seconds} with {power}");
        Precision::Near(1e-6).assert_same("angle", &[ours.unwrap_or(0.0)], &[angle], &format!("{seconds}, {power}"));
    }
}

/// What our events say, with what falls off as the original gives it to physics.
fn seen_after_hit(around: &Around, events: &[Event]) -> Vec<Seen> {
    let mut seen = Vec::new();
    for event in events {
        match event {
            Event::Dropped(throw) => {
                seen.extend([Seen::Thrown { velocity: throw.velocity }, Seen::Spun { spin: throw.spin }]);
            }
            _ => seen.extend(seen_by_ours(around, std::slice::from_ref(event))),
        }
    }
    seen
}
