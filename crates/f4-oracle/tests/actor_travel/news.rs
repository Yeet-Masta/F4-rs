//! What somebody does about new paths, doors, collisions and the like.

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_ai::movement::{
    controller::messages::{Delivery, Legs},
    travel::{
        doors::{AtDoor, Opener, fades_before},
        facing::{FacingSettings, Head},
        news::{Collision, LegSignal, NewPath, NewsSettings, OnNewPath, Push, is_too_far_to_sit},
    },
};
use f4_core::maths::{AngleOrder, rotation::from_angles};
use f4_forms::FormId;
use f4_navigation::{Footing, PathPoint};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    original::{Address, Choices, MANY_USERS, answer, begin, call, get, is_complete, memory, object, put, registry},
    stage::{self, Actor, Did, ME, PLAYER, Restored, WARPS, functions, log, made, near_data, place, process, stand_in},
    strings,
};

/// Everything that the game asks here. Each test uses some of it.
#[derive(Clone, Debug, Default)]
struct Scene {
    fade: u32,
    plays_idle: bool,
    is_at_door: bool,
    is_locked_in: bool,
    is_last: bool,
    player_rests: bool,
    warned: Option<FormId>,
    at: AtDoor,
    shows: bool,
    opens: bool,
    door_distance: f32,
    exists: bool,
    collision: Option<Collision>,
    other: u32,
    other_is_ridden: bool,
    leads_player: bool,
    package: Option<u8>,
    mount: Option<u32>,
    /// What the player sits on, if anything, and whether one has to go there.
    seat: Option<bool>,
    head: Option<Head>,
    looks_at_somebody: bool,
}

