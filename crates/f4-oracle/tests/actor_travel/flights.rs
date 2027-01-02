//! Taking off, hovering, landing, acting in the air, and falling.

use std::{
    cell::RefCell,
    ffi::{CStr, c_void},
    ptr,
};

use f4_ai::{
    life::{Flight, Posture},
    movement::travel::flight::{Act, Action, Deed, Flying, Journey, Landing, Maneuver, Who},
};
use f4_forms::FormId;
use f4_navigation::Facing;
use f4_oracle::game::{Game, game};
use f4_save::Text;
use glam::Vec3;

use super::{
    original::{
        Address, Choices, MANY_USERS, answer, begin, call, get, is_complete, memory, object, part, put, registry,
    },
    requests,
    stage::{self, Actor, Did, ME, PLAYER, Restored, WARPS, log, made, place, process, stand_in},
    strings::{self, text},
};

const TAKE_OFF: usize = 0x1_4079_60a0;
const HOVER: usize = 0x1_4079_3ca0;
const LAND: usize = 0x1_4079_4f40;
const ACT: usize = 0x1_4079_3050;
const FLY: usize = 0x1_4079_2510;

/// A handle that somebody has who rides along, from this number on.
const PASSENGER: u32 = 60;
const TARGET: u32 = 50;
const SEAT: u32 = 51;

/// What the game asks about who flies.
#[derive(Clone, Default)]
struct Scene {
    flying: Flying,
    /// The request that they have, for the game.
    request: Option<usize>,
    conditions_hold: bool,
}

thread_local! {
    static SCENE: RefCell<Scene> = RefCell::default();
}

fn scene<R>(ask: impl FnOnce(&Scene) -> R) -> R {
    SCENE.with_borrow(ask)
}

fn vector(name: &'static str, vector: *const [f32; 3]) {
    // SAFETY: the game passes a vector.
    log(name, unsafe { *vector }.map(|number| (number + 0.0).to_bits()));
}

fn someone(form: u32) -> Address {
    let someone = memory(0x1000);
    put(someone, place::FORM, form);
    put(someone, 0x28, MANY_USERS);
    someone
}

mod answers {
    use super::*;

    /// A world, which is only a number.
    const WORLD: usize = 0x77;

    pub unsafe extern "win64" fn world(_: Address) -> usize {
        if scene(|scene| scene.flying.is_in_world) { WORLD } else { 0 }
    }

    pub unsafe extern "win64" fn airborne(_: Address, flies: bool) {
        log("airborne", [flies.into()]);
    }

    pub unsafe extern "win64" fn leave_sky(_: usize, who: Address) {
        log("leave sky", [get(who, place::FORM)]);
    }

    pub unsafe extern "win64" fn enter_sky(_: usize, who: Address) {
        log("enter sky", [get(who, place::FORM)]);
    }

    /// Lets the game's own function for each passenger run.
    fn for_passengers(address: usize, world: Address) {
        // SAFETY: the test has the game to itself, and this only runs while the test calls it.
        let run: unsafe extern "win64" fn(*const Address, *const Address) -> u32 =
            unsafe { std::mem::transmute(address) };
        let player = [stage::PLAYER_FORM];
        let passengers = scene(|scene| scene.flying.passengers.iter().map(|form| form.0).collect::<Vec<_>>());
        for form in passengers.into_iter().chain(player) {
            let interaction = object(&[]);
            put(interaction, 0x100, form);
            // SAFETY: the function takes what was caught, here the place of the world, and a smart pointer.
            assert_eq!(unsafe { run(&world, &interaction) }, 1);
        }
    }

    pub unsafe extern "win64" fn all_leave(_: Address, world: Address) {
        for_passengers(0x1_40dc_cb90, world);
    }

    pub unsafe extern "win64" fn all_enter(_: Address, world: Address) {
        for_passengers(0x1_40dc_cc50, world);
    }

