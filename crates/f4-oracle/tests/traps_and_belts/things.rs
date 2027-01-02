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
    Bounds, Change, Engine, Filter, Layers, METER, Motion, Physics, Shape, Velocity,
    engine::{Space, Start, rules},
};
use f4_scene::collision;
use f4_world::{
    body::{Bodies, Leader},
    physics::{Belt, CellPhysics, Motor, edge::Edge},
};
use glam::{Mat3, Vec3, Vec4};
use slotmap::SlotMap;

use crate::{
    both::{any_turn, any_vector, number},
    edge::{self, ANSWERS, Answers, Ours, Theirs, ask},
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
    /// Where all bodies are and how fast they are, in ours and in the world of the game.
    fn places(&self) -> Vec<[[Vec3; 2]; 2]> {
        let engine = &self.physics.engine;
        let all = self.ours.bodies_below(engine, 0);
        let places = all.into_iter().map(|key| {
            let (own, other) = (engine.body(key).unwrap(), self.stage.physics.body(number(key)));
            let velocity = self.stage.physics.motion(other.motion).velocity.vector();
            let velocities =
                if own.motion == Motion::Fixed { [Vec3::ZERO; 2] } else { [own.velocity.linear / METER, velocity] };
            let place = other.place.transform().translation * METER;
            [[own.pose.position, velocities[0]], [place, velocities[1]]]
        });
        places.collect()
    }

    fn new(game: &'a Game, file: &[u8], place: &Transform, is_awake: bool) -> Self {
        /// What the game looks at in a reference.
        const LOADED: usize = 0xf0;
        const EXTRA: usize = 0x100;
        const FLAGS: usize = 0x20;
        const IS_ATTACHED: u8 = 1;
        const GET_3D: usize = 0x460;

        let mut stage = Stage::new(game);
        let layers = || Layers { collides: [u64::MAX; 64], triggers: 0 };
        let mut physics = CellPhysics::of_room(layers(), Vec3::ZERO);
        // As large as the world that the game has here, so that its cells are as long.
        physics.engine = Engine::new(layers(), Space { size: 2000.0 * METER, ..Space::EXTERIOR });
        let mut ours = Bodies::new(&collision::blueprint(&Nif::read(file).unwrap()).unwrap(), 1.0);
        ours.set_place(0, *place);
        let theirs = Thing::load(game, file);
        theirs.root.place(place);
        theirs.root.update(None);
        stage.add_and_go_along(theirs.root);
        // The game takes the next number.
        let group = theirs.ties()[0].1.body().map(|body| stage.physics.body(body).filter >> 16).unwrap();
        ours.enter(&mut physics.engine, Start::Resting, Leader::FirstBody, group as u16);
        for (_, tie) in theirs.ties().into_iter().filter(|_| is_awake) {
            stage.physics.wake(tie.body().unwrap());
        }
        for body in ours.bodies_below(&physics.engine, 0).into_iter().filter(|_| is_awake) {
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

/// The meshes of an archive whose path and blocks fit.
fn meshes(archive: &str, every: usize, path: impl Fn(&str) -> bool, fits: impl Fn(&Nif) -> bool) -> Vec<Vec<u8>> {
    let archive = Archive::open(data::folder().join(archive)).unwrap();
    let wanted = |path_of: String| path_of.ends_with(".nif") && path(&path_of);
    let entries = archive.entries().iter().filter(|entry| wanted(data::path_of(entry).to_ascii_lowercase()));
    let files = entries.step_by(every).map(|entry| archive.read(entry).unwrap());
    files.filter(|file| Nif::read(file).is_ok_and(|mesh| fits(&mesh))).collect()
}

/// Every so many meshes of the base game with something that can be moved.
fn movable(every: usize) -> Vec<Vec<u8>> {
    meshes(
        "Fallout4 - Meshes.ba2",
        every,
        |_| true,
        |mesh| {
            let Ok(blueprint) = collision::blueprint(mesh) else { return false };
            let bodies = || blueprint.systems.iter().flat_map(|system| &system.bodies);
            // The game weighs flat shapes in another way, which the tests of solids list.
            let is_flat =
                |body: &f4_physics::Body| body.shape_mass.is_none() && matches!(*body.shape, Shape::Convex { .. });
            // Nodes of other kinds are not loaded, and so what is below them would be missing.
            let is_plain = |block: &Block| block.node().is_none() || matches!(block, Block::NiNode(_));
            let can_move = bodies().any(|body| body.motion == Motion::Dynamic) && !bodies().any(is_flat);
            can_move && mesh.blocks.iter().all(is_plain)
        },
    )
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
    let files = meshes(
        "DLCworkshop02 - Main.ba2",
        1,
        |path| path.contains("conveyor"),
        |mesh| has_node(mesh, "ConveyorBeltsNode"),
    );
    println!("{} meshes with belts", files.len());
    let mut random = Random::new(3);
    let mut running = 0;
    for file in &files {
        for round in 0..3 {
            let mut pair = Pair::new(&game, file, &any_place(&mut random), true);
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
    let files = movable(53);
    let mut random = Random::new(4);
    let (mut farthest, mut turned, mut rested) = (0.0_f32, 0, 0);
    for (round, file) in files.iter().take(40).enumerate() {
        let mut pair = Pair::new(&game, file, &any_place(&mut random), round % 2 == 0);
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
            rested += usize::from(pair.physics.engine.body(key).is_some_and(|state| !state.is_awake));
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
            let [_, theirs] = pair.stage.physics.speed(body);
            turned += 1;
            let apart = own.velocity.angular.distance(theirs) / theirs.length().max(1.0);
            // A step would begin now, in which what was marked wakes.
            pair.physics.engine.prepare();
            pair.stage.physics.prepare();
            assert!(apart < 0.01, "{name} in step {step}: {} and {theirs}, {motor:?}", own.velocity.angular);
            farthest = farthest.max(apart);
        }
    }
    println!("{turned} turns, {rested} of what rests: at most {farthest} apart");
    assert!(turned > 300 && rested > 5);
}

/// What hangs together comes back together, limbs of people and things on ropes among them, and somebody who walks is put
/// somewhere else.
#[test]
#[ignore = "needs the game's executable and its archives"]
fn whole_things_come_back_as_in_the_game() {
    /// How long a cell of the space is, in units of the game: what the last bit of a number can decide about.
    const LENGTH: f32 = 2000.0 * METER / 32_767.0 + 0.1;
    const BRING_BACK: usize = 0x1_4063_7bd0;
    const INSIDE: usize = 0x10;
    const CELL: usize = 0x30;
    const WORLD: usize = 0x38;
    let mut game = game();
    replace(&mut game);
    edge::replace(&mut game);
    let files = movable(11);
    let mut random = Random::new(5);
    let (mut moved, mut stayed, mut walked, mut freed) = ([0; 2], 0, 0, 0);
    for (round, file) in files.iter().enumerate() {
        let place = Transform { translation: any_vector(&mut random) * 40.0 * METER, ..any_place(&mut random) };
        let mut pair = Pair::new(&game, file, &place, round % 3 != 0);
        let cell = Box::leak(Memory::new());
        cell.set(edge::STATE, edge::LOADED);
        ANSWERS.set(Answers { world: pair.stage.physics.memory.address(), cell: cell.address(), ..Answers::default() });
        let mut guide = Ours::default();
        let known = edge::any_known(&mut random);
        let walks = random.below(4) == 0;
        for (_, tie) in pair.theirs.ties() {
            let body = tie.body().unwrap();
            let all = pair.ours.bodies_below(&pair.physics.engine, 0);
            let key = *all.iter().find(|key| number(**key) == body).unwrap();
            if walks {
                let filter = Filter { layer: Layers::CHARACTER, ..pair.physics.engine.world().filter(key).unwrap() };
                pair.physics.engine.change(key, Change::Filter(filter));
                pair.stage.physics.set_filter(body, havok::bits(filter));
            }
            ask(|answers| answers.bodies.insert(body));
            if known.is_some() {
                guide.owners.insert(key, 0);
                ask(|answers| answers.owners.insert(body, 0));
            }
        }
        if let Some(known) = known {
            guide.things.push((SlotMap::with_key().insert(()), known));
            let reference = edge::reference(&known);
            ask(|answers| answers.things.push((known, reference)));
        }

        let loaded = Bounds { min: Vec3::splat(-5.0 * METER), max: Vec3::splat(5.0 * METER) };
        let inside = loaded.grown(METER);
        let bound = Theirs::new(&game).bound;
        bound.set(INSIDE, [inside.min / METER, inside.max / METER].map(|corner| corner.extend(0.0)));
        bound.set(CELL, cell.address());
        bound.set(WORLD, pair.stage.physics.memory.address());
        let before = pair.places();
        // SAFETY: the signature of `WarpBodiesNotOverlappingBound`, with the box of the object itself.
        unsafe {
            let call: unsafe extern "win64" fn(*mut Memory, usize) = game.function(BRING_BACK);
            call(bound, bound.address() + INSIDE);
        }
        Edge::default().build(&mut pair.physics, loaded, &mut guide);

        let (put, limbs) = ask(|answers| (answers.put.clone(), answers.freed));
        assert_eq!(guide.put.len(), put.len(), "{round}");
        for (own, other) in guide.put.iter().zip(&put) {
            assert!(own.abs_diff_eq(*other, 0.02), "{round}: {own} and {other}");
        }
        assert_eq!(guide.freed, limbs, "{round}");
        (walked, freed) = (walked + put.len(), freed + limbs);
        let after = pair.places();
        for ([_, ours], [_, theirs]) in before.iter().zip(&after) {
            stayed += usize::from(ours == theirs);
        }
        for [ours, theirs] in &after {
            assert!(ours[0].abs_diff_eq(theirs[0], LENGTH), "{round}: {ours:?} and {theirs:?}");
            assert!(ours[1].abs_diff_eq(theirs[1], 0.01), "{round}: {ours:?} and {theirs:?}");
        }
        moved[usize::from(after.len() > 1)] += usize::from(before != after);
    }
    println!(
        "{moved:?} things of one body and of several came back, {stayed} bodies stayed, {walked} walked, {freed} freed"
    );
    assert!(moved.iter().all(|&moved| moved > 10) && walked > 5 && freed > 0);
}

/// The game wants to hide the bodies of a whole thing with `bhkWorld::Enable`, but what that calls for each of them is empty.
#[test]
#[ignore = "needs the game's executable and its archives"]
fn nothing_is_hidden_or_shown_by_the_game() {
    const ENABLE: usize = 0x1_41d7_0fb0;
    let game = game();
    let mut random = Random::new(6);
    for file in movable(211).iter().take(20) {
        let pair = Pair::new(&game, file, &any_place(&mut random), true);
        let bodies: Vec<_> = pair.theirs.ties().iter().map(|(_, tie)| tie.body().unwrap()).collect();
        let states = || bodies.iter().map(|&body| format!("{:?}", pair.stage.physics.body(body))).collect::<Vec<_>>();
        let before = states();
        for is_on in [false, true] {
            // SAFETY: its signature.
            let has_bodies = unsafe {
                let enable: unsafe extern "win64" fn(usize, bool, bool, bool) -> bool = game.function(ENABLE);
                enable(pair.theirs.root.address(), is_on, true, true)
            };
            assert!(has_bodies && states() == before);
        }
    }
}
