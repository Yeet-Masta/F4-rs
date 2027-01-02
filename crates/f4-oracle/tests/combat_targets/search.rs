//! Searches for a place beside a target. The ground is made up, and the same for both.

use std::{
    f32::consts::TAU,
    ffi::c_void,
    ptr,
    sync::{Mutex, PoisonError},
};

use f4_ai::{
    combat::{
        controller::{Class, Loaded, Saved, Thing, Things},
        target::{
            Angle, Approach, ApproachSettings, ApproachState, AvoidedBall, Ground, Here, Journey, Landing, Plan, Rings,
            RingsSettings, TriangleId, Waiting, Walk,
        },
    },
    packages::places::Space,
};
use f4_core::random::Random;
use f4_forms::FormId;
use f4_oracle::game::{Game, game};
use f4_save::{Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use glam::Vec3;
use proptest::prelude::*;

use super::{
    buffers::{Loading, Saving, prepare},
    names::{FORMS, NEWEST, Names, actor, bits, cases, position, read, written},
    original::at,
    places::{Original as People, Person, with_people},
    rings::{Original, all_bits, numbers},
    stage::{Object, Shared, replaced},
};

const PEOPLE: u32 = 6;
const TARGET: u32 = 7;
const MESH: u32 = 0x1234;

/// Ground that is decided by chance, but always in the same way.
#[derive(Clone, Copy, Debug)]
struct Terrain {
    seed: u32,
    is_connected: bool,
    has_ground: bool,
    gap: f32,
    is_straight: bool,
}

impl Terrain {
    fn dice(&self, number: i32) -> Random {
        Random::new(self.seed.wrapping_add((number as u32).wrapping_mul(0x9e37_79b1)))
    }

    fn triangle(&self, position: Vec3) -> Option<TriangleId> {
        let place = (position.x / 90.0).floor() as i32 * 31 + (position.y / 90.0).floor() as i32;
        let number = self.dice(place).below(9);
        (number != 0).then_some(TriangleId(MESH << 16 | number))
    }

    fn on_ground(position: Vec3) -> Vec3 {
        position + Vec3::Z * (position.x * 0.01)
    }
}

impl Ground for Terrain {
    fn is_connected(&self, _: Vec3, _: Vec3) -> bool {
        self.is_connected
    }
    fn footing(&self, target: Vec3) -> Option<Vec3> {
        self.has_ground.then(|| Self::on_ground(target))
    }
    fn height_gap(&self, _: Vec3, _: Vec3) -> f32 {
        self.gap
    }
    fn walk(&self, footing: Vec3, to: Vec3) -> Walk {
        let way = to - footing;
        let direction = (way.y.atan2(way.x) / TAU * 24.0).round() as i32;
        let mut dice = self.dice(direction);
        let open = if dice.below(2) == 0 { f32::MAX } else { dice.between(30.0, 400.0) };
        let length = way.length();
        let is_complete = length <= open;
        let end = if is_complete { to } else { footing + way * (open / length) };
        Walk { is_complete, end: Landing { position: end, triangle: self.triangle(end) } }
    }
    fn can_go_straight(&self, _: &Landing) -> bool {
        self.is_straight
    }
    fn settle(&self, position: Vec3, _: &Landing) -> Vec3 {
        Self::on_ground(position)
    }
}

/// What the game's side knows, and what it wanted to have done.
#[derive(Debug)]
struct Script {
    terrain: Terrain,
    /// Something with a function that gives the number of a navigation mesh.
    mesh: usize,
    faced: Option<([f32; 3], f32)>,
    forgets_avoided: bool,
    avoided: Vec<[f32; 4]>,
}

static SCRIPT: Mutex<Option<Script>> = Mutex::new(None);

fn script<R>(action: impl FnOnce(&mut Script) -> R) -> R {
    action(SCRIPT.lock().unwrap_or_else(PoisonError::into_inner).as_mut().unwrap())
}

mod stand_ins {
    use super::{Ground, MESH, Terrain, at, script};
    use glam::Vec3;

    type Location = [f32; 3];

    /// A place for the search of ways begins with its position. Nothing else of it is used here.
    pub extern "win64" fn copy<'a>(to: &'a mut Location, from: &Location) -> &'a mut Location {
        *to = *from;
        to
    }
    pub extern "win64" fn nothing() {}
    pub extern "win64" fn has_ground(_: &Location) -> bool {
        script(|script| script.terrain.has_ground)
    }
    pub extern "win64" fn resolve(place: &mut Location, _: usize) -> bool {
        *place = Terrain::on_ground(Vec3::from(*place)).to_array();
        true
    }
    pub extern "win64" fn height_gap(_: usize, _: usize, _: f32, _: f32) -> f32 {
        script(|script| script.terrain.gap)
    }
    pub extern "win64" fn walk(from: &Location, to: &Location, end: &mut Location) -> bool {
        let walk = script(|script| script.terrain.walk(Vec3::from(*from), Vec3::from(*to)));
        *end = walk.end.position.to_array();
        walk.is_complete
    }
    /// The mesh, the triangle, and the position.
    pub unsafe extern "win64" fn triangle(place: &Location, to: usize) -> bool {
        let (triangle, mesh) = script(|script| (script.terrain.triangle(Vec3::from(*place)), script.mesh));
        let Some(triangle) = triangle else { return false };
        // SAFETY: the game gives room for such a location.
        unsafe {
            *at::<usize>(to) = mesh;
            *at::<u16>(to + 8) = triangle.0 as u16;
            *at::<Location>(to + 0x10) = *place;
        }
        true
    }
    pub extern "win64" fn mesh_number(_: usize) -> u32 {
        MESH
    }
    pub extern "win64" fn can_go_straight(_: usize, _: usize, _: usize) -> bool {
        script(|script| script.terrain.is_straight)
    }
    pub extern "win64" fn is_connected(_: usize, _: usize, _: usize) -> bool {
        script(|script| script.terrain.is_connected)
    }
    pub extern "win64" fn face(_: usize, place: &Location, tolerance: f32) {
        script(|script| script.faced = Some((*place, tolerance)));
    }
    pub extern "win64" fn forget_avoided(_: usize, kind: u32) {
        assert_eq!(kind, AROUND_TARGET);
        script(|script| script.forgets_avoided = true);
    }
    const AROUND_TARGET: u32 = 3;
    /// The position, another one, the radius, the cost and the kind.
    pub extern "win64" fn avoid(_: usize, node: &[f32; 9]) {
        assert_eq!((node[7], node[8].to_bits()), (1.0, AROUND_TARGET));
        script(|script| script.avoided.push([node[0], node[1], node[2], node[6]]));
    }
    pub unsafe extern "win64" fn place_of_person(_: usize, to: usize, person: usize) -> usize {
        // SAFETY: room for a place, and somebody of the test.
        unsafe { *at::<Location>(to) = *at::<Location>(person + 0xd0) };
        to
    }
    /// Whether one can walk straight to somebody.
    pub extern "win64" fn is_open(_: usize, _: &Location) -> bool {
        script(|script| script.terrain.is_straight && script.terrain.has_ground)
    }
}

