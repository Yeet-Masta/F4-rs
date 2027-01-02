//! A made-up world that both sides ask. Each side has its own copy, and both change in the same way as long as the same
//! is done to them.

use std::collections::VecDeque;

use f4_ai::{
    life::Flight,
    packages::{
        choose::Closeness,
        places::{Kind, Presence, Space, Spot, Surroundings},
        rules::flags::Manner,
        tree::{
            Outcome,
            behavior::{Person, Request},
            live::{
                Animation, Answer, Deed, FoundPath, PathKind, Posture, Purpose, Resident, Stroll, Target, UseOrder,
                Walk,
            },
        },
    },
};
use f4_core::random::Random;
use f4_forms::{
    Any, FormId, Link,
    cell::Cell,
    furnishing::IdleMarker,
    idle::Idle,
    keyword::Keyword,
    package::{PackageTarget, TargetChoice},
    quest::Quest,
    world::World as Worldspace,
};
use f4_navigation::{Footing, PathPoint};
use f4_world::{
    ReferenceKey,
    furniture::{Entry, Place, Steps},
};
use glam::Vec3;
use slotmap::SlotMap;

/// The person, and the player.
pub const ME: usize = 0;
pub const PLAYER: usize = 1;
/// Somebody else, who can vanish.
pub const OTHER: usize = 2;
/// How many places each piece of furniture has.
pub const PLACES: usize = 3;
/// The numbers of two rooms and two worlds. The second world has the land of the first one.
/// The number of the first thing. The others come after it.
pub const FIRST_ID: u32 = 0x2000;
pub const ROOMS: [u32; 2] = [0x100, 0x101];
pub const WORLDS: [u32; 2] = [0x200, 0x201];
/// A cell in each world.
pub const OUTDOORS: [u32; 2] = [0x300, 0x301];

/// What one side did.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Deed(Deed<u32>),
    Go(Walk, u32),
    Search(Walk, u32),
    TakeSpeed,
    CountPath,
    CountLook,
    Reserve(usize, u32, bool),
    ReserveFree(usize),
    UseFree(usize, u32),
    ChoosePlace,
    Turn(f32, f32),
    Play(Option<Link<Idle>>),
    PlayEating(Link<Any>),
    BeginUse(UseOrder<u32>),
    GoOnUse(Option<u32>),
    FollowInUse(u32),
    BeginStroll(Stroll),
    GoOnStroll,
    EndPause,
    NextTarget,
}

/// A source of made-up facts. It is no part of the game.
#[derive(Clone, Debug)]
pub struct Chance(u64);

impl Chance {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    pub fn below(&mut self, count: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 20) % u64::from(count)) as u32
    }

    pub fn one_in(&mut self, count: u32) -> bool {
        self.below(count) == 0
    }

    pub fn between(&mut self, least: f32, most: f32) -> f32 {
        least + (most - least) * self.below(1 << 20) as f32 / (1 << 20) as f32
    }

    pub fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len() as u32) as usize]
    }

    fn vector(&mut self, size: f32) -> Vec3 {
        Vec3::new(self.between(-size, size), self.between(-size, size), self.between(-size, size))
    }
}

/// Somebody or something.
#[derive(Clone, Debug)]
pub struct Thing {
    pub key: ReferenceKey,
    pub presence: Presence,
    pub is_gone: bool,
    pub is_disabled: bool,
    pub is_deleted: bool,
    pub is_ignored: bool,
    pub is_ignored_by_sandbox: bool,
    pub is_nothing_for_children: bool,
    pub is_locked: bool,
    pub can_interact: bool,
    pub has_animations: bool,
    /// Whether the person may use it, and whether it belongs to them.
    pub may_use: [bool; 2],
    pub purpose: Option<Purpose>,
    pub is_perch: bool,
    pub is_power_armor: bool,
    pub completes_group: bool,
    pub users: [Option<usize>; PLACES],
    pub reserved: [Option<usize>; PLACES],
    pub ways: Vec<Place<Animation>>,
    pub record: IdleMarker,
    pub idles: Vec<Link<Idle>>,
    pub linked: Option<usize>,
    pub pause: Option<f32>,
    pub label: Option<Link<Keyword>>,
    /// Whether somebody else rests.
    pub rests: bool,
    pub has_model: bool,
    /// The places that one can get out of.
    pub exits: Vec<u32>,
    pub is_for_fights: bool,
}

/// A way that somebody asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    pub kind: PathKind,
    pub goal: Vec3,
    pub space: Option<Space>,
}

#[derive(Clone, Debug)]
pub struct World {
    pub events: Vec<Event>,
    pub chance: Chance,
    pub random: Random,
    pub things: Vec<Thing>,
    keys: SlotMap<ReferenceKey, usize>,
    pub ways: Vec<Way>,
    pub searches: Vec<u32>,
    pub answers: VecDeque<Answer<u32>>,
    pub manner: Manner,

