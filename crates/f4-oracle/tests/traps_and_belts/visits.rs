//! Who is in an area, and whom a trap touches: `ActiveTriggers` and `TESTrapListener` of the game hear the same as ours, in
//! any order, and have to tell the same.
//!
//! The bodies are real ones, in a world of the game and in one of ours. What they belong to is made up.

use std::{cell::RefCell, ffi::c_void, time::Duration};

use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_physics::{BodyKey, Engine, Event, Layers, METER, Pose, engine::Space};
use f4_world::{
    ReferenceKey,
    physics::visits::{Notice, Touched, Traps, VisitSettings, VisitorKind, Visitors, Visits, touched},
};
use glam::Vec3;
use slotmap::SlotMap;

use crate::{
    both::{Both, Kind, Sample, any_vector, number, samples, triggers},
    original::{Number, vector},
};

/// Something that has bodies.
#[derive(Clone, Debug)]
struct Thing {
    bodies: Vec<Number>,
    kind: VisitorKind,
    /// Which areas it can do something with, one bit for each.
    interacts: u32,
    /// Whether its model is gone.
    is_gone: bool,
    /// The `TESObjectREFR`.
    reference: usize,
}

/// Something that the game told: what, where, who, and a number.
type Told = (&'static str, usize, usize, u32);

/// What the stand-ins answer.
#[derive(Default)]
struct Answers {
    things: Vec<Thing>,
    /// Objects that stand for the collision of each body.
    collisions: Vec<&'static Memory>,
    now: i64,
    told: Vec<Told>,
}

thread_local! {
    static ANSWERS: RefCell<Answers> = RefCell::default();
}

fn ask<R>(question: impl FnOnce(&mut Answers) -> R) -> R {
    ANSWERS.with_borrow_mut(question)
}

/// The place of a thing by its reference.
fn place(reference: usize) -> usize {
    ask(|answers| answers.things.iter().position(|thing| thing.reference == reference).unwrap())
}

/// Each stands for a function of the game, with the arguments that it has as far as they matter.
mod stand_ins {
    use super::*;

    const REFERENCES: usize = 0x28;

    fn owner(body: Number) -> usize {
        ask(|answers| {
            answers.things.iter().find(|thing| thing.bodies.contains(&body)).map_or(0, |thing| thing.reference)
        })
    }
    /// `TESHavokUtilities::FindBodyIdRef`
    pub extern "win64" fn owner_of(_: usize, body: Number) -> usize {
        owner(body)
    }
    /// `bhkNPCollisionObject::Getbhk`
    pub unsafe extern "win64" fn collision(body: *const u8) -> usize {
        const NUMBER: usize = 0x60;
        // SAFETY: a `hknpBody` has its number here.
        let body = unsafe { body.add(NUMBER).cast::<Number>().read() };
        ask(|answers| answers.collisions[body as usize].address())
    }
    /// `TESObjectREFR::FindReferenceFor3D`, for the objects of those collisions, which are the numbers of bodies.
    pub extern "win64" fn owner_of_model(body: usize) -> usize {
        ask(|answers| {
            let owner = answers.things.iter().find(|thing| thing.bodies.contains(&(body as Number)));
            owner.filter(|thing| !thing.is_gone).map_or(0, |thing| thing.reference)
        })
    }
    /// `TESObjectREFR::GetHandle`
    pub unsafe extern "win64" fn handle(reference: usize, handle: *mut u32) -> *mut u32 {
        // SAFETY: the game has a place for the answer.
        unsafe { handle.write(place(reference) as u32 + 1) };
        handle
    }
    /// `BSPointerHandleManagerInterface::GetSmartPointer`
    pub unsafe extern "win64" fn pointer(handle: *const u32, pointer: *mut usize) -> bool {
        // SAFETY: as above, and a reference counts who has it.
        unsafe {
            let reference = ask(|answers| answers.things[*handle as usize - 1].reference);
            *((reference + REFERENCES) as *mut u32) += 1;
            pointer.write(reference);
        }
        true
    }
    /// `TESObjectACTI::GetCanInteract`
    pub extern "win64" fn can_interact(who: usize, area: usize) -> bool {
        let area = place(area);
        ask(|answers| answers.things.iter().any(|thing| thing.reference == who && thing.interacts >> area & 1 != 0))
    }
    fn kind(reference: usize) -> VisitorKind {
        let place = place(reference);
        ask(|answers| answers.things[place].kind)
    }
    pub extern "win64" fn is_dead(who: usize) -> bool {
        matches!(kind(who), VisitorKind::Somebody { is_dead: true, .. })
    }
    pub extern "win64" fn is_unconscious(who: usize) -> bool {
        matches!(kind(who), VisitorKind::Somebody { is_unconscious: true, .. })
    }
    pub extern "win64" fn is_limp(who: usize) -> bool {
        matches!(kind(who), VisitorKind::Somebody { is_limp: true, .. })
    }
    /// The virtual `Actor::GetActorBaseData`, for somebody small.
    pub extern "win64" fn base(who: usize) -> usize {
        who
    }
    /// `BSPrecisionTimer::GetTimer`, in milliseconds.
    pub extern "win64" fn now() -> i64 {
        ask(|answers| answers.now)
    }
    /// `bhkUtilFunctions::GetMaterialForShape`
    pub extern "win64" fn material(_: usize, key: u32) -> u32 {
        key.wrapping_mul(7)
    }

    unsafe fn tell(what: &'static str, area: *const usize, who: *const usize, number: u32) {
        // SAFETY: the game hands over two pointers to references.
        let [area, who] = unsafe { [*area, *who] }.map(place);
        ask(|answers| answers.told.push((what, area, who, number)));
    }
    pub unsafe extern "win64" fn stays(area: *const usize, who: *const usize) {
        // SAFETY: as above, here and below.
        unsafe { tell("stays", area, who, 0) };
    }
    pub unsafe extern "win64" fn entered(area: *const usize, who: *const usize) {
        // SAFETY: as above.
        unsafe { tell("entered", area, who, 0) };
    }
    pub unsafe extern "win64" fn left(area: *const usize, who: *const usize) {
        // SAFETY: as above.
        unsafe { tell("left", area, who, 0) };
    }
    /// `TESObjectREFR_Events::SendTrapHit`
    pub unsafe extern "win64" fn trap(
        kind: u32,
        trap: *const usize,
        who: *const usize,
        _: usize,
        _: usize,
        material: u32,
        is_first: bool,
    ) {
        assert!(!is_first, "the game never says so");
        // SAFETY: as above.
        unsafe { tell(if kind == 0 { "touched" } else { "let go" }, trap, who, material) };
    }
}

fn replace(game: &mut Game) {
    /// What one tick of the timer is in milliseconds.
    const TICK: usize = 0x1_4384_5854;
    for (address, function) in [
        (0x1_4063_baf0, stand_ins::owner_of as *const c_void),
        (0x1_41d7_f270, stand_ins::collision as *const c_void),
        (0x1_4040_8580, stand_ins::owner_of_model as *const c_void),
        (0x1_4041_1410, stand_ins::handle as *const c_void),
        (0x1_4000_ab60, stand_ins::pointer as *const c_void),
        (0x1_4000_ac90, stand_ins::pointer as *const c_void),
        (0x1_4032_8bd0, stand_ins::can_interact as *const c_void),
        (0x1_40d8_9d90, stand_ins::is_unconscious as *const c_void),
        (0x1_40d8_a160, stand_ins::is_limp as *const c_void),
        (0x1_41b1_58f0, stand_ins::now as *const c_void),
        (0x1_41d8_c310, stand_ins::material as *const c_void),
        (0x1_4043_7c20, stand_ins::stays as *const c_void),
        (0x1_4043_7d20, stand_ins::entered as *const c_void),
        (0x1_4043_7e20, stand_ins::left as *const c_void),
        (0x1_4043_7ae0, stand_ins::trap as *const c_void),
        // `bhkUtilFunctions::GatherBodies`, which finds no limbs here.
        (0x1_41d8_ce30, nothing as *const c_void),
    ] {
        // SAFETY: the signatures of these functions, as far as their stand-ins look at the arguments.
        unsafe { game.replace(address, function) };
    }
    // SAFETY: a float.
    unsafe { game.global::<f32>(TICK).write(1.0) };
}

/// A `TESObjectREFR`, as far as the game looks at it here.
fn reference(is_person: bool) -> usize {
    const KIND: usize = 0x1a;
    const REFERENCES: usize = 0x28;
    const BASE: usize = 0xe0;
    const PERSON: u8 = 0x41;
    const ACTIVATOR: u8 = 0x1b;
    const FUNCTIONS: [(usize, *const c_void); 4] = [
        (0x600, stand_ins::is_dead as *const c_void),
        (0x488, stand_ins::base as *const c_void),
        (0x458, nothing as *const c_void),
        (0x460, nothing as *const c_void),
    ];
    let [thing, functions, base] = [(); 3].map(|()| Box::leak(Memory::new()));
    for (offset, function) in FUNCTIONS {
        functions.set(offset, function);
    }
    base.set(KIND, ACTIVATOR);
    thing.set(0, functions.address());
    thing.set(KIND, if is_person { PERSON } else { 0x40 });
    thing.set(REFERENCES, 1_u32);
    thing.set(BASE, base.address());
    thing.address()
}

/// Things in both worlds, the first of which are areas or traps.
struct Stage<'a> {
    both: Both<'a>,
    keys: Vec<ReferenceKey>,
    bodies: Vec<BodyKey>,
}