    pub unsafe extern "win64" fn passenger(interaction: Address, who: *mut Address) -> bool {
        let form = get(interaction, 0x100);
        // SAFETY: the game has a pointer there, and passes an empty smart pointer.
        unsafe {
            let player = *(PLAYER as *const Address);
            // The smart pointer gives back a use that nobody has counted.
            put(player, 0x28, MANY_USERS);
            who.write(if form == stage::PLAYER_FORM { player } else { someone(form) });
        }
        true
    }

    pub unsafe extern "win64" fn body(_: Address) -> Address {
        scene(|scene| scene.flying.pitch).map_or(ptr::null_mut(), |pitch| {
            let body = memory(0x400);
            put(body, 0x334, pitch);
            body
        })
    }

    pub unsafe extern "win64" fn turn(_: Address, angles: *const [f32; 3]) {
        vector("turn", angles);
    }

    pub unsafe extern "win64" fn go(_: Address, position: *const [f32; 3]) {
        vector("go", position);
    }

    pub unsafe extern "win64" fn put_off(_: Address, _: bool) {
        log("put off death", []);
    }

    pub unsafe extern "win64" fn allow(_: Address, _: bool) {
        log("allow death", []);
    }

    pub unsafe extern "win64" fn keyword() -> usize {
        1
    }

    pub unsafe extern "win64" fn has_keyword(_: Address, _: usize, _: Address) -> bool {
        scene(|scene| scene.flying.cuts_ground)
    }

    pub unsafe extern "win64" fn is_obstacle(_: Address) -> bool {
        scene(|scene| scene.flying.is_obstacle)
    }

    pub unsafe extern "win64" fn cut(_: Address, _: Address) {
        log("cut", []);
    }

    pub unsafe extern "win64" fn uncut(_: Address, _: Address) {
        log("uncut", []);
    }

    pub unsafe extern "win64" fn set_obstacle(_: Address, is_one: bool) {
        log("obstacle", [is_one.into()]);
    }

    pub unsafe extern "win64" fn end_at(_: Address, position: *const [f32; 3], angles: *const [f32; 3]) {
        vector("end at", position);
        vector("end with", angles);
    }

    pub unsafe extern "win64" fn request(_: Address, request: *mut Address) -> bool {
        let now = scene(|scene| scene.request).map_or(ptr::null_mut(), ptr::with_exposed_provenance_mut);
        // SAFETY: the game passes an empty smart pointer.
        unsafe { request.write(now) };
        !now.is_null()
    }

    pub unsafe extern "win64" fn seat(_: Address, handle: Address) -> Address {
        // SAFETY: the game passes a place for a handle.
        unsafe { answer(handle, if scene(|scene| scene.flying.has_furniture) { SEAT } else { 0_u32 }) };
        handle
    }

    pub unsafe extern "win64" fn thing(handle: *const u32, thing: *mut Address) {
        // SAFETY: the game passes a handle and an empty smart pointer.
        let (handle, thing) = unsafe { (*handle, &mut *thing) };
        *thing = match (handle, scene(|scene| scene.flying.target)) {
            (TARGET, Some(target)) => {
                let other = someone(TARGET);
                put(other, place::POSITION, target.to_array());
                // Whom somebody holds is a person with a body.
                let process = memory(0x100);
                put(process, 0xf0, HELD.get());
                put(other, 0x1a, 0x41_u8);
                put(other, place::PROCESS, process);
                other
            }
            (SEAT, _) => someone(SEAT),
            _ => ptr::null_mut(),
        };
    }

    pub unsafe extern "win64" fn sit(_: Address, _: Address, _: Address) {
        log("sit", []);
    }

    pub unsafe extern "win64" fn carries_player(_: Address, _: Address) -> bool {
        scene(|scene| scene.flying.carries_player)
    }

    pub unsafe extern "win64" fn end_travel() {
        log("end travel", []);
    }

