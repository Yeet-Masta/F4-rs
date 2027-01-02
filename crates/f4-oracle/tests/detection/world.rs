//! Lines through the world, the parts of a body, and directions.

use std::{
    f32::consts::TAU,
    ffi::c_void,
    sync::{Mutex, PoisonError},
};

use f4_ai::detection::{
    BodyPart,
    cones::{self, Gaze},
    reach::{Distant, Reach},
    sight::{Attention, Body, FieldOfView, Light, Lines, Obstacle, PlayerBody, Viewer, is_seen_by_player},
};
use f4_oracle::{
    assert_same,
    game::{Game, game},
};
use glam::Vec3;
use proptest::{prelude::*, sample::select};

use super::stage::{Actor, DISABLED, Object, offset, replaced, set_player};

/// What the game's calls get from the world.
#[derive(Clone, Debug, Default)]
struct World {
    /// What each line meets, in order.
    met: Vec<Option<Obstacle>>,
    lines: Vec<[Vec3; 2]>,
    target: usize,
    parts: [Vec3; 4],
    eyes: Vec3,
    heading: f32,
    nodes: [Option<Vec3>; 3],
    eye_level: f32,
    height: f32,
    answers: [bool; 2],
    bounds: [f32; 2],
    limits: Option<[f32; 2]>,
    distances: [f32; 2],
}

static WORLD: Mutex<Option<World>> = Mutex::new(None);

fn world<R>(action: impl FnOnce(&mut World) -> R) -> R {
    action(WORLD.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

/// `TES::Pick`. The ray begins at 0x20 of its argument, in Havok's units.
unsafe extern "win64" fn pick(_world: usize, data: usize) -> usize {
    const UNITS: usize = 0x1_45ac_66f4;
    // SAFETY: the game's code calls this, so its variables are there, and the ray is a part of the argument.
    let (units, [from, way]) = unsafe { (*(UNITS as *const f32), *((data + 0x20) as *const [[f32; 4]; 2])) };
    let [from, way] = [from, way].map(|[x, y, z, _]| Vec3::new(x, y, z) / units);
    world(|world| {
        world.lines.push([from, from + way]);
        match world.met[world.lines.len() - 1] {
            None => 0,
            Some(Obstacle { is_target: true, .. }) => 0x10,
            Some(Obstacle { is_target: false, .. }) => 0x20,
        }
    })
}

extern "win64" fn owner_of_hit(hit: usize) -> usize {
    if hit == 0x10 { world(|world| world.target) } else { 0 }
}

/// What gets the place of a hit out of Havok's units.
unsafe extern "win64" fn place_of_hit(place: *mut [f32; 3], _hit: usize) {
    let met = world(|world| world.met[world.lines.len() - 1]).expect("a line that met something");
    // SAFETY: the caller gives the place for the result.
    unsafe { place.write(met.place.to_array()) };
}

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn itself(this: usize) -> usize {
    this
}

unsafe extern "win64" fn no_filter(_actor: usize, filter: *mut u32) -> *mut u32 {
    // SAFETY: the caller gives the place for the result.
    unsafe { filter.write(0) };
    filter
}

unsafe extern "win64" fn part(actor: usize, place: *mut [f32; 3], part: u32) -> *mut [f32; 3] {
    let result = world(|world| if actor == world.target { world.parts[part as usize - 1] } else { world.eyes });
    // SAFETY: the caller gives the place for the result.
    unsafe { place.write(result.to_array()) };
    place
}

extern "win64" fn heading() -> f32 {
    world(|world| world.heading)
}

extern "win64" fn height() -> f32 {
    world(|world| world.height)
}

extern "win64" fn eye_level() -> f32 {
    world(|world| world.eye_level)
}

extern "win64" fn first_answer() -> bool {
    world(|world| world.answers[0])
}

extern "win64" fn second_answer() -> bool {
    world(|world| world.answers[1])
}

/// What stands between the game's functions for lines and its physics.
const PHYSICS: [(usize, *const c_void); 5] = [
    // `TES::Pick`, `FindReferenceFor3D`, the change of units, and what gives the collision group of an actor.
    (0x1400fbe70, pick as *const c_void),
    (0x140408580, owner_of_hit as *const c_void),
    (0x140243ab0, place_of_hit as *const c_void),
    (0x140e72d50, nothing as *const c_void),
    (0x140d961b0, no_filter as *const c_void),
];

/// Sets what the game finds.
fn set_world(made_up: &World) {
    *WORLD.lock().unwrap_or_else(PoisonError::into_inner) = Some(made_up.clone());
}

/// Ours: the same answers, with the lines that were asked for.
struct Ours<'a> {
    world: &'a World,
    lines: Vec<[Vec3; 2]>,
}

impl Lines for Ours<'_> {
    fn first(&mut self, from: Vec3, to: Vec3) -> Option<Obstacle> {
        self.lines.push([from, to]);
        self.world.met[self.lines.len() - 1]
    }
}

