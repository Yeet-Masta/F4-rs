//! Whom and what somebody stays away from.

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_ai::movement::avoid::{
    bumps::{Bump, Hit, bump},
    neighbors::{Conduct, Crowd, Neighbor, NeighborSettings, Person, Priority, Talk, avoids_player},
    places::{AvoidedPlace, AvoidedPlaces, PlaceSettings},
};
use f4_forms::{FormId, Link, navigation::Navigation};
use f4_navigation::walk::angles::direction_from_body;
use f4_oracle::game::{Game, game};
use f4_world::ActorKey;
use glam::Vec3;
use slotmap::KeyData;

use super::original::{
    Address, Choices, MANY_USERS, answer, begin, bits, body, call, get, is_complete, memory, object, part, put,
    registry, replace, set_body, set_functions, state_with,
};

/// `BSTArray`: where its items are, for how many there is room, and how many there are.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Array {
    items: usize,
    room: u32,
    _a: u32,
    count: u32,
    _b: u32,
}

/// `BSScrapArray`, which begins with its heap.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct ScrapArray {
    heap: usize,
    array: Array,
}

/// `StaticAvoidNode`.
type GamePlace = [u32; 5];

fn as_numbers(place: &AvoidedPlace) -> GamePlace {
    let [x, y, z] = bits(place.position);
    [x, y, z, place.radius.to_bits(), place.kind]
}

thread_local! {
    /// The meshes of a cell that goes away.
    static LEAVING: RefCell<Address> = const { RefCell::new(ptr::null_mut()) };
}

unsafe extern "win64" fn no_map(_: Address) -> usize {
    1
}

unsafe extern "win64" fn meshes_in_cell(_: Address, _: Address) -> Address {
    LEAVING.with_borrow(|leaving| *leaving)
}

#[test]
#[ignore = "needs the game's executable"]
fn places_to_avoid_are_the_same() {
    const MESHES: usize = 5;
    let mut game = game();
    replace! { game, 0x1_400f_de70 => no_map, 0x1_4075_0a60 => meshes_in_cell, }
    let (mut joined, mut inside, mut removed) = (0, 0, 0);
    for seed in 0..60 {
        begin();
        let settings: PlaceSettings = game.settings(if seed % 4 == 0 { seed } else { 0 });
        let choices = &mut Choices::new(seed);
        let original = memory(0x60);
        call!(game, 0x1_40f4_d2e0, (Address) -> Address, original);
        let infos = [(); MESHES].map(|()| memory(0x80));
        let mesh = |number: usize| Link::<Navigation>::new(FormId(number as u32 + 1));
        let mut places = AvoidedPlaces::default();
        for step in 0..300 {
            let number = choices.0.below(MESHES as u32) as usize;
            let place = AvoidedPlace {
                position: choices.vector(60.0),
                radius: choices.between(1.0, 40.0),
                kind: choices.0.below(2),
            };
            // A `BSPathingLocation` that knows its mesh.
            let spot = memory(0x30);
            put(spot, 0, place.position.to_array());
            put(spot, 0x10, infos[number]);
            match choices.0.below(40) {
                0..20 => {
                    call!(game, 0x1_40f4_d4a0, (Address, Address, f32, u32), original, spot, place.radius, place.kind);
                    let before = places.on_mesh(mesh(number)).len();
                    places.add(mesh(number), place, &settings);
                    joined += u32::from(places.on_mesh(mesh(number)).len() == before);
                }
                20..37 => {
                    let theirs = call!(game, 0x1_40f4_d800, (Address, Address, f32, u32) -> bool, original, spot, place.radius, place.kind);
                    assert_eq!(places.remove(mesh(number), &place, &settings), theirs, "{seed} {step}");
                    removed += u32::from(theirs);
                }
                37 | 38 => {
                    let list = [infos[number], infos[0]];
                    let leaving = memory(size_of::<Array>());
                    put(leaving, 0, Array { items: list.as_ptr().addr(), room: 2, count: 2, ..Array::default() });
                    LEAVING.replace(leaving);
                    /// The event that a cell goes away. The other one says that it comes.
                    const DETACH: u32 = 2;
                    let kind = choices.0.below(2) + 1;
                    let event = memory(0x10);
                    put(event, 8, kind);
                    // Events come to the second base of the class.
                    call!(game, 0x1_40f4_d3e0, (Address, Address, usize) -> u32, part(original, 8), event, 0);
                    if kind == DETACH {
                        places.forget(&[mesh(number), mesh(0)]);
                    }
                }
                _ => {
                    call!(game, 0x1_40f4_dd70, (Address), original);
                    places.clear();
                }
            }
            let position = choices.vector(70.0);
            let is_inside =
                call!(game, 0x1_40f4_da60, (Address, *const [f32; 3]) -> bool, original, &position.to_array());
            assert_eq!(places.contain(position), is_inside, "{seed} {step}");
            inside += u32::from(is_inside);
            for (number, &info) in infos.iter().enumerate() {
                let mut theirs = ScrapArray::default();
                call!(game, 0x1_40f4_d990, (Address, Address, *mut ScrapArray), original, info, &mut theirs);
                let Array { items, count, .. } = theirs.array;
                let ours: Vec<_> = places.on_mesh(mesh(number)).iter().map(as_numbers).collect();
                // SAFETY: the game has written this many places there.
                let theirs = (0..count as usize)
                    .map(|place| unsafe { ptr::with_exposed_provenance::<GamePlace>(items).add(place).read() });
                let theirs: Vec<_> = theirs
                    .map(|[x, y, z, radius, kind]| {
                        let [x, y, z] = bits([x, y, z].map(f32::from_bits));
                        [x, y, z, radius, kind]
                    })
                    .collect();
                assert_eq!(ours, theirs, "{seed} {step}");
            }
        }
    }
    assert!(joined > 300 && inside > 1000 && removed > 300, "{joined} {inside} {removed}");
}