    /// Whether the person stays where they are.
    pub stands_still: bool,
    pub closeness: Closeness,
    pub now: f32,
    pub hour: f32,
    pub day: u32,
    pub is_time_skipped: bool,
    pub posture: Posture,
    pub is_entering: bool,
    pub is_on_mount: bool,
    pub flight: Flight,
    pub can_fly: bool,
    pub always_flies: bool,
    pub float_height: f32,
    pub is_talking: bool,
    pub wants_to_greet: bool,
    pub is_paralyzed: bool,
    pub wears_power_armor: bool,
    pub is_child: bool,
    pub path: Option<u32>,
    pub is_walking: bool,
    pub waits: bool,
    pub has_arrived: bool,
    pub has_failed: bool,
    pub destination: Option<Vec3>,
    pub allows_path: bool,
    pub may_look: bool,
    pub furniture: Option<usize>,
    pub occupied: Option<usize>,
    pub place: Option<u32>,
    pub way_in: (Vec3, f32),
    pub idle: Option<Link<Idle>>,
    pub wants_idle: bool,
    pub is_eating: bool,
    pub has_area: bool,
    /// What they turned their mind to last.
    pub target: Option<usize>,
    /// The things that an input stands for, one after the other.
    pub targets: VecDeque<usize>,
    /// What they use, as they were told after loading.
    pub aimed: Option<Target>,
    /// Whether the package still has its input when it is loaded.
    pub has_input: bool,
    /// Whether the cells are nearly loaded: the two rooms, and the two outdoors.
    pub loaded_cells: [bool; 4],
    pub is_drawn: bool,
    pub fights: bool,
    pub is_stopped: bool,
}

fn link<T>(id: u32) -> Link<T> {
    Link::new(FormId(id))
}

impl World {
    /// A world around a place, with so many things.
    pub fn new(seed: u32, random: Random) -> Self {
        let mut chance = Chance::new(u64::from(seed) + 1);
        let keys = SlotMap::with_key();
        let mut world = Self {
            events: Vec::new(),
            random,
            things: Vec::new(),
            keys,
            ways: Vec::new(),
            searches: Vec::new(),
            answers: VecDeque::new(),
            manner: Manner { flags: Default::default(), behavior: Default::default(), speed: None },
            stands_still: false,
            closeness: Closeness::High,
            now: chance.between(0.0, 1000.0),
            hour: chance.between(0.0, 24.0),
            day: chance.below(5) + 1,
            is_time_skipped: false,
            posture: Posture::Up,
            is_entering: false,
            is_on_mount: false,
            flight: Flight::None,
            can_fly: false,
            always_flies: false,
            float_height: 0.0,
            is_talking: false,
            wants_to_greet: false,
            is_paralyzed: false,
            wears_power_armor: false,
            is_child: chance.one_in(6),
            path: None,
            is_walking: false,
            waits: false,
            has_arrived: false,
            has_failed: false,
            destination: None,
            allows_path: true,
            may_look: true,
            furniture: None,
            occupied: None,
            place: None,
            way_in: (Vec3::ZERO, 0.0),
            idle: None,
            wants_idle: false,
            is_eating: false,
            has_area: false,
            target: None,
            targets: VecDeque::new(),
            aimed: None,
            has_input: true,
            loaded_cells: [false; 4],
            is_drawn: false,
            fights: false,
            is_stopped: false,
            chance,
        };
        let home = world.chance.below(4);
        let middle = world.chance.vector(2000.0);
        let count = 4 + world.chance.below(10) as usize;
        for number in 0..count {
            let thing = world.thing(number, home, middle);
            world.things.push(thing);
        }
        world
    }

    /// The space and the cell with a number from 0 to 3.
    pub fn space_of(number: u32) -> (Space, Link<Cell>) {
        match number {
            0 | 1 => (Space::Room(link(ROOMS[number as usize])), link(ROOMS[number as usize])),
            _ => (Space::World(link(WORLDS[number as usize - 2])), link(OUTDOORS[number as usize - 2])),
        }
    }