/// Lets the game work with the people and the ground of the test.
///
/// # Safety
///
/// As for [`with_people`].
unsafe fn on_ground<R>(game: &mut Game, action: impl FnOnce(&Game) -> R) -> R {
    let functions: [(usize, *const c_void); 18] = [
        (0x1_4248_8de0, stand_ins::copy as _),
        (0x1_4248_8da0, stand_ins::nothing as _),
        (0x1_4248_91c0, stand_ins::nothing as _),
        (0x1_4248_8e90, stand_ins::nothing as _),
        (0x1_4248_9110, stand_ins::copy as _),
        (0x1_4248_c5c0, stand_ins::nothing as _),
        (0x1_4248_9a60, stand_ins::has_ground as _),
        (0x1_4248_a810, stand_ins::resolve as _),
        (0x1_410b_6680, stand_ins::height_gap as _),
        (0x1_410b_47f0, stand_ins::walk as _),
        (0x1_4248_9990, stand_ins::triangle as _),
        (0x1_411e_40f0, stand_ins::can_go_straight as _),
        (0x1_4076_be60, stand_ins::is_connected as _),
        (0x1_4250_3940, stand_ins::face as _),
        (0x1_424c_2730, stand_ins::forget_avoided as _),
        (0x1_411e_db70, stand_ins::avoid as _),
        (0x1_4076_8570, stand_ins::place_of_person as _),
        (0x1_410b_4720, stand_ins::is_open as _),
    ];
    let pointer = ptr::from_mut(game);
    // SAFETY: the signatures are those of what each replaces. Both change the image and nothing in the `Game`, and
    // `with_people` does not look at it again before `action` is over.
    unsafe { with_people(&mut *pointer, |_| replaced(&mut *pointer, &functions, || action(&*pointer))) }
}