    pub unsafe extern "win64" fn holds(_: Address, _: Address, _: Address) -> bool {
        scene(|scene| scene.conditions_hold)
    }

    pub unsafe extern "win64" fn watch(_: Address, _: Address) {
        log("arrived", []);
    }

    pub unsafe extern "win64" fn tell(_: Address, _: Address, works: bool) {
        log("tell", [works.into()]);
    }
}

fn prepare(game: &mut Game) -> [Restored; 3] {
    let body = stage::prepare(game);
    let strings = strings::prepare(game);
    let others = stand_in! { *game,
        0x1_4040_f290 => answers::world,
        0x1_40da_d2a0 => answers::airborne,
        0x1_4049_67c0 => answers::leave_sky,
        0x1_4049_65f0 => answers::enter_sky,
        0x1_40dd_90a0 => answers::all_leave,
        0x1_40dd_9110 => answers::all_enter,
        0x1_40f1_ca40 => answers::passenger,
        0x1_40e7_2d50 => answers::body,
        0x1_4040_bd70 => answers::turn,
        0x1_4040_c060 => answers::go,
        0x1_40e0_3e40 => answers::put_off,
        0x1_40e0_3e80 => answers::allow,
        0x1_4019_bf50 => answers::keyword,
        0x1_4075_71c0 => answers::cut,
        0x1_4075_7260 => answers::uncut,
        0x1_4015_3fa0 => answers::set_obstacle,
        0x1_40dc_4f30 => answers::end_at,
        0x1_40f2_1130 => answers::request,
        0x1_40e7_5370 => answers::seat,
        0x1_4000_ac90 => answers::thing,
        0x1_40e7_ac10 => answers::sit,
        0x1_40db_4ff0 => answers::carries_player,
        0x1_40be_97b0 => answers::end_travel,
        0x1_4072_af80 => answers::holds,
        0x1_4253_2d60 => answers::tell,
    };
    let player: Address = vec![0_u128; 0x100].leak().as_mut_ptr().cast();
    put(player, place::FORM, stage::PLAYER_FORM);
    put(player, 0x28, MANY_USERS);
    // SAFETY: the game has a pointer there.
    unsafe { *game.global::<Address>(PLAYER) = player };
    [body, strings, others]
}

/// An animation, as the game has its name.
fn idle(name: &'static CStr) -> Address {
    let idle = memory(0x60);
    put(idle, 0x50, text(name));
    idle
}

const NAMES: [&CStr; 3] = [c"Approach", c"Grab", c"Miss"];

fn ours(name: &CStr) -> Text {
    Text(name.to_bytes().into())
}

/// Any maneuver, and the game's request for it. What only the port does not need says so in the C++.
fn any_maneuver(game: &Game, choices: &mut Choices) -> (Option<Maneuver>, Address) {
    let request = memory(0x200);
    let make = |address: usize| {
        // SAFETY: the constructors take the memory, which is large enough.
        unsafe { game.function::<unsafe extern "win64" fn(Address) -> Address>(address)(request) };
        put(request, 8, MANY_USERS);
    };
    let animation = (!choices.one_in(3)).then(|| ours(c"Own"));
    let own = if animation.is_some() { idle(c"Own") } else { ptr::null_mut() };
    let position = choices.vector(4000.0);
    let maneuver = match choices.0.below(6) {
        0 => {
            make(TAKE_OFF);
            Maneuver::TakeOff { animation }
        }
        1 => {
            make(HOVER);
            put(request, 0x160, position.to_array());
            Maneuver::Hover { animation, position }
        }
        2 => {
            make(LAND);
            put(request, 0x164, position.to_array());
            let landing = choices.0.below(4);
            put(request, 0x170, landing);
            Maneuver::Land { animation, ground: position, landing: Landing::from_number(landing) }
        }
        3 => {
            make(ACT);
            let target = choices.one_in(2).then_some(FormId(TARGET));
            let action = 81 + choices.0.below(4);
            put(request, 0x160, action);
            put(request, 0x164, target.map_or(0, |target| target.0));
            put(request, 0x168, position.to_array());
            NAMES.into_iter().enumerate().for_each(|(number, name)| put(request, 0x178 + 8 * number, idle(name)));
            let [approach, animation, failure] = NAMES.map(ours);
            return (
                Some(Maneuver::Act(Act { action, target, position, approach, animation, failure, target_group: 0 })),
                request,
            );
        }
        4 => {
            make(FLY);
            Maneuver::Cruise
        }
        _ => {
            make(0x1_4077_b570);
            return (None, request);
        }
    };
    put(request, 0x148, own);
    (Some(maneuver), request)
}

