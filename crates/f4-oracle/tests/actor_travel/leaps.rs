//! People who are put to other places, and followers of a player who goes to jail.

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_ai::movement::travel::{
    jail::{Companion, JailOrder},
    leap::{Arrival, Leap, LeapDeed, Leaper, warp},
};
use f4_forms::{FormId, Link, cell::Cell, location::Location, navmesh::Place};
use f4_navigation::follow::Warp;
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    original::{Address, Choices, MANY_USERS, begin, call, get, is_complete, memory, object, put},
    stage::{self, Actor, Did, PLAYER, Restored, functions, log, made, place, stand_in},
};

/// What somebody is like who is put elsewhere. Worlds, locations and cells are numbers, and 0 is none.
#[derive(Clone, Debug, Default)]
struct Scene {
    follows: bool,
    is_exempt: bool,
    is_closed: bool,
    is_seated: bool,
    seat_comes_along: bool,
    roll: f32,
    /// The world and the location, before and after they have moved.
    before: [usize; 2],
    after: [usize; 2],
    is_in_sky: bool,
    /// The cell that they get to, and whether it is loaded.
    cell: usize,
    is_loaded: bool,
    player_travels: bool,
    has_moved: bool,
    companions: Vec<Companion>,
    /// Who rides on them, by their forms. 0 is a seat without anybody.
    passengers: Option<Vec<u32>>,
    procedure: Option<u32>,
}

thread_local! {
    static SCENE: RefCell<Scene> = RefCell::default();
}

fn scene<R>(ask: impl FnOnce(&mut Scene) -> R) -> R {
    SCENE.with_borrow_mut(ask)
}

fn now(scene: &Scene) -> [usize; 2] {
    if scene.has_moved { scene.after } else { scene.before }
}

fn bits(vector: Vec3) -> [u32; 3] {
    (vector + 0.0).to_array().map(f32::to_bits)
}

/// Where the sky and the other cells of a world begin among the numbers of cells.
const SKY: usize = 0x100;
const GROUND: usize = 0x200;

mod answers {
    use super::*;

    pub unsafe extern "win64" fn follows(_: Address, _: Address) -> bool {
        scene(|scene| scene.follows)
    }

    pub unsafe extern "win64" fn is_exempt(_: Address) -> bool {
        scene(|scene| scene.is_exempt)
    }

    pub unsafe extern "win64" fn is_closed(_: Address) -> bool {
        scene(|scene| scene.is_closed)
    }

    pub unsafe extern "win64" fn sits(_: Address) -> u32 {
        scene(|scene| if scene.is_seated { 3 } else { 0 })
    }

    pub unsafe extern "win64" fn seat_comes_along(_: Address) -> bool {
        scene(|scene| scene.seat_comes_along)
    }

    pub unsafe extern "win64" fn get_up(_: Address, _: bool, _: bool, _: bool) {
        log("get up", []);
    }

    pub unsafe extern "win64" fn stand(_: Address, _: Address, _: bool) {
        log("stand", []);
    }

    pub unsafe extern "win64" fn world(_: Address) -> usize {
        scene(|scene| now(scene)[0])
    }

    pub unsafe extern "win64" fn location(_: Address) -> usize {
        scene(|scene| now(scene)[1])
    }

    pub unsafe extern "win64" fn go(_: Address, position: *const [f32; 3], _: bool) {
        // SAFETY: the game passes a position.
        log("move", bits(unsafe { *position }.into()));
    }

    pub unsafe extern "win64" fn sky(_: Address) -> usize {
        scene(|scene| if scene.cell == 0 { 0 } else { SKY + scene.cell })
    }

    pub unsafe extern "win64" fn ground(_: Address, _: Address) -> usize {
        scene(|scene| if scene.cell == 0 { 0 } else { GROUND + scene.cell })
    }

    pub unsafe extern "win64" fn roll(_: Address) -> f32 {
        scene(|scene| scene.roll)
    }

    pub unsafe extern "win64" fn turn(_: Address, angles: *const [f32; 3]) {
        // SAFETY: the game passes three angles.
        log("turn", bits(unsafe { *angles }.into()));
    }

    pub unsafe extern "win64" fn is_loaded(_: Address, cell: usize, _: bool) -> bool {
        scene(|scene| cell != 0 && scene.is_loaded)
    }

    pub unsafe extern "win64" fn doubt(_: Address) {
        log("doubt", []);
    }