fn terrain(random: &mut Random) -> Terrain {
    let mut mostly = |count| random.below(count) != 0;
    let (is_connected, has_ground, is_straight, is_flat) = (mostly(12), mostly(12), mostly(2), mostly(3));
    let gap = if is_flat { 0.0 } else { random.between(1.0, 250.0) };
    Terrain { seed: random.number(), is_connected, has_ground, gap, is_straight }
}

/// Some of the people have places around the target already.
fn take_some(ours: &mut Rings, theirs: &mut Original, game: &Game, random: &mut Random) {
    for who in 1..=random.below(PEOPLE + 1) {
        let angle = Angle::new(random.angle(), random.between(0.2, 1.6));
        let offset = position(random, 250.0);
        let stand = ours.take(actor(TARGET), actor(who), angle, offset);
        let taken = theirs.take(game, FORMS + TARGET, who, &numbers(&angle), offset);
        assert_eq!(stand.is_some(), taken != 0);
        theirs.stands.extend(stand.map(|stand| (stand, taken)));
    }
}

fn same_rings(ours: &Rings, theirs: &Original, game: &Game) -> Result<(), TestCaseError> {
    for who in 1..=PEOPLE {
        prop_assert_eq!(
            all_bits(ours.angle_of(actor(TARGET), actor(who)).iter().map(numbers)),
            all_bits(theirs.angle_of(game, FORMS + TARGET, who)),
            "where {} is",
            who
        );
    }
    Ok(())
}

/// What the game saves for a search, as if nobody waited for it.
///
/// # Safety
///
/// `search` is one of the game.
unsafe fn save_theirs(game: &mut Game, search: usize) -> Vec<u8> {
    let mut saving = Saving::new();
    // SAFETY: the caller vouches for the search, whose `SaveGame` this is.
    unsafe {
        let result = std::mem::take(&mut *at::<usize>(search + 0x10));
        on_ground(game, |game| {
            game.function::<unsafe extern "win64" fn(usize, &mut Saving)>(0x1_4109_3590)(search, &mut saving);
        });
        *at::<usize>(search + 0x10) = result;
    }
    saving.written().to_vec()
}

fn save_ours(approach: &Approach) -> Vec<u8> {
    let names = Names { gone: vec![] };
    written(|writer| approach.save(None, &names, &mut Saved::default(), Clock::default(), writer))
}

