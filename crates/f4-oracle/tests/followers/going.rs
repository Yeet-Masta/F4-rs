//! Somebody in sight who goes somewhere, for both sides: what the game asks about them is answered from the same made-up
//! [`Scene`], and what it has them do is noted in our words.

use std::{
    ffi::c_void,
    sync::{Mutex, MutexGuard},
};

use f4_ai::{
    life::Movement,
    packages::{
        old::{
            deeds::Deed,
            going::{Arrival, Avoids, Goer, HeightOffset, Landing, MeshPlace, Move, Pace, Search, Way},
            trail::{Footing, OnMesh},
            travel::TravelDeed,
        },
        places::Space,
        tree::walk::order::{Aim, OnWay, Order, Where},
    },
};
use f4_core::random::Random;
use f4_forms::{FormId, Link};
use f4_navigation::Facing;
use f4_oracle::game::Game;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    stage::{ME, Object, PEOPLE, PLAYER, chance, key, lock, one_of, read, room, things, write},
    stubs::{fake, stub},
};

/// Something that somebody did, or asked others to look at.
#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    Act(Deed),
    Go(Move),
    Travel(TravelDeed),
    /// Looked whether they see somebody.
    Looked(ReferenceKey),
}

/// What is so about each person here.
#[derive(Clone, Copy, Debug, Default)]
pub struct Body {
    pub swims: bool,
    pub is_moving: bool,
    pub is_on_ground: bool,
    pub movement: u16,
    pub height: f32,
    pub water: f32,
    pub level: i32,
    pub is_down: bool,
    pub is_dead: bool,
    pub is_drawn: bool,
    /// Where they are on a navigation mesh, and whether that is right there or only close.
    pub on_mesh: Option<(OnMesh, bool)>,
}

/// A navigation mesh that may be loaded.
#[derive(Clone, Copy, Debug)]
pub struct Mesh {
    pub id: FormId,
    /// The room that it is in, by its place, if it is loaded.
    pub room: Option<usize>,
}

/// All that both sides ask.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub bodies: [Body; PEOPLE],
    pub sees: [bool; PEOPLE],
    /// How near the person is to every place that they are asked about, in game units.
    pub nearness: f32,
    pub meshes: Vec<Mesh>,
    pub way: OnWay,
    /// Whether ways are found at all.
    pub finds_ways: bool,
    pub did: Vec<Did>,
}

/// How things are for the game now.
pub static THEIRS: Mutex<Option<Scene>> = Mutex::new(None);

/// A change of the scene, or a question about it.
pub fn theirs<R>(action: impl FnOnce(&mut Scene) -> R) -> R {
    let mut scene: MutexGuard<'_, Option<Scene>> = lock(&THEIRS);
    action(scene.as_mut().unwrap())
}

pub fn did(deed: Did) {
    theirs(|scene| scene.did.push(deed));
}

pub fn act(deed: Deed) {
    did(Did::Act(deed));
}

pub fn go(deed: Move) {
    did(Did::Go(deed));
}

impl Body {
    fn new(random: &mut Random, position: Vec3) -> Self {
        let swims = chance(random, 5);
        Self {
            swims,
            is_moving: chance(random, 2),
            is_on_ground: !chance(random, 3),
            movement: one_of(random, &[0, 0x41, 0x81, 0x81, 0x401, 0x481]),
            height: one_of(random, &[100.0, 128.0]),
            water: position.z + one_of(random, &[-50.0, 30.0, 500.0]),
            level: one_of(random, &[0, 0, 0, 1, 3, 3]),
            is_down: chance(random, 8),
            is_dead: chance(random, 12),
            is_drawn: chance(random, 2),
            on_mesh: (!chance(random, 6)).then(|| {
                let mesh = (!chance(random, 6)).then(|| FormId(0xa00 + random.below(3)));
                (OnMesh { position: position + Vec3::Z * 4.0, mesh }, chance(random, 2))
            }),
        }
    }
}