    pub unsafe extern "win64" fn enter(_: Address, room: Address, world: Address) {
        scene(|scene| scene.has_moved = true);
        log("enter", [room, world].map(|place| if place.is_null() { 0 } else { get(place, 0x14) }));
    }

    pub unsafe extern "win64" fn tell_location(_: *const Address, old: usize, _: usize) {
        log("tell location", [old as u32]);
    }

    pub unsafe extern "win64" fn move_model(_: Address, _: Address, cell: usize) {
        // Rooms are objects in the test, and have their number.
        let room = || get(ptr::with_exposed_provenance_mut(cell), 0x14);
        log("model", [if cell < 0x1000 { cell as u32 } else { room() }]);
    }

    pub unsafe extern "win64" fn forget(_: Address) {
        log("forget", []);
    }

    pub unsafe extern "win64" fn stop_fighting(_: Address, _: Address) {
        log("stop fighting", []);
    }

    pub unsafe extern "win64" fn end_interruption(_: Address, _: bool) {
        log("end interruption", []);
    }

    pub unsafe extern "win64" fn catch_up(_: Address) {
        log("catch up", []);
    }

    pub unsafe extern "win64" fn choose(_: Address, _: Address, _: bool) {
        log("choose", []);
    }

    pub unsafe extern "win64" fn clear(_: Address) {
        log("clear", []);
    }

    pub unsafe extern "win64" fn forget_trouble(_: Address) {
        log("forget trouble", []);
    }

    pub unsafe extern "win64" fn part(controller: Address, name: usize) -> Address {
        assert_eq!(name, 0x1_4659_4988);
        controller
    }

    // For the jail.

    fn companion(who: Address) -> (u32, Companion) {
        let number = get::<u32>(who, place::FORM);
        (number, scene(|scene| scene.companions[number as usize]))
    }

    pub unsafe extern "win64" fn person(handle: *const u32, person: *mut Address) {
        let who = memory(0x1000);
        // SAFETY: the game passes a handle and an empty smart pointer.
        unsafe {
            put(who, place::FORM, *handle - 1);
            person.write(who);
        }
        put(who, 0x28, MANY_USERS);
        let process = memory(0x100);
        put(process, 0, who);
        put(who, place::PROCESS, process);
    }

    pub unsafe extern "win64" fn follows_player(_: Address, who: Address) -> bool {
        companion(who).1.follows_player
    }

    pub unsafe extern "win64" fn go_through_door(who: Address, _: Address, _: bool) {
        log("through", [companion(who).0]);
    }

    pub unsafe extern "win64" fn level(_: Address) -> u32 {
        0
    }

    pub unsafe extern "win64" fn waits(who: Address) -> bool {
        companion(who).1.waits
    }

    pub unsafe extern "win64" fn package(process: Address) -> Address {
        let (number, companion) = companion(get(process, 0));
        let package = memory(0x100);
        put(package, 0x22, u8::from(companion.package_waits));
        put(package, 0x80, number);
        package
    }

    pub unsafe extern "win64" fn teleport(door: Address) -> Address {
        door
    }

    pub unsafe extern "win64" fn inside(_: *const u32, door: *mut Address) {
        let inside = memory(0x1000);
        put(inside, 0x28, MANY_USERS);
        // SAFETY: the game passes an empty smart pointer.
        unsafe { door.write(inside) };
    }

    // For the end of a path.

    pub unsafe extern "win64" fn interruption(_: Address) -> Address {
        scene(|scene| scene.procedure).map_or(ptr::null_mut(), |procedure| {
            let package = memory(0x100);
            put(package, 0xc0, procedure);
            package
        })
    }

    pub unsafe extern "win64" fn is_ridden(_: Address) -> bool {
        scene(|scene| scene.passengers.is_some())
    }

    /// The list of who rides on somebody.
    pub unsafe extern "win64" fn interactions(_: Address) -> Address {
        let passengers = scene(|scene| scene.passengers.clone()).unwrap();
        let (list, all) = (memory(0x40), memory(0x40));
        for (number, form) in passengers.iter().enumerate() {
            let interaction = object(&[]);
            put(interaction, 0x100, *form);
            put(all, 8 * number, interaction);
        }
        put(list, 0x18, all);
        put(list, 0x28, passengers.len() as u32);
        list
    }