proptest! {
    #![proptest_config(cases(1_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn both_find_the_same_places(seed: u32, steps in 0_usize..8) {
        type Make = unsafe extern "win64" fn(usize, usize, usize, f32);
        type Two = unsafe extern "win64" fn(usize, usize);
        type Goal = unsafe extern "win64" fn(usize, &mut [f32; 3]) -> bool;
        type Arrive = unsafe extern "win64" fn(usize, usize) -> bool;
        type Take = unsafe extern "win64" fn(usize, &mut usize) -> bool;

        let mut game = game();
        prepare(&mut game);
        let mut random = Random::new(seed);
        let mut shared = Shared::default();
        let varied = if seed % 4 == 0 { random.number() } else { 0 };
        let sizes: RingsSettings = shared.vary(&game, varied);
        let mut settings: ApproachSettings = shared.vary(&game, varied);
        // So many directions that a test is over some time.
        settings.directions = [24, 24, 8, 1, 30][random.below(5) as usize];
        // SAFETY: the value of `iCombatTargetLocationCount`.
        unsafe { *game.global::<i32>(0x1_4372_00c0) = settings.directions };

        let person = |random: &mut Random| Person { is_there: true, ..Person::new(random) };
        let people: Vec<_> = (1..=TARGET).map(|_| person(&mut random)).collect();
        let bodies: Vec<_> = (1..).zip(&people).map(|(handle, it)| People::person(&game, handle, it)).collect();
        let (mut rings, mut their_rings) = (Rings::default(), Original::new(&game));
        take_some(&mut rings, &mut their_rings, &game, &mut random);

        let who = 1 + random.below(PEOPLE);
        let me = &people[who as usize - 1];
        let target = &people[TARGET as usize - 1];
        let goal = if random.below(2) == 0 { target.position } else { position(&mut random, 500.0) };
        let (flags, allows_straight) = [(0_u32, true), (1 << 16, false), (1 << 30, false), (2 << 30, false)]
            [random.below(6).saturating_sub(2) as usize];
        let journey =
            Journey { start: me.position, goal, target: target.position, radius: me.radius, allows_straight };
        let distance = random.between(40.0, 400.0);

        let mesh_functions = [0, stand_ins::mesh_number as *const () as usize];
        let mut mesh = Object::new(0x10);
        mesh.set(0, mesh_functions.as_ptr());
        let ground = terrain(&mut random);
        *SCRIPT.lock().unwrap_or_else(PoisonError::into_inner) = Some(Script {
            terrain: ground, mesh: mesh.address(), faced: None, forgets_avoided: false, avoided: Vec::new(),
        });

        let (search, result) = (Object::new(0x80), Object::new(0x20));
        let (mut policy, mut solution, mut builder) = (Object::new(0x30), Object::new(0xb0), Object::new(0x80));
        solution.set(0, 0_usize);
        builder.set(0x10, solution.address());
        let (mut request, mut navigation) = (Object::new(0x168), Object::new(0x200));
        request.set(0x10, journey.start.to_array());
        request.set(0x58, journey.goal.to_array());
        request.set(0xc0, journey.radius);
        request.set(0x140, who);
        request.set(0x144, flags);
        navigation.set(0x168, builder.address());
        navigation.set(0x170, request.address());
        policy.set(0, navigation.address());
        policy.set(0x28, search.address());
        // SAFETY: the constructors of a search and of what waits for it, and `Setup`, which begins a search for a way.
        unsafe {
            on_ground(&mut game, |game| {
                game.function::<Make>(0x1_4109_2480)(
                    search.address(), bodies[who as usize - 1].address(), bodies[TARGET as usize - 1].address(), distance,
                );
                game.function::<Two>(0x1_4109_3c20)(result.address(), search.address());
                *at::<u32>(search.address() + 8) = 100;
                game.function::<Two>(0x1_4109_5ff0)(policy.address(), navigation.address());
            });
        }
        let size = sizes.size(me.radius, me.width);
        let mut ours = Approach::new(actor(who), actor(TARGET), distance, size);
        let plan = ours.plan(&journey, &mut rings, &ground, &settings, &sizes);

        let has_goals = policy.get::<usize>(0x28) != 0;
        let has_failed = navigation.get::<u32>(0x1c8) == 2;
        let (faced, forgets, avoided) =
            script(|script| (script.faced, script.forgets_avoided, std::mem::take(&mut script.avoided)));
        match &plan {
            Plan::Target => prop_assert!(!has_goals && !has_failed),
            Plan::Nowhere => prop_assert!(!has_goals && has_failed),
            Plan::Goals { tolerance, avoided: around } => {
                prop_assert!(has_goals);
                prop_assert_eq!(faced, Some((goal.to_array(), *tolerance)));
                prop_assert_eq!(around.is_some(), forgets);
                let around: Vec<_> = around.iter().flatten()
                    .map(|&AvoidedBall { center, radius }| bits(center.extend(radius).to_array()))
                    .collect();
                prop_assert_eq!(around, avoided.into_iter().map(bits).collect::<Vec<_>>());
            }
        }
        // SAFETY: the search is that from above.
        let theirs = unsafe { save_theirs(&mut game, search.address()) };
        prop_assert_eq!(save_ours(&ours), theirs, "{:?} {:?} {:?}", plan, ours, ground);
        same_rings(&rings, &their_rings, &game)?;

        // The search for a way comes to some triangles.
        if !has_goals {
            return Ok(());
        }
        for _ in 0..steps {
            let any = random.below(ours.goals().len() as u32 + 1) as usize;
            let triangle = ours.goals().get(any).map_or(TriangleId(MESH << 16 | 77), |goal| goal.triangle);
            let parent = (random.below(3) != 0).then(|| position(&mut random, 600.0));
            let (mut last, mut before, mut reached) = (Object::new(0x60), Object::new(0x60), Object::new(0x20));
            before.set(0x18, parent.unwrap_or_default().to_array());
            last.set(0x50, if parent.is_some() { before.address() } else { 0 });
            navigation.set(0x118, last.address());
            reached.set(0, mesh.address());
            reached.set(8, triangle.0 as u16);
            // SAFETY: `IsGoal` of what began the search, which asks it with `FindGoal`.
            let is_over = unsafe {
                on_ground(&mut game, |game| {
                    game.function::<Arrive>(0x1_4109_6280)(policy.address(), reached.address())
                })
            };
            prop_assert_eq!(ours.arrive(triangle, parent.unwrap_or(journey.start), &mut rings), is_over);
            // SAFETY: as above.
            let theirs = unsafe { save_theirs(&mut game, search.address()) };
            prop_assert_eq!(save_ours(&ours), theirs);
            same_rings(&rings, &their_rings, &game)?;
            if is_over {
                prop_assert_eq!(ours.state(), ApproachState::Found);
                let mut end = [0.0; 3];
                // SAFETY: `GetGoalLocation` of what began the search.
                unsafe { game.function::<Goal>(0x1_4109_62c0)(policy.address(), &mut end) };
                prop_assert_eq!(ours.end().map(|end| end.to_array()), Some(end));
                break;
            }
        }
        for _ in 0..2 {
            let mut stand = 0;
            // SAFETY: `GetResult` of what waits for the search.
            let is_there = unsafe { game.function::<Take>(0x1_4109_3d10)(result.address(), &mut stand) };
            prop_assert!(is_there);
            prop_assert_eq!(ours.take_stand().is_some(), stand != 0);
        }

        // Ours reads what the game wrote, and the game what ours did.
        let data = save_ours(&ours);
        let mut names = Names { gone: vec![] };
        let (mut back, waits) = read(&data, |reader| {
            Approach::load(&mut names, &mut Loaded::default(), Clock::default(), reader)
        });
        prop_assert!(waits.is_none() && !back.is_wanted);
        back.is_wanted = true;
        prop_assert_eq!(&back, &ours);
        let (other, mut loading) = (Object::new(0x80), Loading::new(&data, NEWEST));
        // SAFETY: an empty search, whose `LoadGame` this is.
        let again = unsafe {
            game.function::<unsafe extern "win64" fn(usize)>(0x1_4109_a2f0)(other.address());
            on_ground(&mut game, |game| {
                game.function::<unsafe extern "win64" fn(usize, &mut Loading<'_>)>(0x1_4109_38e0)(other.address(), &mut loading);
            });
            save_theirs(&mut game, other.address())
        };
        prop_assert_eq!(loading.position as usize, data.len());
        prop_assert_eq!(again, data);
    }

    /// Somebody takes the place where they are.
    #[test]
    #[ignore = "needs the game's executable"]
    fn people_keep_the_place_where_they_are(seed: u32) {
        type TakeHere = unsafe extern "win64" fn(usize, usize, &mut usize) -> bool;

        let mut game = game();
        prepare(&mut game);
        let mut random = Random::new(seed);
        let settings: RingsSettings = game.settings(0);
        let mut people: Vec<_> =
            (1..=TARGET).map(|_| Person { is_there: true, ..Person::new(&mut random) }).collect();
        let who = 1 + random.below(PEOPLE);
        if random.below(8) == 0 {
            // Right above the target.
            let target = people[TARGET as usize - 1].position;
            people[who as usize - 1].position = target + Vec3::Z * 90.0;
        }
        let bodies: Vec<_> = (1..).zip(&people).map(|(handle, it)| People::person(&game, handle, it)).collect();
        let (mut rings, mut their_rings) = (Rings::default(), Original::new(&game));
        take_some(&mut rings, &mut their_rings, &game, &mut random);
        let ground = terrain(&mut random);
        *SCRIPT.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(Script { terrain: ground, mesh: 0, faced: None, forgets_avoided: false, avoided: Vec::new() });

        let me = &people[who as usize - 1];
        let here = rings.take_here(
            [actor(who), actor(TARGET)],
            [me.position, people[TARGET as usize - 1].position],
            settings.size(me.radius, me.width),
            me.aim_heading,
            &settings,
            || ground.has_ground.then_some(ground.is_straight),
        );
        let mut stand = 0;
        // SAFETY: `ReserveCurrentLocation`.
        let is_good = unsafe {
            on_ground(&mut game, |game| {
                game.function::<TakeHere>(0x1_4109_5da0)(
                    bodies[who as usize - 1].address(), bodies[TARGET as usize - 1].address(), &mut stand,
                )
            })
        };
        let expected = match here {
            Here::Taken(_) => (true, true),
            Here::Unknown => (true, false),
            Here::Blocked | Here::Full => (false, false),
        };
        prop_assert_eq!(expected, (is_good, stand != 0));
        same_rings(&rings, &their_rings, &game)?;
        if let Here::Taken(stand_here) = here {
            // SAFETY: where a place of the game has its offset.
            let offset = unsafe { *at::<[f32; 3]>(stand + 0x28) };
            prop_assert_eq!(rings.stand(stand_here).unwrap().offset.to_array(), offset);
        }
    }
}