    fn thing(&mut self, number: usize, home: u32, middle: Vec3) -> Thing {
        let key = self.keys.insert(number);
        let chance = &mut self.chance;
        let kind = match number {
            ME | PLAYER | OTHER => Kind::Actor,
            _ => chance.one_of(&[
                Kind::Furniture,
                Kind::Furniture,
                Kind::Furniture,
                Kind::IdleMarker,
                Kind::IdleMarker,
                Kind::Object,
            ]),
        };
        let (space, cell) = Self::space_of(if chance.one_in(12) { chance.below(4) } else { home });
        let size = if chance.one_in(4) { 30.0 } else { 400.0 };
        let position = middle + chance.vector(size) * Vec3::new(1.0, 1.0, 0.5);
        let heading = chance.between(-3.1, 6.2);
        let presence = Presence {
            position,
            angle: Vec3::new(0.0, 0.0, heading),
            scale: 1.0,
            cell: Some(cell),
            space: Some(space),
            is_cell_loaded: true,
            base: Some(link(0x1000 + number as u32)),
            kind,
            shape: None,
            radius: 10.0,
            is_absent: false,
            can_move: number <= OTHER,
            floats: false,
        };
        let rarely = |chance: &mut Chance| chance.one_in(25);
        let mut thing = Thing {
            key,
            presence,
            is_gone: false,
            is_disabled: number > 1 && rarely(chance),
            is_deleted: number > 1 && rarely(chance),
            is_ignored: rarely(chance),
            is_ignored_by_sandbox: rarely(chance),
            is_nothing_for_children: chance.one_in(4),
            is_locked: rarely(chance),
            can_interact: !rarely(chance),
            has_animations: !rarely(chance),
            may_use: [!rarely(chance), !chance.one_in(3)],
            purpose: chance.one_of(&[
                Some(Purpose::Seat),
                Some(Purpose::Seat),
                Some(Purpose::Bed),
                Some(Purpose::Special),
                Some(Purpose::Seat),
                None,
            ]),
            is_perch: chance.one_in(3),
            is_power_armor: chance.one_in(3),
            completes_group: chance.one_in(10),
            users: Default::default(),
            reserved: Default::default(),
            ways: Vec::new(),
            record: IdleMarker::default(),
            idles: Vec::new(),
            linked: chance.one_in(3).then(|| chance.below(5) as usize),
            pause: chance.one_in(2).then(|| chance.between(-1.0, 5.0)),
            label: None,
            rests: chance.one_in(2),
            has_model: false,
            exits: Vec::new(),
            is_for_fights: false,
        };
        thing.presence.is_absent = thing.is_disabled || thing.is_deleted;
        if kind == Kind::Furniture {
            thing.ways = ways_into(position, chance);
        }
        if kind == Kind::IdleMarker {
            let count = if chance.one_in(3) { 0 } else { chance.below(4) + 1 };
            let idles = (0..count).map(|idle| link(0x5000 + number as u32 * 16 + idle));
            thing.record.animations.list = idles.clone().map(Some).collect();
            thing.record.animations.flags = chance.below(8) as u8;
            thing.record.animations.wait = chance.one_of(&[0.0, 1.5, 4.0, -2.0]);
            thing.record.archetype = chance.one_in(3).then(|| link(0x6000));
            thing.record.flavor = chance.one_in(3).then(|| link(0x6001));
            thing.idles = idles.filter(|_| !chance.one_in(4)).collect();
        }
        thing
    }

    pub fn by_key(&self, key: ReferenceKey) -> Option<usize> {
        self.keys.get(key).copied()
    }

    pub fn number(&self, key: ReferenceKey) -> usize {
        self.keys[key]
    }

    /// The order of a cell: the rooms first, and then the two outdoors.
    pub fn cell_number(cell: Link<Cell>) -> usize {
        match cell.id.0 {
            id if ROOMS.contains(&id) => (id - ROOMS[0]) as usize,
            id => (id - OUTDOORS[0]) as usize + 2,
        }
    }

    pub fn here(&self, number: usize) -> Option<&Thing> {
        self.things.get(number).filter(|thing| !thing.is_gone)
    }

    fn key(&self, number: Option<usize>) -> Option<ReferenceKey> {
        number.map(|number| self.things[number].key)
    }

    pub fn log(&mut self, event: Event) {
        self.events.push(event);
    }

