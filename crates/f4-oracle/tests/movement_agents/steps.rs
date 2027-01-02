//! Plans and steps that others decide or change: forced and ordered moves, sprinting, stairs.

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_ai::movement::agents::{
    attached,
    forced::Forced,
    ordered::{OrderSettings, Ordered},
    sprint::{Change, Runner, Sprint, SprintPath, SprintSettings, Sprinter},
    stairs::{StairSettings, keep_going},
};
use f4_navigation::walk::{
    Ahead, Body, Motion, Plan,
    choice::{Path, PathPlace, TurnInPlace},
    smoothing::Limits,
};
use f4_oracle::{
    game::{Game, game},
    numbers::same,
};
use glam::Vec3;

use super::original::{
    Address, Aligned, Choices, MANY_USERS, answer, begin, bits, body, call, get, is_complete, memory, object, part,
    put, registry, replace, set_body, set_functions, state, state_with,
};

/// `MovementHandlerAgentUpdateDataSmallDelta` for a plan: what the game's agents may change before somebody steers.
struct Handed {
    plan: Address,
    step: Address,
}

impl Handed {
    fn new(plan: &Plan) -> Self {
        let (address, step) = (memory(0xe0), memory(0x40));
        let goal = plan.goal.unwrap_or_default();
        put(address, 0x80, Aligned::from(plan.motion.direction));
        put(address, 0x90, plan.motion.speed);
        put(address, 0xb0, [goal.distance, goal.speed]);
        put(address, 0xc4, [plan.seconds, plan.limits.acceleration, plan.limits.deceleration]);
        put(address, 0xd0, plan.limits.turn.to_array());
        put(address, 0xdc, plan.limits.turn_acceleration);
        Self { plan: address, step }
    }

    fn both(&self) -> [Address; 2] {
        [self.plan, self.step]
    }

    /// The speed, the speed at the goal, and the limits for turning.
    fn numbers(&self) -> [u32; 6] {
        let [x, y, z, acceleration]: [f32; 4] = get(self.plan, 0xd0);
        [get(self.plan, 0x90), get(self.plan, 0xb4), x, y, z, acceleration].map(|number| (number + 0.0).to_bits())
    }
}

fn numbers(plan: &Plan) -> [u32; 6] {
    let Vec3 { x, y, z } = plan.limits.turn;
    let goal = plan.goal.unwrap_or_default().speed;
    [plan.motion.speed, goal, x, y, z, plan.limits.turn_acceleration].map(|number| (number + 0.0).to_bits())
}

