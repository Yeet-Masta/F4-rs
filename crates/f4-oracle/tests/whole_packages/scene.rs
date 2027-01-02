//! The made-up world that both sides are in.
//!
//! Nothing in it follows from what people do, but for what each side keeps for itself. Every answer follows from the
//! seed, the frame, the question and what it is about. So both sides can ask as often as they like, and in any order.

use std::{cell::RefCell, rc::Rc};

use f4_ai::{
    life::{Flight, Movement, Weapon},
    packages::{
        choose::Closeness,
        places::{Kind, Presence, Space, Spot},
        tree::{
            live::Posture,
            walk::{
                follow::InWater,
                order::{OnWay, Where},
            },
            whole::Facts,
        },
    },
};
use f4_core::random::Random;
use f4_forms::{Any, FormId, Link};
use f4_navigation::walk::{Body, Motion};
use f4_world::{ReferenceKey, time::Clock};
use glam::Vec3;
use slotmap::{Key, KeyData};

/// The places of some things in the list.
pub const ME: usize = 0;
pub const PLAYER: usize = 1;
const LAST_PERSON: usize = 5;
const KINDS: [Kind; 8] = [
    Kind::Furniture,
    Kind::Furniture,
    Kind::Furniture,
    Kind::IdleMarker,
    Kind::HeadingMarker,
    Kind::Marker,
    Kind::Object,
    Kind::Object,
];
/// How many things there are.
pub const COUNT: usize = LAST_PERSON + 1 + KINDS.len();
/// The number of the first one in saves. Objects that others are made from have numbers from [`FIRST_BASE`].
pub const FIRST_ID: u32 = 0x100;
const FIRST_BASE: u32 = 0x200;
/// The rooms and worlds that there are.
pub const ROOM: u32 = 0x300;
pub const LAND: u32 = 0x310;

/// How far somebody can be with a way, in the order of the numbers that the game has for it.
pub const STAGES: [OnWay; 4] = [
    OnWay { has_failed: true, ..NOT_ON_WAY },
    OnWay { waits: true, walks: true, ..NOT_ON_WAY },
    OnWay { walks: true, ..NOT_ON_WAY },
    OnWay { is_done: true, ..NOT_ON_WAY },
];
const NOT_ON_WAY: OnWay = OnWay { waits: false, walks: false, is_done: false, has_failed: false };
/// The place among them of those who have just asked.
pub const WAITS: usize = 1;

/// Something or somebody in the world.
#[derive(Clone, Debug)]
pub struct Thing {
    pub kind: Kind,
    pub position: Vec3,
    pub angles: Vec3,
    /// Whether they are not in the world any more.
    pub is_gone: bool,
    pub is_dead: bool,
    pub is_disabled: bool,
    pub is_deleted: bool,
    pub radius: f32,
    pub floats: bool,
    pub movement: Movement,
    pub speed: f32,
    pub posture: Posture,
}

/// What the world is like in a frame.
#[derive(Clone, Debug)]
pub struct Scene {
    pub seed: u32,
    pub frame: u32,
    pub space: Option<Space>,
    pub things: Vec<Thing>,
    pub facts: Facts,
}

thread_local! {
    static SCENE: RefCell<Option<Rc<Scene>>> = const { RefCell::new(None) };
}

/// Lets a scene be the one in which the game is.
pub fn enter(scene: &Rc<Scene>) {
    SCENE.set(Some(Rc::clone(scene)));
}

/// The scene that the game is in.
pub fn scene() -> Rc<Scene> {
    SCENE.with_borrow(|scene| Rc::clone(scene.as_ref().unwrap_or_else(|| panic!("nobody is anywhere"))))
}

/// The key of a thing.
pub fn key(number: usize) -> ReferenceKey {
    KeyData::from_ffi(1 << 32 | (number as u64 + 1)).into()
}

/// The place of a thing in the list.
pub fn number(key: ReferenceKey) -> usize {
    (key.data().as_ffi() as u32 - 1) as usize
}

/// The record from which a thing was made.
pub fn base(number: usize) -> FormId {
    FormId(FIRST_BASE + number as u32)
}

fn any_vector(random: &mut Random, distance: f32) -> Vec3 {
    let [x, y, z] = [1.0, 1.0, 0.1].map(|share| random.between(-distance, distance) * share);
    Vec3::new(x, y, z)
}

fn one_in(random: &mut Random, count: u32) -> bool {
    random.below(count) == 0
}

/// How often what somebody is stays the same: for so many frames.
const PHASE: u32 = 12;

impl Scene {
    /// Choices that follow from a question and what it is about.
    pub fn ask(&self, what: &str, about: &[u32]) -> Random {
        self.ask_at(self.frame, what, about)
    }

    /// The same for what changes more rarely.
    pub fn ask_slowly(&self, what: &str, about: &[u32]) -> Random {
        self.ask_at(u32::MAX - self.frame / PHASE, what, about)
    }