/// Lines are the same but for what changing the units and back takes from them.
fn check_lines(ours: &[[Vec3; 2]], theirs: &[[Vec3; 2]]) -> Result<(), TestCaseError> {
    prop_assert_eq!(ours.len(), theirs.len());
    for (ours, theirs) in ours.iter().flatten().zip(theirs.iter().flatten()) {
        prop_assert!(ours.distance(*theirs) <= 0.01, "{} here, {} in the game", ours, theirs);
    }
    Ok(())
}

fn place() -> impl Strategy<Value = Vec3> {
    prop_oneof![4 => Just(300.0f32), 1 => Just(3000.0f32)]
        .prop_flat_map(|size| prop::array::uniform3(-size..size))
        .prop_map(Vec3::from_array)
}

fn obstacle() -> impl Strategy<Value = Option<Obstacle>> {
    prop::option::weighted(0.7, (prop::bool::weighted(0.3), place()))
        .prop_map(|met| met.map(|(is_target, place)| Obstacle { is_target, place }))
}

/// The angle of a cone, where nothing is that of the setting.
fn degrees() -> impl Strategy<Value = Option<f32>> {
    prop_oneof![Just(None), Just(Some(360.0f32)), (10.0f32..360.0).prop_map(Some)]
}

fn cell(is_loaded: bool) -> Object {
    const LOADED: u8 = 8;

    let mut cell = Object::new(0x50);
    cell.set(0x44, if is_loaded { LOADED } else { 5 });
    cell
}

/// The observer and the target of a line.
fn two(game: &Game, [position, target_position]: [Vec3; 2]) -> [Actor; 2] {
    let [mut observer, mut target] = [Actor::new(game, 1), Actor::new(game, 2)];
    for actor in [&mut observer, &mut target] {
        actor.functions[0x460 / 8] = itself as *const c_void;
        actor.functions[0x638 / 8] = heading as *const c_void;
        actor.functions[0x6e8 / 8] = eye_level as *const c_void;
        actor.functions[0x728 / 8] = heading as *const c_void;
        actor.functions[0x730 / 8] = eye_angles as *const c_void;
        actor.functions[0x898 / 8] = part as *const c_void;
    }
    observer.place(position);
    target.place(target_position);
    [observer, target]
}