    pub unsafe extern "win64" fn passenger(interaction: Address, who: *mut Address) -> bool {
        let form: u32 = get(interaction, 0x100);
        if form != 0 {
            let passenger = memory(0x1000);
            put(passenger, place::FORM, form);
            put(passenger, 0x28, MANY_USERS);
            // SAFETY: the game passes an empty smart pointer.
            unsafe { who.write(passenger) };
        }
        form != 0
    }

    pub unsafe extern "win64" fn kind_of_cell(_: Address) -> u32 {
        7
    }

    pub unsafe extern "win64" fn world_of_cell(cell: Address) -> u64 {
        get::<u32>(cell, 0x10).into()
    }

    pub unsafe extern "win64" fn room_of_cell(cell: Address) -> u64 {
        get::<u32>(cell, 0x14).into()
    }

    /// What both functions that put people elsewhere are told.
    unsafe fn put_there(name: &'static str, who: Address, to: *const [f32; 3], angles: [f32; 2], rest: [u32; 5]) {
        // SAFETY: the game passes a position.
        let position = unsafe { *to }.map(f32::to_bits);
        log(name, [get(who, place::FORM)].into_iter().chain(position).chain(angles.map(f32::to_bits)).chain(rest));
    }

    pub unsafe extern "win64" fn put_elsewhere(
        who: Address,
        to: *const [f32; 3],
        heading: f32,
        pitch: f32,
        room: u32,
        world: u32,
        starts_anew: bool,
        with_mount: bool,
        ignores_bans: bool,
    ) {
        let rest = [room, world, starts_anew.into(), with_mount.into(), ignores_bans.into()];
        // SAFETY: as the game passes them.
        unsafe { put_there("put", who, to, [heading, pitch], rest) };
    }

    pub unsafe extern "win64" fn put_followers(
        who: Address,
        to: *const [f32; 3],
        heading: f32,
        pitch: f32,
        room: u32,
        world: u32,
        keep_distance: bool,
        even_if_seen: bool,
    ) {
        let rest = [room, world, keep_distance.into(), even_if_seen.into(), 0];
        // SAFETY: as the game passes them.
        unsafe { put_there("followers", who, to, [heading, pitch], rest) };
    }

    pub unsafe extern "win64" fn position(door: Address) -> Address {
        door
    }

    pub unsafe extern "win64" fn distance_squared(who: Address, _: Address) -> f32 {
        let distance = companion(who).1.distance_inside.unwrap_or(f32::MAX);
        distance * distance
    }

    pub unsafe extern "win64" fn set_waiting(package: Address, waits: bool) {
        assert!(!waits);
        log("stop waiting", [get(package, 0x80)]);
    }
}

fn prepare(game: &mut Game) -> [Restored; 2] {
    let player: Address = vec![0_u128; 0x200].leak().as_mut_ptr().cast();
    // SAFETY: the game has a pointer there.
    unsafe { *game.global::<Address>(PLAYER) = player };
    let body = stage::prepare(game);
    let others = stand_in! { *game,
        0x1_40da_6f10 => answers::follows,
        0x1_40d7_7bf0 => answers::is_exempt,
        0x1_4049_31d0 => answers::is_closed,
        0x1_403b_5780 => answers::is_closed,
        0x1_40e0_efa0 => answers::seat_comes_along,
        0x1_40e0_eaa0 => answers::get_up,
        0x1_40e7_43e0 => answers::stand,
        0x1_4040_f290 => answers::world,
        0x1_4040_eff0 => answers::location,
        0x1_4049_68a0 => answers::sky,
        0x1_4049_3df0 => answers::ground,
        0x1_40e7_3a90 => answers::roll,
        0x1_40da_8ba0 => answers::turn,
        0x1_400f_73a0 => answers::is_loaded,
        0x1_4008_fbc0 => answers::doubt,
        0x1_4040_d170 => answers::enter,
        0x1_4043_4c70 => answers::tell_location,
        0x1_40d5_b990 => answers::move_model,
        0x1_40f1_f820 => answers::forget,
        0x1_40d5_9d60 => answers::stop_fighting,
        0x1_40d8_92e0 => answers::end_interruption,
        0x1_40e2_9120 => answers::catch_up,
        0x1_40e2_8f80 => answers::choose,
    };
    [body, others]
}

/// The same person for the port.
struct Ours {
    scene: Scene,
    thinks: bool,
    is_steered: bool,
    done: Vec<Did>,
}