thread_local! {
    static SCENE: RefCell<Scene> = RefCell::default();
    /// The cell of the actor for paths.
    static CELL: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn scene<R>(ask: impl FnOnce(&Scene) -> R) -> R {
    SCENE.with_borrow(ask)
}

fn someone(form: u32) -> Address {
    let someone = memory(0x1000);
    put(someone, place::FORM, form);
    put(someone, 0x28, MANY_USERS);
    someone
}

/// The player, who stays when a test forgets its objects.
fn player() -> Address {
    // SAFETY: the game has a pointer there.
    unsafe { *(PLAYER as *const Address) }
}

fn collision() -> Collision {
    scene(|scene| scene.collision).unwrap_or_else(|| std::process::abort())
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn fade(_: Address) -> u32 {
        scene(|scene| scene.fade)
    }

    pub unsafe extern "win64" fn show(_: Address, _: Address) {
        log("show", []);
    }

    pub unsafe extern "win64" fn variable(_: Address, variable: u32, to: *mut bool) -> bool {
        assert_eq!(variable, 0x13);
        // SAFETY: the game passes a place for the answer.
        unsafe { to.write(scene(|scene| scene.plays_idle)) };
        true
    }

    pub unsafe extern "win64" fn door_in_use(_: Address, handle: Address) -> Address {
        let (is_at_door, at) = scene(|scene| (scene.is_at_door, scene.at));
        // SAFETY: the game passes a place for a handle.
        unsafe { answer(handle, if is_at_door || at.is_opening { DOOR } else { 0 }) };
        handle
    }

    pub unsafe extern "win64" fn stop_idle(_: Address, _: Address, _: bool, _: bool) {
        log("stop idle", []);
    }

    pub unsafe extern "win64" fn is_locked_in(_: Address, _: Address) -> bool {
        scene(|scene| scene.is_locked_in)
    }

    pub unsafe extern "win64" fn cell_for_paths(_: Address, _: Address, cell: *mut Address) -> bool {
        // SAFETY: the game passes an empty smart pointer.
        unsafe { cell.write(ptr::with_exposed_provenance_mut(CELL.get())) };
        true
    }

    pub unsafe extern "win64" fn is_last(_: Address, _: Address) -> bool {
        scene(|scene| scene.is_last)
    }

    pub unsafe extern "win64" fn lock(_: Address, _: bool) {
        log("lock", []);
    }

    pub unsafe extern "win64" fn player_rests(_: Address) -> bool {
        scene(|scene| scene.player_rests || scene.at.player_rests)
    }

    pub unsafe extern "win64" fn find_warned(_: Address, finder: Address) {
        let warned = scene(|scene| scene.warned).map_or(ptr::null_mut(), |form| someone(form.0));
        put(finder, 8, warned);
    }

    /// A place of a package, without anything in it.
    pub unsafe extern "win64" fn no_place(at: Address) -> Address {
        put(at, 0, [0_usize; 4]);
        at
    }

    pub unsafe extern "win64" fn nothing() {}

    pub unsafe extern "win64" fn forget(_: Address) {
        log("forget", []);
    }

    pub unsafe extern "win64" fn warn(_: Address, whom: Address, _: Address) {
        log("warn", [get(whom, place::FORM)]);
    }

    pub unsafe extern "win64" fn watch(_: Address, _: Address) {
        log("watch", []);
    }

    pub unsafe extern "win64" fn get_up(_: Address, _: bool, _: bool, _: bool) {
        log("get up", []);
    }

    pub unsafe extern "win64" fn event(event: Address, _: Address, _: Address) -> Address {
        put(event, 0, [0_usize; 2]);
        event
    }

    pub unsafe extern "win64" fn tell_fighter(_: Address, _: Address) {
        log("fighter", []);
    }

    pub unsafe extern "win64" fn validate(_: Address, _: Address) {
        log("validate", []);
    }

    /// The handle of the door in all tests.
    const DOOR: u32 = 70;
    const SEAT: u32 = 71;

    pub unsafe extern "win64" fn kind_of_door(_: Address) -> u32 {
        // SAFETY: the game's own function, which takes nothing. Only the test that calls the game runs.
        unsafe { std::mem::transmute::<usize, unsafe extern "win64" fn() -> u32>(0x1_4077_7a40)() }
    }

    pub unsafe extern "win64" fn door(_: Address, handle: Address) -> Address {
        // SAFETY: the game passes a place for a handle.
        unsafe { answer(handle, DOOR) };
        handle
    }

    pub unsafe extern "win64" fn thing(handle: *const u32, thing: *mut Address) {
        // SAFETY: the game passes a handle and an empty smart pointer.
        let (handle, thing) = unsafe { (*handle, &mut *thing) };
        let found = match handle {
            DOOR if scene(|scene| scene.exists) => {
                let (door, base) = (someone(DOOR), memory(0x200));
                put(base, 0x130, u8::from(scene(|scene| scene.at.is_hidden)) << 1);
                put(door, 0xe0, base);
                door
            }
            SEAT => someone(SEAT),
            _ => ptr::null_mut(),
        };
        *thing = found;
    }

    pub unsafe extern "win64" fn person(handle: *const u32, person: *mut Address) {
        // SAFETY: as above.
        let (handle, place) = unsafe { (*handle, &mut *person) };
        assert_eq!(handle, scene(|scene| scene.other));
        let other = if handle == stage::PLAYER_FORM { player() } else { someone(handle) };
        put(other, 0x28, MANY_USERS);
        let way = collision().way;
        stage::actor(|actor| put(other, place::POSITION, (actor.position + way).to_array()));
        functions(other, place::STATE, &[(31, sprints as *const c_void)]);
        *place = other;
    }

    pub unsafe extern "win64" fn teleport(_: Address) -> Address {
        if scene(|scene| scene.at.leads_elsewhere) { ptr::dangling_mut() } else { ptr::null_mut() }
    }

    pub unsafe extern "win64" fn play_opening(_: Address, _: Address, action: u32, _: Address, _: Address) -> bool {
        log("play opening", [action]);
        scene(|scene| scene.shows)
    }

    pub unsafe extern "win64" fn remember(_: Address, _: Address, _: bool) {
        log("remember", []);
    }

    pub unsafe extern "win64" fn open(_: Address, _: Address, _: Address, _: u32, _: bool, _: bool, _: bool) -> bool {
        log("open", []);
        scene(|scene| scene.opens)
    }

    pub unsafe extern "win64" fn leads_player(_: Address) -> bool {
        scene(|scene| scene.leads_player || scene.at.leads_player)
    }

    pub unsafe extern "win64" fn door_distance(_: Address) -> f32 {
        scene(|scene| scene.door_distance)
    }

    pub unsafe extern "win64" fn fade_out(_: Address, _: Address, _: u32, _: bool) {
        log("fade out", []);
    }

    pub unsafe extern "win64" fn responds(_: Address, _: Address, _: Address) -> bool {
        true
    }

    pub unsafe extern "win64" fn package(_: Address) -> Address {
        let (package, at) = scene(|scene| (scene.package, scene.at));
        let Some(kind) = package else { return ptr::null_mut() };
        let package = memory(0x100);
        put(package, 0x24, kind);
        put(package, 0xc0, if at.is_warning { 0x31_u32 } else { 7 });
        package
    }

    pub unsafe extern "win64" fn bumped(_: Address) -> i32 {
        if collision().is_bumped { 0 } else { -1 }
    }

    pub unsafe extern "win64" fn set_bumped(_: Address, kind: u32) {
        log("bumped", [kind]);
    }

    pub unsafe extern "win64" fn set_direction(_: Address, direction: f32) {
        log("direction", [direction.to_bits()]);
    }

    pub unsafe extern "win64" fn react(_: Address, kind: u32) {
        log("react", [kind]);
    }

    pub unsafe extern "win64" fn is_ridden(_: Address) -> bool {
        scene(|scene| scene.other_is_ridden)
    }

    pub unsafe extern "win64" fn mount(_: Address, mount: *mut Address) -> bool {
        // The same object as the one that they ran into, if it is that one.
        let found = scene(|scene| scene.mount).map_or(ptr::null_mut(), |form| {
            if form == scene(|scene| scene.other) { OTHER.get() } else { someone(form) }
        });
        // SAFETY: the game passes an empty smart pointer.
        unsafe { mount.write(found) };
        !found.is_null()
    }

    pub unsafe extern "win64" fn speed(_: Address) -> f32 {
        collision().speed
    }

    pub unsafe extern "win64" fn sprints(_: Address) -> bool {
        collision().other_sprints
    }

    pub unsafe extern "win64" fn follows(_: Address, _: Address) -> bool {
        collision().follows_player
    }

    pub unsafe extern "win64" fn stumble(_: Address, _: Address, is_large: bool, _: bool) {
        log("stumble", [is_large.into()]);
    }

    pub unsafe extern "win64" fn notice(_: Address, _: Address, _: Address) {
        log("notice", []);
    }

    pub unsafe extern "win64" fn set_number(_: Address, name: *const *const std::ffi::c_char, number: u32) {
        // SAFETY: the game passes a text of the stand-ins.
        log("number", [strings::name(unsafe { *name }), number]);
    }

    pub unsafe extern "win64" fn hold_events(_: Address, holds: bool) {
        log("hold events", [holds.into()]);
    }

    pub unsafe extern "win64" fn seat(_: Address, handle: Address) -> Address {
        let has_seat = scene(|scene| scene.seat.is_some());
        // SAFETY: the game passes a place for a handle.
        unsafe { answer(handle, if has_seat { SEAT } else { 0 }) };
        handle
    }

    pub unsafe extern "win64" fn goes_to_seat(_: Address) -> bool {
        scene(|scene| scene.seat) == Some(true)
    }

    pub unsafe extern "win64" fn head(_: Address) -> Address {
        scene(|scene| scene.head).map_or(ptr::null_mut(), |head| {
            let node = memory(0x200);
            // Rows of the original's matrix have room for four numbers each.
            let rows = from_angles(AngleOrder::Zxy, Vec3::Z * head.heading).to_cols_array_2d();
            rows.into_iter().enumerate().for_each(|(row, numbers)| put(node, 0x70 + 16 * row, numbers));
            put(node, 0xa0, head.position.to_array());
            node
        })
    }

    pub unsafe extern "win64" fn head_speed(_: Address) -> f32 {
        scene(|scene| scene.head).map_or(0.0, |head| head.speed)
    }

    pub unsafe extern "win64" fn looks_at(_: Address) -> bool {
        scene(|scene| scene.looks_at_somebody)
    }

    pub unsafe extern "win64" fn named_variable(_: Address, _: Address, to: *mut bool) -> bool {
        // SAFETY: the game passes a place for the answer.
        unsafe { to.write(scene(|scene| scene.head).is_some_and(|head| head.is_out_of_reach)) };
        true
    }
}

thread_local! {
    /// Whom somebody ran into, once the game has asked for them.
    static OTHER: std::cell::Cell<Address> = const { std::cell::Cell::new(ptr::null_mut()) };
}

/// [`answers::person`], which also remembers whom it gave.
unsafe extern "win64" fn person(handle: *const u32, person: *mut Address) {
    // SAFETY: the same arguments.
    unsafe {
        answers::person(handle, person);
        OTHER.set(*person);
    }
}

fn prepare(game: &mut Game) -> [Restored; 3] {
    let player: Address = vec![0_u128; 0x200].leak().as_mut_ptr().cast();
    put(player, place::FORM, stage::PLAYER_FORM);
    let loading: Address = vec![0_u128; 0x100].leak().as_mut_ptr().cast();
    // SAFETY: the game has pointers there. The second is who loads saves.
    unsafe {
        *game.global::<Address>(PLAYER) = player;
        *game.global::<Address>(LOADS) = loading;
    }
    let (body, strings) = (stage::prepare(game), strings::prepare(game));
    let others = stand_in! { *game,
        0x1_40e4_4ad0 => answers::fade,
        0x1_40e4_5170 => answers::show,
        0x1_40e3_cc90 => answers::door_in_use,
        0x1_40e3_58c0 => answers::stop_idle,
        0x1_403b_38d0 => answers::is_locked_in,
        0x1_4076_c130 => answers::cell_for_paths,
        0x1_403b_39a0 => answers::is_last,
        0x1_403b_55f0 => answers::lock,
        0x1_40e9_9520 => answers::player_rests,
        0x1_406e_93f0 => answers::find_warned,
        0x1_406a_b230 => answers::no_place,
        0x1_4072_68b0 => answers::nothing,
        0x1_40da_eec0 => answers::forget,
        0x1_40d8_1840 => answers::warn,
        0x1_40e0_eaa0 => answers::get_up,
        0x1_408b_f4a0 => answers::event,
        0x1_40dd_be10 => answers::tell_fighter,
        0x1_4077_89b0 => answers::door,
        0x1_4000_ac90 => answers::thing,
        0x1_4002_3740 => person,
        0x1_4047_fc20 => answers::teleport,
        0x1_40e3_52d0 => answers::play_opening,
        0x1_40e3_ccc0 => answers::remember,
        0x1_4040_c750 => answers::open,
        0x1_40da_7080 => answers::leads_player,
        0x1_40e4_4b80 => answers::fade_out,
        0x1_40e7_2bb0 => answers::package,
        0x1_40e4_48b0 => answers::bumped,
        0x1_40e4_4890 => answers::set_bumped,
        0x1_40e4_7900 => answers::set_direction,
        0x1_40e4_7550 => answers::react,
        0x1_404d_e3d0 => answers::is_ridden,
        0x1_40e0_f2c0 => answers::mount,
        0x1_40da_6f10 => answers::follows,
        0x1_40d8_0dc0 => answers::stumble,
        0x1_40e4_4810 => answers::notice,
        0x1_4081_d3f0 => answers::set_number,
        0x1_40e4_7b10 => answers::hold_events,
        0x1_40e7_5370 => answers::seat,
        0x1_4031_5340 => answers::goes_to_seat,
        0x1_40e7_8520 => answers::head,
        0x1_40e3_c5b0 => answers::looks_at,
    };
    [body, strings, others]
}

/// Where the game has the address of what loads saves.
const LOADS: usize = 0x1_45a7_3360;

fn did(name: &'static str, numbers: &[u32]) -> Did {
    Did::Other(name, numbers.to_vec())
}

#[test]
#[ignore = "needs the game"]
fn new_paths_have_the_same_consequences() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let mut choices = Choices::new(21);
    for _ in 0..40_000 {
        begin();
        let actor = Actor::any(&mut choices);
        let mut flag = |one_in| choices.one_in(one_in);
        let [thinks, is_near, plays_idle, is_at_door, is_locked_in, is_last, player_rests, needs_start, is_loading] =
            [10, 2, 2, 3, 2, 2, 2, 2, 3].map(&mut flag);
        let [fights, leaves, is_room, faded, at_door] = [2, 2, 2, 2, 2].map(&mut flag);
        let thinks = !thinks;
        let warned = flag(2).then_some(FormId(80));
        let interacting = choices.0.below(4);
        SCENE.replace(Scene {
            fade: if faded { 2 } else { choices.0.below(2) },
            plays_idle,
            is_at_door,
            is_locked_in,
            is_last,
            player_rests,
            warned,
            ..Scene::default()
        });
        let me = made(
            &actor,
            &[(0x990 / 8, answers::validate as *const c_void)],
            &[(WARPS, object(&[(2, answers::watch as *const c_void)]))],
        );
        functions(me, 0x48, &[(0x88 / 8, answers::variable as *const c_void)]);
        put(process(me), place::LEVEL, if is_near { 0_u8 } else { 1 + choices.0.below(3) as u8 });
        put(near_data(me), 0x57f, at_door);
        if !thinks {
            put(me, place::PROCESS, ptr::null_mut::<c_void>());
        }
        put(me, place::STANCE, interacting << 18);
        put(me, place::FIGHTER, if fights { memory(0x200) } else { ptr::null_mut() });
        let cell = memory(0x100);
        put(cell, 0x40, u8::from(is_room));
        put(me, place::CELL, cell);
        // SAFETY: the test has put an object there.
        put(unsafe { *game.global::<Address>(LOADS) }, 0x360, u32::from(is_loading) << 1);

        let (here, there) = (object(&[]), object(&[]));
        CELL.set(here.expose_provenance());
        let (message, request) = (memory(0x40), object(&[]));
        put(request, 0x78, if leaves { there } else { here });
        put(request, 0x139, needs_start);
        put(message, 0x10, request);
        call!(game, 0x1_40db_1a00, (Address, Address) -> u32, me, message);

        let path = NewPath {
            is_near: is_near && thinks,
            thinks,
            vanished_at_door: faded && at_door,
            plays_idle: plays_idle && !is_at_door,
            leaves_locked_room: is_room && is_locked_in && is_last && leaves,
            must_warn: warned.filter(|_| player_rests),
            uses_furniture: interacting == 2,
            needs_start,
            is_loading,
            fights,
        };
        let mut ours = Vec::new();
        for deed in path.deeds() {
            match deed {
                OnNewPath::ShowAgain => ours.push(did("show", &[])),
                OnNewPath::StopIdle => ours.push(did("stop idle", &[])),
                OnNewPath::LockRoom => ours.push(did("lock", &[])),
                OnNewPath::Warn(whom) => ours.extend([did("forget", &[]), did("warn", &[whom.0])]),
                OnNewPath::BeginWatching => ours.push(did("watch", &[])),
                OnNewPath::GetUp => ours.push(did("get up", &[])),
                OnNewPath::TellFighter => ours.push(did("fighter", &[])),
            }
        }
        ours.push(did("validate", &[]));
        assert_eq!(ours, stage::done(), "{path:?}");
        assert!(is_complete());
    }
}