fn any_plan(choices: &mut Choices) -> Plan {
    Plan {
        motion: Motion { direction: choices.vector(3.0), speed: choices.speed() },
        goal: Some(Ahead { distance: choices.between(0.0, 2000.0), speed: choices.speed(), is_soft: false }),
        limits: Limits {
            acceleration: choices.between(0.0, 900.0),
            deceleration: choices.between(0.0, 900.0),
            turn: choices.vector(5.0),
            turn_acceleration: choices.between(0.0, 30.0),
        },
        seconds: choices.seconds(),
        ..Plan::default()
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn forced_steps_are_the_same() {
    let game = game();
    for seed in 0..300 {
        begin();
        let choices = &mut Choices::new(seed);
        let agent = memory(0x90);
        call!(game, 0x1_40f3_7bd0, (Address) -> Address, agent);
        put(agent, 0x10, state());
        let mut body = choices.body();
        let mut forced = Forced::default();
        set_body(&body);
        if !choices.one_in(3) {
            call!(game, 0x1_40f3_7d30, (Address), agent);
            forced.take_over(&body);
        }
        // Some changes take a whole number of frames, and end with one.
        let frame_length = choices.one_in(3).then_some(0.03125);
        for frame in 0..200 {
            let seconds = match frame_length {
                Some(length) => length * choices.0.below(6) as f32,
                None if choices.one_in(3) => choices.one_of(&[0.0, 0.0099, 0.01]),
                None => choices.between(0.0, 2.0),
            };
            let at_once = choices.one_in(2);
            let angles = Aligned::from(choices.vector(9.0));
            let parts = Aligned::from(choices.vector(1.0));
            let pace = choices.between(0.0, 3.0);
            match choices.0.below(40) {
                0 if at_once => {
                    call!(game, 0x1_40f3_8170, (Address, *const Aligned), agent, &angles);
                    forced.set_direction(angles.into(), 0.0);
                }
                0 | 1 => {
                    call!(game, 0x1_40f3_82b0, (Address, *const Aligned, f32), agent, &angles, seconds);
                    forced.set_direction(angles.into(), seconds);
                }
                2 if at_once => {
                    call!(game, 0x1_40f3_81e0, (Address, f32), agent, pace);
                    forced.set_pace(pace, 0.0);
                }
                2 | 3 => {
                    call!(game, 0x1_40f3_84c0, (Address, f32, f32), agent, pace, seconds);
                    forced.set_pace(pace, seconds);
                }
                4 if at_once => {
                    call!(game, 0x1_40f3_8240, (Address, *const Aligned), agent, &parts);
                    forced.set_turn(parts.into(), 0.0);
                }
                4 | 5 => {
                    call!(game, 0x1_40f3_8550, (Address, *const Aligned, f32), agent, &parts, seconds);
                    forced.set_turn(parts.into(), seconds);
                }
                6 if at_once => {
                    call!(game, 0x1_40f3_85d0, (Address), agent);
                    forced.clear();
                }
                _ => {}
            }
            let plan = Plan { seconds: frame_length.unwrap_or_else(|| choices.seconds()), ..Plan::default() };
            let handed = Handed::new(&plan);
            call!(game, 0x1_40f3_7e60, (Address, *const [Address; 2]), part(agent, 0x18), &handed.both());
            let step = forced.next(&body, plan.seconds);
            let place = (seed, frame);
            assert_eq!(bits(step.motion.direction), bits(get::<[f32; 3]>(handed.step, 0)), "{place:?}");
            assert!(same(step.motion.speed, get::<f32>(handed.step, 0x20)));
            assert_eq!(bits(step.turn), bits(get::<[f32; 3]>(handed.step, 0x10)), "{place:?}");
            body.motion = step.motion;
            body.turn = step.turn;
            body.is_sprinting = choices.one_in(3);
            set_body(&body);
        }
        assert!(is_complete());
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn ordered_plans_are_the_same() {
    let game = game();
    let (mut looks, mut ignores) = (0, 0);
    for seed in 0..20_000 {
        begin();
        let settings: OrderSettings = game.settings(if seed % 4 == 0 { seed } else { 0 });
        let choices = &mut Choices::new(seed);
        let agent = memory(0x90);
        call!(game, 0x1_40f3_bd50, (Address) -> Address, agent);
        put(agent, 0x10, state());
        let mut body = choices.body();
        if choices.one_in(3) {
            // Who only runs backward, or only walks, goes backward too.
            body.speeds[3] = choices.one_of(&[[0.0, 4.9, 300.0, 0.0], [0.0, 80.0, 4.9, 0.0], [0.0, 5.0, 0.0, 0.0]]);
        }
        set_body(&body);
        let mut ordered = Ordered::default();
        let has_heading = choices.one_in(4);
        for _ in 0..3 {
            let heading = match choices.0.below(4) {
                0 => ordered.motion.direction.z + 3.0,
                1 => settings.backward_angle.to_radians(),
                _ => choices.between(-7.0, 7.0),
            };
            match choices.0.below(8) {
                0 if has_heading => {
                    call!(game, 0x1_40f3_c2c0, (Address), agent);
                    ordered = Ordered::default();
                }
                0..3 => {
                    let direction = Aligned::from(choices.vector(3.2));
                    call!(game, 0x1_40f3_c180, (Address, *const Aligned), agent, &direction);
                    ordered.motion.direction = direction.into();
                }
                3 | 4 => {
                    ordered.motion.speed = choices.speed();
                    call!(game, 0x1_40f3_c1e0, (Address, f32), agent, ordered.motion.speed);
                }
                _ => {
                    call!(game, 0x1_40f3_c230, (Address, *const Aligned), agent, &Aligned([1.0, 2.0, heading]));
                    ordered.heading = Some(heading);
                }
            }
        }
        let result = memory(0x40);
        call!(game, 0x1_40f3_bfe0, (Address, Address, Address), part(agent, 0x18), ptr::null_mut(), result);
        assert_eq!(bits(ordered.motion.direction), bits(get::<[f32; 3]>(result, 0x10)));
        assert!(same(ordered.motion.speed, get::<f32>(result, 0x20)));
        // The game says with a vector of endless numbers that it does not matter.
        let theirs: [f32; 3] = get(result, 0x34);
        let theirs = (theirs[0] < f32::MAX).then(|| bits(theirs));
        let ours = ordered.facing(&body.speeds, &settings);
        assert_eq!(ours.map(bits), theirs, "{seed}: {ordered:?}");
        if ours.is_some() {
            looks += 1;
        } else if ordered.heading.is_some() {
            ignores += 1;
        }
        assert!(is_complete());
    }
    assert!(looks > 500 && ignores > 500, "{looks} {ignores}");
}

/// What the game's stand-ins answer about somebody who sprints or is on stairs.
#[derive(Clone, Debug, Default)]
struct Scene {
    is_alive: bool,
    can_run: bool,
    is_lame: bool,
    is_running: bool,
    is_blocked: bool,
    width: f32,
    has_path: bool,
    moves_freely: bool,
    /// How fast the path lets somebody go, and the closest place on it.
    path_speed: Option<f32>,
    closest: Option<PathPlace>,
    /// What the path was asked.
    asked: Option<[f32; 6]>,
    /// What somebody is to do.
    changes: Vec<Change>,
    /// Whether it counts as a failure of the path that something is in the way.
    may_fail: Option<bool>,
}

thread_local! {
    static SCENE: RefCell<Scene> = RefCell::default();
    static ACTOR: RefCell<Address> = const { RefCell::new(ptr::null_mut()) };
    static ACTIONS: RefCell<Address> = const { RefCell::new(ptr::null_mut()) };
}

/// Where the list of default objects has the actions for starting to sprint and for stopping.
const ACTION_PLACES: [usize; 2] = [0x1d0, 0x1d8];

fn scene<R>(ask: impl FnOnce(&mut Scene) -> R) -> R {
    SCENE.with_borrow_mut(ask)
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn find_actor(_: Address, place: Address) -> bool {
        let actor = if scene(|scene| scene.is_alive) { ACTOR.with_borrow(|actor| *actor) } else { ptr::null_mut() };
        // SAFETY: the game passes a smart pointer, which is empty.
        unsafe { answer(place, actor) };
        true
    }

    pub unsafe extern "win64" fn can_run(_: Address) -> bool {
        scene(|scene| scene.can_run)
    }

    pub unsafe extern "win64" fn is_lame(_: Address) -> bool {
        scene(|scene| scene.is_lame)
    }

    pub unsafe extern "win64" fn is_running(_: Address) -> bool {
        scene(|scene| scene.is_running)
    }

    pub unsafe extern "win64" fn width(_: Address) -> f32 {
        scene(|scene| scene.width)
    }

    pub unsafe extern "win64" fn moves_freely(_: Address) -> bool {
        scene(|scene| scene.moves_freely)
    }

    pub unsafe extern "win64" fn path_speed(
        _: Address,
        speed: f32,
        turn: f32,
        turn_acceleration: f32,
        deceleration: f32,
        fastest_turn: f32,
        distance: f32,
        place: Address,
    ) -> bool {
        scene(|scene| scene.asked = Some([speed, turn, turn_acceleration, deceleration, fastest_turn, distance]));
        let answered = scene(|scene| scene.path_speed);
        // SAFETY: a place for a number.
        unsafe { answer(place, answered.unwrap_or(9999.0)) };
        answered.is_some()
    }

    pub unsafe extern "win64" fn closest(
        _: Address,
        _: Address,
        _: Address,
        position: Address,
        direction: Address,
    ) -> bool {
        let Some(closest) = scene(|scene| scene.closest) else { return false };
        // SAFETY: places for two vectors.
        unsafe {
            answer(position, closest.position.to_array());
            answer(direction, closest.direction.to_array());
        }
        true
    }

    /// Gives the list of default objects, which has the actions for starting and for stopping.
    pub unsafe extern "win64" fn default_objects() -> Address {
        ACTIONS.with_borrow(|actions| *actions)
    }

    /// Stands for the function that lets somebody do an action, which needs their animations.
    pub unsafe extern "win64" fn act(data: Address) {
        let actions = ACTIONS.with_borrow(|actions| *actions);
        let [start, stop] = ACTION_PLACES.map(|place| get::<Address>(actions, place));
        // The action is one of the first fields.
        let is_in = |action| (1..6).any(|word| get::<Address>(data, word * 8) == action);
        scene(|scene| {
            scene.changes.extend(is_in(start).then_some(Change::Start));
            scene.changes.extend(is_in(stop).then_some(Change::Stop));
        });
    }

    pub unsafe extern "win64" fn is_stairs(material: u32) -> bool {
        material == STAIRS
    }

    pub unsafe extern "win64" fn is_blocked(_: Address) -> bool {
        scene(|scene| scene.is_blocked)
    }

    pub unsafe extern "win64" fn may_fail(_: Address, may_fail: bool) {
        scene(|scene| scene.may_fail = Some(may_fail));
    }
}

/// A number that stands for the material of stairs.
const STAIRS: u32 = 77;

impl Path for Scene {
    fn direction(&self) -> Option<Vec3> {
        None
    }

    fn after(&self, _: f32) -> Option<PathPlace> {
        None
    }

    fn closest(&self, _: Vec3) -> Option<(PathPlace, f32)> {
        self.closest.map(|closest| (closest, 0.0))
    }

    fn turn_in_place(&self) -> Option<TurnInPlace> {
        None
    }

    fn direction_after(&self, _: f32) -> Option<Vec3> {
        None
    }
}

impl SprintPath for Scene {
    fn speed_for(&self, sprinter: &Sprinter) -> Option<f32> {
        let Sprinter { speed, turn, fastest_turn, turn_acceleration, deceleration, distance } = *sprinter;
        // The game has asked for the same.
        let ours = [speed, turn, turn_acceleration, deceleration, fastest_turn, distance];
        assert_eq!(self.asked.map(|asked| asked.map(f32::to_bits)), Some(ours.map(f32::to_bits)));
        self.path_speed
    }
}

/// A scene in which people sprint now and then.
fn any_scene(choices: &mut Choices, body: &Body) -> Scene {
    let sprinting = body.speeds[2][3];
    let heading = body.angles.z + choices.between(-0.12, 0.12);
    let direction = if choices.one_in(8) { Vec3::Z } else { Vec3::new(heading.sin(), heading.cos(), 0.3) * 40.0 };
    let width = choices.between(10.0, 90.0);
    let away = choices.vector(width * 0.6);
    Scene {
        is_alive: !choices.one_in(16),
        can_run: !choices.one_in(6),
        is_lame: choices.one_in(6),
        is_running: !choices.one_in(6),
        is_blocked: choices.one_in(2),
        width,
        has_path: !choices.one_in(8),
        moves_freely: !choices.one_in(8),
        path_speed: (!choices.one_in(8)).then(|| sprinting * choices.one_of(&[0.9, 1.0, 1.0, 1.5])),
        closest: (!choices.one_in(8)).then_some(PathPlace { position: body.position + away, direction }),
        ..Scene::default()
    }
}

fn prepare(game: &mut Game) {
    replace! { game,
        0x1_4002_3740 => answers::find_actor,
        0x1_40d7_2380 => answers::can_run,
        0x1_40d7_2290 => answers::is_running,
        0x1_41d8_f650 => answers::is_stairs,
        0x1_40df_76c0 => answers::is_lame,
        0x1_4006_b2a0 => answers::default_objects,
        0x1_40f1_e880 => answers::act,
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_sprint_in_the_same_way() {
    let mut game = game();
    prepare(&mut game);
    let mut counts = [0; 3];
    for seed in 0..20_000 {
        begin();
        let settings: SprintSettings = game.settings(if seed % 4 == 0 { seed } else { 0 });
        let choices = &mut Choices::new(seed);
        let body = choices.body();
        set_body(&body);
        let given = any_scene(choices, &body);
        SCENE.replace(given.clone());
        let actor = memory(0x900);
        set_functions(actor, 0x128, &state_with(&[]));
        put(actor, 0x28, MANY_USERS);
        ACTOR.replace(actor);
        let actions = memory(0x200);
        ACTION_PLACES.into_iter().for_each(|place| put(actions, place, memory(0x40)));
        ACTIONS.replace(actions);

        let agent = memory(0x40);
        call!(game, 0x1_40f3_9610, (Address) -> Address, agent);
        put(agent, 0x10, object(&state_with(&[(17, answers::width as *const c_void)])));
        let follower = object(&[(13, answers::path_speed as *const c_void), (16, answers::closest as *const c_void)]);
        let freedom = object(&[(4, answers::moves_freely as *const c_void)]);
        let mut parts = vec![(0x1_4659_46b8, freedom)];
        if given.has_path {
            parts.push((0x1_4659_48e0, follower));
        }
        put(agent, 0x30, registry(&parts));

        let sprint =
            Sprint { is_wanted: !choices.one_in(3), is_crippled: choices.one_in(6), is_off: choices.one_in(20) };
        call!(game, 0x1_40f3_9db0, (Address, bool), part(agent, 0x20), sprint.is_wanted);
        call!(game, 0x1_40f3_9dc0, (Address, bool), part(agent, 0x20), sprint.is_crippled);
        put(agent, 0x38, u32::from(sprint.is_off));
        assert_eq!(sprint.is_possible(), call!(game, 0x1_40f3_a740, (Address) -> bool, part(agent, 0x20)));
        assert_eq!(!sprint.is_crippled, call!(game, 0x1_40f3_9df0, (Address) -> bool, part(agent, 0x20)));

        let mut plan = any_plan(choices);
        if choices.one_in(2) {
            plan.motion.speed = body.speeds[2][3] - choices.one_of(&[4.0, 5.0, 6.0]);
        }
        let handed = Handed::new(&plan);
        call!(game, 0x1_40f3_98f0, (Address, *const [Address; 2]), part(agent, 0x18), &handed.both());
        let after = scene(|scene| scene.clone());
        let is_free = given.has_path && given.moves_freely;
        let runner = Runner {
            body: &body,
            width: given.width,
            is_running: given.is_running,
            can_run: given.can_run,
            is_lame: given.is_lame,
            path: is_free.then_some(&after as &dyn SprintPath),
        };
        let change = if given.is_alive { sprint.next(&mut plan, &runner, &settings) } else { None };
        assert_eq!(change.as_slice(), after.changes, "{seed}: {given:?} {sprint:?} {plan:?}");
        assert_eq!(numbers(&plan), handed.numbers(), "{seed}");
        counts[change.map_or(0, |change| change as usize + 1)] += 1;
        assert!(is_complete());
    }
    assert!(counts.iter().all(|&count| count > 500), "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn people_climb_stairs_in_the_same_way() {
    let mut game = game();
    prepare(&mut game);
    for seed in 0..5_000 {
        begin();
        let settings: StairSettings = game.settings(if seed % 4 == 0 { seed } else { 0 });
        let choices = &mut Choices::new(seed);
        SCENE.replace(Scene { is_blocked: choices.one_in(2), ..Scene::default() });
        let is_on_stairs = !choices.one_in(3);
        // Somebody whose process knows a character that stands on something.
        let (actor, character) = (memory(0x900), memory(0x500));
        put(character, 0x41c, if is_on_stairs { STAIRS } else { STAIRS + 1 });
        ACTOR.replace(character);
        let agent = memory(0x40);
        put(agent, 0x20, actor);
        let asked = object(&[(2, answers::is_blocked as *const c_void)]);
        let told = object(&[(2, answers::may_fail as *const c_void)]);
        put(agent, 0x28, registry(&[(0x1_4659_4988, told), (0x1_4659_4990, asked)]));

        let mut plan = any_plan(choices);
        let handed = Handed::new(&plan);
        unsafe extern "win64" fn character_of(_: Address) -> Address {
            ACTOR.with_borrow(|character| *character)
        }
        let run = |game: &Game| {
            call!(game, 0x1_40f3_aa40, (Address, *const [Address; 2]), part(agent, 0x18), &handed.both());
        };
        // SAFETY: both take somebody and give their character.
        unsafe { game.with_replaced(0x1_40d7_3a00, character_of as *const c_void, run) };
        let Scene { is_blocked, may_fail, .. } = scene(|scene| scene.clone());
        if is_on_stairs {
            keep_going(&mut plan, is_blocked, &settings);
        }
        assert_eq!(numbers(&plan), handed.numbers(), "{seed}");
        assert_eq!(may_fail, Some(!is_on_stairs));
        assert!(is_complete());
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_follow_parts_in_the_same_way() {
    unsafe extern "win64" fn transform(_: Address, place: Address) {
        // SAFETY: a place for a transform, whose last numbers are the translation and the scale.
        unsafe { answer(place.byte_add(0x30), body(|body| body.position.to_array())) };
    }

    let mut game = game();
    prepare(&mut game);
    for seed in 0..2_000 {
        begin();
        let choices = &mut Choices::new(seed);
        let body = choices.body();
        set_body(&body);
        SCENE.replace(Scene { is_alive: !choices.one_in(8), ..Scene::default() });
        let actor = memory(0x100);
        put(actor, 0x28, MANY_USERS);
        ACTOR.replace(actor);
        let agent = memory(0x50);
        call!(game, 0x1_40f3_eee0, (Address) -> Address, agent);
        let node = object(&[]);
        let there = choices.vector(4000.0);
        put(node, 0xa0, there.to_array());
        let has_node = !choices.one_in(8);
        if has_node {
            call!(game, 0x1_40f3_f2f0, (Address, *const Address), part(agent, 0x20), &node);
        }
        let result = memory(0x20);
        let run = |game: &Game| {
            call!(game, 0x1_40f3_f1a0, (Address, Address, Address), part(agent, 0x18), ptr::null_mut(), result);
        };
        // SAFETY: both take somebody and a place for a transform.
        unsafe { game.with_replaced(0x1_4040_8850, transform as *const c_void, run) };
        let is_there = has_node && scene(|scene| scene.is_alive);
        let nudge = if is_there { attached::follow(body.position, there) } else { Default::default() };
        assert_eq!(bits(nudge.translation), bits(get::<[f32; 3]>(result, 0)), "{seed}");
        assert_eq!(bits(nudge.rotation), bits(get::<[f32; 3]>(result, 0xc)), "{seed}");
    }
}