/// `IMovementAvoidanceManager::AvoidanceData`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct GameNeighbor {
    position: [f32; 3],
    direction: [f32; 3],
    priority: [u32; 2],
    actor: u32,
    radius: f32,
    speed: f32,
}

const _: () = assert!(size_of::<GameNeighbor>() == 0x2c);

/// What the two have to have in common.
type Numbers = ([u32; 3], [u32; 2], [u32; 2]);

impl GameNeighbor {
    fn numbers(&self) -> Numbers {
        let &Self { position, priority, radius, speed, .. } = self;
        (bits(position), priority, [radius, speed].map(f32::to_bits))
    }
}

fn numbers(neighbor: &Neighbor) -> Numbers {
    let Neighbor { position, priority, radius, speed, .. } = *neighbor;
    (bits(position), [priority.rank, priority.tie], [radius, speed].map(f32::to_bits))
}

/// What the game's stand-ins answer about somebody.
#[derive(Clone, Copy, Debug)]
struct Scene {
    actor: Address,
    player: Address,
    controller: Address,
    form: u32,
    radius: f32,
    height: f32,
    is_dead: bool,
    should_be_avoided: bool,
    is_driven: bool,
    moves_freely: bool,
    long_body: Option<(Vec3, f32)>,
    talks: bool,
    gaze: Vec3,
}

impl Scene {
    fn conduct(&self) -> Conduct {
        match *self {
            Scene { is_dead: true, .. } | Scene { should_be_avoided: false, .. } => Conduct::Ignored,
            Scene { is_driven: false, .. } => Conduct::NotDriven,
            _ if self.controller.is_null() => Conduct::NotDriven,
            Scene { moves_freely: false, .. } => Conduct::Animated,
            _ => Conduct::Walks,
        }
    }
}