fn any_flying(choices: &mut Choices, actor: &Actor) -> Flying {
    let mut flag = |one_in| choices.one_in(one_in);
    let [is_in_world, is_in_sky, dies_on_ground, cuts_ground, is_obstacle, has_furniture, carries_player] =
        [2, 2, 2, 2, 2, 2, 3].map(&mut flag);
    let passengers = (0..choices.0.below(3)).map(|number| FormId(PASSENGER + number)).collect();
    let target = match choices.0.below(5) {
        0 => None,
        1 => Some(actor.position),
        2 => Some(actor.position + choices.vector(0.1)),
        _ => Some(choices.vector(4000.0)),
    };
    Flying {
        flight: actor.flight,
        position: actor.position,
        heading: actor.angles.z,
        is_in_world: !is_in_world,
        is_in_sky,
        pitch: (!choices.one_in(3)).then(|| choices.between(-1.0, 1.0)),
        dies_on_ground,
        cuts_ground,
        is_obstacle,
        has_furniture,
        target,
        carries_player,
        passengers,
    }
}

/// What the game would do for these deeds.
fn translate(deeds: &[Deed], flying: &mut Flying, plays: bool) -> Vec<Did> {
    let mut done = Vec::new();
    for deed in deeds {
        let mut did = |name, numbers: &[u32]| done.push(Did::Other(name, numbers.to_vec()));
        let bits = |vector: Vec3| (vector + 0.0).to_array().map(f32::to_bits);
        let form = |who: &Who| match who {
            Who::Flyer => ME,
            Who::Passenger(form) => form.0,
        };
        match deed {
            // The state is compared at the end.
            Deed::Fly(_) => {}
            Deed::SetAirborne(flies) => did("airborne", &[u32::from(*flies)]),
            Deed::EnterSky(who) => did("enter sky", &[form(who)]),
            Deed::LeaveSky(who) => did("leave sky", &[form(who)]),
            Deed::Turn(angles) => did("turn", &bits(*angles)),
            Deed::PutOffDeath => did("put off death", &[]),
            Deed::AllowDeath => did("allow death", &[]),
            Deed::CutGround => {
                did("cut", &[]);
                did("obstacle", &[1]);
            }
            Deed::FreeGround => {
                did("uncut", &[]);
                did("obstacle", &[0]);
            }
            Deed::EndAnimationAt(position, heading) => {
                did("end at", &bits(*position));
                did("end with", &bits(Vec3::Z * heading.unwrap_or(f32::MAX)));
            }
            Deed::SitDown => did("sit", &[]),
            Deed::Appear(position, heading) => {
                did("turn", &bits(Vec3::Z * *heading));
                did("go", &bits(*position));
            }
            Deed::Play { action, animation, target, or_else } => {
                let name = animation.as_ref().map_or(0, |name| strings::number(&name.0));
                did("play", &[action.place(), 0, target.map_or(0, |target| target.0), name]);
                if let Some(flight) = or_else.filter(|_| !plays) {
                    let more = flying.change(flight);
                    done.extend(translate(&more, flying, plays));
                }
            }
            Deed::EndFastTravel => did("end travel", &[]),
        }
    }
    done
}