    /// Time passes, and much changes.
    pub fn pass_time(&mut self) {
        let chance = &mut self.chance;
        self.now += chance.between(0.0, 2.0);
        self.hour += if chance.one_in(12) { chance.between(0.0, 5.0) } else { chance.between(0.0, 0.02) };
        if self.hour >= 24.0 {
            self.hour -= 24.0;
            self.day += 1;
        }
        let count = self.things.len() as u32;
        self.is_time_skipped = chance.one_in(20);
        self.occupied = match chance.below(6) {
            0..3 => self.target,
            3 => self.furniture,
            4 => Some(chance.below(count) as usize),
            _ => None,
        };
        self.furniture = match chance.below(6) {
            0 => self.occupied,
            1 => Some(chance.below(count) as usize),
            2 => None,
            _ => self.furniture,
        };
        self.posture = match chance.below(8) {
            0..3 => Posture::Sitting,
            3 | 4 => Posture::Sleeping,
            5 | 6 => Posture::Up,
            _ => chance.one_of(&[
                Posture::WantsToSit,
                Posture::WaitsToSit,
                Posture::WantsToStand,
                Posture::WantsToSleep,
                Posture::WaitsToSleep,
                Posture::WantsToWake,
            ]),
        };
        self.is_entering = chance.one_in(6);
        self.is_on_mount = chance.one_in(15);
        self.flight = if chance.one_in(6) {
            chance.one_of(&[Flight::Cruising, Flight::Perching, Flight::Hovering])
        } else {
            Flight::None
        };
        self.can_fly = chance.one_in(3);
        self.always_flies = chance.one_in(3);
        self.float_height = chance.one_of(&[0.0, 0.0, 0.0, 0.0, 50.0]);
        self.is_talking = chance.one_in(12);
        self.wants_to_greet = chance.one_in(12);
        self.is_paralyzed = chance.one_in(15);
        self.wears_power_armor = chance.one_in(3);
        self.place = chance.one_in(2).then(|| chance.below(PLACES as u32));
        self.way_in = (chance.vector(100.0), chance.between(-3.0, 3.0));
        self.idle = chance.one_in(3).then(|| link(0x7000));
        self.wants_idle = chance.one_in(3);
        self.has_area &= !chance.one_in(15);
        self.allows_path = !chance.one_in(8);
        self.may_look = !chance.one_in(8);
        match chance.below(12) {
            0 => self.path = None,
            1 | 2 => {
                let kind = chance.one_of(&[PathKind::Ordinary, PathKind::ClosePoint, PathKind::Stop]);
                let goal = self.things[ME].presence.position + chance.vector(100.0);
                let way = Way { kind, goal, space: self.things[ME].presence.space };
                self.path = Some(self.ways.len() as u32);
                self.ways.push(way);
            }
            _ => {}
        }
        self.is_walking = !chance.one_in(3);
        self.waits = chance.one_in(8);
        self.has_arrived = chance.one_in(2);
        self.has_failed = chance.one_in(12);
        let player = self.things[PLAYER].presence.position;
        self.destination = match chance.below(8) {
            0 => Some(player + chance.vector(60.0)),
            1 | 2 => None,
            _ => Some(chance.vector(5000.0)),
        };
        self.move_people();
        self.change_things();
        self.answer_searches();
        for _ in 0..2 {
            if self.chance.one_in(3) && self.targets.len() < 4 {
                let next = self.chance.below(count) as usize;
                self.targets.push_back(next);
            }
        }
    }

    fn move_people(&mut self) {
        let chance = &mut self.chance;
        let goal = chance.below(self.things.len() as u32) as usize;
        let goal = self.target.filter(|_| chance.one_in(2)).unwrap_or(goal);
        let (goal, heading) = (self.things[goal].presence.position, self.things[goal].presence.angle.z);
        let middle = self.things[self.things.len() - 1].presence;
        let size = chance.one_of(&[5.0, 30.0, 300.0, 300.0, 300.0, 3000.0]);
        let to = match chance.below(4) {
            0 | 2 => goal + chance.vector(20.0),
            1 => middle.position + chance.vector(size),
            _ => self.things[ME].presence.position,
        };
        let to = if self.stands_still { self.things[ME].presence.position } else { to };
        let me = &mut self.things[ME].presence;
        me.position = to;
        me.angle.z = if chance.one_in(2) {
            heading + chance.one_of(&[0.0, 0.016, -0.019, 0.1])
        } else {
            chance.between(-3.0, 9.0)
        };
        if chance.one_in(10) {
            (me.space, me.cell) = (middle.space, middle.cell);
        }
        if chance.one_in(20) {
            let (space, cell) = Self::space_of(chance.below(4));
            (me.space, me.cell) = (Some(space), Some(cell));
        }
        me.is_cell_loaded = !chance.one_in(4);
        if chance.one_in(3) {
            self.things[PLAYER].presence.position = middle.position + chance.vector(900.0);
        }
    }

    fn change_things(&mut self) {
        let count = self.things.len();
        for number in 2..count {
            let chance = &mut self.chance;
            let others = [None, None, Some(ME), Some(ME), Some(PLAYER), Some(OTHER)];
            let thing = &mut self.things[number];
            for place in 0..PLACES {
                if chance.one_in(8) {
                    thing.users[place] = chance.one_of(&others);
                }
                if chance.one_in(8) {
                    thing.reserved[place] = chance.one_of(&others);
                }
            }
            thing.is_gone |= chance.one_in(200);
            if chance.one_in(100) {
                thing.is_disabled = !thing.is_disabled;
                thing.presence.is_absent = thing.is_disabled || thing.is_deleted;
            }
        }
    }

    fn answer_searches(&mut self) {
        if self.searches.is_empty() || self.chance.one_in(3) {
            return;
        }
        let count = self.chance.below(self.searches.len() as u32 + 1);
        for _ in 0..count {
            let path = self.searches.remove(self.chance.below(self.searches.len() as u32) as usize);
            let found = (!self.chance.one_in(4)).then(|| self.any_path(path));
            self.answers.push_back(Answer { path, found });
        }
    }