fn number_of(part: Option<BodyPart>) -> u32 {
    part.map_or(0, |part| part as u32 + 1)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 5000, ..ProptestConfig::default() })]

    /// `Actor::CalculateLOS` for a target.
    #[test]
    #[ignore = "needs the game's executable"]
    fn visible_parts(
        met in prop::array::uniform3(obstacle()),
        parts in prop::array::uniform4(place()),
        [position, target_position, eyes] in [place(), place(), place()],
        aim in 0.0f32..6.25,
        degrees in degrees(),
        [is_target_player, is_viewer_player, fights_target, at_middle_range] in any::<[bool; 4]>(),
        is_loaded in prop::bool::weighted(0.9),
        seen_before in prop::option::of(select(vec![
            BodyPart::Eyes, BodyPart::Head, BodyPart::Torso, BodyPart::Feet,
        ])),
    ) {
        let mut game = game();
        let view: FieldOfView = game.settings(0);
        let [mut observer, target] = two(&game, [position, target_position]);
        let cell = cell(is_loaded);
        observer.actor.set(0xb8, cell.address());
        observer.actor.set(0x380, if fights_target { target.handle() } else { 0 });
        // What the observer knows of the target from before.
        let [mut knowledge, mut state] = [Object::new(0x58), Object::new(0x58)];
        state.set(0x50, number_of(seen_before) << 4);
        knowledge.set(0x28, state.address());
        let known = [0x102usize, knowledge.address()];
        observer.high.set(0x2e8, known.as_ptr());
        observer.high.set(0x2f8, 1u32);
        set_player(&game, match (is_target_player, is_viewer_player) {
            (true, _) => target.address(),
            (false, true) => observer.address(),
            (false, false) => 8,
        });
        let made_up = World {
            met: met.to_vec(),
            target: target.address(),
            parts,
            eyes,
            heading: aim,
            answers: [at_middle_range, false],
            ..World::default()
        };
        set_world(&made_up);
        // SAFETY: the signatures of `Actor::CalculateLOS`, of `Actor::IsMidRangedAttack` and of all in the list.
        let theirs = unsafe {
            let look: unsafe extern "win64" fn(usize, usize, f32) -> u32 = game.function(0x140daabe0);
            let mut functions = PHYSICS.to_vec();
            functions.push((0x140e00cb0, first_answer as *const c_void));
            replaced(&mut game, &functions, || {
                look(observer.address(), target.address(), degrees.map_or(-1.0, f32::to_radians))
            })
        };
        let lines = world(|world| std::mem::take(&mut world.lines));

        let viewer = Viewer { position, heading: aim, eyes, is_loaded };
        let is_about_player = is_target_player || is_viewer_player;
        let attention = Attention { is_about_player, fights_target, at_middle_range, seen_before };
        let mut ours = Ours { world: &made_up, lines: Vec::new() };
        let places = attention.parts().iter().map(|&part| (part, parts[part as usize]));
        let degrees = degrees.unwrap_or_else(|| view.degrees());
        prop_assert_eq!(number_of(viewer.visible_part(target_position, places, degrees, &mut ours)), theirs);
        check_lines(&ours.lines, &lines)?;
    }

    /// `Actor::CalculateLOS` for places, and for a thing at a place.
    #[test]
    #[ignore = "needs the game's executable"]
    fn visible_places(
        met in obstacle(),
        is_near in any::<bool>(),
        [position, point, eyes] in [place(), place(), place()],
        aim in 0.0f32..6.25,
        degrees in degrees(),
        is_loaded in prop::bool::weighted(0.9),
    ) {
        // Something that is met next to the point does not hide it.
        let met = met.map(|met| if is_near { Obstacle { place: point + met.place * 0.02, ..met } } else { met });
        let mut game = game();
        let view: FieldOfView = game.settings(0);
        let [mut observer, target] = two(&game, [position, point]);
        let cell = cell(is_loaded);
        observer.actor.set(0xb8, cell.address());
        let made_up = World {
            met: vec![met; 2],
            target: target.address(),
            eyes,
            heading: aim,
            ..World::default()
        };
        set_world(&made_up);
        // SAFETY: the signatures of both functions, and of all in the list.
        let theirs = unsafe {
            let sees: unsafe extern "win64" fn(usize, &[f32; 3], f32) -> bool = game.function(0x140dab110);
            let sees_target: unsafe extern "win64" fn(usize, usize, &[f32; 3], f32) -> bool =
                game.function(0x140daab90);
            let (observer, target) = (observer.address(), target.address());
            let (point, angle) = (point.to_array(), degrees.map_or(-1.0, f32::to_radians));
            replaced(&mut game, &PHYSICS, || {
                [sees(observer, &point, angle), sees_target(observer, target, &point, angle)]
            })
        };
        let lines = world(|world| std::mem::take(&mut world.lines));

        let viewer = Viewer { position, heading: aim, eyes, is_loaded };
        let degrees = degrees.unwrap_or_else(|| view.degrees());
        let mut ours = Ours { world: &made_up, lines: Vec::new() };
        let sees = viewer.sees_point(point, degrees, &mut ours);
        prop_assert_eq!([sees, viewer.sees_target(point, degrees, &mut ours)], theirs);
        check_lines(&ours.lines, &lines)?;
    }

    /// Whether a light shines on somebody.
    #[test]
    #[ignore = "needs the game's executable"]
    fn lights(
        met in obstacle(),
        [place_of_light, point] in [place(), place()],
        radius in prop_oneof![Just(0.0f32), 0.0f32..2000.0],
        is_directional: bool,
    ) {
        let mut game = game();
        let [_, target] = two(&game, [Vec3::ZERO, point]);
        let mut functions = Box::new([std::ptr::null::<c_void>(); 8]);
        functions[6] = first_answer as *const c_void;
        let mut shining = Object::new(0x140);
        shining.set(0xa0, place_of_light.to_array());
        shining.set(0x138, radius);
        let direction = (place_of_light + Vec3::Z * 0.1).normalize();
        shining.set(0x70, direction.to_array());
        let mut light = Object::new(0x100);
        light.set(0, functions.as_ptr());
        light.set(LIGHT, shining.address());
        let made_up = World {
            met: vec![met],
            target: target.address(),
            answers: [is_directional, false],
            ..World::default()
        };
        set_world(&made_up);
        // SAFETY: the signature of `DetectionManager::CheckLightVisibility`, and of all in the list.
        let theirs = unsafe {
            let reaches: unsafe extern "win64" fn(usize, usize, usize, &[f32; 3]) -> bool = game.function(0x140f60040);
            replaced(&mut game, &PHYSICS, || reaches(0, light.address(), target.address(), &point.to_array()))
        };
        let lines = world(|world| std::mem::take(&mut world.lines));

        let light = if is_directional {
            Light::Directional { direction }
        } else {
            Light::Point { position: place_of_light, radius }
        };
        let mut ours = Ours { world: &made_up, lines: Vec::new() };
        prop_assert_eq!(light.reaches(point, &mut ours), theirs);
        check_lines(&ours.lines, &lines)?;
    }

    /// `PlayerCharacter::HasLOSToTarget`.
    #[test]
    #[ignore = "needs the game's executable"]
    fn what_the_player_sees(
        met in prop::array::uniform3(obstacle()),
        [camera, position] in [place(), place()],
        bounds in [-50.0f32..0.0, 0.0f32..150.0],
        scale in 0.5f32..2.0,
        [is_on_screen, is_actor, knows] in any::<[bool; 3]>(),
    ) {
        const ACTOR: u8 = 0x41;
        const WORLD_ROOT: usize = 0x1_45aa_4358;

        let mut game = game();
        let [player, mut target] = two(&game, [camera, position]);
        target.functions[0x20 / 8] = itself as *const c_void;
        target.functions[0x498 / 8] = least_bound as *const c_void;
        target.functions[0x4a0 / 8] = greatest_bound as *const c_void;
        target.actor.set(0x1a, if is_actor { ACTOR } else { 1 });
        let [mut root, mut node] = [Object::new(0x150), Object::new(0x80)];
        node.set(0x60, camera.to_array());
        let children = [node.address()];
        root.set(0x128, children.as_ptr());
        root.set(0x132, 1u16);
        let made_up = World {
            met: met.to_vec(),
            target: target.address(),
            answers: [is_on_screen, knows],
            bounds,
            height: scale,
            ..World::default()
        };
        set_world(&made_up);
        let mut was_looked = false;
        // SAFETY: the signatures of the function, of `NodeInFrustum`, of `TESObjectREFR::GetScale`, of
        // `Actor::RequestLOS`, and of all in the list.
        let theirs = unsafe {
            *game.global::<usize>(WORLD_ROOT) = root.address();
            let sees: unsafe extern "win64" fn(usize, usize, &mut bool) -> bool = game.function(0x140ea55b0);
            let mut functions = PHYSICS.to_vec();
            functions.extend([
                (0x1401cf520, first_answer as *const c_void),
                (0x1403f8540, height as *const c_void),
                (0x140daa460, second_answer as *const c_void),
            ]);
            replaced(&mut game, &functions, || sees(player.address(), target.address(), &mut was_looked))
        };
        let lines = world(|world| std::mem::take(&mut world.lines));

        prop_assert_eq!(was_looked, is_on_screen);
        let mut ours = Ours { world: &made_up, lines: Vec::new() };
        let height = (bounds[1] - bounds[0]) * scale;
        let sees =
            is_seen_by_player(camera, is_on_screen, position, height, &mut ours, || is_actor && knows);
        prop_assert_eq!(sees, theirs);
        check_lines(&ours.lines, &lines)?;
    }

    /// `CalculateLOSLocation` of people and of the player.
    #[test]
    #[ignore = "needs the game's executable"]
    fn parts_of_a_body(
        position in place(),
        nodes in prop::array::uniform3(prop::option::of(place())),
        [eye_level, height] in [0.0f32..200.0, 0.0f32..200.0],
        own in prop::array::uniform2(prop::option::of(0.0f32..200.0)),
        is_shown: bool,
    ) {
        type Place = unsafe extern "win64" fn(usize, *mut [f32; 3], u32) -> *mut [f32; 3];

        let mut game = game();
        let [mut player, _] = two(&game, [position; 2]);
        player.functions[0x470 / 8] = first_answer as *const c_void;
        let own_nodes = own.map(|height| {
            let mut node = Object::new(0xb0);
            node.set(0xa8, height.unwrap_or_default());
            node
        });
        for (index, offset) in [0xb88, 0xb80].into_iter().enumerate() {
            player.actor.set(offset, if own[index].is_some() { own_nodes[index].address() } else { 0 });
        }
        let made_up = World { nodes, eye_level, height, answers: [is_shown, false], ..World::default() };
        set_world(&made_up);
        let places = nodes.map(|place| {
            let mut node = Object::new(0xb0);
            node.set(0xa0, place.unwrap_or_default().to_array());
            node
        });
        NODES.lock().unwrap_or_else(PoisonError::into_inner).clone_from(&[
            places[1].address(),
            places[2].address(),
        ]);

        let body = Body { position, eyes: nodes[0], head: nodes[1], torso: nodes[2], eye_level, height };
        let of_player = PlayerBody { body, is_shown, own_eyes: own[0], own_torso: own[1] };
        let functions = [
            (0x140e494a0, eye_node as *const c_void),
            (0x140e78520, head_node as *const c_void),
            (0x140e78540, torso_node as *const c_void),
            (0x140d86a10, self::height as *const c_void),
        ];
        for part in [BodyPart::Eyes, BodyPart::Head, BodyPart::Torso, BodyPart::Feet] {
            let mut theirs = [[0.0f32; 3]; 2];
            // SAFETY: the signatures of both functions, and of those that give the nodes and the height.
            unsafe {
                let of_actor: Place = game.function(0x140dab330);
                let of_player: Place = game.function(0x140eba5f0);
                replaced(&mut game, &functions, || {
                    of_actor(player.address(), &mut theirs[0], part as u32 + 1);
                    of_player(player.address(), &mut theirs[1], part as u32 + 1);
                });
            }
            prop_assert_eq!([body.part(part), of_player.part(part)].map(|place| place.to_array()), theirs);
        }
    }

    /// What lies in which direction.
    #[test]
    #[ignore = "needs the game's executable"]
    fn directions(
        [position, point, eyes] in [place(), place(), place()],
        is_above in prop::bool::weighted(0.1),
        [facing, other] in [0.0..TAU, 0.0..TAU],
        pitch in -1.5f32..1.5,
        height in prop_oneof![Just(0.0f32), 0.0f32..300.0],
        [cone, left, right] in [0.0f32..7.0, 0.0f32..3.5, 0.0f32..3.5],
        limits in prop::option::of([0.0f32..180.0, 0.0f32..180.0]),
    ) {
        type Cone = unsafe extern "win64" fn(usize, &[f32; 3], f32) -> bool;

        let mut game = game();
        let point = if is_above { position.with_z(point.z) } else { point };
        let [mut observer, _] = two(&game, [position; 2]);
        let mut graph = Box::new([std::ptr::null::<c_void>(); 0x20]);
        graph[0x80 / 8] = graph_number as *const c_void;
        graph[0x88 / 8] = graph_flag as *const c_void;
        observer.actor.set(0x48, graph.as_ptr());
        set_world(&World { heading: facing, eyes, bounds: [facing, pitch], limits, ..World::default() });

        let (this, at) = (observer.address(), point.to_array());
        let mut offset = [0.0f32; 2];
        // SAFETY: the signatures of all these functions.
        let (between, cones, sides, can_aim, to_aim) = unsafe {
            let turn: unsafe extern "win64" fn(f32, f32) -> f32 = game.function(0x1406c7d90);
            let offsets: unsafe extern "win64" fn(usize, &[f32; 3], f32, *mut f32, *mut f32) =
                game.function(0x140dab560);
            offsets(this, &at, height, &raw mut offset[0], &raw mut offset[1]);
            let sides: unsafe extern "win64" fn(usize, &[f32; 3], f32, f32) -> bool = game.function(0x140dab9f0);
            let can_aim: unsafe extern "win64" fn(usize, &[f32; 3]) -> bool = game.function(0x140dab730);
            let to_aim: unsafe extern "win64" fn(usize, &[f32; 3]) -> f32 = game.function(0x140dab8b0);
            let in_cone = [0x140dab4a0, 0x140dab700, 0x140dab9c0].map(|address| game.function::<Cone>(address));
            let aim = [(0x140db6ec0, heading as *const c_void)];
            let cones = replaced(&mut game, &aim, || in_cone.map(|is_in| is_in(this, &at, cone)));
            (
                turn(facing, other),
                cones,
                sides(this, &at, left, right),
                can_aim(this, &at),
                replaced(&mut game, &aim, || to_aim(this, &at)),
            )
        };
        assert_same!(cones::turn(facing, other), between);
        let gaze = Gaze { eyes, heading: facing, pitch };
        let ours = gaze.offset(point, height);
        assert_same!(ours.turn, offset[0]);
        assert_same!(ours.rise, offset[1]);
        let turn = cones::turn_to(position, facing, point);
        prop_assert_eq!([cones::is_within(turn, cone); 3], cones);
        assert_same!(turn.abs(), to_aim);
        prop_assert_eq!(cones::is_between(turn, left, right), sides);
        prop_assert_eq!(cones::can_aim(turn, limits), can_aim);
    }

    /// `DetectionManager::CanRunDetection`.
    #[test]
    #[ignore = "needs the game's executable"]
    fn reach(
        seed: u32,
        [is_unconscious, is_disabled, observer_flies, target_flies, is_player] in any::<[bool; 5]>(),
        on_screen in [0u32..8, 0u32..8],
        distances in [0.0f32..60_000.0, 0.0f32..30_000.0],
        undetectable in prop_oneof![3 => Just(0.0f32), 1 => Just(1.0)],
    ) {
        const UNCONSCIOUS: u32 = 3 << 17;
        const FLYING: u32 = 1 << 14;
        // Hovering, standing and so on are states of their own, and one of them does not count.
        const PERCHED: u32 = 5 << 14;

        let mut game = game();
        let reach: Reach = game.settings(seed);
        let [mut observer, mut target] = two(&game, [Vec3::ZERO; 2]);
        set_player(&game, if is_player { target.address() } else { 8 });
        let life = if is_unconscious && !observer_flies { UNCONSCIOUS } else { 2 << 17 };
        observer.actor.set(0x130, life | if observer_flies { FLYING } else { PERCHED });
        target.actor.set(0x130, if target_flies { FLYING } else { 0 });
        target.actor.set(offset::FORM_FLAGS, if is_disabled && !target_flies { DISABLED } else { 0 });
        observer.actor.set(0x484, on_screen[0]);
        target.actor.set(0x484, on_screen[1]);
        set_world(&World {
            distances: distances.map(|distance| distance * distance),
            bounds: [undetectable, 0.0],
            ..World::default()
        });
        let functions = [
            (0x14040bcb0, itself_in_second as *const c_void),
            (0x140390da0, next_distance as *const c_void),
            (0x1402f7b50, instance as *const c_void),
            (0x140560d00, undetectable_perk as *const c_void),
        ];
        // SAFETY: the signatures of the function, of `GetWorldLocation`, `BGSWorldLocation::GetDistanceSquared`, the
        // constructor of an instance, and `BGSEntryPoint::HandleEntryPoint`.
        let theirs = unsafe {
            let can_run: unsafe extern "win64" fn(usize, usize, usize) -> bool = game.function(0x140f60620);
            replaced(&mut game, &functions, || can_run(0, observer.address(), target.address()))
        };
        let pair = Distant {
            is_observer_unconscious: is_unconscious && !observer_flies,
            is_target_gone: is_disabled && !target_flies,
            is_on_screen: on_screen.contains(&7),
            has_player: is_player,
            is_flying: observer_flies || target_flies,
            to_player_squared: distances[0] * distances[0],
            to_target_squared: distances[1] * distances[1],
        };
        prop_assert_eq!(reach.has(&pair, || undetectable > 0.0), theirs);
    }
}