impl Scene {
    pub fn new(random: &mut Random, positions: [Vec3; PEOPLE]) -> Self {
        Self {
            bodies: positions.map(|position| Body::new(random, position)),
            sees: std::array::from_fn(|_| chance(random, 2)),
            nearness: random.between(0.0, 500.0),
            meshes: (0..3)
                .map(|number| Mesh {
                    id: FormId(0xa00 + number),
                    room: (!chance(random, 3)).then(|| random.below(2) as usize),
                })
                .collect(),
            way: OnWay {
                waits: chance(random, 4),
                walks: chance(random, 2),
                is_done: chance(random, 2),
                has_failed: chance(random, 8),
            },
            finds_ways: !chance(random, 5),
            did: Vec::new(),
        }
    }

    /// What happens to the way of somebody who asks for one.
    pub fn set_out(&mut self) {
        let found = self.finds_ways;
        self.way = OnWay { waits: found, walks: false, is_done: !found, has_failed: !found };
    }

    pub fn halt(&mut self) {
        self.way = OnWay { is_done: true, ..OnWay::default() };
        self.bodies[ME].is_moving = false;
    }
}

/// The two rooms, by their places.
pub fn space(room: usize) -> Space {
    Space::Room(Link::new(FormId(0x910 + room as u32)))
}

/// The space that is a cell of the game.
pub fn space_there(cell: Object) -> Space {
    // Nothing here is without a cell, but for ways that lead nowhere.
    Space::Room(Link::new(FormId(if cell == 0 { 0 } else { read(cell, 0x14) })))
}

impl Goer for Scene {
    fn act(&mut self, deed: Deed) {
        if deed == Deed::Halt {
            self.halt();
        }
        self.did.push(Did::Act(deed));
    }
    fn go(&mut self, deed: Move) {
        let sets_out = matches!(deed, Move::Go(_) | Move::GoNear(_));
        self.did.push(Did::Go(deed));
        if sets_out {
            self.set_out();
        }
    }
    fn on_way(&self) -> OnWay {
        self.way
    }
    fn is_moving(&self) -> bool {
        self.bodies[ME].is_moving
    }
    fn sees(&mut self, person: ReferenceKey) -> bool {
        self.did.push(Did::Looked(person));
        self.sees[place_of(person)]
    }
    fn place_of_mesh(&self, mesh: FormId) -> Option<MeshPlace> {
        let room = self.meshes.iter().find(|known| known.id == mesh)?.room?;
        let own: Object = read(things().objects[ME], CELL);
        Some(MeshPlace { space: space(room), is_in_own_cell: space_there(own) == space(room) })
    }
    fn is_at(&self, _: Vec3, radius: f32) -> bool {
        self.nearness <= radius
    }
}

pub fn place_of(person: ReferenceKey) -> usize {
    things().keys.iter().position(|&known| known == person).unwrap()
}

/// The person that an object of the game is.
pub fn who(object: Object) -> usize {
    things().place_of(object)
}

/// Where a reference has the cell that it is in, and where it is.
pub const CELL: usize = 0xb8;
pub const POSITION: usize = 0xd0;
/// Where an actor has how they move.
const STATE: usize = 0x128;