/// Somebody at a door, who writes down what they do as the game does.
struct Ours<'a> {
    scene: &'a Scene,
    done: Vec<Did>,
    has_failed: bool,
}

impl Opener for Ours<'_> {
    fn play_opening(&mut self) -> bool {
        // `ActionActivate`.
        self.done.push(did("play opening", &[0x2b]));
        if self.scene.shows {
            self.done.push(did("remember", &[]));
        }
        self.scene.shows
    }

    fn open(&mut self) -> bool {
        self.done.push(did("open", &[]));
        self.scene.opens
    }

    fn note_failure(&mut self) {
        self.has_failed = true;
    }

    fn forget_path(&mut self) {
        self.done.push(did("forget", &[]));
    }
}

#[test]
#[ignore = "needs the game"]
fn people_go_through_doors_in_the_same_way() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let mut choices = Choices::new(22);
    for _ in 0..40_000 {
        begin();
        let actor = Actor::any(&mut choices);
        let mut flag = |one_in| choices.one_in(one_in);
        let [is_warning, is_opening, is_near, player_rests, leads_elsewhere, is_hidden, leads_player] =
            [6, 6, 2, 4, 2, 3, 3].map(&mut flag);
        let at = AtDoor { is_warning, is_opening, is_near, player_rests, leads_elsewhere, is_hidden, leads_player };
        let [shows, opens, exists, is_shown] = [2, 2, 2, 2].map(&mut flag);
        let door_distance = choices.one_of(&[-1.0, 0.0, 0.5, 300.0]);
        let scene = Scene {
            at,
            shows,
            opens,
            exists: exists || !choices.one_in(6),
            package: (is_warning || choices.one_in(2)).then_some(3),
            fade: u32::from(!is_shown),
            door_distance,
            ..Scene::default()
        };
        SCENE.replace(scene.clone());
        let me = made(&actor, &[], &[]);
        put(process(me), place::LEVEL, u8::from(!is_near));
        put(near_data(me), 0x57f, true);
        let (message, door) = (
            memory(0x40),
            object(&[(1, answers::kind_of_door as *const c_void), (14, answers::door_distance as *const c_void)]),
        );
        put(message, 0x10, door);

        let goes_on = call!(game, 0x1_40db_1240, (Address, Address) -> u32, me, message);
        let mut ours = Ours { scene: &scene, done: Vec::new(), has_failed: false };
        let delivery = if scene.exists { at.go_through(&mut ours) } else { Delivery::GoesOn };
        assert_eq!(goes_on, u32::from(delivery == Delivery::GoesOn), "{scene:?}");
        assert_eq!(ours.done, stage::done(), "{scene:?}");
        assert_eq!(get::<u32>(me, place::FLAGS) >> 27 & 1, u32::from(ours.has_failed));
        // They are not on the way to the door any more.
        assert!(!get::<bool>(near_data(me), 0x57f));

        call!(game, 0x1_40db_22d0, (Address, Address) -> u32, me, message);
        let fades = fades_before(door_distance, is_shown);
        assert_eq!(stage::done().len(), usize::from(fades));
        assert_eq!(get::<bool>(near_data(me), 0x57f), fades);
        assert!(is_complete());
    }
}