impl Visitors for Stage<'_> {
    fn thing_of(&self, body: BodyKey) -> Option<ReferenceKey> {
        let place = self.owner(body).filter(|&place| !ask(|answers| answers.things[place].is_gone));
        place.map(|place| self.keys[place])
    }
    fn bodies_of(&self, _: ReferenceKey) -> Vec<BodyKey> {
        Vec::new()
    }
    fn kind_of(&self, thing: ReferenceKey) -> VisitorKind {
        ask(|answers| answers.things[self.place(thing)].kind)
    }
    fn can_interact(&self, thing: ReferenceKey, area: ReferenceKey) -> bool {
        ask(|answers| answers.things[self.place(thing)].interacts >> self.place(area) & 1 != 0)
    }
}

impl<'a> Stage<'a> {
    fn new(game: &'a Game, areas: &'a [Sample], movers: &'a [Sample], people: usize, random: &mut Random) -> Self {
        let mut both = Both::new(game);
        let layers = Layers { collides: [u64::MAX; 64], triggers: u64::MAX };
        both.ours = Engine::new(layers, Space { size: 2000.0 * METER, ..Space::EXTERIOR });
        let (mut answers, mut keys) = (Answers::default(), SlotMap::with_key());
        let mut add = |both: &mut Both<'a>, sample: &'a Sample, things: &mut Vec<Thing>, is_new: bool, person: bool| {
            let index = things.iter().map(|thing| thing.bodies.len()).sum::<usize>();
            both.add(sample, Pose { position: Vec3::X * 500.0 * index as f32, ..Pose::default() });
            let body = number(both.body(index));
            if !is_new {
                things.last_mut().unwrap().bodies.push(body);
                return;
            }
            let mut maybe = || random.below(3) == 0;
            let somebody = VisitorKind::Somebody { is_dead: maybe(), is_unconscious: maybe(), is_limp: maybe() };
            let kind = if person { somebody } else { VisitorKind::Thing };
            let interacts = random.below(8) | random.below(8);
            things.push(Thing { bodies: vec![body], kind, interacts, is_gone: false, reference: reference(person) });
        };
        for area in areas {
            add(&mut both, area, &mut answers.things, true, false);
        }
        for (index, mover) in movers.iter().enumerate() {
            add(&mut both, mover, &mut answers.things, index % 2 == 0, index / 2 < people);
        }
        let bodies: Vec<_> = (0..areas.len() + movers.len()).map(|index| both.body(index)).collect();
        answers.collisions = (0..=bodies.len())
            .map(|body| {
                const OBJECT: usize = 0x10;
                let collision = Box::leak(Memory::new());
                collision.set(OBJECT, body);
                &*collision
            })
            .collect();
        let keys = answers.things.iter().map(|_| keys.insert(())).collect();
        ANSWERS.set(answers);
        Self { both, keys, bodies }
    }