/// Where a request for a way has these things.
pub mod request {
    pub const SIZE: usize = 0x28;
    pub const USERS: usize = 8;
    pub const PARAMETERS: usize = 0x100;
    /// Places that nothing here reads, for what stand-ins were told.
    pub const GOAL: usize = 0x110;
    pub const RADIUS: usize = 0x11c;
    pub const SPACE: usize = 0x120;
    pub const AVOIDS_NOBODY: usize = 0x128;
    /// Whether the way leads through the air, and whether it ends with landing.
    pub const FLIES: usize = 0x12c;
    pub const LANDS: usize = 0x12d;
    /// Whom the one does not avoid, by address of a list of their numbers, and how many these are.
    pub const IGNORED: usize = 0x130;
    pub const IGNORED_COUNT: usize = 0x138;
    /// What the game itself writes.
    pub const GOAL_BITS: usize = 0x83;
    pub const START_BITS: usize = 0x3b;
    pub const START_HEADING: usize = 0x40;
    pub const HEADING: usize = 0x48;
    pub const TOLERANCE: usize = 0x54;
    pub const SEARCH_BITS: usize = 0xba;
    pub const MORE_BITS: usize = 0xd8;
    pub const LANDING_PLACE: usize = 0x160;
    pub const LANDING_KIND: usize = 0x170;
    pub const HEIGHTS: usize = 0x154;
    pub const SEARCH: usize = 0x174;
    /// The size of one for landing, in words of eight bytes.
    pub const LANDING_SIZE: usize = 0x30;
}

/// Where the parameters of a request say how fast somebody goes, and, for stand-ins only, that they run.
const PACE: usize = 0x1c;
const RUNS: usize = 0x58;

/// How many hold on to what stand-ins make, so that the game never frees it.
const KEPT: u32 = 0x1000;

/// What the stand-ins answer.
pub mod instead {
    use super::*;

    fn body<R>(object: Object, question: impl FnOnce(&Body) -> R) -> R {
        theirs(|scene| question(&scene.bodies[who(object)]))
    }

    pub extern "win64" fn nothing() -> usize {
        0
    }
    pub extern "win64" fn is_moving(person: Object) -> bool {
        body(person, |body| body.is_moving)
    }
    pub extern "win64" fn has_movement(state: Object, bits: u16) -> bool {
        assert_eq!(bits, 0x400);
        body(state - STATE, |body| body.swims)
    }
    pub extern "win64" fn movement(state: Object) -> u16 {
        body(state - STATE, |body| body.movement)
    }
    pub extern "win64" fn level(person: Object) -> i32 {
        body(person, |body| body.level)
    }
    pub extern "win64" fn height(person: Object) -> f32 {
        body(person, |body| body.height)
    }
    pub extern "win64" fn water(person: Object) -> f32 {
        body(person, |body| body.water)
    }
    pub extern "win64" fn is_dead(person: Object, for_good: bool) -> bool {
        body(person, |body| if for_good { body.is_dead } else { body.is_down })
    }
    pub extern "win64" fn model(person: Object) -> Object {
        // The bits beside it say what is on the screen.
        person
    }
    pub extern "win64" fn is_at(_: Object, _: Object, radius: f32, reaches: bool, height_counts: bool) -> bool {
        assert!(!reaches && !height_counts);
        theirs(|scene| scene.nearness <= radius)
    }
    pub extern "win64" fn sees(_: Object, person: Object, priority: i32) -> bool {
        assert_eq!(priority, 3);
        let place = who(person);
        did(Did::Looked(key(place)));
        theirs(|scene| scene.sees[place])
    }
    pub extern "win64" fn world(_: Object) -> Object {
        0
    }
    pub extern "win64" fn has_arrived(_: Object) -> bool {
        theirs(|scene| scene.way.is_done)
    }
    pub extern "win64" fn waits(_: Object) -> bool {
        theirs(|scene| scene.way.waits)
    }
    pub extern "win64" fn walks(_: Object) -> bool {
        theirs(|scene| scene.way.walks)
    }
    pub extern "win64" fn has_failed(_: Object) -> bool {
        theirs(|scene| scene.way.has_failed)
    }
    pub extern "win64" fn halt(_: Object, slowness: f32) {
        assert_eq!(slowness, 1.0);
        act(Deed::Halt);
        theirs(Scene::halt);
    }