impl Ours {
    fn did(&mut self, name: &'static str, numbers: &[u32]) {
        self.done.push(Did::Other(name, numbers.to_vec()));
    }
}

impl Leaper for Ours {
    fn act(&mut self, deed: LeapDeed) {
        match deed {
            LeapDeed::GetUp => self.did("get up", &[]),
            LeapDeed::Stand => self.did("stand", &[]),
            LeapDeed::Move(position) => self.did("move", &bits(position)),
            LeapDeed::Turn(angles) => self.did("turn", &bits(angles)),
            LeapDeed::DoubtPlace => self.did("doubt", &[]),
            LeapDeed::Enter(place) => {
                self.scene.has_moved = true;
                match place {
                    Place::Cell(room) => self.did("enter", &[room.unwrap().id.0, 0]),
                    Place::World { world, .. } => self.did("enter", &[0, world.id.0]),
                }
            }
            LeapDeed::TellLocation(old) => self.did("tell location", &[old.map_or(0, |old| old.id.0)]),
            LeapDeed::MoveModel(cell) => self.did("model", &[cell.id.0]),
            LeapDeed::ForgetPath => self.did("forget", &[]),
            LeapDeed::StopFighting => self.did("stop fighting", &[]),
            LeapDeed::EndInterruption => self.did("end interruption", &[]),
            LeapDeed::CatchUp => self.did("catch up", &[]),
            LeapDeed::ChoosePackage => self.did("choose", &[]),
            LeapDeed::ClearController => self.did("clear", &[]),
            LeapDeed::ForgetTrouble => self.did("forget trouble", &[]),
        }
    }

    fn is_banned(&self, _: Place) -> bool {
        self.scene.follows && !self.scene.is_exempt && self.scene.is_closed
    }

    fn has_to_get_up(&self) -> bool {
        self.scene.is_seated && !self.scene.seat_comes_along
    }

    fn thinks(&self) -> bool {
        self.thinks
    }

    fn is_steered(&self) -> bool {
        self.is_steered
    }

    fn roll(&self) -> f32 {
        self.scene.roll
    }

    fn surroundings(&self) -> (Option<Place>, Option<Link<Location>>) {
        let id = |number: usize| (number != 0).then_some(FormId(number as u32));
        let [world, location] = now(&self.scene);
        // Where they are in the world does not matter.
        let place = match id(world) {
            Some(world) => Place::World { world: Link::new(world), x: i16::from(self.scene.has_moved), y: 0 },
            None => Place::Cell(None),
        };
        (Some(place), id(location).map(Link::new))
    }

    fn cell(&self, place: Place, _: Vec3) -> Option<Link<Cell>> {
        let number = match place {
            Place::Cell(room) => return room.map(|room| Link::new(room.id)),
            Place::World { .. } if self.scene.cell == 0 => return None,
            Place::World { .. } if self.scene.is_in_sky => SKY + self.scene.cell,
            Place::World { .. } => GROUND + self.scene.cell,
        };
        Some(Link::new(FormId(number as u32)))
    }

    fn is_loaded(&self, _: Link<Cell>) -> bool {
        self.scene.is_loaded
    }

    fn player_travels(&self) -> bool {
        self.scene.player_travels
    }
}