    fn ask_at(&self, time: u32, what: &str, about: &[u32]) -> Random {
        let mut sum = self.seed.wrapping_mul(7919) ^ time.wrapping_mul(0x9e37_79b1);
        for number in what.bytes().map(u32::from).chain(about.iter().copied()) {
            sum = (sum ^ number).wrapping_mul(0x0100_0193).rotate_left(11);
        }
        let mut random = Random::new(sum);
        random.number();
        random
    }

    /// Whether something is so, which it is in one of so many cases.
    pub fn is(&self, what: &str, about: &[u32], one_in: u32) -> bool {
        self.ask(what, about).below(one_in) == 0
    }

    pub fn thing(&self, key: ReferenceKey) -> Option<&Thing> {
        self.things.get(number(key)).filter(|thing| !thing.is_gone)
    }

    /// What the links in packages stand for here.
    pub fn stands_for(&self, id: FormId) -> Option<usize> {
        /// The player in the game's files.
        const PLAYER_ID: u32 = 0x14;
        let number = match id.0 {
            PLAYER_ID => PLAYER,
            id if (FIRST_ID..FIRST_ID + COUNT as u32).contains(&id) => (id - FIRST_ID) as usize,
            id => (id.wrapping_mul(0x9e37_79b1) >> 16) as usize % (COUNT + 1),
        };
        self.things.get(number).filter(|thing| !thing.is_gone).map(|_| number)
    }

    pub fn place_of(&self, number: usize) -> Where {
        Where { position: self.things[number].position, space: self.space }
    }

    pub fn presence(&self, number: usize) -> Option<Presence> {
        let thing = self.things.get(number).filter(|thing| !thing.is_gone)?;
        Some(Presence {
            position: thing.position,
            angle: thing.angles,
            scale: 1.0,
            // Outdoors there are cells as well.
            cell: Some(Link::new(FormId(ROOM))),
            space: self.space,
            is_cell_loaded: true,
            base: base(number).link::<Any>(),
            kind: thing.kind,
            shape: None,
            radius: thing.radius,
            is_absent: thing.is_disabled || thing.is_deleted,
            can_move: thing.kind == Kind::Actor,
            floats: thing.floats,
        })
    }

    /// Where a package began.
    pub fn start(&self) -> Spot {
        Spot { position: Vec3::new(30.0, -40.0, 0.0), heading: 1.0, space: self.space }
    }

    /// How far somebody is with a way that they do not wait for since this frame, as a place in [`STAGES`].
    pub fn stage_of(&self, way: u32) -> usize {
        match self.ask("on way", &[way]).below(12) {
            0..2 => WAITS,
            2..9 => 2,
            9..11 => 3,
            _ => 0,
        }
    }

    /// Everything in the first frame.
    pub fn new(seed: u32) -> Self {
        let mut random = Random::new(seed);
        let random = &mut random;
        let space = if one_in(random, 2) {
            Space::Room(Link::new(FormId(ROOM)))
        } else {
            Space::World(Link::new(FormId(LAND)))
        };
        let things = (0..COUNT)
            .map(|number| Thing {
                kind: if number <= LAST_PERSON { Kind::Actor } else { KINDS[number - LAST_PERSON - 1] },
                position: any_vector(random, 500.0),
                angles: Vec3::new(0.0, 0.0, random.between(0.0, 6.0)),
                is_gone: false,
                is_dead: number > PLAYER && one_in(random, 8),
                is_disabled: number > PLAYER && one_in(random, 12),
                is_deleted: false,
                radius: random.between(10.0, 60.0),
                floats: number == ME && one_in(random, 6),
                movement: Movement::WALKS,
                speed: 0.0,
                posture: Posture::Up,
            })
            .collect();
        let mut scene = Self { seed, frame: 0, space: Some(space), things, facts: any_facts(random) };
        scene.finish();
        scene
    }

    /// What it is like in the next frame. `goal` is where somebody wants to be, and sometimes is.
    pub fn next(&self, goal: Option<Vec3>) -> Self {
        let mut scene = Self { frame: self.frame + 1, ..self.clone() };
        let mut random = self.ask("next", &[]);
        let random = &mut random;
        scene.things[ME].position = match goal {
            Some(goal) if one_in(random, 4) => goal + any_vector(random, 40.0),
            _ => scene.things[ME].position + any_vector(random, 120.0),
        };
        for number in PLAYER..COUNT {
            let thing = &mut scene.things[number];
            if thing.kind == Kind::Actor && one_in(random, 3) {
                thing.position += any_vector(random, 90.0);
            }
            if thing.kind == Kind::Actor && one_in(random, 10) {
                thing.posture = any_posture(random);
            }
            if number > PLAYER && one_in(random, 150) {
                thing.is_gone ^= true;
            }
        }
        if scene.frame.is_multiple_of(PHASE) {
            let Facts { has_wings, cannot_open_doors, .. } = scene.facts;
            scene.facts = Facts { has_wings, cannot_open_doors, ..any_facts(random) };
        }
        scene.facts.now = self.facts.now + 0.1;
        scene.finish();
        scene
    }