/// Things that are only a number: the search is 0, and the place 1.
struct Numbers(Names);

const CLASSES: [&str; 2] = ["CombatTargetLocationSearch", "CombatTargetLocation"];

fn thing(index: usize) -> Thing {
    Thing::Kept(slotmap::KeyData::from_ffi((1 << 32) | (index as u64 + 1)).into())
}

fn index(wanted: Thing) -> usize {
    [0, 1].into_iter().find(|&index| thing(index) == wanted).unwrap()
}

impl Things for Numbers {
    fn id(&self, reference: ReferenceKey) -> FormId {
        self.0.id(reference)
    }
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.0.reference(id)
    }
    fn actor(&self, id: FormId) -> Option<ActorKey> {
        self.0.actor(id)
    }
    fn space(&self, id: FormId) -> Option<Space> {
        self.0.space(id)
    }
    fn class(&self, thing: Thing) -> Class {
        Class::named(CLASSES[index(thing)])
    }
    fn save(&self, thing: Thing, _: &mut Saved, _: Clock, writer: &mut Writer<'_>) {
        writer.bytes([index(thing) as u8]);
    }
    fn create(&mut self, class: Class) -> Option<Thing> {
        CLASSES.iter().position(|&name| Class::named(name) == class).map(thing)
    }
    fn load(&mut self, thing: Thing, _: &mut Loaded, _: Clock, reader: &mut Reader<'_>) -> f4_formats::Result<()> {
        assert_eq!(reader.read::<u8>()?, index(thing) as u8);
        Ok(())
    }
}