#[test]
#[ignore = "needs the game"]
fn people_run_into_each_other_in_the_same_way() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let mut choices = Choices::new(23);
    for _ in 0..40_000 {
        begin();
        let actor = Actor::any(&mut choices);
        let way = match choices.0.below(4) {
            0 => Vec3::Z * 5.0,
            1 => Vec3::new(0.0, choices.between(-50.0, 50.0), 0.0),
            _ => choices.vector(100.0),
        };
        // The game adds and takes away again, and so does the test.
        let way = actor.position + way - actor.position;
        let mut flag = |one_in| choices.one_in(one_in);
        let [is_bumped, gets_aside, other_sprints, follows_player, other_is_ridden, by_script, leads_player, is_it] =
            [2, 3, 3, 3, 2, 3, 3, 2].map(&mut flag);
        let other = if flag(2) { stage::PLAYER_FORM } else { 90 };
        let mount = flag(2).then(|| if is_it { 90 } else { 91 });
        let is_their_mount = other_is_ridden && mount == Some(other);
        let is_player = other == stage::PLAYER_FORM && !by_script && !leads_player || is_their_mount;
        let speed = choices.one_of(&[0.0, 599.0, 600.0, 700.0]);
        let collision = Collision {
            way,
            heading: actor.angles.z,
            speed,
            is_bumped,
            gets_aside,
            is_player,
            other_sprints,
            follows_player,
        };
        SCENE.replace(Scene {
            collision: Some(collision),
            other,
            other_is_ridden,
            leads_player,
            mount,
            package: if gets_aside { Some(0x20) } else { choices.one_in(2).then_some(0x12) },
            ..Scene::default()
        });
        put(player(), 0xdfe, u8::from(by_script) << 1);
        let me = made(&actor, &[(0x980 / 8, answers::responds as *const c_void)], &[]);
        functions(me, place::STATE, &[(5, answers::speed as *const c_void)]);
        put(me, place::LIFE, 0_u32);
        let message = memory(0x40);
        put(message, 0x10, other);
        call!(game, 0x1_40db_1730, (Address, Address) -> u32, me, message);

        let mut ours = Vec::new();
        if let Some(stumble) = collision.stumble(&NewsSettings::default()) {
            if !is_bumped {
                ours.push(did("bumped", &[0]));
            }
            ours.extend([did("direction", &[stumble.direction.to_bits()]), did("react", &[14])]);
            match stumble.reaction {
                Some(Push::Large) => {
                    assert_eq!(stumble.push, Some(Push::Large));
                    ours.extend([did("bumped", &[1]), did("stumble", &[1])]);
                }
                Some(Push::Small) => ours.push(did("notice", &[])),
                None => {}
            }
            if stumble.reaction != Some(Push::Large) {
                assert_eq!(stumble.push, (!is_bumped).then_some(Push::Small));
            }
        }
        assert_eq!(ours, stage::done(), "{collision:?}");
        assert!(is_complete());
    }
}