/// Where a light of the renderer has the one of the scene.
const LIGHT: usize = 0xb8;

/// The nodes of the head and the torso.
static NODES: Mutex<[usize; 2]> = Mutex::new([0; 2]);

fn node(index: usize) -> usize {
    let is_there = world(|world| world.nodes[index + 1].is_some());
    if is_there { NODES.lock().unwrap_or_else(PoisonError::into_inner)[index] } else { 0 }
}

extern "win64" fn head_node() -> usize {
    node(0)
}

extern "win64" fn torso_node() -> usize {
    node(1)
}

unsafe extern "win64" fn eye_node(_process: usize, _actor: usize, place: *mut [f32; 3]) -> bool {
    let eyes = world(|world| world.nodes[0]);
    if let Some(eyes) = eyes {
        // SAFETY: the caller gives the place for the result.
        unsafe { place.write(eyes.to_array()) };
    }
    eyes.is_some()
}

unsafe extern "win64" fn least_bound(_this: usize, place: *mut [f32; 3]) -> *mut [f32; 3] {
    // SAFETY: the caller gives the place for the result.
    unsafe { place.write([0.0, 0.0, world(|world| world.bounds[0])]) };
    place
}

unsafe extern "win64" fn greatest_bound(_this: usize, place: *mut [f32; 3]) -> *mut [f32; 3] {
    // SAFETY: the caller gives the place for the result.
    unsafe { place.write([0.0, 0.0, world(|world| world.bounds[1])]) };
    place
}