    /// Makes an empty request.
    pub extern "win64" fn new_request(request: Object) -> Object {
        (0..request::SIZE).for_each(|word| write(request, word * 8, 0_u64));
        write(request, request::USERS, KEPT);
        write(request, request::TOLERANCE, NO_TOLERANCE);
        write(request, request::SEARCH_BITS, 1_u16);
        request
    }
    pub extern "win64" fn new_flight(request: Object) -> Object {
        new_request(request);
        write(request, request::FLIES, true);
        request
    }
    pub extern "win64" fn new_landing(request: Object) -> Object {
        (0..request::LANDING_SIZE).for_each(|word| write(request, word * 8, 0_u64));
        new_flight(request);
        write(request, request::LANDS, true);
        request
    }
    /// The kind of all parameters here.
    pub extern "win64" fn parameters_kind() -> u32 {
        7
    }
    fn new_parameters() -> Object {
        let class: Object = read(fake(1, &[(0x30, parameters_kind as *const c_void)]), 0);
        let parameters = room(0x10);
        write(parameters, 0, class);
        write(parameters, 8, KEPT);
        parameters
    }
    /// Gives the parameters for who runs.
    pub extern "win64" fn run(_: Object, parameters: &mut Object) {
        *parameters = new_parameters();
        write(*parameters, RUNS, true);
    }
    pub extern "win64" fn avoid_nobody(request: Object) {
        write(request, request::AVOIDS_NOBODY, true);
    }
    fn build(request: &Object, goal: &[f32; 3], cell: Object, radius: f32) {
        write(*request, request::GOAL, *goal);
        write(*request, request::SPACE, cell);
        write(*request, request::RADIUS, radius);
        if read::<Object>(*request, request::PARAMETERS) == 0 {
            write(*request, request::PARAMETERS, new_parameters());
        }
    }
    pub extern "win64" fn build_in_cell(
        _: Object,
        request: &Object,
        goal: &[f32; 3],
        cell: Object,
        _: Object,
        radius: f32,
        _: Object,
        _: bool,
    ) {
        build(request, goal, cell, radius);
    }
    pub extern "win64" fn build_in_space(
        _: Object,
        request: &Object,
        goal: &[f32; 3],
        space: Object,
        radius: f32,
        _: Object,
        _: bool,
    ) {
        build(request, goal, space, radius);
    }
    pub extern "win64" fn set_out(_: Object, request: &Object) -> bool {
        go(Move::Go(way_there(*request)));
        theirs(|scene| {
            scene.set_out();
            scene.finds_ways
        })
    }

    pub extern "win64" fn go_on(_: Object, _: Object, steps: i32) {
        act(Deed::GoOn(steps));
    }
    pub extern "win64" fn end_interruption(_: Object, _: bool) {
        act(Deed::EndInterruption);
    }
    pub extern "win64" fn finish(_: Object, _: bool, _: bool) {
        act(Deed::Finish);
    }
    pub extern "win64" fn get_up(_: Object) {
        act(Deed::GetUp);
    }
    pub extern "win64" fn watch(_: Object, _: Object, person: Object) {
        act(Deed::Watch(key(who(person))));
    }
    pub extern "win64" fn drop_package(_: Object, _: Object) {
        act(Deed::Drop);
    }
    pub extern "win64" fn never_again(_: Object, reference: Object, never: bool) {
        assert!(never);
        go(Move::NeverAgain(key(who(reference))));
    }
    pub extern "win64" fn appear(
        _: Object,
        position: &[f32; 3],
        heading: f32,
        pitch: f32,
        cell: Object,
        _: Object,
        is_spaced: bool,
        is_for_all: bool,
        is_complete: bool,
    ) {
        assert!(pitch == 0.0 && is_spaced && is_for_all && is_complete);
        let place = Where { position: Vec3::from_array(*position), space: Some(space_there(cell)) };
        go(Move::Appear(Arrival { place, heading }));
    }
    pub extern "win64" fn animate(_: Object, _: Object, movement: i32, may_always_run: bool) {
        // The stand-in below gives what no movement is.
        let pace = lock(&PACE).take();
        let pace = pace.unwrap_or_else(|| Pace::As(Movement::from_bits_retain(movement as u16)));
        go(Move::Move { pace, may_always_run });
    }
    static PACE: Mutex<Option<Pace>> = Mutex::new(None);
    pub extern "win64" fn choose_movement(
        _: Object,
        _: Object,
        distance: f32,
        near: f32,
        far: f32,
        is_alarmed: bool,
        only_travels: bool,
    ) -> i32 {
        *lock(&PACE) = Some(Pace::ByDistance { distance, near, far, is_alarmed, only_travels });
        0x2000
    }
}