    /// Some way to a goal. Most come there in the direction that an entry wants.
    fn any_path(&mut self, path: u32) -> FoundPath {
        let goal = self.ways[path as usize].goal;
        let heading = self.things.iter().flat_map(|thing| &thing.ways).flat_map(|place| &place.entries);
        let heading = heading.filter(|entry| entry.position == goal).map(|entry| entry.heading).next().unwrap_or(0.0);
        let chance = &mut self.chance;
        let start = self.things[ME].presence.position;
        let heading = if chance.one_in(4) { heading + chance.between(-0.5, 0.5) } else { heading };
        let way = Vec3::new(heading.sin(), heading.cos(), 0.0);
        let length = chance.one_of(&[20.0, 40.0, 100.0, 100.0]);
        let first = goal - way * length;
        let mut places = vec![(start, first - start), (first, way * length), (goal, way * length)];
        if chance.one_in(3) {
            places.remove(0);
        }
        if chance.one_in(15) {
            places.truncate(1);
        }
        let point = |&(position, tangent): &(Vec3, Vec3)| PathPoint {
            footing: Footing::Unknown,
            position,
            tangent,
            is_in_water: false,
            action: None,
            is_not_loaded: false,
        };
        let points: Vec<_> = places.iter().map(point).collect();
        let first = points[0].position;
        let forward = points[0].tangent;
        let count = chance.below(5) + 1;
        let starts = (0..count)
            .map(|_| {
                let position = if chance.one_in(2) { first } else { first + chance.vector(1.5) };
                let heading = forward.x.atan2(forward.y) + chance.one_of(&[0.0, 0.3, -0.6, 0.8, 2.0]);
                (position, (!chance.one_in(3)).then_some(heading))
            })
            .collect();
        FoundPath { points, starts }
    }

    pub fn act_out(&mut self, deed: Deed<u32>) {
        // To mean something that is gone is to mean nothing. The game sees at some time that it is gone.
        let deed = match deed {
            Deed::Target(target) => Deed::Target(target.filter(|&key| self.presence(key).is_some())),
            other => other,
        };
        match &deed {
            Deed::Target(target) => self.target = target.map(|key| self.number(key)),
            Deed::StayIn(_) => self.has_area = true,
            Deed::LeaveArea => self.has_area = false,
            Deed::ForgetSearches => {
                self.searches.clear();
                self.answers.clear();
            }
            Deed::TakePath(path) => self.path = Some(*path),
            Deed::ForgetPath => self.path = None,
            Deed::ChooseFurniture(furniture) | Deed::ChooseWayIn { furniture, .. } => {
                self.furniture = Some(self.number(*furniture));
            }
            Deed::ForgetFurniture => self.furniture = None,
            Deed::StopIdle => self.idle = None,
            Deed::SetEating(is_eating) => self.is_eating = *is_eating,
            Deed::Pose(posture) => self.posture = *posture,
            Deed::StandAtOnce => self.posture = Posture::Up,
            Deed::UseAtOnce { furniture, place } => {
                self.occupied = Some(self.number(*furniture));
                (self.furniture, self.place, self.posture) = (self.occupied, Some(*place), Posture::Sitting);
            }
            _ => {}
        }
        self.log(Event::Deed(deed));
    }

    pub fn new_path(&mut self, walk: &Walk) -> u32 {
        let id = self.ways.len() as u32;
        self.ways.push(Way { kind: PathKind::Ordinary, goal: walk.position, space: walk.space });
        id
    }

    pub fn is_user(&self, number: usize, place: u32, counts_reserved: bool) -> Option<usize> {
        let thing = &self.things[number];
        let is_furniture = thing.presence.kind == Kind::Furniture;
        let place = place as usize;
        let user = thing.users.get(place).copied().flatten().filter(|_| is_furniture);
        user.or_else(|| thing.reserved.get(place).copied().flatten().filter(|_| counts_reserved))
    }

    pub fn first_free(&self, number: usize, counts_reserved: bool) -> Option<u32> {
        (0..PLACES as u32).find(|&place| self.is_user(number, place, counts_reserved).is_none_or(|user| user == ME))
    }

    pub fn reserve_for_me(&mut self, number: usize, place: u32, is_reserved: bool) -> bool {
        self.log(Event::Reserve(number, place, is_reserved));
        let Some(reserved) = self.things[number].reserved.get_mut(place as usize) else { return true };
        if reserved.is_some_and(|other| other != ME) {
            return false;
        }
        *reserved = is_reserved.then_some(ME);
        true
    }

    pub fn reserve_first_free(&mut self, number: usize) -> Option<u32> {
        self.log(Event::ReserveFree(number));
        let place = self.first_free(number, true)?;
        self.things[number].reserved[place as usize] = Some(ME);
        Some(place)
    }

    pub fn use_first_free(&mut self, number: usize) -> Option<u32> {
        let place = self.first_free(number, false)?;
        self.log(Event::UseFree(number, place));
        self.things[number].users[place as usize] = Some(ME);
        Some(place)
    }