/// Whether both did the same. The heading over a target has an arc tangent, for which the original has another function.
fn is_same(ours: &[Did], theirs: &[Did]) -> bool {
    const CLOSE: f32 = 5e-7;
    let is_same = |(ours, theirs): (&Did, &Did)| match (ours, theirs) {
        (Did::Other("end with", ours), Did::Other("end with", theirs)) => {
            let [ours, theirs] = [ours, theirs].map(|angles| f32::from_bits(angles[2]));
            (ours - theirs).abs() <= CLOSE
        }
        _ => ours == theirs,
    };
    ours.len() == theirs.len() && ours.iter().zip(theirs).all(is_same)
}

/// Somebody who flies, for the game and for us.
struct Both<'g> {
    game: &'g Game,
    me: Address,
    flying: Flying,
    journey: Option<Journey>,
    request: Address,
    plays: bool,
}

impl<'g> Both<'g> {
    fn any(game: &'g Game, choices: &mut Choices) -> Self {
        begin();
        let actor = Actor::any(choices);
        let flying = any_flying(choices, &actor);
        let (maneuver, request) = any_maneuver(game, choices);
        // Where it leads, and which way they look there.
        let errand = requests::any_errand(choices, &actor);
        let goal = &errand.search.request.goal;
        let (target, kind) = match goal.facing {
            None => (Vec3::ZERO, 0),
            Some(Facing::Heading(heading)) => (Vec3::X * heading, 1),
            Some(Facing::Toward(point)) => (point, 3),
        };
        put(request, 0x48, target.to_array());
        put(request, 0x58, goal.position.to_array());
        put(request, 0x83, (kind as u8) << 2);
        let has_journey = !choices.one_in(6);
        let me = made(&actor, &[(0x110 / 8, answers::is_obstacle as *const c_void)], &[]);
        let watches = registry(&[(WARPS, object(&[(3, answers::watch as *const c_void)]))]);
        put(me, place::CONTROLLER, watches);
        let cell = memory(0x100);
        put(cell, 0x10, u32::from(flying.is_in_sky) << 13);
        put(me, place::CELL, cell);
        stage::functions(me, place::KEYWORDS, &[(1, answers::has_keyword as *const c_void)]);
        let race: Address = get(me, place::RACE);
        put(race, 0x1d8, get::<u32>(race, 0x1d8) | u32::from(flying.dies_on_ground) << 13);
        if flying.pitch.is_none() && choices.one_in(2) {
            // Who does not think has no body either.
            put(me, place::PROCESS, if flying.has_furniture { process(me) } else { ptr::null_mut() });
        }
        SCENE.replace(Scene {
            flying: flying.clone(),
            request: has_journey.then(|| request.expose_provenance()),
            conditions_hold: choices.one_in(2),
        });
        let journey = has_journey.then(|| Journey { errand, maneuver });
        Self { game, me, flying, journey, request, plays: actor.plays }
    }

    fn check(&mut self, deeds: &[Deed], rest: &[Did]) {
        let mut ours = translate(deeds, &mut self.flying, self.plays);
        ours.extend_from_slice(rest);
        let theirs = stage::done();
        assert!(is_same(&ours, &theirs), "{ours:?} and not {theirs:?}: {:?} {:?}", self.flying, self.journey);
        let flight = get::<u32>(self.me, place::LIFE) >> 14 & 7;
        assert_eq!(self.flying.flight as u32, flight);
        assert!(is_complete());
    }
}