#[test]
#[ignore = "needs the game"]
fn people_are_put_to_other_places_in_the_same_way() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let mut choices = Choices::new(31);
    for _ in 0..40_000 {
        begin();
        let actor = Actor::any(&mut choices);
        let mut flag = |one_in| choices.one_in(one_in);
        let [follows, is_exempt, is_closed, is_seated, seat_comes_along, is_in_sky, is_loaded, player_travels] =
            [3, 3, 2, 2, 3, 2, 2, 4].map(&mut flag);
        let [thinks, is_steered, starts_anew, with_mount, ignores_bans, is_room] = [6, 6, 2, 2, 2, 2].map(&mut flag);
        let mut number = |most| choices.0.below(most) as usize;
        let scene_now = Scene {
            follows,
            is_exempt,
            is_closed,
            is_seated,
            seat_comes_along,
            roll: number(4) as f32 * 0.1,
            before: [number(3), number(3)],
            after: [number(3), number(3)],
            is_in_sky,
            cell: number(5),
            is_loaded,
            player_travels,
            ..Scene::default()
        };
        SCENE.replace(scene_now.clone());
        // SAFETY: the test has put the player there.
        let player = unsafe { *game.global::<Address>(PLAYER) };
        let [by_door, by_map] = if player_travels { choices.one_of(&[[1_u8, 0], [0, 1], [1, 1]]) } else { [0, 0] };
        put(player, 0xdff, by_door << 4);
        put(player, 0xdfc, by_map << 3);

        let me = made(&actor, &[(0x650 / 8, answers::go as *const c_void)], &[]);
        functions(me, place::STATE, &[(0x120 / 8, answers::sits as *const c_void)]);
        let controller = object(&[
            (1, answers::forget_trouble as *const c_void),
            (3, answers::part as *const c_void),
            (6, answers::clear as *const c_void),
        ]);
        put(me, place::CONTROLLER, if is_steered { ptr::null_mut() } else { controller });
        let cell = memory(0x100);
        put(cell, 0x10, u32::from(is_in_sky) << 13);
        put(me, place::CELL, if is_in_sky || choices.one_in(2) { cell } else { ptr::null_mut() });
        if thinks {
            put(me, place::PROCESS, ptr::null_mut::<c_void>());
        }
        let id = FormId(1 + choices.0.below(9));
        let to =
            if is_room { Place::Cell(Some(Link::new(id))) } else { Place::World { world: Link::new(id), x: 3, y: 4 } };
        let there = memory(0x100);
        put(there, 0x14, id.0);
        put(there, 0x40, 1_u8);
        let [room, world] = if is_room { [there, ptr::null_mut()] } else { [ptr::null_mut(), there] };
        let leap = Leap {
            position: choices.vector(5000.0),
            place: to,
            heading: choices.between(-3.0, 3.0),
            pitch: choices.between(-1.0, 1.0),
            starts_anew,
            with_mount,
            ignores_bans,
        };
        call!(
            game,
            0x1_40d7_7c50,
            (Address, *const [f32; 3], f32, f32, Address, Address, bool, bool, bool),
            me,
            &leap.position.to_array(),
            leap.heading,
            leap.pitch,
            room,
            world,
            starts_anew,
            with_mount,
            ignores_bans
        );
        let theirs = stage::done();

        let mut ours = Ours { scene: scene_now, thinks: !thinks, is_steered: !is_steered, done: Vec::new() };
        leap.apply(&mut ours);
        assert_eq!(ours.done, theirs, "{leap:?} {:?}", ours.scene);
        assert!(is_complete());
    }
}

#[test]
#[ignore = "needs the game"]
fn companions_go_to_jail_in_the_same_way() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let _jail = stand_in! { game,
        0x1_4002_3870 => answers::person,
        0x1_4002_3740 => answers::person,
        0x1_40ea_2270 => answers::follows_player,
        0x1_40d9_ee60 => answers::go_through_door,
        0x1_40d7_3dd0 => answers::level,
        0x1_40d7_2820 => answers::waits,
        0x1_40e2_a710 => answers::package,
        0x1_4047_fc20 => answers::teleport,
        0x1_4000_ac90 => answers::inside,
        0x1_400d_ff90 => answers::position,
        0x1_4040_f5b0 => answers::distance_squared,
        0x1_4071_7950 => answers::set_waiting,
    };
    let mut choices = Choices::new(32);
    for _ in 0..20_000 {
        begin();
        stage::set_actor(&Actor::default());
        // Four lists by how closely the game looks at people, each with somebody in it.
        let lists = [0; 4].map(|_| 1 + choices.0.below(3));
        let companions: Vec<_> = (0..lists.iter().sum())
            .map(|_| Companion {
                follows_player: choices.one_in(3),
                waits: choices.one_in(2),
                package_waits: choices.one_in(2),
                distance_inside: Some(choices.one_of(&[0.0, 199.0, 200.0, 201.0])),
            })
            .collect();
        scene(|scene| scene.companions.clone_from(&companions));
        let all = memory(0x200);
        let mut next = 1_u32;
        for (number, count) in lists.into_iter().enumerate() {
            let (list, handles) = (memory(0x20), memory(0x10));
            (0..count).for_each(|place| put(handles, 4 * place as usize, next + place));
            next += count;
            put(list, 0, handles);
            put(list, 0x10, count);
            put(all, 0xa0 + 8 * number, list);
        }
        put(all, 0x50, 2_u32);
        let [door, other] = [0; 2].map(|_: u32| if choices.one_in(3) { ptr::null_mut() } else { memory(0x100) });
        call!(game, 0x1_40f0_9ad0, (Address, Address, Address, bool), all, door, other, true);

        let ours: Vec<_> = (0..)
            .zip(&companions)
            .filter_map(|(number, companion)| {
                let distance_inside = companion.distance_inside.filter(|_| !other.is_null());
                let order = Companion { distance_inside, ..*companion }.order(!door.is_null())?;
                let name = match order {
                    JailOrder::GoThroughDoor => "through",
                    JailOrder::StopWaiting => "stop waiting",
                };
                Some(Did::Other(name, vec![number]))
            })
            .collect();
        assert_eq!(ours, stage::done(), "{companions:?}");
        assert!(is_complete());
    }
}