/// The way that a request of the game is.
pub fn way_there(request: Object) -> Way {
    let space = space_there(read(request, request::SPACE));
    let goal = Where { position: Vec3::from_array(read(request, request::GOAL)), space: Some(space) };
    let mut order = Order::new(goal, read(request, request::RADIUS));
    let bits: u8 = read(request, request::GOAL_BITS);
    order.is_soft = bits & 3 == 1;
    if bits & 4 != 0 {
        let tolerance: f32 = read(request, request::TOLERANCE);
        let tolerance = (tolerance != NO_TOLERANCE).then_some(tolerance);
        order.aim = Some(Aim { at: Facing::Heading(read(request, request::HEADING)), tolerance });
    }
    if read::<u8>(request, request::START_BITS) & 1 != 0 {
        order.start_heading = Some(read(request, request::START_HEADING));
    }
    order.flies = read(request, request::FLIES);
    let mut way = Way::new(order);
    way.is_whole = read::<u16>(request, request::SEARCH_BITS) & 1 == 0;
    let parameters: Object = read(request, request::PARAMETERS);
    if parameters != 0 {
        way.runs = read(parameters, RUNS);
        let pace: f32 = read(parameters, PACE);
        way.player_pace = (pace != 0.0).then_some(pace);
    }
    // The ways of the player have a mark of their own.
    assert_eq!(way.player_pace.is_some(), read::<u32>(request, request::MORE_BITS) & 0x100 != 0);
    if read(request, request::AVOIDS_NOBODY) {
        way.avoids = Avoids::Nobody;
    } else if way.player_pace.is_some() {
        let (first, count): (Object, usize) = (read(request, request::IGNORED), read(request, request::IGNORED_COUNT));
        let ignored = (0..count).map(|at| read::<u32>(first, at * 4));
        way.avoids = Avoids::AllBut(ignored.map(|number| place_with_number(number).map(key).unwrap()).collect());
    }
    if read(request, request::LANDS) {
        way.landing = Some(Landing {
            at: things().key_of_handle(read(request, request::LANDING_PLACE)),
            crashes: read::<u32>(request, request::LANDING_KIND) == 2,
            search: search_there(request),
            height: (read::<f32>(request, request::HEIGHTS) != 0.0).then(|| HeightOffset {
                range: read(request, request::HEIGHTS),
                is_used: read(request, request::HEIGHTS + 8),
            }),
        });
    }
    way
}

/// How somebody looks for room to land, if they do.
pub fn search_there(request: Object) -> Option<Search> {
    let (distance, radius): (f32, f32) = (read(request, request::SEARCH), read(request, request::SEARCH + 4));
    (distance == f32::MAX).then(|| Search { radius, attempts: read(request, request::SEARCH + 8) })
}

/// What stands for a tolerance that was not given.
const NO_TOLERANCE: f32 = -7.0;

fn place_with_number(number: u32) -> Option<usize> {
    (0..super::stage::COUNT).find(|&place| super::stage::id(place).0 == number)
}