    /// Somebody uses an object for a frame: they get a way there, or come to sit.
    pub fn use_object(&mut self, path: &mut Option<u32>) {
        self.log(Event::GoOnUse(*path));
        let something = self.chance.below(6);
        match something {
            0 | 1 => {
                let goal = self.target.map_or(Vec3::ZERO, |target| self.things[target].presence.position);
                self.ways.push(Way { kind: PathKind::Ordinary, goal, space: self.things[ME].presence.space });
                let new = Some(self.ways.len() as u32 - 1);
                (*path, self.path) = (new, new);
            }
            2 => self.furniture = None,
            3 => self.has_failed = true,
            4 => *path = self.path,
            _ => {}
        }
    }

    /// Somebody strolls for a frame.
    pub fn stroll(&mut self) -> Outcome {
        self.log(Event::GoOnStroll);
        if self.chance.one_in(3) {
            let kind = self.chance.one_of(&[PathKind::Ordinary, PathKind::Ordinary, PathKind::ClosePoint]);
            let way = Way { kind, goal: self.chance.vector(3000.0), space: self.things[ME].presence.space };
            self.ways.push(way);
            self.path = Some(self.ways.len() as u32 - 1);
        }
        match self.chance.below(8) {
            0 => Outcome::Succeeded,
            1 => Outcome::Failed,
            _ => Outcome::Continues,
        }
    }

    /// Whether an animation or something like it begins.
    pub fn begins(&mut self, event: Event) -> bool {
        self.log(event);
        !self.chance.one_in(4)
    }
}

/// The ways into some furniture.
fn ways_into(position: Vec3, chance: &mut Chance) -> Vec<Place<Animation>> {
    let always_stands = chance.one_in(3);
    let count = if chance.one_in(8) { 0 } else { chance.below(3) + 1 };
    let marker_offset = chance.below(2) as usize;
    let mut places: Vec<_> = (0..count as usize)
        .map(|place| {
            let entries = (0..chance.below(3) + u32::from(place == 0))
                .map(|number| {
                    let steps = if always_stands || chance.one_in(3) {
                        Steps::default()
                    } else {
                        let time = |chance: &mut Chance| (!chance.one_in(3)).then(|| chance.between(0.0, 1.0));
                        Steps { left: time(chance), right: time(chance) }
                    };
                    Entry {
                        idle: Animation { idle: link(0x8000 + number), graph: u64::from(chance.below(1000)) },
                        position: position + chance.vector(90.0),
                        heading: chance.between(-3.0, 3.0),
                        steps,
                    }
                })
                .collect();
            Place { marker: place + marker_offset, entries }
        })
        .collect();
    // If all are too near to walk there, the game takes one whose number it reads from memory that it never wrote.
    if let Some(Entry { position, steps, .. }) = places.first_mut().and_then(|place| place.entries.last_mut()) {
        position.z += 9000.0;
        if !always_stands {
            steps.left = Some(0.5);
        }
    }
    places
}

impl Surroundings for World {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        Some(self.here(id.0.checked_sub(FIRST_ID)? as usize)?.key)
    }
    fn id(&self, reference: ReferenceKey) -> Option<FormId> {
        let number = self.by_key(reference)?;
        self.here(number).map(|_| FormId(FIRST_ID + number as u32))
    }
    fn presence(&self, reference: ReferenceKey) -> Option<Presence> {
        Some(self.here(self.by_key(reference)?)?.presence)
    }
    fn linked(&self, reference: ReferenceKey, _: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        let linked = self.things[self.number(reference)].linked.filter(|&linked| self.here(linked).is_some());
        self.key(linked)
    }
    fn origin(&self, _: ReferenceKey) -> Option<Spot> {
        None
    }
    fn package_start(&self, _: ReferenceKey) -> Spot {
        unimplemented!()
    }
    fn alias(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }
    fn alias_member(&self, _: Link<Quest>, _: u32, _: u32) -> Option<ReferenceKey> {
        None
    }
    fn alias_marker(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }
    fn space(&self, _: Link<Cell>) -> Option<Space> {
        None
    }
    fn entrance(&self, _: Link<Cell>) -> Vec3 {
        Vec3::ZERO
    }
    fn land(&self, _: Link<Worldspace>) -> Link<Worldspace> {
        link(WORLDS[0])
    }
    fn ground(&self, _: ReferenceKey, _: Vec3, _: f32, _: f32) -> Option<Vec3> {
        None
    }
    fn is_in_trigger(&self, _: ReferenceKey, _: ReferenceKey) -> Option<bool> {
        None
    }
}

impl Person for World {
    fn manner(&mut self) -> &mut Manner {
        &mut self.manner
    }
    fn reconsider_combat(&mut self) {}
    fn is_fighting(&mut self) -> bool {
        false
    }
    fn has_weapon_drawn(&self) -> bool {
        false
    }
    fn follows_player(&mut self) -> bool {
        false
    }
    fn request(&mut self, request: Request) {
        assert_eq!(request, Request::TakeSpeed);
        self.log(Event::TakeSpeed);
    }
}

impl Resident for World {
    type Path = u32;
    type Use = Option<u32>;
    type Stroll = ();

