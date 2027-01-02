//! Models of beams, walls, arrows that wobble and limbs on arrows, against the game's own.

use std::ffi::c_void;

use f4_core::{
    maths::{AngleOrder, Transform, rotation},
    random::Random,
};
use f4_forms::projectile::Projectile as Record;
use f4_gameplay::projectile::{
    Barriers, Design, Event, Pins, Projectile, Rules, Shot, State, Wobble,
    beam::{stretched, stretched_bound},
};
use f4_oracle::game::{Game, game};
use glam::{Mat3, Vec3};

use crate::{
    assert_near, call,
    lives::LOCAL,
    ours::Around,
    rotation_of, rows,
    stage::{self, at, get, put},
};

/// Where nodes have how they are turned and where they are in the world.
const WORLD: usize = 0x70;
/// Where either of them has the place.
const PLACE: usize = 0x30;

fn turned(random: &mut Random) -> Mat3 {
    let angles = Vec3::new(random.between(-1.5, 1.5), random.between(-3.0, 3.0), random.between(-3.0, 3.0));
    rotation::from_angles(AngleOrder::Zxy, angles)
}

fn place(random: &mut Random, size: f32) -> Vec3 {
    Vec3::from_array([(); 3].map(|()| random.between(-size, size)))
}

extern "win64" fn nothing() -> usize {
    0
}