/// The stand-ins that going somewhere needs.
pub fn stubs() -> Vec<(usize, *const c_void)> {
    use instead as it;
    vec![
        (0x1_40db_86e0, it::is_moving as *const c_void),
        (0x1_40e2_3070, it::has_movement as *const c_void),
        (0x1_40e2_3040, it::movement as *const c_void),
        (0x1_40db_8920, it::level as *const c_void),
        (0x1_40d8_66a0, it::height as *const c_void),
        (0x1_4041_0b80, it::water as *const c_void),
        (0x1_40da_a460, it::sees as *const c_void),
        (0x1_4040_f290, it::world as *const c_void),
        (0x1_40da_f7c0, it::has_arrived as *const c_void),
        (0x1_40da_f7e0, it::waits as *const c_void),
        (0x1_40da_f800, it::walks as *const c_void),
        (0x1_40f2_0d70, it::walks as *const c_void),
        (0x1_40da_f860, it::has_failed as *const c_void),
        (0x1_40da_eda0, it::halt as *const c_void),
        (0x1_4077_b570, it::new_request as *const c_void),
        (0x1_40da_f5f0, it::run as *const c_void),
        (0x1_424c_28d0, it::avoid_nobody as *const c_void),
        (0x1_40da_f050, it::build_in_cell as *const c_void),
        (0x1_40da_f160, it::build_in_space as *const c_void),
        (0x1_40da_e310, it::set_out as *const c_void),
        (0x1_40e2_a800, it::go_on as *const c_void),
        (0x1_40d8_92e0, it::end_interruption as *const c_void),
        (0x1_40d7_f980, it::finish as *const c_void),
        (0x1_40e4_5250, it::watch as *const c_void),
        (0x1_40e7_2c50, it::drop_package as *const c_void),
        (0x1_40e2_a670, it::drop_package as *const c_void),
        (0x1_40e2_8f80, it::nothing as *const c_void),
        (0x1_4071_7de0, it::never_again as *const c_void),
        (0x1_40d8_5160, it::appear as *const c_void),
        (0x1_40e3_bc40, it::animate as *const c_void),
        (0x1_40e3_bae0, it::choose_movement as *const c_void),
    ]
}

/// The mind of the person, and its parts.
#[derive(Clone, Copy)]
pub struct Mind {
    pub object: Object,
    pub process: Object,
    pub middle: Object,
    pub high: Object,
}

/// Lets all people have a made-up class and mind for a test. Afterwards they are what they were.
pub fn with_minds(game: &Game, action: impl FnOnce(&Game, Mind)) {
    use instead as it;
    /// What changes in people.
    const CHANGED: [usize; 4] = [0, 0x300, 0x308, 0x328];

    let class: Object = read(
        fake(
            1,
            &[
                (0x460, it::model as *const c_void),
                (0x600, it::is_dead as *const c_void),
                (0x7c8, it::get_up as *const c_void),
                (0x848, it::is_at as *const c_void),
                (0x68, stub::<0x1_5000_0068> as *const c_void),
            ],
        ),
        0,
    );
    let people = &things().objects[..PEOPLE];
    let old: Vec<[Object; 4]> = people.iter().map(|&person| CHANGED.map(|at| read(person, at))).collect();
    let (process, middle, high) = (room(0x40), room(0x98), room(0xb8));
    write(process, 0, [room(8), middle, high]);
    for &person in people {
        write(person, 0, class);
        write(person, 0x308, room(1));
    }
    action(game, Mind { object: people[ME], process, middle, high });
    for (&person, old) in people.iter().zip(old) {
        CHANGED.into_iter().zip(old).for_each(|(at, value)| write(person, at, value));
    }
    assert_ne!(ME, PLAYER);
}

/// Says to the game what of a body it reads by itself.
pub fn apply_bodies(scene: &Scene) {
    const SCREEN: usize = 0x484;
    for (&person, body) in things().objects.iter().zip(&scene.bodies) {
        write(person, SCREEN, if body.is_drawn { 7_u32 } else { 3 });
    }
}

pub fn footing(enters_water: bool) -> Footing {
    if enters_water { Footing::Water } else { Footing::Ground }
}