    fn me(&self) -> ReferenceKey {
        self.things[ME].key
    }
    fn player(&self) -> ReferenceKey {
        self.things[PLAYER].key
    }
    fn closeness(&self) -> Option<Closeness> {
        Some(self.closeness)
    }
    fn now(&self) -> f32 {
        self.now
    }
    fn hour(&self) -> f32 {
        self.hour
    }
    fn day(&self) -> u32 {
        self.day
    }
    fn is_time_skipped(&self) -> bool {
        self.is_time_skipped
    }
    fn random(&mut self) -> &mut Random {
        &mut self.random
    }
    fn rest(&self) -> Posture {
        self.posture
    }
    fn is_resting(&self) -> bool {
        !self.is_on_mount && !self.is_entering && self.posture != Posture::Up
    }
    fn does_rest(&self, other: ReferenceKey) -> bool {
        self.things[self.number(other)].rests
    }
    fn is_entering_furniture(&self) -> bool {
        self.is_entering
    }
    fn flight(&self) -> Flight {
        self.flight
    }
    fn can_fly(&self) -> bool {
        self.can_fly
    }
    fn always_flies(&self) -> bool {
        self.always_flies
    }
    fn float_height(&self) -> f32 {
        self.float_height
    }
    fn is_talking(&self) -> bool {
        self.is_talking || self.wants_to_greet
    }
    fn is_paralyzed(&self) -> bool {
        self.is_paralyzed
    }
    fn wears_power_armor(&self) -> bool {
        self.wears_power_armor
    }
    fn path(&self) -> Option<u32> {
        self.path
    }
    fn path_kind(&self, path: &u32) -> PathKind {
        self.ways[*path as usize].kind
    }
    fn path_goal(&self, path: &u32) -> (Vec3, Option<Space>) {
        let way = self.ways[*path as usize];
        (way.goal, way.space)
    }
    fn destination(&self) -> Option<Vec3> {
        self.destination
    }
    fn is_walking(&self) -> bool {
        self.is_walking
    }
    fn waits_for_path(&self) -> bool {
        self.waits
    }
    fn has_arrived(&self) -> bool {
        self.has_arrived
    }
    fn has_path_failed(&self) -> bool {
        self.has_failed
    }
    fn allows_path(&mut self, counts: bool) -> bool {
        if counts && self.allows_path {
            self.log(Event::CountPath);
        }
        self.allows_path
    }
    fn count_path(&mut self) {
        self.log(Event::CountPath);
    }
    fn go(&mut self, walk: &Walk) -> u32 {
        let path = self.new_path(walk);
        self.path = Some(path);
        self.log(Event::Go(*walk, path));
        path
    }
    fn search(&mut self, walk: &Walk) -> u32 {
        let path = self.new_path(walk);
        self.searches.push(path);
        self.log(Event::Search(*walk, path));
        path
    }
    fn next_answer(&mut self) -> Option<Answer<u32>> {
        self.answers.pop_front()
    }
    fn turn(&mut self, heading: f32, tolerance: f32) -> bool {
        let turns = self.begins(Event::Turn(heading, tolerance));
        if turns {
            let goal = self.things[ME].presence.position;
            self.ways.push(Way { kind: PathKind::Ordinary, goal, space: self.things[ME].presence.space });
            self.path = Some(self.ways.len() as u32 - 1);
        }
        turns
    }
    fn furniture(&self) -> Option<ReferenceKey> {
        self.key(self.furniture.filter(|&it| self.here(it).is_some()))
    }
    fn occupied_furniture(&self) -> Option<ReferenceKey> {
        self.key(self.occupied)
    }
    fn place_in_furniture(&self) -> Option<u32> {
        self.place
    }
    fn choose_place(&mut self) -> bool {
        let is_chosen = self.begins(Event::ChoosePlace);
        if is_chosen {
            self.place = Some(self.chance.below(PLACES as u32));
        }
        is_chosen
    }
    fn way_in(&self) -> (Vec3, f32) {
        self.way_in
    }
    fn ways_in(&self, furniture: ReferenceKey) -> Vec<Place<Animation>> {
        self.things[self.number(furniture)].ways.clone()
    }
    fn user(&self, furniture: ReferenceKey, place: u32, counts_reserved: bool) -> Option<ReferenceKey> {
        let user = self.is_user(self.number(furniture), place, counts_reserved);
        self.key(user.filter(|&user| self.here(user).is_some()))
    }
    fn free_place(&self, furniture: ReferenceKey, counts_reserved: bool) -> Option<u32> {
        self.first_free(self.number(furniture), counts_reserved)
    }
    fn reserve(&mut self, furniture: ReferenceKey, place: u32, is_reserved: bool) -> bool {
        self.reserve_for_me(self.number(furniture), place, is_reserved)
    }
    fn reserve_free(&mut self, furniture: ReferenceKey) -> Option<u32> {
        self.reserve_first_free(self.number(furniture))
    }
    fn completes_group(&self, furniture: ReferenceKey) -> bool {
        self.things[self.number(furniture)].completes_group
    }
    fn is_disabled(&self, object: ReferenceKey) -> bool {
        self.things[self.number(object)].is_disabled
    }
    fn may_use(&self, object: ReferenceKey, needs_owner: bool) -> bool {
        self.things[self.number(object)].may_use[usize::from(needs_owner)]
    }
    fn purpose(&self, furniture: ReferenceKey) -> Option<Purpose> {
        self.things[self.number(furniture)].purpose
    }
    fn is_perch(&self, furniture: ReferenceKey) -> bool {
        self.things[self.number(furniture)].is_perch
    }
    fn is_power_armor(&self, furniture: ReferenceKey) -> bool {
        self.things[self.number(furniture)].is_power_armor
    }
    fn idle_marker(&self, object: ReferenceKey) -> Option<&IdleMarker> {
        Some(&self.things[self.number(object)].record)
    }
    fn possible_idles(&self, marker: ReferenceKey) -> Vec<Link<Idle>> {
        self.things[self.number(marker)].idles.clone()
    }
    fn has_idle_for(&self, marker: ReferenceKey) -> bool {
        !self.things[self.number(marker)].idles.is_empty()
    }
    fn has_area(&self) -> bool {
        self.has_area
    }
    fn patrol_pause(&self, marker: ReferenceKey) -> Option<f32> {
        self.things[self.number(marker)].pause
    }
    fn may_look_around(&mut self) -> bool {
        self.may_look
    }
    fn count_look(&mut self) {
        self.log(Event::CountLook);
    }
    fn objects_near(&self, position: Vec3, radius: f32, kind: Kind) -> Vec<ReferenceKey> {
        let is_near = |thing: &&Thing| {
            thing.presence.kind == kind && thing.presence.position.distance(position) <= radius && !thing.is_gone
        };
        self.things.iter().filter(is_near).map(|thing| thing.key).collect()
    }
    fn is_offered(&self, object: ReferenceKey) -> bool {
        let thing = &self.things[self.number(object)];
        !thing.is_ignored && !thing.is_ignored_by_sandbox && !(self.is_child && thing.is_nothing_for_children)
    }
    fn is_locked(&self, object: ReferenceKey) -> bool {
        self.things[self.number(object)].is_locked
    }
    fn can_use(&self, furniture: ReferenceKey) -> bool {
        let thing = &self.things[self.number(furniture)];
        thing.can_interact && thing.has_animations
    }
    fn has_keyword(&self, object: ReferenceKey, keyword: Link<Keyword>) -> bool {
        self.things[self.number(object)].label == Some(keyword)
    }
    fn target(&self, _: u8) -> Option<ReferenceKey> {
        self.key(self.targets.front().copied().filter(|&it| self.here(it).is_some()))
    }
    fn stands_for(&self, target: &PackageTarget) -> Option<ReferenceKey> {
        let TargetChoice::Reference(Some(reference)) = target.who else { return None };
        self.key(Some(reference.id.0 as usize).filter(|&it| self.here(it).is_some()))
    }
    fn is_target(&self, _: u8, reference: ReferenceKey) -> bool {
        self.targets.front() == Some(&self.number(reference))
    }
    fn next_target(&mut self, _: u8) -> bool {
        let has_more = self.targets.len() > 1;
        if has_more {
            self.targets.pop_front();
            self.log(Event::NextTarget);
        }
        has_more
    }
    fn idle(&self) -> Option<Link<Idle>> {
        self.idle
    }
    fn wants_new_idle(&self) -> bool {
        self.wants_idle
    }
    fn play(&mut self, idle: Option<Link<Idle>>) -> bool {
        self.begins(Event::Play(idle))
    }
    fn play_eating(&mut self, food: Link<Any>) -> bool {
        self.begins(Event::PlayEating(food))
    }
    fn is_eating(&self) -> bool {
        self.is_eating
    }
    fn begin_use(&mut self, order: UseOrder<u32>) -> Option<u32> {
        let path = order.path;
        self.log(Event::BeginUse(order));
        path
    }
    fn go_on_use(&mut self, usage: &mut Option<u32>) {
        self.use_object(usage);
    }
    fn path_of_use(&self, usage: &Option<u32>) -> Option<u32> {
        *usage
    }
    fn follow_in_use(&mut self, usage: &mut Option<u32>, path: u32) {
        *usage = Some(path);
        self.log(Event::FollowInUse(path));
    }
    fn aim_use(&mut self, _: &mut Option<u32>, target: Target) {
        self.aimed = Some(target);
    }
    fn begin_stroll(&mut self, stroll: Stroll) {
        self.log(Event::BeginStroll(stroll));
    }
    fn go_on_stroll(&mut self, (): &mut ()) -> Outcome {
        self.stroll()
    }
    fn end_pause(&mut self, (): &mut ()) {
        self.log(Event::EndPause);
    }
    fn act(&mut self, deed: Deed<u32>) {
        self.act_out(deed);
    }
}