    fn place(&self, thing: ReferenceKey) -> usize {
        self.keys.iter().position(|key| *key == thing).unwrap()
    }

    fn owner(&self, body: BodyKey) -> Option<usize> {
        ask(|answers| answers.things.iter().position(|thing| thing.bodies.contains(&number(body))))
    }

    fn told(&self, notices: &[Notice]) -> Vec<Told> {
        let told = notices.iter().map(|notice| match *notice {
            Notice::Entered { area, who } => ("entered", area, who),
            Notice::Stays { area, who } => ("stays", area, who),
            Notice::Left { area, who } => ("left", area, who),
        });
        told.map(|(what, area, who)| (what, self.place(area), self.place(who), 0)).collect()
    }
}

/// A `TESTrapListener` in a made-up `bhkWorld` with a real world of Havok.
struct Listener<'a> {
    game: &'a Game,
    memory: &'static mut Memory,
}

impl<'a> Listener<'a> {
    /// Where its second base class begins, which has the functions for bodies.
    const SECOND: usize = 0x10;

    fn new(game: &'a Game, physics: usize) -> Self {
        const PHYSICS: usize = 0x60;
        const WORLD: usize = 0x18;
        let [memory, world] = [(); 2].map(|()| Box::leak(Memory::new()));
        world.set(PHYSICS, physics);
        // SAFETY: the signature of the constructor.
        unsafe { game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4064_0f20)(memory) };
        memory.set(WORLD, world.address());
        Self { game, memory }
    }

    fn second(&self) -> usize {
        self.memory.address() + Self::SECOND
    }

    /// `contactPointAddedCallback` or `contactPointRemovedCallback`
    fn touch(&mut self, trap: Number, body: Number, point: Vec3, key: u32, comes: bool) -> bool {
        const BODY: usize = 0x28;
        const KEY: usize = 0x30;
        const TRAP: usize = 0x40;
        let mut contact = Memory::new();
        contact.set(0, vector(point));
        contact.set(BODY, body);
        contact.set(KEY, key);
        contact.set(TRAP, trap);
        // SAFETY: the signature of both.
        unsafe {
            let call: unsafe extern "win64" fn(usize, *const Memory) -> bool =
                self.game.function(if comes { 0x1_4064_12a0 } else { 0x1_4064_1380 });
            call(self.second(), &raw const *contact)
        }
    }

    /// All that it knows: the trap, who it touches, where, how fast the trap is, and the number of the material.
    fn touched(&self) -> Vec<(u32, u32, Vec3, Vec3, u32)> {
        const TRAPS: usize = 0x8;
        const NEXT: usize = 0x10;
        const WHO: usize = 0x1c;
        const TARGETS: usize = 0x20;
        const POINT: usize = 0x20;
        const VELOCITY: usize = 0x30;
        const MATERIAL: usize = 0x40;
        let mut all = Vec::new();
        // SAFETY: lists of `ZoneEntry` and `TargetEntry`, which have these fields.
        unsafe {
            let field = |object: usize, offset: usize| *((object + offset) as *const usize);
            let corner = |object: usize, offset: usize| Vec3::from(*((object + offset) as *const [f32; 3]));
            let mut trap = self.memory.get::<usize>(TRAPS);
            while trap != 0 {
                let mut target = field(trap, TARGETS);
                while target != 0 {
                    let [trap, who] = [trap, target].map(|object| *((object + WHO) as *const u32));
                    let material = *((target + MATERIAL) as *const u32);
                    all.push((trap, who, corner(target, POINT), corner(target, VELOCITY), material));
                    target = field(target, NEXT);
                }
                trap = field(trap, NEXT);
            }
        }
        all
    }
}