    /// Lets all that is known twice agree.
    fn finish(&mut self) {
        let mut random = self.ask("facts", &[]);
        let random = &mut random;
        for (number, thing) in self.things.iter_mut().enumerate() {
            if thing.kind == Kind::Actor && number != ME {
                thing.speed = if one_in(random, 2) { 0.0 } else { random.between(20.0, 300.0) };
            }
        }
        let place = self.place_of(ME);
        let me = &self.things[ME];
        let facts = &mut self.facts;
        facts.place = place;
        facts.floats = me.floats;
        facts.clock = Clock::default();
        facts.clock.advance(facts.now);
        facts.is_in_combat = one_in(random, 5);
        facts.is_fighting = one_in(random, 6);
        facts.follows_player = one_in(random, 3);
        facts.is_turning = one_in(random, 6);
        facts.looks_at_something = one_in(random, 6);
        facts.can_move = !one_in(random, 5);
        facts.is_busy = one_in(random, 8);
        facts.is_animated = one_in(random, 8);
        facts.is_moving = one_in(random, 2);
        facts.is_stopping = one_in(random, 6);
        facts.body = Body {
            position: place.position,
            angles: me.angles,
            motion: Motion { direction: me.angles, speed: me.speed },
            ..Body::default()
        };
        facts.weapon = if one_in(random, 3) { Weapon::Out } else { Weapon::Away };
        facts.remembered = (!one_in(random, 4)).then(|| any_vector(random, 300.0));
    }
}

fn any_posture(random: &mut Random) -> Posture {
    match random.below(12) {
        0 => Posture::Sitting,
        1 => Posture::Sleeping,
        2 => Posture::WantsToSit,
        3 => Posture::WantsToStand,
        _ => Posture::Up,
    }
}

/// What somebody is for a while.
fn any_facts(random: &mut Random) -> Facts {
    let closeness = match random.below(12) {
        0..8 => Closeness::High,
        8..10 => Closeness::MiddleHigh,
        10 => Closeness::MiddleLow,
        _ => Closeness::Low,
    };
    let flight = if one_in(random, 4) { Flight::from_number(random.below(7) as u8) } else { Flight::None };
    Facts {
        closeness: Some(closeness),
        now: 1000.0,
        clock: Clock::default(),
        hour: random.between(0.0, 24.0),
        day: 3,
        player_sleeps: 0,
        seconds_since: random.between(0.1, 60.0),
        is_player: false,
        is_child: one_in(random, 8),
        is_immobile: one_in(random, 20),
        has_wings: flight != Flight::None || one_in(random, 8),
        floats: false,
        float_height: random.between(0.0, 60.0),
        water: InWater::Sometimes,
        fetches: false,
        cannot_open_doors: one_in(random, 6),
        is_persistent: one_in(random, 2),
        energy: random.below(101) as u8,
        avoids_roads: one_in(random, 4),
        place: Where { position: Vec3::ZERO, space: None },
        body: Body::default(),
        room: random.between(10.0, 60.0),
        path_radius: random.between(10.0, 60.0),
        body_radius: random.between(10.0, 60.0),
        scale: 1.0,
        movement: [Movement::WALKS, Movement::RUNS][random.below(2) as usize],
        pace: random.between(0.5, 2.0),
        is_moving: false,
        is_stopping: false,
        acceleration: 1.0,
        stop_distance: random.between(0.0, 50.0),
        can_run: !one_in(random, 4),
        must_run: one_in(random, 6),
        is_overburdened: one_in(random, 8),
        can_move: true,
        is_turning: false,
        is_animated: false,
        is_sneaking: one_in(random, 5),
        is_bound_to_water: false,
        flight,
        can_fly: flight != Flight::None || one_in(random, 8),
        is_paralyzed: false,
        is_deleted: false,
        has_model: !one_in(random, 4),
        is_busy: false,
        must_end_idle: one_in(random, 2),
        posture: any_posture(random),
        furniture: None,
        occupied_furniture: None,
        place_in_furniture: None,
        is_mounted: one_in(random, 6),
        is_passenger: one_in(random, 8),
        wears_power_armor: false,
        is_locked_in_armor: false,
        is_in_combat: false,
        is_fighting: false,
        follows_player: false,
        is_talking: one_in(random, 8),
        turns_to_look: one_in(random, 2),
        looks_at_something: false,
        remembered: None,
        has_area: false,
        suspects_player: one_in(random, 2),
        has_command: one_in(random, 5),
        idle: None,
        wants_new_idle: false,
        has_idles: one_in(random, 2),
        is_eating: false,
        weapon: Weapon::Away,
    }
}