thread_local! {
    static SCENE: RefCell<Option<Scene>> = const { RefCell::new(None) };
    static MESSAGES: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

mod answers {
    use super::*;

    /// The handle that stands for the player.
    pub const PLAYER: u32 = 1;

    fn scene<R>(ask: impl FnOnce(&Scene) -> R) -> R {
        SCENE.with_borrow(|scene| ask(scene.as_ref().unwrap_or_else(|| std::process::abort())))
    }

    pub unsafe extern "win64" fn find_actor(handle: *const u32, place: Address) -> bool {
        // SAFETY: the game passes a handle and a smart pointer.
        unsafe { answer(place, scene(|scene| if *handle == PLAYER { scene.player } else { scene.actor })) };
        true
    }

    pub unsafe extern "win64" fn is_dead(_: Address, _: bool) -> bool {
        scene(|scene| scene.is_dead)
    }

    pub unsafe extern "win64" fn should_be_avoided(_: Address) -> bool {
        scene(|scene| scene.should_be_avoided)
    }

    pub unsafe extern "win64" fn controller(_: Address) -> *const Address {
        SCENE.with_borrow(|scene| scene.as_ref().map_or(ptr::null(), |scene| &raw const scene.controller))
    }

    pub unsafe extern "win64" fn is_driven(_: Address) -> bool {
        scene(|scene| scene.is_driven)
    }

    pub unsafe extern "win64" fn moves_freely(_: Address) -> bool {
        scene(|scene| scene.moves_freely)
    }

    pub unsafe extern "win64" fn is_long(_: Address) -> bool {
        scene(|scene| scene.long_body.is_some())
    }

    pub unsafe extern "win64" fn long_body(_: Address, place: Address) -> f32 {
        let (middle, radius) = scene(|scene| scene.long_body).unwrap_or_default();
        // SAFETY: a place for a vector.
        unsafe { answer(place, middle.to_array()) };
        radius
    }

    pub unsafe extern "win64" fn talks(_: Address) -> bool {
        scene(|scene| scene.talks)
    }

    pub unsafe extern "win64" fn gaze(_: Address, place: Address) {
        // SAFETY: as above.
        unsafe { answer(place, scene(|scene| scene.gaze).to_array()) };
    }

    pub unsafe extern "win64" fn form(_: Address) -> u32 {
        scene(|scene| scene.form)
    }

    pub unsafe extern "win64" fn radius(_: Address) -> f32 {
        scene(|scene| scene.radius)
    }

    pub unsafe extern "win64" fn height(_: Address) -> f32 {
        scene(|scene| scene.height)
    }

    pub unsafe extern "win64" fn form_by_number(number: u32) -> Address {
        scene(|scene| if number == scene.form { scene.actor } else { ptr::null_mut() })
    }

    pub unsafe extern "win64" fn group(actor: Address) -> usize {
        get(actor, 0x400)
    }

    pub unsafe extern "win64" fn sees(actor: Address, _: Address) -> bool {
        get(actor, 0x408)
    }

    /// The level of an actor's process, where 0 is the nearest.
    pub unsafe extern "win64" fn level(actor: Address) -> u32 {
        get(actor, 0x410)
    }

    pub unsafe extern "win64" fn is_moved_by_ai(actor: Address) -> bool {
        get(actor, 0x414)
    }

    pub unsafe extern "win64" fn handle(actor: Address, place: *mut u32) -> *mut u32 {
        // SAFETY: a place for a handle.
        unsafe { place.write(get(actor, 0x418)) };
        place
    }

    pub unsafe extern "win64" fn post(_: Address, message: *const Address) {
        // SAFETY: the game passes a smart pointer to its `MovementMessageActorCollision`.
        MESSAGES.with_borrow_mut(|messages| messages.push(get(unsafe { *message }, 0x10)));
    }
}

fn prepare(game: &mut Game) {
    replace! { game,
        0x1_4002_3740 => answers::find_actor,
        0x1_40db_9270 => answers::should_be_avoided,
        0x1_40da_dbf0 => answers::controller,
        0x1_40f2_8d80 => answers::is_driven,
        0x1_40d7_1c30 => answers::is_long,
        0x1_40ca_6aa0 => answers::long_body,
        0x1_40da_8e80 => answers::talks,
        0x1_40da_fcc0 => answers::gaze,
        0x1_4015_2c90 => answers::form_by_number,
        0x1_40da_aa10 => answers::sees,
        0x1_40d8_c710 => answers::level,
        0x1_40e6_e3d0 => answers::is_moved_by_ai,
        0x1_40d8_9690 => answers::handle,
    }
}

/// Where the game keeps the handle of the player, and the player.
const PLAYER_HANDLE: usize = 0x1_45aa_4390;
const PLAYER: usize = 0x1_45aa_4388;
/// The place of an actor's position.
const POSITION: usize = 0xd0;
/// What tells an actor from other forms.
const IS_ACTOR: u8 = 0x41;

fn actor() -> Address {
    let actor = memory(0x600);
    set_functions(actor, 0, &[(0xc0, answers::is_dead as *const c_void), (0xf2, answers::group as *const c_void)]);
    put(actor, 0x1a, IS_ACTOR);
    put(actor, 0x28, MANY_USERS);
    actor
}

#[test]
#[ignore = "needs the game's executable"]
fn neighbors_are_the_same() {
    let mut game = game();
    prepare(&mut game);
    let mut ranks = [0; 4];
    for seed in 0..20_000 {
        begin();
        let settings: NeighborSettings = game.settings(if seed % 4 == 0 { seed } else { 0 });
        let choices = &mut Choices::new(seed);
        // The game's own manager, which the collector asks for priorities.
        call!(game, 0x1_40f2_4d10, (Address) -> Address, memory(0x50));
        // SAFETY: a number in the game.
        unsafe { *game.global::<u32>(PLAYER_HANDLE) = answers::PLAYER };

        let (is_player, has_talk_flag) = (choices.one_in(4), choices.one_in(4));
        let (actor, player) = (actor(), actor());
        let someone = choices.body();
        set_body(&someone);
        let functions = state_with(&[
            (1, answers::form as *const c_void),
            (11, answers::radius as *const c_void),
            (14, answers::height as *const c_void),
        ]);
        let player_position = if choices.one_in(8) { someone.position } else { choices.vector(4000.0) };
        put(player, POSITION, player_position.to_array());
        let actor = if is_player { player } else { actor };
        set_functions(actor, 0x128, &functions);
        put(actor, POSITION, someone.position.to_array());
        /// The flag of somebody who talks to the player.
        const TALKS: u32 = 1 << 3;
        put(actor, 0x440, if has_talk_flag { TALKS } else { 0 });
        let controller = memory(0x200);
        set_functions(controller, 0x128, &[(4, answers::moves_freely as *const c_void)]);
        let scene = Scene {
            actor,
            player,
            controller: if choices.one_in(8) { ptr::null_mut() } else { controller },
            form: choices.0.below(1 << 24),
            radius: choices.between(5.0, 90.0),
            height: choices.between(20.0, 400.0),
            is_dead: choices.one_in(8),
            should_be_avoided: !choices.one_in(8),
            is_driven: !choices.one_in(6),
            moves_freely: !choices.one_in(6),
            long_body: choices.one_in(4).then(|| (choices.vector(4000.0), choices.between(5.0, 200.0))),
            talks: choices.one_in(2),
            gaze: if choices.one_in(8) { Vec3::ZERO } else { choices.vector(3.0) },
        };
        SCENE.replace(Some(scene));

        let mut list = ScrapArray::default();
        let collector = &raw mut list;
        let handle = if is_player { answers::PLAYER } else { 2 };
        call!(game, 0x1_40f2_6960, (*const *mut ScrapArray, *const u32) -> bool, &collector, &handle);
        assert_eq!(list.array.count, 1);
        // SAFETY: the game has written one there.
        let theirs = unsafe { ptr::with_exposed_provenance::<GameNeighbor>(list.array.items).read() };

        let conduct = scene.conduct();
        let talk = match (is_player, has_talk_flag || is_player && scene.talks) {
            (_, false) => None,
            (true, true) => Some(Talk::OfPlayer(scene.gaze)),
            (false, true) => Some(Talk::ToPlayer(player_position)),
        };
        let person = Person {
            actor: ActorKey::default(),
            form: FormId(scene.form),
            position: someone.position,
            direction: direction_from_body(someone.angles, someone.motion.direction, true),
            speed: someone.motion.speed,
            radius: scene.radius,
            height: scene.height,
            long_body: scene.long_body,
            conduct,
            talk,
        };
        let ours = Neighbor::new(&person, &settings);
        assert_eq!(numbers(&ours), theirs.numbers(), "{seed}: {person:?}");
        // The direction comes from `direction_from_body`, where the last bits of sines differ.
        let off = ours.direction - Vec3::from(theirs.direction);
        assert!(off.abs().max_element() < 1e-6, "{} {:?}", ours.direction, theirs.direction);
        assert_eq!(theirs.actor, scene.form);
        ranks[conduct as usize] += 1;

        // The same priority, if others ask for it.
        let priority = Priority::of(person.form, conduct, person.height, person.speed);
        let mut theirs = [0_u32; 2];
        let manager = ptr::null_mut();
        call!(game, 0x1_40f2_53a0, (Address, u32, *mut [u32; 2]), manager, scene.form, &mut theirs);
        assert_eq!([priority.rank, priority.tie], theirs);
        let odd = choices.one_of(&[-1.5, 5e9, 1e20, f32::INFINITY, f32::NAN]);
        let height = if choices.one_in(8) { odd } else { choices.between(20.0, 400.0) };
        let speed = choices.speed();
        call!(
            game,
            0x1_40f2_5460,
            (Address, u32, f32, f32, *mut [u32; 2]),
            manager,
            scene.form,
            height,
            speed,
            &mut theirs
        );
        let priority = Priority::of(person.form, conduct, height, speed);
        assert_eq!([priority.rank, priority.tie], theirs);
        call!(game, 0x1_40f2_53a0, (Address, u32, *mut [u32; 2]), manager, scene.form + 1, &mut theirs);
        assert_eq!([Priority::NOBODY.rank, Priority::NOBODY.tie], theirs);
        assert!(is_complete());
        assert!(body(|body| body.position) == someone.position);
    }
    assert!(ranks.iter().all(|&count| count > 500), "{ranks:?}");
}

fn key(number: u32) -> ActorKey {
    KeyData::from_ffi(1 << 32 | u64::from(number)).into()
}

#[test]
#[ignore = "needs the game's executable"]
fn the_closest_neighbors_are_the_same() {
    let game = game();
    let (mut found, mut skipped) = (0, 0);
    for seed in 0..4_000 {
        begin();
        let choices = &mut Choices::new(seed);
        let count = choices.0.below(60);
        let theirs: Vec<_> = (0..count)
            .map(|number| GameNeighbor {
                position: choices.vector(900.0).to_array(),
                radius: choices.between(0.0, 90.0),
                actor: number,
                priority: [number, 7],
                ..GameNeighbor::default()
            })
            .collect();
        let ours = theirs.iter().map(|neighbor| Neighbor {
            actor: key(neighbor.actor),
            position: neighbor.position.into(),
            direction: neighbor.direction.into(),
            speed: neighbor.speed,
            radius: neighbor.radius,
            priority: Priority { rank: neighbor.actor, tie: 7 },
        });
        let crowd = Crowd(ours.collect());
        let manager = memory(0x50);
        call!(game, 0x1_40f2_4d10, (Address) -> Address, manager);
        put(manager, 0x18, Array { items: theirs.as_ptr().addr(), room: count, count, ..Array::default() });
        let position = choices.vector(900.0);
        let mut distances: Vec<_> =
            theirs.iter().map(|neighbor| position.distance_squared(neighbor.position.into()).to_bits()).collect();
        distances.sort_unstable();
        distances.dedup();
        if distances.len() < theirs.len() {
            // Which of two comes first that are as far away depends on how the game sorts.
            put(manager, 0x18, Array::default());
            skipped += 1;
            continue;
        }
        let (radius, most) = (choices.between(0.0, 900.0), choices.one_of(&[1, 4, 32, 64]));
        let mut result = [GameNeighbor::default(); 64];
        let closest = call!(
            game, 0x1_40f2_4f60, (Address, *const [f32; 3], f32, *mut GameNeighbor, u32) -> u32,
            manager, &position.to_array(), radius, result.as_mut_ptr(), most
        );
        let theirs: Vec<_> = result[..closest as usize].iter().map(GameNeighbor::numbers).collect();
        let ours: Vec<_> = crowd.closest(position, radius, most as usize).into_iter().map(numbers).collect();
        assert_eq!(ours, theirs, "{seed}");
        found += closest;
        // The game would free our list otherwise.
        put(manager, 0x18, Array::default());
    }
    assert!(found > 5_000 && skipped < 20, "{found} {skipped}");
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_people_go_around_the_player() {
    let mut game = game();
    prepare(&mut game);
    for seed in 0..1_000 {
        begin();
        let choices = &mut Choices::new(seed);
        let (somebody, player) = (actor(), actor());
        /// The flag of those who travel with the player.
        const IS_COMPANION: u32 = 1 << 26;
        let (is_companion, sees_player) = (choices.one_in(4), choices.one_in(2));
        put(somebody, 0x2d0, if is_companion { IS_COMPANION } else { !IS_COMPANION });
        let groups = [0; 2].map(|_| choices.0.below(3) as usize);
        put(somebody, 0x400, groups[0]);
        put(player, 0x400, groups[1]);
        put(somebody, 0x408, sees_player);
        put(player, 0x14, 0x14_u32);
        // SAFETY: the game has the address of the player there.
        unsafe { *game.global::<Address>(PLAYER) = player };
        let scene = Scene {
            actor: somebody,
            player,
            controller: ptr::null_mut(),
            form: 0x800,
            radius: 0.0,
            height: 0.0,
            is_dead: false,
            should_be_avoided: true,
            is_driven: true,
            moves_freely: true,
            long_body: None,
            talks: false,
            gaze: Vec3::ZERO,
        };
        SCENE.replace(Some(scene));
        let ask = |other: u32| call!(game, 0x1_40f2_54f0, (Address, u32, u32) -> bool, ptr::null_mut(), 0x800, other);
        let fights_beside = groups[1] != 0 && groups[0] == groups[1];
        assert_eq!(avoids_player(is_companion, fights_beside, || sees_player), ask(0x14), "{seed}");
        assert!(ask(0x15));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_are_told_of_bumps_in_the_same_way() {
    let mut game = game();
    prepare(&mut game);
    let mut told = 0;
    for seed in 0..2_000 {
        begin();
        let choices = &mut Choices::new(seed);
        let handler = memory(0x10);
        call!(game, 0x1_40f2_44f0, (Address) -> Address, handler);
        // What moves a character knows the form that it moves. That does not have to be an actor.
        let mut hit = |number: u32| {
            let (character, form) = (memory(0x400), actor());
            let is_actor = !choices.one_in(6);
            put(form, 0x1a, if is_actor { IS_ACTOR } else { IS_ACTOR - 1 });
            put(form, 0x410, choices.0.below(2));
            put(form, 0x414, !choices.one_in(4));
            put(form, 0x418, number);
            let has_form = !choices.one_in(8);
            put(character, 0x3e0, if has_form { form } else { ptr::null_mut() });
            let is_moved = get::<u32>(form, 0x410) == 0 && get(form, 0x414);
            (character, (is_actor && has_form).then(|| Hit { actor: key(number), is_moved_by_ai: is_moved }))
        };
        let (first, second) = (hit(11), hit(12));
        let inbox = object(&[(2, answers::post as *const c_void)]);
        let has_controller = !choices.one_in(6);
        let controller = if has_controller { registry(&[(0x1_4659_46a0, inbox)]) } else { ptr::null_mut() };
        SCENE.replace(Some(Scene {
            actor: ptr::null_mut(),
            player: ptr::null_mut(),
            controller,
            form: 0,
            radius: 0.0,
            height: 0.0,
            is_dead: false,
            should_be_avoided: true,
            is_driven: true,
            moves_freely: true,
            long_body: None,
            talks: false,
            gaze: Vec3::ZERO,
        }));
        MESSAGES.take();
        call!(game, 0x1_40f2_4590, (Address, Address, Address), handler, first.0, second.0);
        let ours = bump(first.1, second.1).filter(|_| has_controller);
        let theirs = MESSAGES.take();
        assert_eq!(ours.map(|_| 11).as_slice(), theirs, "{seed}");
        assert!(ours.is_none_or(|ours| ours == Bump { who: key(12), by: key(11) }));
        told += theirs.len();
        assert!(part(handler, 0) == handler);
    }
    assert!(told > 300, "{told}");
}