#[test]
#[ignore = "needs the game"]
fn people_arrive_in_the_same_way() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let mut choices = Choices::new(11);
    for _ in 0..40_000 {
        let mut both = Both::any(&game, &mut choices);
        // The request of the message can be another one than what they have now.
        let is_other = choices.one_in(8);
        let message = memory(0x40);
        put(message, 0x10, if is_other { any_maneuver(&game, &mut choices).1 } else { both.request });
        call!(game, 0x1_40db_1db0, (Address, Address) -> u32, both.me, message);
        // If nobody has a way, the one that the message names counts, but whoever asks for its details finds none.
        let journey = both.journey.clone().filter(|_| !is_other);
        if both.journey.is_none() {
            continue;
        }
        let deeds = journey.map_or_else(Vec::new, |journey| both.flying.arrive(&journey));
        let rest = [Did::Other("arrived", Vec::new()), Did::Other("tell", vec![1])];
        both.check(&deeds, &rest);
    }
}

#[test]
#[ignore = "needs the game"]
fn people_fly_and_land_in_the_same_way() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let mut choices = Choices::new(12);
    for _ in 0..40_000 {
        let mut both = Both::any(&game, &mut choices);
        let journey = both.journey.clone();
        let (me, flying) = (both.me, &mut both.flying);
        let flight = Flight::from_number(choices.0.below(7) as u8);
        let deeds = match choices.0.below(5) {
            0 => {
                call!(game, 0x1_40db_8230, (Address, u32) -> bool, me, flight as u32);
                flying.change(flight)
            }
            1 => {
                call!(game, 0x1_40da_c770, (Address, u32), me, flight as u32);
                flying.start(flight, journey.as_ref())
            }
            2 => {
                let at_once = choices.one_in(2);
                call!(game, 0x1_40da_c8e0, (Address, bool), me, at_once);
                flying.stop(at_once, journey.as_ref())
            }
            3 => {
                call!(game, 0x1_40da_cfa0, (Address), me);
                flying.start_hover(journey.as_ref())
            }
            _ => {
                call!(game, 0x1_40da_d140, (Address), me);
                flying.stop_hover(journey.as_ref())
            }
        };
        both.check(&deeds, &[]);
    }
}

#[test]
#[ignore = "needs the game"]
fn people_act_in_the_air_in_the_same_way() {
    thread_local!(static GROUPS: RefCell<[u32; 2]> = const { RefCell::new([0; 2]) });
    /// The body of somebody, by the place of their group.
    unsafe extern "win64" fn body(process: Address) -> Address {
        get(process, 0xf0)
    }
    unsafe extern "win64" fn filter(body: Address, filter: Address) -> Address {
        let number: usize = get(body, 0x80);
        // Other bits of it must stay.
        put(filter, 0, GROUPS.with_borrow(|groups| groups[number]) << 16 | 0x1234);
        filter
    }
    unsafe extern "win64" fn set_filter(_: Address, filter: u32) {
        log("group", [filter]);
    }
    unsafe extern "win64" fn model(_: Address) -> Address {
        ptr::dangling_mut()
    }
    unsafe extern "win64" fn set_model(_: Address, layer: u32, group: u32) {
        log("model", [layer, group]);
    }

    let mut game = game();
    let _restored = prepare(&mut game);
    let _bodies = stand_in! { game,
        0x1_40e7_2d50 => body,
        0x1_41d8_0640 => filter,
        0x1_4040_5e50 => model,
        0x1_41d8_da50 => set_model,
    };
    let mut choices = Choices::new(13);
    let mut acts = 0;
    for _ in 0..40_000 {
        let both = Both::any(&game, &mut choices);
        let Some(Journey { maneuver, .. }) = &both.journey else { continue };
        let holds = scene(|scene| scene.conditions_hold);
        call!(game, 0x1_40da_cb70, (Address), both.me);
        let Some(Maneuver::Act(act)) = maneuver else {
            assert_eq!(stage::done(), []);
            continue;
        };
        acts += 1;
        let mut act = act.clone();
        // A target that is gone is not in the action.
        let is_there = act.target.is_some() && both.flying.target.is_some();
        act.target = act.target.filter(|_| is_there);
        assert_eq!(stage::done(), translate(&[act.perform(holds)], &mut both.flying.clone(), true));

        // They hold somebody, and let go.
        let groups = [0; 2].map(|_: u32| choices.0.below(0x1_0000));
        GROUPS.replace(groups);
        if get::<Address>(both.me, place::PROCESS).is_null() {
            continue;
        }
        let bodies = [0_usize, 1].map(|number| {
            let body = object(&[(0x180 / 8, set_filter as *const c_void)]);
            put(body, 0x80, number);
            body
        });
        put(process(both.me), 0xf0, bodies[0]);
        HELD.set(bodies[1].expose_provenance());
        for holds in [true, false] {
            call!(game, 0x1_40da_cd80, (Address, bool), both.me, holds);
            let group = if holds { act.hold(groups[0], groups[1]) } else { act.let_go() };
            let expected = [Did::Other("group", vec![group << 16 | 0x1234]), Did::Other("model", vec![0, group])];
            assert_eq!(stage::done(), if is_there { expected.to_vec() } else { Vec::new() });
        }
        assert!(is_complete());
    }
    assert!(acts > 1000);
}