#[test]
#[ignore = "needs the game"]
fn legs_change_their_direction_in_the_same_way() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let mut choices = Choices::new(24);
    for _ in 0..10_000 {
        begin();
        let me = made(&Actor::any(&mut choices), &[], &[]);
        let heading = choices.between(-8.0, 8.0);
        let (number, legs) = choices.one_of(&[
            (0, Legs::Keep(heading)),
            (1, Legs::BlendInto(heading)),
            (2, Legs::Release),
            (4, Legs::Turn),
        ]);
        let message = memory(0x40);
        put(message, 0x10, number);
        put(message, 0x14, heading);
        call!(game, 0x1_40db_1f70, (Address, Address) -> u32, me, message);

        /// It comes before other actions.
        const PRIORITY: u32 = 2;
        let signal = LegSignal::of(legs);
        let number = |name: Option<&str>| name.map_or(0, |name| strings::number(name.as_bytes()));
        let variable = signal.variable.map(|(name, quarter)| did("number", &[number(Some(name)), quarter]));
        let play = did("play", &[signal.action, PRIORITY, 0, number(signal.event)]);
        let holds = signal.holds_events.map(|holds| did("hold events", &[holds.into()]));
        let ours: Vec<_> = variable.into_iter().chain([play]).chain(holds).collect();
        assert_eq!(ours, stage::done(), "{legs:?}");
        assert!(is_complete());
    }
}

