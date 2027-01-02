//! Belts, motors and the way back for whole things: the game loads meshes of the owner, and gets a made-up reference for
//! each. What scripts call then has to do the same with its bodies as ours.

use std::{cell::RefCell, ffi::c_void};

use f4_core::{maths::Transform, name::Name, random::Random};
use f4_formats::{
    archive::Archive,
    nif::{Block, Nif},
};
use f4_oracle::{
    data,
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_physics::{
    Change, Layers, METER, Motion, Physics, Velocity,
    engine::{Start, rules},
};
use f4_scene::collision;
use f4_world::{
    body::{Bodies, Leader},
    physics::{Belt, CellPhysics, Motor},
};
use glam::{Mat3, Vec3, Vec4};

use crate::{
    both::{any_turn, any_vector, number},
    scene::{
        havok::{self, Number, vector},
        original::{Stage, Thing},
    },
};

thread_local! {
    /// The `ExtraInitActions` of the thing that the game is asked about.
    static ACTIONS: RefCell<usize> = const { RefCell::new(0) };
}

/// Stands for `ExtraInitActions::GetOrCreate` and for `BaseExtraList::GetExtraData`.
extern "win64" fn actions() -> usize {
    ACTIONS.with_borrow(|actions| *actions)
}

/// Stands for the virtual `TESObjectREFR::Get3D`, which finds its model where the test put it.
unsafe extern "win64" fn model(thing: *const Memory) -> usize {
    // SAFETY: only things of this test have this function.
    unsafe { (*thing).get(MODEL) }
}

const MODEL: usize = 0x800;

fn replace(game: &mut Game) {
    for (address, function) in [
        (0x1_4004_4d90, actions as *const c_void),
        (0x1_4008_0680, actions as *const c_void),
        // The locks of extra data.
        (0x1_41b1_0930, nothing as *const c_void),
        (0x1_41b1_0bf0, nothing as *const c_void),
    ] {
        // SAFETY: what they stand for takes more arguments, and gives back an address or nothing.
        unsafe { game.replace(address, function) };
    }
}

/// A thing in a world of the game and in one of ours.
struct Pair<'a> {
    stage: Stage<'a>,
    physics: CellPhysics,
    ours: Bodies,
    theirs: Thing<'a>,
    /// The `TESObjectREFR`.
    reference: &'static mut Memory,
    /// The `ExtraInitActions`.
    actions: &'static Memory,
}

impl<'a> Pair<'a> {
    fn new(game: &'a Game, file: &[u8], place: &Transform) -> Self {
        /// What the game looks at in a reference.
        const LOADED: usize = 0xf0;
        const EXTRA: usize = 0x100;
        const FLAGS: usize = 0x20;
        const IS_ATTACHED: u8 = 1;
        const GET_3D: usize = 0x460;

        let mut stage = Stage::new(game);
        let mut physics = CellPhysics::of_room(Layers { collides: [u64::MAX; 64], triggers: 0 }, Vec3::ZERO);
        let mut ours = Bodies::new(&collision::blueprint(&Nif::read(file).unwrap()).unwrap(), 1.0);
        ours.set_place(0, *place);
        let theirs = Thing::load(game, file);
        theirs.root.place(place);
        theirs.root.update(None);
        stage.add(theirs.root);
        stage.set_times(0.0, 0.0);
        stage.with_object(0x1_41d8_1150, theirs.root);
        ours.enter(&mut physics.engine, Start::Resting, Leader::Place, 1);
        for (_, tie) in theirs.ties() {
            stage.physics.wake(tie.body().unwrap());
        }
        for body in ours.bodies_below(&physics.engine, 0) {
            physics.engine.change(body, Change::Wake);
        }
        physics.engine.prepare();
        stage.physics.prepare();

        let [reference, functions, loaded, extra, actions] = [(); 5].map(|()| Box::leak(Memory::new()));
        functions.set(GET_3D, model as *const c_void);
        loaded.set(FLAGS, IS_ATTACHED);
        reference.set(0, functions.address());
        reference.set(LOADED, loaded.address());
        reference.set(EXTRA, extra.address());
        reference.set(MODEL, theirs.root.address());
        ACTIONS.set(actions.address());
        Self { stage, physics, ours, theirs, reference, actions }
    }