thread_local! {
    /// The body of whom somebody holds.
    static HELD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
#[ignore = "needs the game"]
fn people_can_fly_and_are_about_to_land_in_the_same_way() {
    thread_local!(static ABLE: RefCell<(bool, f32)> = const { RefCell::new((false, 0.0)) });
    unsafe extern "win64" fn is_injured(_: Address, _: Address, place: *mut bool) -> bool {
        // SAFETY: the game passes a place for the answer.
        unsafe { place.write(ABLE.with_borrow(|able| able.0)) };
        true
    }
    unsafe extern "win64" fn health(_: Address, value: usize) -> f32 {
        assert_eq!(value, WINGS);
        ABLE.with_borrow(|able| able.1)
    }
    /// The list of actor values. Each is only its place.
    unsafe extern "win64" fn values() -> Address {
        let values = memory(0x400);
        put(values, WINGS, WINGS);
        values
    }
    const WINGS: usize = 0xd8;

    let mut game = game();
    let _restored = prepare(&mut game);
    let _able = stand_in! { game, 0x1_4006_b1f0 => values, };
    let mut choices = Choices::new(14);
    for _ in 0..20_000 {
        let both = Both::any(&game, &mut choices);
        let me = both.me;
        let landing = both.journey.as_ref().map_or(Landing::Any, Journey::landing);
        assert_eq!(call!(game, 0x1_40da_d340, (Address) -> u32, me), landing.number());
        let bits = both.flying.flight as u32;
        let race: Address = get(me, place::RACE);
        let flies = choices.one_in(2);
        put(race, 0x1a0, u32::from(flies) << 7);
        let cuts = Flying::is_in_the_way(flies, both.flying.cuts_ground, both.flying.flight);
        assert_eq!(call!(game, 0x1_40db_92f0, (Address) -> bool, me), cuts);
        assert_eq!(call!(game, 0x1_40dc_3cb0, (Address) -> bool, part(me, place::STATE)), bits == 3);

        let bits = choices.0.number() & ((1 << 9) - 1);
        put(me, place::STANCE, bits);
        let posture =
            Posture { may_fly: bits >> 8 & 1 != 0, is_flight_blocked: bits >> 5 & 1 != 0, ..Posture::default() };
        let able = (choices.one_in(3), choices.one_of(&[-1.0, 0.0, 0.1, 50.0]));
        ABLE.replace(able);
        stage::functions(me, 0x48, &[(0xa8 / 8, is_injured as *const c_void)]);
        stage::functions(me, 0x58, &[(1, health as *const c_void)]);
        let can_fly = Flying::can_fly(flies, able.0, &posture, able.1);
        assert_eq!(call!(game, 0x1_40d7_1c70, (Address) -> bool, me), can_fly);
        stage::done();
    }
}