#[test]
#[ignore = "needs the game"]
fn people_warp_with_the_same_others() {
    const WARNS_TO_LEAVE: u32 = 0x31;

    let mut game = game();
    let _restored = prepare(&mut game);
    let _others = stand_in! { game,
        0x1_40e7_2bb0 => answers::interruption,
        0x1_404d_e3d0 => answers::is_ridden,
        0x1_403f_74d0 => answers::interactions,
        0x1_40f1_ca40 => answers::passenger,
        0x1_4077_61b0 => answers::kind_of_cell,
        0x1_4077_6450 => answers::world_of_cell,
        0x1_4077_6520 => answers::room_of_cell,
        0x1_40d7_7c50 => answers::put_elsewhere,
        0x1_40d8_52d0 => answers::put_followers,
    };
    let mut choices = Choices::new(33);
    for _ in 0..20_000 {
        begin();
        let me = made(&Actor::any(&mut choices), &[], &[]);
        let count = choices.0.below(4);
        let passengers = choices.one_in(2).then(|| (0..count).map(|_| choices.0.below(5)).collect::<Vec<_>>());
        let procedure = (!choices.one_in(3)).then(|| choices.0.below(3) + WARNS_TO_LEAVE - 1);
        SCENE.replace(Scene { passengers: passengers.clone(), procedure, ..Scene::default() });
        let (position, angles) = (choices.vector(5000.0), choices.vector(3.0));
        let to = Warp { position, place: stage::any_place(&mut choices), angles };

        let message = memory(0x100);
        // SAFETY: the location is in the middle of the message.
        stage::put_place(unsafe { message.byte_add(0x10) }, to.position, Some(to.place));
        functions(get(message, 0x30), 0, &[(1, answers::kind_of_cell as *const c_void)]);
        put(message, 0x40, to.angles.to_array());
        assert_eq!(call!(game, 0x1_40db_0fc0, (Address, Address) -> u32, me, message), 1);

        let [world, room] = stage::cell_of(to.place);
        let own = get::<u32>(me, place::FORM);
        let put_there = |name, who, leap: Leap, flags: [bool; 3]| {
            let numbers = [who].into_iter().chain(leap.position.to_array().map(f32::to_bits));
            let angles = [leap.heading, leap.pitch].map(f32::to_bits);
            Did::Other(name, numbers.chain(angles).chain([room, world]).chain(flags.map(u32::from)).collect())
        };
        let riders = passengers.into_iter().flatten().filter(|form| *form != 0);
        let arrivals = warp(&to, procedure == Some(WARNS_TO_LEAVE), riders);
        let ours: Vec<_> = arrivals
            .into_iter()
            .map(|arrival| match arrival {
                Arrival::Traveler(leap) => {
                    put_there("put", own, leap, [leap.starts_anew, leap.with_mount, leap.ignores_bans])
                }
                Arrival::Passenger(who, leap) => {
                    put_there("put", who, leap, [leap.starts_anew, leap.with_mount, leap.ignores_bans])
                }
                Arrival::Followers(warp) => {
                    let [heading, pitch] = [warp.angles.z, warp.angles.x];
                    let leap = Leap {
                        position: warp.position,
                        place: warp.place,
                        heading,
                        pitch,
                        starts_anew: false,
                        with_mount: false,
                        ignores_bans: false,
                    };
                    put_there("followers", own, leap, [false; 3])
                }
            })
            .collect();
        assert_eq!(ours, stage::done(), "{to:?}");
        assert!(is_complete());
    }
}