unsafe extern "win64" fn eye_angles(_actor: usize, heading: *mut f32, pitch: *mut f32) {
    let angles = world(|world| world.bounds);
    // SAFETY: the caller gives the places for the results.
    unsafe {
        heading.write(angles[0]);
        pitch.write(angles[1]);
    }
}

/// Gives the limits of aiming, the left one first.
unsafe extern "win64" fn graph_number(_graph: usize, _name: usize, number: *mut f32) -> bool {
    let limit = world(|world| {
        world.answers[0] = !world.answers[0];
        world.limits.map(|[left, right]| if world.answers[0] { left } else { right })
    });
    if let Some(limit) = limit {
        // SAFETY: the caller gives the place for the result.
        unsafe { number.write(limit) };
    }
    limit.is_some()
}

unsafe extern "win64" fn graph_flag(_graph: usize, _name: usize, flag: *mut bool) -> bool {
    // SAFETY: the caller gives the place for the result.
    unsafe { flag.write(true) };
    true
}

extern "win64" fn itself_in_second(_this: usize, second: usize) -> usize {
    second
}

/// The distance to the player comes first, and then the one to the target.
extern "win64" fn next_distance() -> f32 {
    world(|world| {
        world.distances.swap(0, 1);
        world.distances[1]
    })
}

unsafe extern "win64" fn instance(this: *mut [usize; 2], form: usize, _data: usize) -> *mut [usize; 2] {
    // SAFETY: the caller gives the place for the new object.
    unsafe { this.write([form, 0]) };
    this
}

unsafe extern "win64" fn undetectable_perk(entry_point: u32, _owner: usize, _other: usize, value: *mut f32) {
    assert_eq!(entry_point, 0x80);
    // SAFETY: the caller puts the value there.
    unsafe { value.write(world(|world| world.bounds[0])) };
}