#[test]
#[ignore = "needs the game's executable"]
fn beams_are_stretched_the_same() {
    /// `ScaleBeamUtil::ScaleYRotation`.
    const STRETCH: usize = 0x140fa5a80;

    let mut game = game();
    stage::prepare(&mut game);
    let mut random = Random::new(21);
    let node = stage::node(0);
    for number in 0..20_000 {
        let mut before = turned(&mut random);
        before.y_axis *= [0.0, 1.0, random.between(0.01, 200.0)][random.below(3) as usize];
        let factor = [0.0, random.between(0.0, 300.0)][random.below(2) as usize];
        put(node, LOCAL, rows(&before));
        // SAFETY: the signature of the function, and a node whose functions do nothing.
        unsafe { game.function::<unsafe extern "win64" fn(usize, f32)>(STRETCH)(node, factor) };
        let case = format!("{number}: {before:?} by {factor}");
        let theirs = rotation_of(get(node, LOCAL));
        // Its square roots come from a table.
        assert_near("axes", &stretched(&before, factor).to_cols_array(), &theirs.to_cols_array(), 1e-3, &case);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn bounds_of_beams_are_the_same() {
    /// `ScaleBeamUtil::UpdateBound`, and where a shape has the sphere around it as it was made and in the world.
    const UPDATE: usize = 0x140fa5c00;
    const OWN: usize = 0x120;
    const IN_WORLD: usize = 0xb0;

    let game = game();
    let mut random = Random::new(22);
    let shape = stage::zeros(0x400);
    for number in 0..20_000 {
        let place_of_part =
            Transform { rotation: turned(&mut random), translation: place(&mut random, 9e3), scale: random.unit() };
        let (middle, radius) = (place(&mut random, 100.0), random.between(0.0, 100.0));
        let factor = random.between(0.0, 50.0);
        put(shape, WORLD, rows(&place_of_part.rotation));
        put(shape, WORLD + PLACE, place_of_part.translation.extend(place_of_part.scale).to_array());
        put(shape, OWN, middle.extend(radius).to_array());
        // SAFETY: the signature of the function, which only looks at these fields.
        unsafe { game.function::<unsafe extern "win64" fn(usize, f32)>(UPDATE)(shape, factor) };
        let (middle, radius) = stretched_bound((middle, radius), &place_of_part, factor);
        let theirs: [f32; 4] = get(shape, IN_WORLD);
        assert_near("bound", &middle.extend(radius).to_array(), &theirs, 1e-6, &format!("{number}, {factor}"));
    }
}

/// A projectile of the game and one of ours, of the same kind and turned in the same way.
fn pair(game: &Game, construct: usize, motion: u32, angles: [f32; 2]) -> (usize, Projectile) {
    let [theirs, form, data] = [0x380, 0x200, 0xa0].map(stage::zeros);
    put(form, 0xc0, motion);
    put(data, 0x18, form);
    put(data, 0x90, -1_i32);
    // SAFETY: the signature of the constructors.
    unsafe { game.function::<unsafe extern "win64" fn(usize, usize, i32) -> usize>(construct)(theirs, data, 0) };
    let around = Around::new(game, &[], Vec::new());
    let record = Record { flags: motion, ..Record::default() };
    let shot = Shot { heading: angles[0], pitch: angles[1], ..Shot::default() };
    let (rules, mut random, mut events) = (Rules::default(), Random::new(1), Vec::<Event>::new());
    let design = Design { ..around.design(&record, false) };
    let ours = Projectile::launch(design, &shot, &mut around.moment(0.0, &rules, &mut random, &mut events));
    (theirs, ours.expect("a projectile"))
}

/// How the model of a beam is turned by itself.
#[test]
#[ignore = "needs the game's executable"]
fn beams_hold_their_models_the_same() {
    const BEAM: usize = 0x140fa4350;
    /// `BeamProjectile::Process3D`.
    const SHOW: usize = 0x140fa4fe0;
    const HOLD: usize = 0x130;

    let mut game = game();
    stage::prepare(&mut game);
    let mut random = Random::new(23);
    for number in 0..500 {
        let angles = [random.angle(), random.between(-1.4, 1.4)];
        let (theirs, mut ours) = pair(&game, BEAM, Record::BEAM, angles);
        stage::set(&game, Vec::new(), Vec::new(), false);
        stage::STAGE.with_borrow_mut(|stage| {
            stage.with_model = theirs;
            stage.muzzle = Some((Vec3::ZERO, angles));
        });
        let model = turned(&mut random);
        stage::turn_model(&model);
        call(&game, SHOW, theirs);
        let muzzle = rotation::from_angles(AngleOrder::Zxy, Vec3::new(angles[1], 0.0, angles[0]));
        ours.hold_model(&model, &muzzle);
        let hold = rotation_of(get(theirs, HOLD));
        let case = format!("{number}: {angles:?}");
        assert_near("hold", &ours.hold.rotation.to_cols_array(), &hold.to_cols_array(), 1e-5, &case);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn arrows_wobble_the_same() {
    const ARROW: usize = 0x140fa20c0;
    /// `Projectile::WobbleControl::Update`, and the fields of what it works on.
    const WOBBLE: usize = 0x140fc8c20;
    const PROJECTILE: usize = 0x30;
    const ELAPSED: usize = 0x34;
    const FRAME_TIME: usize = 0x145b5b6d0;

    let mut game = game();
    stage::prepare(&mut game);
    let mut random = Random::new(24);
    let (theirs, _) = pair(&game, ARROW, Record::ARROW, [0.0; 2]);
    // So that nothing thinks that it was the last one to use it.
    const USERS: usize = 0x28;
    put(theirs, USERS, get::<u32>(theirs, USERS) + 100);
    let number = stage::handle(&game, theirs);
    let (rules, mut still) = (Wobble::default(), 0);
    for shot in 0..300 {
        let before = turned(&mut random);
        let power = [1.0, random.between(0.0, 1.0)][random.below(2) as usize];
        let seconds = random.between(0.005, 0.05);
        // SAFETY: a number of the game.
        unsafe { *game.global(FRAME_TIME) = seconds };
        stage::set(&game, Vec::new(), Vec::new(), false);
        stage::STAGE.with_borrow_mut(|stage| stage.with_model = theirs);
        put(theirs, at::POWER, power);
        let control = stage::zeros(0x40);
        put(control, 0, rows(&before));
        put(control, PROJECTILE, number);
        let mut elapsed = 0.0;
        for frame in 0..300 {
            // SAFETY: the signature of the function.
            let wobbles = unsafe { game.function::<unsafe extern "win64" fn(usize) -> bool>(WOBBLE)(control) };
            elapsed += seconds;
            assert_eq!(elapsed, get::<f32>(control, ELAPSED));
            let case = format!("shot {shot}, frame {frame}, {power}, {seconds}");
            let ours = rules.turn(elapsed, power, &before);
            assert_eq!(ours.is_some(), wobbles, "{case}");
            let Some(ours) = ours else {
                still += 1;
                break;
            };
            let theirs = rotation_of(get(stage::model_node(), LOCAL));
            // The original turns it with a fast sine.
            assert_near("rotation", &ours.to_cols_array(), &theirs.to_cols_array(), 1e-5, &case);
        }
    }
    assert!(still > 200, "only {still} came to rest");
}

#[test]
#[ignore = "needs the game's executable"]
fn cameras_turn_the_same_models() {
    /// The constructors of both kinds, and `ShouldUseDesiredTarget` of each.
    const KINDS: [(u32, usize, usize); 2] =
        [(Record::BEAM, 0x140fa4350, 0x140fa5700), (Record::FLAMES, 0x140fb6e90, 0x140fb80e0)];
    const VATS: usize = 0x1458e2a30;
    const MODE: usize = 0x40;
    const FOLLOWED: [usize; 2] = [0x58, 0x60];
    const SHOOTER: usize = 0x1a8;
    const HAS_OWN_ORIGIN: u64 = 1 << 29;

    let mut game = game();
    stage::prepare(&mut game);
    let people = [(); 2].map(|()| stage::reference(&game, true));
    let around = Around::new(&game, &[true, true], people.to_vec());
    stage::set(&game, Vec::new(), people.to_vec(), false);
    stage::meet(&game, &[], people[1]);
    for (motion, construct, asks) in KINDS {
        let (theirs, mut ours) = pair(&game, construct, motion, [0.0; 2]);
        for case in 0..64_u32 {
            let [has_origin, has_target, is_slow, is_first, is_second, is_players] =
                std::array::from_fn(|bit| case >> bit & 1 == 1);
            let vats: usize = get(VATS, 0);
            put(vats, MODE, u32::from(is_slow));
            for (offset, is_followed) in FOLLOWED.into_iter().zip([is_first, is_second]) {
                put(vats, offset, if is_followed { theirs } else { 0 });
            }
            put(theirs, SHOOTER, stage::handle(&game, people[usize::from(is_players)]));
            put(theirs, at::TARGET, if has_target { stage::handle(&game, people[0]) } else { 0 });
            put(theirs, at::FLAGS, if has_origin { HAS_OWN_ORIGIN } else { 0 });
            ours.state.set(State::HAS_OWN_ORIGIN, has_origin);
            ours.target = has_target.then(|| around.target(0));
            // SAFETY: the signature of the function.
            let theirs = unsafe { game.function::<unsafe extern "win64" fn(usize) -> bool>(asks)(theirs) };
            let is_followed = is_slow && (is_first || is_second);
            assert_eq!(ours.points_at_target(is_followed, is_players), theirs, "{motion:x}, {case:b}");
        }
    }
}

thread_local!(static WALL: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });

/// Stands in for `TESObjectREFR::Load3D`: the model has a root with one part.
extern "win64" fn load_wall() -> usize {
    WALL.get()
}

#[test]
#[ignore = "needs the game's executable"]
fn walls_have_the_same_pieces() {
    const BARRIER: usize = 0x140fa2e60;
    /// `BarrierProjectile::Load3D`.
    const LOAD: usize = 0x140fa3000;
    const LOAD_ANY: usize = 0x140403470;
    const MAKE_NODE: usize = 0x141b98920;
    /// Where a node has its parts and how many, and the place of `AttachChild` among its functions.
    const PARTS: usize = 0x128;
    const COUNT: usize = 0x132;
    const ATTACH: usize = 0x1d0;
    const WIDTH: usize = 0x270;

    let mut game = game();
    let mut random = Random::new(25);
    let (theirs, _) = pair(&game, BARRIER, Record::BARRIER, [0.0; 2]);
    // SAFETY: the stand-in looks at none of its arguments, and nothing else calls it while this test has the game.
    unsafe {
        game.with_replaced(LOAD_ANY, load_wall as *const c_void, |game| {
            for _ in 0..100 {
                let make = || {
                    let node = stage::zeros(0x180);
                    game.function::<unsafe extern "win64" fn(usize, u32) -> usize>(MAKE_NODE)(node, 0);
                    put(node, 0x8, 100_u32);
                    node
                };
                let (root, part) = (make(), make());
                let attach: unsafe extern "win64" fn(usize, usize, bool) = game.function(get(get(root, 0), ATTACH));
                attach(root, part, true);
                WALL.set(root);
                let width = [0.0, 25.0, 50.0, random.between(0.0, 600.0)][random.below(4) as usize];
                put(theirs, WIDTH, width);
                game.function::<unsafe extern "win64" fn(usize, bool) -> usize>(LOAD)(theirs, false);
                let count = usize::from(get::<u16>(root, COUNT));
                let parts: usize = get(root, PARTS);
                let pieces: Vec<f32> =
                    (0..count).map(|index| get(get::<usize>(parts, index * 8), LOCAL + PLACE)).collect();
                assert_eq!(Barriers::default().pieces(width).collect::<Vec<_>>(), pieces, "{width} wide");
            }
        });
    }
}

thread_local!(static LIMB: std::cell::Cell<[usize; 2]> = const { std::cell::Cell::new([0; 2]) });

/// Stands in for the list of limbs that somebody has lost.
extern "win64" fn lost_limbs() -> usize {
    LIMB.get()[0]
}

extern "win64" fn node_of_limb() -> usize {
    LIMB.get()[1]
}

extern "win64" fn yes() -> bool {
    true
}

#[test]
#[ignore = "needs the game's executable"]
fn limbs_are_pinned_the_same() {
    const MISSILE: usize = 0x140fc3220;
    /// `MissileProjectile::ProcessImpale`.
    const PIN: usize = 0x140fc5160;
    const PINNED: usize = 0x270;
    const PINNED_AT: usize = 0x2a0;
    const STRUCK: usize = 0x20;
    const LIMB_OF_IMPACT: usize = 0x38;
    const PROCESS: usize = 0x300;
    const PEOPLE: usize = 0x1458cee98;
    const ANSWERED: [(usize, *const c_void); 14] = [
        (0x1400971c0, lost_limbs as *const c_void), // ExtraDataList::GetDismembermentExtra
        (0x1404099d0, yes as *const c_void),        // TESObjectREFR::GetDismembered
        (0x140e78500, node_of_limb as *const c_void), // AIProcess::GetDamageNode
        (0x140409990, nothing as *const c_void),    // TESObjectREFR::SetLimbRemoved
        (0x140e784b0, nothing as *const c_void),    // AIProcess::StoreDismemberedLimbNode
        (0x140f0db00, nothing as *const c_void),    // ProcessLists::RemoveParticleTempEffectsFor3D
        (0x141ba3be0, nothing as *const c_void),    // NiAVObject::Update
        (0x141d70a50, nothing as *const c_void),    // bhkWorld::AddObjects
        (0x140d589f0, nothing as *const c_void),    // TaskQueueInterface::QueueNodeAttach
        (0x141b97810, nothing as *const c_void),    // NiObjectNET::SetName
        (0x141d70df0, nothing as *const c_void),    // bhkWorld::SetCollisionGroup
        (0x141d70f30, nothing as *const c_void),    // bhkWorld::UpdatePosition
        (0x141d70e90, nothing as *const c_void),    // bhkWorld::SetMotion
        (0x141c93980, nothing as *const c_void),    // BSUtilities::GetObjectByName
    ];

    let mut game = game();
    stage::prepare(&mut game);
    for (address, function) in ANSWERED {
        // SAFETY: none of them looks at an argument.
        unsafe { game.replace(address, function) };
    }
    let mut random = Random::new(26);
    let somebody = stage::reference(&game, true);
    put(somebody, PROCESS, stage::zeros(0x40));
    // SAFETY: a pointer of the game to a list that only stand-ins look at.
    unsafe { *game.global(PEOPLE) = stage::zeros(0x100) };
    let (projectile, _) = pair(&game, MISSILE, Record::MISSILE, [0.0; 2]);
    let model = is_node(stage::node(0));
    for number in 0..5_000 {
        let [arrow, limb] = [(); 2].map(|()| turned(&mut random));
        let thickness = random.between(0.0, 30.0);
        stage::set(&game, Vec::new(), vec![somebody], true);
        let node = stage::node(0);
        put(node, WORLD, rows(&limb));
        put(model, WORLD, rows(&arrow));
        MODEL.set(model);

        // The limb, in a list of one.
        let (lost, list) = (stage::zeros(0x30), stage::zeros(0x40));
        put(lost, 0x20, thickness);
        put(lost, 0x24, 1_u8);
        let entry = stage::zeros(0x10);
        put(entry, 0, lost);
        put(list, 0x20, entry);
        put(list, 0x30, 1_u32);
        LIMB.set([list, node]);

        let impact = stage::zeros(0x60);
        put(impact, STRUCK, stage::handle(&game, somebody));
        put(impact, LIMB_OF_IMPACT, 1_u32);
        put(projectile, at::IMPACTS, impact);
        put(projectile, at::IMPACT_COUNT, 1_u32);
        put(projectile, at::CELL, stage::cell());
        // SAFETY: the stand-in looks at none of its arguments, and nothing else calls it while this test has the game.
        unsafe {
            game.with_replaced(0x140405e50, model_of_arrow as *const c_void, |game| call(game, PIN, projectile));
        }

        let ours = Pins::default().pin(&arrow, &limb, thickness);
        let case = format!("{number}: {arrow:?}, {limb:?}, {thickness}");
        let theirs = rotation_of(get(projectile, PINNED));
        assert_near("rotation", &ours.rotation.to_cols_array(), &theirs.to_cols_array(), 1e-6, &case);
        let offset: [f32; 3] = get(projectile, PINNED_AT);
        assert_near("offset", &ours.offset.to_array(), &offset, 1e-6, &case);
        assert_eq!(offset, get::<[f32; 3]>(node, LOCAL + PLACE), "{case}");
    }
}

thread_local!(static MODEL: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });

extern "win64" fn model_of_arrow() -> usize {
    MODEL.get()
}

/// Lets a node say that it is one: it has functions of its own, of which the fifth gives itself.
fn is_node(node: usize) -> usize {
    const FUNCTIONS: usize = 0x200;
    const IS_NODE: usize = 0x20;
    let functions = stage::zeros(FUNCTIONS * 8);
    (0..FUNCTIONS).for_each(|index| put(functions, index * 8, nothing as *const c_void));
    put(functions, IS_NODE, same as *const c_void);
    put(node, 0, functions);
    node
}

extern "win64" fn same(node: usize) -> usize {
    node
}