    /// Calls a function of the game that takes the reference and a `bool`.
    fn switch(&mut self, address: usize, is_on: bool) -> bool {
        // SAFETY: the callers name functions with this signature.
        unsafe {
            let call: unsafe extern "win64" fn(*mut Memory, bool) -> bool = self.stage.physics.game.function(address);
            call(self.reference, is_on)
        }
    }
}

/// A `BSFixedString`, which stays as long as the process.
fn fixed(game: &Game, text: &str) -> usize {
    let text = std::ffi::CString::new(text).unwrap();
    let mut string = 0;
    // SAFETY: the signature of its constructor.
    unsafe {
        let create: unsafe extern "win64" fn(*mut usize, *const i8) = game.function(0x1_41b4_1d40);
        create(&raw mut string, text.as_ptr());
    }
    string
}

/// The meshes of the base game whose path and blocks fit.
fn meshes(every: usize, path: impl Fn(&str) -> bool, fits: impl Fn(&Nif) -> bool) -> Vec<Vec<u8>> {
    let archive = Archive::open(data::folder().join("Fallout4 - Meshes.ba2")).unwrap();
    let wanted = |path_of: String| path_of.ends_with(".nif") && path(&path_of);
    let entries = archive.entries().iter().filter(|entry| wanted(data::path_of(entry).to_ascii_lowercase()));
    let files = entries.step_by(every).map(|entry| archive.read(entry).unwrap());
    files.filter(|file| Nif::read(file).is_ok_and(|mesh| fits(&mesh))).collect()
}

fn has_node(mesh: &Nif, name: &str) -> bool {
    mesh.blocks.iter().filter_map(Block::node).any(|node| node.placed.object.name.eq_ignore_ascii_case(name))
}

fn any_place(random: &mut Random) -> Transform {
    let rotation = Mat3::from_quat(any_turn(random));
    Transform { rotation, translation: any_vector(random) * 10.0 * METER, scale: 1.0 }
}

/// The belt of a body of the game as a velocity, if it has one and uses it.
fn their_belt(stage: &Stage, body: Number) -> Option<Vec3> {
    const LIBRARY: usize = 0x5c8;
    const ITEMS: usize = 0x28;
    const SPACE: usize = 0x10;
    const VELOCITY: usize = 0x30;
    /// The flag of bodies that says that somebody has to look at their belts.
    const HAS_BELT: u32 = 0x200_0000;
    let body = stage.physics.body(body);
    // SAFETY: the library of materials has its list here, and a belt is a `hknpLinearSurfaceVelocity`.
    unsafe {
        let materials = havok::list::<havok::Material>(stage.physics.memory.get(LIBRARY), ITEMS);
        let belt = materials[usize::from(body.material)].belt.cast::<u8>();
        assert_eq!(!belt.is_null(), body.flags & HAS_BELT != 0);
        (!belt.is_null()).then(|| {
            assert_eq!(belt.add(SPACE).read(), 0, "it does not turn with its body");
            belt.add(VELOCITY).cast::<Vec4>().read().truncate()
        })
    }
}