const TRIGGERS: [&str; 3] = [
    r"Meshes\Traps\GasTrap01.nif",
    r"Meshes\Markers\DummyMarkers\TriggerBoxWedge01.nif",
    r"Meshes\Markers\ActivatorVolumeSphere01.nif",
];

/// `ActiveTriggers::ContactEvent`, as the game calls it for a step.
fn hear(stage: &Stage, trigger: Number, body: Number, enters: bool, is_reversed: bool) {
    const REVERSED: usize = 0x20;
    const BODIES: usize = 8;
    const KIND: usize = 0x11;
    let (mut input, mut event) = (Memory::new(), Memory::new());
    input.set(0, stage.both.theirs.memory.address());
    input.set(REVERSED, u32::from(is_reversed));
    event.set(BODIES, if is_reversed { [body, trigger] } else { [trigger, body] });
    event.set(KIND, u8::from(!enters));
    // SAFETY: its signature.
    unsafe {
        let hear: unsafe extern "win64" fn(*const Memory, *const Memory) =
            stage.both.theirs.game.function(0x1_4064_0ae0);
        hear(&raw const *input, &raw const *event);
    }
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn the_same_are_in_areas() {
    const CLOSE: usize = 0x1_4064_0d40;
    const IS_IN: usize = 0x1_4064_0c60;
    const COUNT: usize = 0x1_4064_0db0;
    const REBUILT: usize = 0x1_4064_0ef0;
    const TIDY: usize = 0x1_4064_1080;
    const CLEAR: usize = 0x1_4064_11d0;
    const BODY_GONE: usize = 0x1_4064_1510;
    let mut game = game();
    replace(&mut game);
    let areas = triggers(&game, &TRIGGERS);
    let movers: Vec<_> = samples(&game, 97, Kind::Solid).into_iter().take(10).collect();
    let settings = VisitSettings::default();
    let mut random = Random::new(1);
    let mut told = std::collections::BTreeMap::new();
    for _ in 0..200 {
        let mut stage = Stage::new(&game, &areas, &movers, 3, &mut random);
        for &body in &stage.bodies[areas.len()..] {
            if random.below(2) == 0 {
                let filter = f4_physics::Filter { layer: Layers::CHARACTER, ..Default::default() };
                f4_physics::Physics::change(&mut stage.both.ours, body, f4_physics::Change::Filter(filter));
                stage.both.theirs.set_filter(number(body), u32::from(Layers::CHARACTER));
            }
        }
        let listener = Listener::new(&game, stage.both.theirs.memory.address());
        let mut ours = Visits::default();
        // SAFETY: the signatures of `Revert` and `IgnoreActiveTriggerDeletion`. The game has one list for all worlds.
        unsafe {
            game.function::<unsafe extern "win64" fn()>(CLEAR)();
            game.function::<unsafe extern "win64" fn(usize)>(REBUILT)(0);
        }
        for _ in 0..80 {
            let mut notices = Vec::new();
            let area = random.below(areas.len() as u32) as usize;
            let body = stage.bodies[areas.len() + random.below(movers.len() as u32) as usize];
            let now = ask(|answers| {
                answers.now += i64::from(random.below(400));
                Duration::from_millis(answers.now as u64)
            });
            // SAFETY: the signatures of these functions, which take handles by their address.
            unsafe {
                match random.below(24) {
                    0 => {
                        let thing = areas.len() + random.below(5) as usize;
                        ask(|answers| answers.things[thing].is_gone ^= true);
                    }
                    1 => {
                        let handle = area as u32 + 1;
                        game.function::<unsafe extern "win64" fn(*const u32)>(CLOSE)(&raw const handle);
                        ours.close(stage.keys[area], &mut notices);
                    }
                    2 => {
                        game.function::<unsafe extern "win64" fn(usize, f32)>(TIDY)(listener.second(), 0.1);
                        ours.tidy();
                    }
                    3 => {
                        let gone: unsafe extern "win64" fn(usize, usize, Number) = game.function(BODY_GONE);
                        gone(listener.second(), stage.both.theirs.memory.address(), number(body));
                        ours.body_gone(body, &stage.both.ours, &stage, &mut notices);
                    }
                    4 => {
                        let who = (random.below(2) == 0).then(|| areas.len() + random.below(5) as usize);
                        let reference = who.map_or(0, |who| ask(|answers| answers.things[who].reference));
                        game.function::<unsafe extern "win64" fn(usize)>(REBUILT)(reference);
                        ours.rebuilt = who.map(|who| stage.keys[who]);
                    }
                    choice => {
                        let (enters, trigger) = (choice < 15, stage.bodies[area]);
                        hear(&stage, number(trigger), number(body), enters, random.below(2) == 0);
                        let event =
                            if enters { Event::Entered { trigger, body } } else { Event::Left { trigger, body } };
                        ours.hear(&event, &stage.both.ours, &stage, &settings, now, &mut notices);
                    }
                }
            }
            let theirs = ask(|answers| std::mem::take(&mut answers.told));
            assert_eq!(stage.told(&notices), theirs);
            theirs.iter().for_each(|(what, ..)| *told.entry(*what).or_insert(0) += 1);
            for area in 0..areas.len() {
                let handle = area as u32 + 1;
                // SAFETY: as above, but here the handles themselves are passed.
                unsafe {
                    let count: unsafe extern "win64" fn(*const u32) -> u32 = game.function(COUNT);
                    assert_eq!(ours.count(stage.keys[area]), count(&raw const handle) as usize);
                    for who in areas.len()..stage.keys.len() {
                        let other = who as u32 + 1;
                        let is_in: unsafe extern "win64" fn(*const u32, *const u32) -> bool = game.function(IS_IN);
                        let is_in = is_in(&raw const other, &raw const handle);
                        assert_eq!(ours.is_in(stage.keys[who], stage.keys[area]), is_in);
                    }
                }
            }
        }
    }
    // SAFETY: as above.
    unsafe { game.function::<unsafe extern "win64" fn(usize)>(REBUILT)(0) };
    println!("{told:?}");
    assert!(["entered", "stays", "left"].iter().all(|what| told[what] > 200), "{told:?}");
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn traps_touch_the_same_people() {
    const FORGET: usize = 0x1_4062_faf0;
    const CLOSE: usize = 0x1_4063_0040;
    let mut game = game();
    replace(&mut game);
    let mut traps = triggers(&game, &TRIGGERS[..1]);
    let mut solids = samples(&game, 97, Kind::Solid);
    let movers = solids.split_off(2);
    traps.extend(solids);
    let movers: Vec<_> = movers.into_iter().take(8).collect();
    let mut random = Random::new(2);
    let (mut told, mut known) = (std::collections::BTreeMap::new(), 0);
    for _ in 0..200 {
        let mut stage = Stage::new(&game, &traps, &movers, 3, &mut random);
        let mut listener = Listener::new(&game, stage.both.theirs.memory.address());
        let mut ours = Traps::default();
        for _ in 0..60 {
            let trap = random.below(traps.len() as u32) as usize;
            let (body, trap_body) = (stage.bodies[traps.len() + random.below(8) as usize], stage.bodies[trap]);
            let who = stage.owner(body).unwrap();
            let is_person = stage.kind_of(stage.keys[who]) != VisitorKind::Thing;
            if trap > 0 {
                stage.both.set_speed(trap, any_vector(&mut random), Vec3::ZERO);
            }
            let (point, key) = (any_vector(&mut random) * 10.0, random.below(1000));
            let material = stand_ins::material(0, key);
            let mut expected = Vec::new();
            match random.below(12) {
                0 => {
                    let handle = who as u32 + 1;
                    // SAFETY: the signature of `RemoveTarget`.
                    unsafe {
                        let forget: unsafe extern "win64" fn(*mut Memory, *const u32) = game.function(FORGET);
                        forget(&raw mut *listener.memory, &raw const handle);
                    }
                    ours.forget(stage.keys[who]);
                }
                1 => {
                    // SAFETY: the signature of `RemoveZoneEntry`, for the first body of the trap, as `ReleaseTriggers` does.
                    unsafe {
                        const TRAPS: usize = 0x8;
                        let mut entry = listener.memory.get::<usize>(TRAPS);
                        while entry != 0 && *((entry + 0x1c) as *const u32) != trap as u32 + 1 {
                            entry = *((entry + 0x10) as *const usize);
                        }
                        game.function::<unsafe extern "win64" fn(*mut Memory, usize)>(CLOSE)(listener.memory, entry);
                    }
                    ours.close(stage.keys[trap]);
                }
                choice => {
                    let comes = choice < 8;
                    let was_used = listener.touch(number(trap_body), number(body), point / METER, key, comes);
                    // Only people who can do something with the trap are touched, which its callers ask.
                    let can = is_person && (!comes || stage.can_interact(stage.keys[who], stage.keys[trap]));
                    if can && comes {
                        let now = Duration::ZERO;
                        let engine = &stage.both.ours;
                        let new: Touched = touched(engine, trap_body, stage.keys[who], body, point, material, now);
                        if ours.touch(stage.keys[trap], trap_body, new) {
                            expected.push(("touched", trap, who, new.material.unwrap_or_default()));
                        }
                        assert!(was_used);
                    } else if can {
                        let tells = ours.leave(trap_body, stage.keys[who]);
                        assert_eq!(was_used, tells);
                        expected.extend(tells.then_some(("let go", trap, who, 0)));
                    } else {
                        assert!(!was_used);
                    }
                }
            }
            let theirs = ask(|answers| std::mem::take(&mut answers.told));
            assert_eq!(expected, theirs);
            theirs.iter().for_each(|(what, ..)| *told.entry(*what).or_insert(0) += 1);
            let own: Vec<_> = ours.all().map(|(trap, touched)| (trap, *touched)).collect();
            let other = listener.touched();
            assert_eq!(own.len(), other.len());
            for ((trap, own), (their_trap, who, point, velocity, material)) in own.into_iter().zip(other) {
                let handles = [trap, own.who].map(|thing| stage.place(thing) as u32 + 1);
                assert_eq!((handles, own.material.unwrap_or_default()), ([their_trap, who], material));
                assert!(own.point.abs_diff_eq(point * METER, 1e-3) && own.velocity.abs_diff_eq(velocity * METER, 1e-2));
                known += 1;
            }
        }
    }
    println!("{told:?}, {known} known");
    assert!(told["touched"] > 500 && told["let go"] > 200);
}