#[test]
#[ignore = "needs the game"]
fn the_player_gives_up_the_same_ways_to_furniture() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let mut choices = Choices::new(25);
    let mut counts = [0; 2];
    for _ in 0..10_000 {
        begin();
        let seat = choices.one_in(6).then_some(false).or_else(|| (!choices.one_in(6)).then_some(true));
        SCENE.replace(Scene { seat, ..Scene::default() });
        let me = made(&Actor::any(&mut choices), &[], &[]);
        let mut position = choices.vector(5000.0);
        let points: Vec<_> = (0..choices.0.below(9))
            .map(|_| {
                position += choices.vector(120.0);
                PathPoint {
                    footing: Footing::Unknown,
                    position,
                    tangent: Vec3::ZERO,
                    is_in_water: false,
                    action: None,
                    is_not_loaded: false,
                }
            })
            .collect();
        let (message, path, nodes) = (memory(0x40), memory(0xb0), memory(0x48 * points.len().max(1)));
        points.iter().enumerate().for_each(|(number, point)| put(nodes, 0x48 * number, point.position.to_array()));
        put(path, 0x90, nodes);
        put(path, 0xa0, points.len() as u32);
        put(message, 0x18, path);
        call!(game, 0x1_40ec_1e70, (Address, Address), me, message);
        let gives_up = seat == Some(true) && is_too_far_to_sit(&points, &NewsSettings::default());
        counts[usize::from(gives_up)] += 1;
        assert_eq!(stage::done().len(), usize::from(gives_up));
    }
    assert!(counts.iter().all(|count| *count > 500), "{counts:?}");
}