/// Whoever waits for a search has it in front of the place that it found.
#[test]
#[ignore = "needs the game's executable"]
fn who_waits_for_a_search_is_in_saves() {
    extern "win64" fn save(buffer: &mut Saving, object: usize) {
        buffer.push(&[object as u8]);
    }
    extern "win64" fn load(buffer: &mut Loading<'_>) -> usize {
        let [object] = buffer.take::<1>();
        OBJECTS.get()[usize::from(object)]
    }
    thread_local! {
        static OBJECTS: std::cell::Cell<[usize; 2]> = const { std::cell::Cell::new([0; 2]) };
    }

    let mut game = game();
    let (mut result, back) = (Object::new(0x20), Object::new(0x20));
    let objects = [Object::new(0x80), Object::new(0x80)];
    OBJECTS.set(objects.each_ref().map(Object::address));
    // What is written of a thing here is its number, which the stand-in gets in place of an address.
    result.set(0x10, [0_usize, 1]);
    let (mut saving, data) = (Saving::new(), [0, 1]);
    let mut loading = Loading::new(&data, NEWEST);
    let functions: [(usize, *const c_void); 2] = [(0x1_4108_bbf0, save as _), (0x1_4108_b190, load as _)];
    let pointer = ptr::from_ref(&*game);
    // SAFETY: `CombatObjectT::Save` and `Load` are replaced, and then `SaveGame` and `LoadGame` of what waits for a search.
    unsafe {
        replaced(&mut game, &functions, || {
            let game = &*pointer;
            game.function::<unsafe extern "win64" fn(usize, &mut Saving)>(0x1_4109_3df0)(result.address(), &mut saving);
            game.function::<unsafe extern "win64" fn(usize, &mut Loading<'_>)>(0x1_4109_3e30)(
                back.address(),
                &mut loading,
            );
        });
    }
    assert_eq!(saving.written(), data);
    assert_eq!(back.get::<[usize; 2]>(0x10), OBJECTS.get());

    let mut names = Numbers(Names { gone: vec![] });
    let waiting = Waiting { search: Some(thing(0)), stand: Some(thing(1)) };
    let ours = written(|writer| waiting.save(&names, &mut Saved::default(), Clock::default(), writer));
    // In front of each are its number in the save and its class.
    const ONE: usize = 8 + 4 + 1;
    assert_eq!([ours[ONE - 1], ours[2 * ONE - 1]], data);
    let back = read(&ours, |reader| Waiting::load(&mut names, &mut Loaded::default(), Clock::default(), reader));
    assert_eq!(back, waiting);
}
