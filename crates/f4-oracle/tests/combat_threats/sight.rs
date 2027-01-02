//! What is between two places. The engine for physics is the test's own: it says what each line meets.

use std::{
    cell::RefCell,
    ffi::c_void,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_ai::{
    combat::questions::sight::{self, Blocked, Met, Obstacle, Probe, Shot, ShotSettings, Sought, View, Viewpoint},
    detection::awareness::Awareness,
};
use f4_core::random::Random;
use f4_forms::projectile::Projectile;
use f4_oracle::game::{Game, game};
use f4_world::time::{Clock, TimeStamp};
use glam::Vec3;

use super::{
    places::WORLD_GRAVITY,
    stage::{Actor, Object, replaced, set_player, set_time},
    world::{IS_ACTOR, at, key, vector},
};

/// What a line was asked for, as the game and the port say it: both ends, how thick it is, whose body does not count, and the layers.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Asked {
    ends: [Vec3; 2],
    radius: f32,
    group: u32,
    sought: Sought,
}

/// What the engine answers, and what it was asked.
#[derive(Default)]
struct Engine {
    /// The line that meets something, counted from 0, which thing that is, and how far along the line.
    meets: Option<(usize, usize, f32)>,
    ends: [Vec3; 2],
    asked: Vec<Asked>,
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

fn with_engine<R>(action: impl FnOnce(&mut Engine) -> R) -> R {
    action(ENGINE.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

unsafe extern "win64" fn set_ends(_: usize, from: *const [f32; 3], to: *const [f32; 3]) {
    // SAFETY: the game gives two places.
    let ends = unsafe { [from.read().into(), to.read().into()] };
    with_engine(|engine| engine.ends = ends);
}

/// Where the data of a pick has its filter and its layers.
const FILTER: usize = 0xc;
const LAYERS: usize = 0xc8;

/// Gives what a line meets: an address, or 0.
unsafe extern "win64" fn pick(_: usize, data: usize) -> usize {
    // SAFETY: the game gives the data of a pick.
    let (filter, layers) = unsafe { (at::<u32>(data, FILTER), at::<u64>(data, LAYERS)) };
    let sought = if layers == 0 { Sought::MetBy(filter as u8 & 0x7f) } else { Sought::Layers(layers) };
    with_engine(|engine| {
        let number = engine.asked.len();
        engine.asked.push(Asked { ends: engine.ends, radius: 0.0, group: filter >> 16, sought });
        engine.meets.filter(|(line, ..)| *line == number).map_or(0, |(_, thing, _)| thing)
    })
}

/// A line in the units of the engine: where it begins, and its direction with a factor.
///
/// # Safety
///
/// There must be one.
unsafe fn ends_of(ray: usize) -> [Vec3; 2] {
    // SAFETY: the caller vouches for it.
    unsafe {
        let [x, y, z, _] = at::<[f32; 4]>(ray, 0);
        let [along_x, along_y, along_z, factor] = at::<[f32; 4]>(ray, 0x10);
        let (from, way) = (Vec3::new(x, y, z), Vec3::new(along_x, along_y, along_z) * factor);
        [from, from + way].map(|end| end / at::<f32>(SCALE, 0))
    }
}
/// Where the game has the factor for these units.
const SCALE: usize = 0x1_45ad_87e0;

/// The pick in a cell, whose data has the line.
unsafe extern "win64" fn pick_in_cell(cell: usize, data: usize) -> usize {
    // SAFETY: as above.
    unsafe {
        let ends = ends_of(data + 0x20);
        with_engine(|engine| engine.ends = ends);
        pick(cell, data)
    }
}

/// A ball that moves along a line: `hknpWorld::castShape`.
unsafe extern "win64" fn cast(_: usize, query: usize, _: usize, collector: usize) {
    /// Where the collector has the first thing that was met, and whether there is one.
    const BODY: usize = 0x60;
    const HAS_HIT: usize = 0x80;
    // SAFETY: the game gives a question with a ball and a filter with layers, and a collector.
    unsafe {
        let ball = at::<usize>(query, 0x20);
        let sought = at::<usize>(query, 0);
        let (layers, filter) = (at(sought, 0x18), at::<u32>(sought, 0x20));
        let asked = Asked {
            ends: ends_of(query + 0x30),
            radius: at::<f32>(ball, 0x14) / at::<f32>(SCALE, 0),
            group: filter >> 16,
            sought: Sought::Layers(layers),
        };
        let thing = with_engine(|engine| {
            engine.asked.push(asked);
            engine.meets.filter(|(line, ..)| *line + 1 == engine.asked.len()).map(|(_, thing, _)| thing)
        });
        if let Some(thing) = thing {
            // What is not a thing has no model of its own.
            BODY_MODEL.store(if thing == GROUND { 0 } else { thing }, Ordering::Relaxed);
            ((collector + BODY) as *mut u32).write(1);
            ((collector + HAS_HIT) as *mut bool).write(true);
        }
    }
}
/// The model of the body that a ball met.
static BODY_MODEL: AtomicUsize = AtomicUsize::new(0);
extern "win64" fn model_of_body() -> usize {
    BODY_MODEL.load(Ordering::Relaxed)
}
extern "win64" fn ground() -> usize {
    GROUND
}

extern "win64" fn part(_: usize) -> f32 {
    with_engine(|engine| engine.meets.map_or(0.0, |(.., part)| part))
}

/// What is met is the thing itself here. The ground is none.
extern "win64" fn thing_of(model: usize) -> usize {
    if model == GROUND { 0 } else { model }
}
const GROUND: usize = 0x10;

/// Somebody's group is their number.
unsafe extern "win64" fn group(actor: usize) -> u32 {
    // SAFETY: somebody of the test.
    unsafe { at::<u32>(actor, 0x14) }
}
unsafe extern "win64" fn filter(actor: usize, filter: *mut u32) -> *mut u32 {
    // SAFETY: as above, and room for the result.
    unsafe { filter.write(group(actor) << 16 | 0x1e) };
    filter
}

/// Where a test puts the offset of somebody's head.
const HEAD: usize = 0xdc0;
unsafe extern "win64" fn head(actor: usize, place: *mut [f32; 3], _: u32) -> *mut [f32; 3] {
    // SAFETY: as above.
    unsafe { place.write((Vec3::from(at::<[f32; 3]>(actor, 0xd0)) + Vec3::from(at::<[f32; 3]>(actor, HEAD))).into()) };
    place
}
unsafe extern "win64" fn highest(thing: usize, corner: *mut [f32; 4]) -> *mut [f32; 4] {
    // SAFETY: as above. Together with the lowest corner, which is at the origin, this is twice the middle.
    unsafe { corner.write((Vec3::from(at::<[f32; 3]>(thing, HEAD)) * 2.0).extend(0.0).to_array()) };
    corner
}
unsafe extern "win64" fn lowest(_: usize, corner: *mut [f32; 4]) -> *mut [f32; 4] {
    // SAFETY: as above.
    unsafe { corner.write([0.0; 4]) };
    corner
}

/// Some place in memory that is not 0, for what the game only looks for.
extern "win64" fn there(_: usize) -> usize {
    static THERE: [usize; 0x40] = [1; 0x40];
    THERE.as_ptr().expose_provenance()
}
extern "win64" fn nothing() {}

const FUNCTIONS: [(usize, *const c_void); 8] = [
    (0x1_4002_66c0, set_ends as *const c_void),
    (0x1_400f_be70, pick as *const c_void),
    (0x1_41d7_2ff0, part as *const c_void),
    (0x1_4040_8580, thing_of as *const c_void),
    (0x1_40d9_6270, group as *const c_void),
    (0x1_40d9_61b0, filter as *const c_void),
    (0x1_403b_49a0, there as *const c_void),
    (0x1_4083_6480, nothing as *const c_void),
];

/// What only shots need.
const FOR_SHOTS: [(usize, *const c_void); 9] = [
    (0x1_403b_4aa0, pick_in_cell as *const c_void),
    (0x1_4151_fd40, cast as *const c_void),
    (0x1_41d7_2fb0, nothing as *const c_void),
    (0x1_41d8_c5f0, model_of_body as *const c_void),
    (0x1_403b_30f0, ground as *const c_void),
    (0x1_41d6_d8d0, nothing as *const c_void),
    (0x1_41d6_d8f0, nothing as *const c_void),
    (0x1_414b_2500, nothing as *const c_void),
    (0x1_414b_2640, nothing as *const c_void),
];

/// Where the game has its table of layers, and in it the layers that each collides with.
const TABLE: usize = 0x1_458e_0ad8;
const COLLIDES: usize = 0x1a0;
/// Where it has the number of the last group, and what that is in a test. Without somebody, it takes the next one.
const LAST_GROUP: usize = 0x1c;
const GROUP: u32 = 77;

struct World {
    table: Object,
    people: [Actor; 2],
    engine: RefCell<Engine>,
}

impl World {
    fn new(game: &Game, random: &mut Random) -> Self {
        let mut table = Object::new(0x600);
        for layer in 0..64 {
            let bits = u64::from(random.below(u32::MAX)) << 32 | u64::from(random.below(u32::MAX));
            table.set(COLLIDES + layer * 8, bits);
        }
        table.set(LAST_GROUP, GROUP);
        let people = [1, 2].map(|index| {
            let mut person = Actor::new(game, index);
            person.actor.set(0x14, index);
            person.actor.set(0x1a, IS_ACTOR);
            person.place(vector(random, 500.0));
            person.actor.set(HEAD, vector(random, 100.0).to_array());
            person.functions[0x898 / 8] = head as *const c_void;
            person.functions[0x498 / 8] = lowest as *const c_void;
            person.functions[0x4a0 / 8] = highest as *const c_void;
            // A cell, and a part of the process that says which group somebody is in.
            person.actor.set(0xb8, there(0));
            person.actor.set(0xf0, there(0));
            person
        });
        // SAFETY: a pointer in the image.
        unsafe { *game.global::<usize>(TABLE) = table.address() };
        Self { table, people, engine: RefCell::default() }
    }

    /// Lets one of the next lines meet something, or none.
    fn meet(&self, random: &mut Random, lines: u32) {
        let thing = [GROUND, self.people[0].address(), self.people[1].address()][random.below(3) as usize];
        let meets = (random.below(3) > 0).then(|| (random.below(lines) as usize, thing, random.unit()));
        with_engine(|engine| *engine = Engine { meets, ..Engine::default() });
        *self.engine.borrow_mut() = Engine { meets, ..Engine::default() };
    }

    /// Whether both asked the same. Ways that fall can differ by `off`.
    fn is_same(&self, off: f32) -> bool {
        with_engine(|theirs| {
            let ours = &self.engine.borrow().asked;
            let same = |(ours, theirs): (&Asked, &Asked)| {
                let same_end = |index: usize| ours.ends[index].abs_diff_eq(theirs.ends[index], off);
                let same_radius = (ours.radius - theirs.radius).abs() < 1e-4;
                same_end(0) && same_end(1) && same_radius && ours.group == theirs.group && ours.sought == theirs.sought
            };
            let is_same = ours.len() == theirs.asked.len() && ours.iter().zip(&theirs.asked).all(same);
            if !is_same {
                println!("{ours:?}\n{:?}", theirs.asked);
            }
            is_same
        })
    }

    fn address(&self, blocked: Option<Blocked>) -> usize {
        let thing = blocked.and_then(|blocked| blocked.by);
        (0..2).find(|index| thing == Some(key(*index as u32 + 1))).map_or(0, |index| self.people[index].address())
    }

    fn viewpoint(&self, index: usize) -> Viewpoint {
        let person = &self.people[index].actor;
        let [place, head] = [0xd0, HEAD].map(|offset| Vec3::from_array(person.get(offset)));
        Viewpoint { thing: key(index as u32 + 1), is_actor: person.get::<u8>(0x1a) == IS_ACTOR, place, head }
    }
}

impl View for World {
    fn first(&self, probe: &Probe<'_>) -> Option<Met> {
        let mut engine = self.engine.borrow_mut();
        let number = engine.asked.len();
        let group = probe.besides.map_or(GROUP + 1, super::world::index_of);
        engine.asked.push(Asked { ends: [probe.from, probe.to], radius: probe.radius, group, sought: probe.sought });
        let (_, thing, part) = engine.meets.filter(|(line, ..)| *line == number)?;
        let thing = (0..2).find(|index| self.people[*index].address() == thing).map(|index| key(index as u32 + 1));
        Some(Met { thing, part })
    }
    fn met_by(&self, layer: u8) -> u64 {
        self.table.get(COLLIDES + usize::from(layer) * 8)
    }
    fn push(&self, _: &Obstacle, _: f32) -> f32 {
        unreachable!("only things that are in the way are asked about")
    }
}

/// What the game says about something in the way.
#[derive(Clone, Copy, Debug)]
struct GameBlocked {
    thing: usize,
    place: [f32; 3],
    part: f32,
}

const UNTOUCHED: GameBlocked = GameBlocked { thing: 0, place: [7.0; 3], part: 7.0 };

fn same_answer(world: &World, ours: Result<(), Blocked>, is_open: bool, theirs: &GameBlocked, off: f32) -> bool {
    match ours {
        Ok(()) => is_open,
        Err(blocked) => {
            !is_open
                && world.address(Some(blocked)) == theirs.thing
                && blocked.place.abs_diff_eq(theirs.place.into(), off)
                && (blocked.part - theirs.part).abs() < 1e-5
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_ask_for_the_same_layers() {
    const MOVE: usize = 0x1_410b_16a0;
    const MOVE_TO: usize = 0x1_410b_16f0;
    const FREE: usize = 0x1_410b_17b0;
    type Place = *const [f32; 3];
    type Move = unsafe extern "win64" fn(usize, Place, Place, *mut [f32; 3], *mut usize, *mut f32) -> bool;
    type MoveTo = unsafe extern "win64" fn(usize, usize, Place, Place, *mut [f32; 3], *mut usize, *mut f32) -> bool;
    type Free = unsafe extern "win64" fn(Place, Place, *mut [f32; 3], *mut usize, *mut f32) -> bool;

    let mut game = game();
    let mut random = Random::new(3);
    for _ in 0..500 {
        let world = World::new(&game, &mut random);
        let [from, to] = [(); 2].map(|()| vector(&mut random, 900.0));
        let (start, end) = (from.to_array(), to.to_array());
        let walker = (random.below(4) > 0).then(|| key(1));
        let address = walker.map_or(0, |_| world.people[0].address());

        let mut theirs = UNTOUCHED;
        world.meet(&mut random, 1);
        let ours = sight::can_move(&world, walker, from, to);
        // SAFETY: the signatures are those of the originals.
        let is_open = unsafe {
            let call = game.function::<Move>(MOVE);
            replaced(&mut game, &FUNCTIONS, || {
                call(address, &start, &end, &mut theirs.place, &mut theirs.thing, &mut theirs.part)
            })
        };
        assert!(world.is_same(0.0) && same_answer(&world, ours, is_open, &theirs, 1e-3), "{ours:?} {theirs:?}");

        let mut theirs = UNTOUCHED;
        world.meet(&mut random, 1);
        let target = world.people[1].address();
        let ours = sight::can_move_to(&world, Some(key(1)), key(2), from, to);
        // SAFETY: as above.
        let is_open = unsafe {
            let call = game.function::<MoveTo>(MOVE_TO);
            replaced(&mut game, &FUNCTIONS, || {
                let walker = world.people[0].address();
                call(walker, target, &start, &end, &mut theirs.place, &mut theirs.thing, &mut theirs.part)
            })
        };
        assert!(world.is_same(0.0) && same_answer(&world, ours, is_open, &theirs, 1e-3), "{ours:?} {theirs:?}");

        // Each line of nobody has a new group.
        let mut theirs = UNTOUCHED;
        world.meet(&mut random, 1);
        // SAFETY: a pointer to the table of the test.
        unsafe { *game.global::<u32>(world.table.address() + LAST_GROUP) = GROUP };
        let ours = sight::is_free(&world, from, to);
        // SAFETY: as above.
        let is_open = unsafe {
            let call = game.function::<Free>(FREE);
            replaced(&mut game, &FUNCTIONS, || {
                call(&start, &end, &mut theirs.place, &mut theirs.thing, &mut theirs.part)
            })
        };
        assert!(world.is_same(0.0) && same_answer(&world, ours, is_open, &theirs, 1e-3), "{ours:?} {theirs:?}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_see_each_other_the_same() {
    const SEES: usize = 0x1_410b_1800;
    const SEES_EXACTLY: usize = 0x1_410b_1af0;
    const HAS_CLEAR_VIEW: usize = 0x1_410b_1cf0;
    const KNOWLEDGE: usize = 0x1_40da_a310;
    type Sees = unsafe extern "win64" fn(usize, usize, *const [f32; 3], *const [f32; 3], i32) -> bool;
    type HasClearView = unsafe extern "win64" fn(usize, usize) -> bool;

    /// Where somebody has what they know of the other one here.
    const KNOWN: usize = 0xdd0;
    unsafe extern "win64" fn knowledge(actor: usize) -> usize {
        // SAFETY: somebody of the test.
        unsafe { at(actor, KNOWN) }
    }

    let mut game = game();
    let mut random = Random::new(4);
    for _ in 0..1000 {
        let mut world = World::new(&game, &mut random);
        if random.below(3) == 0 {
            world.people[1].actor.set(0x1a, 0x40_u8);
        }
        let through = (random.below(2) == 0).then(|| random.below(64) as u8);
        let layer = through.map_or(-1, i32::from);
        let [observer, target] = [0, 1].map(|index| world.viewpoint(index));
        let [one, other] = [0, 1].map(|index| world.people[index].address());

        world.meet(&mut random, 1);
        let ours = sight::sees(&world, &observer, &target, through);
        // SAFETY: the signatures are those of the originals.
        let theirs = unsafe {
            let call = game.function::<Sees>(SEES);
            replaced(&mut game, &FUNCTIONS, || {
                call(one, other, &observer.place.to_array(), &target.place.to_array(), layer)
            })
        };
        assert!(world.is_same(1e-3) && ours == theirs, "{observer:?} {target:?} {ours} {theirs}");

        // Each of them can be missing.
        world.meet(&mut random, 1);
        let [has_observer, has_target] = [(); 2].map(|()| random.below(3) > 0);
        let ends = [(); 2].map(|()| vector(&mut random, 900.0));
        let given = [has_observer.then_some(&observer), has_target.then_some(&target)];
        if has_observer || has_target && target.is_actor {
            let ours = sight::sees_exactly(&world, given[0], given[1], ends, through);
            let [one, other] = [if has_observer { one } else { 0 }, if has_target { other } else { 0 }];
            // SAFETY: as above.
            let theirs = unsafe {
                let call = game.function::<Sees>(SEES_EXACTLY);
                replaced(&mut game, &FUNCTIONS, || call(one, other, &ends[0].to_array(), &ends[1].to_array(), layer))
            };
            assert!(world.is_same(0.0) && ours == theirs, "{given:?} {ours} {theirs}");
        }

        // What they know from before.
        let seconds = random.between(10.0, 20.0);
        let clock: Clock = set_time(&game, seconds);
        let known = (random.below(4) > 0).then(|| Awareness {
            unobstructed: random.below(2) == 0,
            looked_at: TimeStamp::from_saved(random.between(-4.0, 1.0), clock),
            ..Awareness::default()
        });
        let mut state = Object::new(0x60);
        state.set(8, 5_u32);
        if let Some(known) = known {
            state.set(0x48, seconds - known.looked_at.elapsed(clock));
            state.set(0x50, u32::from(known.unobstructed) << 3);
        }
        world.people[0].actor.set(KNOWN, if known.is_some() { state.address() } else { 0 });
        world.meet(&mut random, 1);
        let ours = sight::has_clear_view(known.as_ref(), clock, || sight::sees(&world, &observer, &target, None));
        // SAFETY: as above.
        let theirs = unsafe {
            let call = game.function::<HasClearView>(HAS_CLEAR_VIEW);
            let functions: Vec<_> = FUNCTIONS.into_iter().chain([(KNOWLEDGE, knowledge as *const c_void)]).collect();
            replaced(&mut game, &functions, || call(one, other))
        };
        assert!(world.is_same(1e-3) && ours == theirs, "{known:?} {ours} {theirs}");
    }
}

/// Writes a record as far as the game reads it here.
fn write_projectile(object: &mut Object, record: &Projectile, layer: &Object) {
    object.set(0xc0, record.flags);
    object.set(0xc4, record.gravity);
    object.set(0x110, record.force);
    object.set(0x124, record.radius);
    object.set(0x138, layer.address());
}

#[test]
#[ignore = "needs the game's executable"]
fn shots_look_along_the_same_way() {
    const REACHES: usize = 0x1_410b_0dc0;
    type Place = *const [f32; 3];
    type Reaches =
        unsafe extern "win64" fn(usize, usize, f32, Place, Place, *mut [f32; 3], *mut usize, *mut f32) -> bool;

    let mut game = game();
    let mut random = Random::new(5);
    let (mut curves, mut thick) = (0, 0);
    for _ in 0..2000 {
        let world = World::new(&game, &mut random);
        // With less than no parts, the game counts on for a very long time.
        let has_parts = |settings: &ShotSettings| settings.parts >= 0 && settings.player_parts >= 0;
        let settings = (random.below(9)..).map(|seed| game.settings(seed)).find(has_parts).unwrap();
        let motions = [Projectile::MISSILE, Projectile::GRENADE, Projectile::BEAM, Projectile::ARROW];
        let extra = [0, Projectile::HITS_AT_ONCE, Projectile::PASSES_TRANSPARENT][random.below(3) as usize];
        let record = Projectile {
            flags: motions[random.below(4) as usize] | extra,
            gravity: random.between(0.1, 1.5) * random.below(2) as f32,
            force: random.between(0.0, 20.0),
            radius: random.between(0.0, 10.0),
            ..Projectile::default()
        };
        // The number of a layer is behind its name.
        let number = random.below(64);
        let mut layer = Object::new(0x80);
        for offset in (0x20..0x80).step_by(4) {
            layer.set(offset, number);
        }
        let mut object = Object::new(0x180);
        write_projectile(&mut object, &record, &layer);
        let has_projectile = random.below(5) > 0;
        let is_player = random.below(3) == 0;
        let shot = Shot {
            projectile: has_projectile.then_some(&record),
            layer: has_projectile.then_some(number as u8),
            speed: random.between(500.0, 3000.0),
            shooter: key(1),
            is_player,
        };
        set_player(&game, world.people[usize::from(!is_player)].address());
        let from = vector(&mut random, 500.0);
        let to = from + vector(&mut random, 1000.0);
        let fall = random.between(400.0, 900.0);
        world.meet(&mut random, 4);
        let ours = settings.reaches(&world, &shot, from, to, fall);
        let mut theirs = UNTOUCHED;
        // SAFETY: a number in the image, and the signature of the original.
        let is_open = unsafe {
            *game.global::<f32>(WORLD_GRAVITY) = fall;
            let call = game.function::<Reaches>(REACHES);
            let functions: Vec<_> = FUNCTIONS.into_iter().chain(FOR_SHOTS).collect();
            let projectile = if has_projectile { object.address() } else { 0 };
            replaced(&mut game, &functions, || {
                call(
                    world.people[0].address(),
                    projectile,
                    shot.speed,
                    &from.to_array(),
                    &to.to_array(),
                    &mut theirs.place,
                    &mut theirs.thing,
                    &mut theirs.part,
                )
            })
        };
        // Rounded sines and tangents count more on steep ways.
        let way = to - from;
        let steepness = way.length() / way.truncate().length();
        let off = 0.01 + 0.02 * steepness * steepness;
        assert!(
            world.is_same(off) && same_answer(&world, ours, is_open, &theirs, off),
            "{shot:?} {from} {to}: {ours:?} {is_open} {theirs:?}"
        );
        let asked = &world.engine.borrow().asked;
        curves += usize::from(asked.len() > 1);
        thick += usize::from(asked.iter().any(|asked| asked.radius > 0.0));
    }
    assert!(curves > 300 && thick > 300, "{curves} {thick}");
}

/// What the game's own function makes of a force.
struct Pushes<'a>(&'a Game);

impl View for Pushes<'_> {
    fn first(&self, _: &Probe<'_>) -> Option<Met> {
        unreachable!("only what is in the way is asked about")
    }
    fn met_by(&self, _: u8) -> u64 {
        unreachable!("as above")
    }
    fn push(&self, obstacle: &Obstacle, force: f32) -> f32 {
        const PUSH: usize = 0x1_4063_bb20;
        // SAFETY: the signature is that of the original.
        let push = unsafe { self.0.function::<unsafe extern "win64" fn(f32, u32, f32, bool) -> f32>(PUSH) };
        // SAFETY: it only needs settings.
        unsafe { push(force, obstacle.layer.into(), obstacle.mass.unwrap(), true) }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn shots_ignore_the_same_things() {
    const CREATE: usize = 0x1_410b_e4f0;
    const ADD_HIT: usize = 0x1_410b_ed00;
    const ADD_CLOSEST: usize = 0x1_414a_e7e0;
    type Create = unsafe extern "win64" fn(usize, usize, f32);
    type AddHit = unsafe extern "win64" fn(usize, usize);
    /// Where the test sees that something counts.
    const COUNTS: usize = 0xb8;
    unsafe extern "win64" fn add_closest(collector: usize) {
        // SAFETY: the collector of the test.
        unsafe { ((collector + COUNTS) as *mut u32).write(1) };
    }

    let mut game = game();
    let mut random = Random::new(6);
    let mut counts = [0; 2];
    for _ in 0..3000 {
        let settings: ShotSettings = game.settings(random.below(3));
        let layer = [4, 29, 64, random.below(128)][random.below(4) as usize];
        let force = random.between(-2.0, 30.0);
        let can_be_pushed = random.below(4) > 0;
        // The engine has one divided by the mass, and only the upper half of that number.
        let inverse = f32::from_bits((1.0 / random.between(0.5, 30.0)).to_bits() & 0xffff_0000);
        let (mut body, mut motion) = (Object::new(0x90), Object::new(0x80));
        body.set(0x40, if can_be_pushed { 2_u32 } else { [1, 4][random.below(2) as usize] });
        motion.set(0x26, (inverse.to_bits() >> 16) as u16);
        let mut engine = Object::new(0x700);
        engine.set(0x20, body.address());
        engine.set(0xe0, motion.address());
        let mut hit = Object::new(0x60);
        hit.set(0x20, 0.5_f32);
        hit.set(0x4c, layer | 3 << 16);
        let collector = Object::new(0xc0);
        // SAFETY: the signatures are those of the originals, and a number in the image.
        unsafe {
            let (create, add) = (game.function::<Create>(CREATE), game.function::<AddHit>(ADD_HIT));
            let add_closest = [(ADD_CLOSEST, add_closest as *const c_void)];
            let functions: Vec<_> = FOR_SHOTS.into_iter().chain(add_closest).collect();
            replaced(&mut game, &functions, || {
                create(collector.address(), engine.address(), force);
                add(collector.address(), hit.address());
            });
        }
        let obstacle = Obstacle { layer: layer as u8, mass: can_be_pushed.then_some(1.0 / inverse) };
        let ours = settings.ignores(&Pushes(&game), &obstacle, force);
        assert_eq!(ours, collector.get::<u32>(COUNTS) == 0, "{obstacle:?} {force}");
        counts[usize::from(ours)] += 1;
    }
    assert!(counts.iter().all(|count| *count > 300), "{counts:?}");
}