fn compare_belts(pair: &Pair, what: &str) -> usize {
    let mut running = 0;
    for (index, tie) in pair.theirs.ties() {
        let theirs = their_belt(&pair.stage, tie.body().unwrap());
        let name = pair.theirs.objects[index].name();
        let engine = &pair.physics.engine;
        let all = pair.ours.bodies_below(engine, 0);
        let body = *all.iter().find(|body| number(**body) == tie.body().unwrap()).unwrap();
        let ours = engine.rules(body, 0).belt.map(|belt| match belt {
            rules::Belt::Straight { velocity } => velocity,
            other => panic!("{other:?}"),
        });
        assert_eq!(ours.is_some(), theirs.is_some(), "{name} {what}");
        let [own, other] = [ours, theirs].map(Option::unwrap_or_default);
        assert!(own.abs_diff_eq(other, 1e-5), "{name} {what}: {own} and {other}");
        running += usize::from(ours.is_some());
    }
    running
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn belts_run_as_scripts_want_them_to() {
    const ADD_OWN: usize = 0x1_4005_6df0;
    const ADD: usize = 0x1_4005_6ef0;
    const SET_VELOCITY: usize = 0x1_4005_7230;
    const SET_ON: usize = 0x1_4005_72f0;
    const IS_ON: usize = 0x1_4005_7380;
    const SET_REVERSE: usize = 0x1_4005_7400;
    let mut game = game();
    replace(&mut game);
    let files = meshes(1, |path| path.contains("conveyor"), |mesh| has_node(mesh, "ConveyorBeltsNode"));
    println!("{} meshes with belts", files.len());
    let mut random = Random::new(3);
    let mut running = 0;
    for file in &files {
        for round in 0..3 {
            let mut pair = Pair::new(&game, file, &any_place(&mut random));
            // SAFETY: the signature of `Add` for a thing with its model.
            unsafe {
                let add: unsafe extern "win64" fn(*mut Memory, usize) -> i32 = game.function(ADD_OWN);
                add(pair.reference, pair.theirs.root.address());
            }
            let mut belt = Belt::of_mesh(&pair.ours).unwrap();
            pair.physics.run_belt(&pair.ours, &belt);
            running += compare_belts(&pair, "as the mesh has it");
            for _ in 0..12 {
                let velocity = vector(any_vector(&mut random) * 3.0);
                match random.below(4) {
                    0 => {
                        belt.is_on = random.below(2) == 0;
                        assert!(pair.switch(SET_ON, belt.is_on));
                    }
                    1 => {
                        belt.is_reversed = random.below(2) == 0;
                        assert!(pair.switch(SET_REVERSE, belt.is_reversed));
                    }
                    2 => {
                        belt.velocity = velocity.vector();
                        // SAFETY: the signature of `SetLinVelLocalSpace`.
                        unsafe {
                            type Set = unsafe extern "win64" fn(*mut Memory, *const havok::Columns<1>) -> bool;
                            assert!(game.function::<Set>(SET_VELOCITY)(pair.reference, &raw const velocity));
                        }
                    }
                    _ => {
                        // A thing that has a belt keeps its object, whatever the script says now.
                        let target = fixed(&game, "Somewhere else");
                        (belt.is_on, belt.is_reversed) = (random.below(2) == 0, random.below(2) == 0);
                        belt.velocity = velocity.vector();
                        // SAFETY: the signature of `Add` for a thing and all that a script says.
                        unsafe {
                            type Add = unsafe extern "win64" fn(
                                *mut Memory,
                                *const usize,
                                *const havok::Columns<1>,
                                bool,
                                bool,
                            ) -> i32;
                            let add = game.function::<Add>(ADD);
                            let velocity = &raw const velocity;
                            add(pair.reference, &raw const target, velocity, belt.is_on, belt.is_reversed);
                        }
                    }
                }
                pair.physics.run_belt(&pair.ours, &belt);
                running += compare_belts(&pair, &format!("{belt:?} in {round}"));
                // SAFETY: the signature of `IsOn`.
                let is_on =
                    unsafe { game.function::<unsafe extern "win64" fn(*mut Memory) -> bool>(IS_ON)(pair.reference) };
                assert_eq!(is_on, belt.is_on);
            }
        }
    }
    println!("{running} times a belt ran");
    assert!(running > 20);
}

/// Motors turn bodies as in the game, whether these rest or not.
#[test]
#[ignore = "needs the game's executable and its archives"]
fn motors_turn_things_as_in_the_game() {
    const ADD: usize = 0x1_4005_99c0;
    const SET_ON: usize = 0x1_4005_9d50;
    const IS_ON: usize = 0x1_4005_9df0;
    const APPLY: usize = 0x1_4005_b300;
    const FIRST: usize = 0x18;
    const ACTION: usize = 0x10;
    let mut game = game();
    replace(&mut game);
    let files = meshes(
        53,
        |_| true,
        |mesh| {
            let Ok(blueprint) = collision::blueprint(mesh) else { return false };
            let mut bodies = blueprint.systems.iter().flat_map(|system| &system.bodies);
            let is_plain = |block: &Block| block.node().is_none() || matches!(block, Block::NiNode(_));
            bodies.any(|body| body.motion == Motion::Dynamic) && mesh.blocks.iter().all(is_plain)
        },
    );
    let mut random = Random::new(4);
    let (mut farthest, mut turned, mut rested) = (0.0_f32, 0, 0);
    for file in files.iter().take(40) {
        let mut pair = Pair::new(&game, file, &any_place(&mut random));
        let ties = pair.theirs.ties();
        let (index, tie) = ties[random.below(ties.len() as u32) as usize];
        let (name, body) = (pair.theirs.objects[index].name(), tie.body().unwrap());
        let (speed, strength) = (any_vector(&mut random) * 4.0, random.signed_unit() * 3.0);
        let mut motor = Motor { target: Name::new(&name), speed, strength, is_on: true };
        let target = fixed(&game, &name);
        let force = havok::Columns([speed.extend(strength)]);
        // SAFETY: the signature of `Add`.
        unsafe {
            type Add = unsafe extern "win64" fn(*mut Memory, *const usize, *const havok::Columns<1>, bool) -> i32;
            game.function::<Add>(ADD)(pair.reference, &raw const target, &raw const force, true);
        }
        let Some(key) = pair.ours.find(motor.target).and_then(|part| pair.ours.body(&pair.physics.engine, part)) else {
            continue;
        };
        if number(key) != body {
            // Another object has the same name, and the game finds that one.
            continue;
        }
        for step in 0..30 {
            if step % 10 == 9 {
                motor.is_on ^= true;
                assert!(pair.switch(SET_ON, motor.is_on));
                // SAFETY: the signature of `IsOn`.
                let is_on =
                    unsafe { game.function::<unsafe extern "win64" fn(*mut Memory) -> bool>(IS_ON)(pair.reference) };
                assert_eq!(is_on, motor.is_on);
            }
            if step % 7 == 6 {
                let spin = any_vector(&mut random) * 5.0;
                let velocity = Velocity { linear: Vec3::ZERO, angular: spin };
                pair.physics.engine.change(key, Change::Velocity(velocity));
                pair.stage.physics.set_speed(body, Vec3::ZERO, spin);
            }
            // SAFETY: the list of actions begins with the one that was made, which has its `hknpAction`.
            unsafe {
                let action = *((pair.actions.get::<usize>(FIRST) + ACTION) as *const usize);
                if action == 0 {
                    break;
                }
                type Apply = unsafe extern "win64" fn(usize, usize, f32) -> i32;
                game.function::<Apply>(APPLY)(action, pair.stage.physics.memory.address(), 1.0 / 60.0);
            }
            motor.turn(&mut pair.physics.engine, key, 1.0 / 60.0);
            let Some(own) = pair.physics.engine.body(key).filter(|state| state.motion == Motion::Dynamic) else {
                break;
            };
            rested += usize::from(!own.is_awake);
            let [_, theirs] = pair.stage.physics.speed(body);
            turned += 1;
            let apart = own.velocity.angular.distance(theirs) / theirs.length().max(1.0);
            assert!(apart < 0.01, "{name} in step {step}: {} and {theirs}, {motor:?}", own.velocity.angular);
            farthest = farthest.max(apart);
        }
    }
    println!("{turned} turns, {rested} of what rests: at most {farthest} apart");
    assert!(turned > 300);
}