#[test]
#[ignore = "needs the game"]
fn people_look_at_each_other_in_the_same_way() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let mut choices = Choices::new(26);
    for _ in 0..40_000 {
        begin();
        let position = choices.vector(500.0);
        let speed = choices.one_of(&[0.0, 4.9, 5.0, 100.0]);
        // Many look close to one of the limits.
        let target = if choices.one_in(30) { position + Vec3::Z } else { position + choices.vector(300.0) };
        let way = target - position;
        let off = choices.one_of(&[9.9_f32, 10.1, 79.9, 80.1, 170.0]) * choices.one_of(&[-1.0, 1.0]);
        let heading = way.x.atan2(way.y) + off.to_radians();
        let uses_head = choices.one_in(2);
        let looks_at_somebody = choices.one_in(2);
        let is_strained = choices.one_in(2);
        let head = Head { position, heading, speed, is_out_of_reach: is_strained };
        SCENE.replace(Scene { head: Some(head), looks_at_somebody, ..Scene::default() });
        let moves = object(&[(1, answers::head_speed as *const c_void)]);
        let me = made(&Actor::any(&mut choices), &[], &[(0x1_4659_4b18, moves)]);
        functions(me, 0x48, &[(0xa8 / 8, answers::named_variable as *const c_void)]);
        let race: Address = get(me, place::RACE);
        put(race, 0x1a0, u32::from(uses_head) << 15);
        let other = memory(0x100);
        put(other, place::POSITION, target.to_array());
        let theirs = call!(game, 0x1_40d7_3430, (Address, Address) -> bool, me, other);
        let head = Head { is_out_of_reach: is_strained && looks_at_somebody && uses_head, ..head };
        assert_eq!(head.looks_at(target, &FacingSettings::default()), theirs, "{head:?} {target}");
    }
}
