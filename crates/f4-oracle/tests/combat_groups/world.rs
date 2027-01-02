//! A made-up world that answers the same to ours and to the game, and notes what each of them wants to have done.

use std::collections::HashMap;

use f4_ai::{
    combat::{
        board::Board,
        controller::{Class, GroupId, Line, Loaded, Saved, Thing, Things},
        events::Event,
        group::{Aim, Cluster, Clusters, Condition, Lookout, SavedSeen, Scene, SeenKey},
        state::{Place, Report},
    },
    detection::{Awareness, Pair},
    packages::places::Space,
};
use f4_core::random::Random;
use f4_formats::Result;
use f4_forms::{FormId, Link};
use f4_save::{Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use glam::Vec3;
use slotmap::{Key, KeyData};

pub const PEOPLE: usize = 8;
/// Who the player is.
pub const PLAYER: usize = 0;
pub const DOORS: usize = 5;
/// The handle of the first door.
pub const FIRST_DOOR: u32 = 20;
/// The numbers of two worlds and a room between them.
pub const SPACES: [u32; 3] = [0x200, 0x201, 0x202];
pub const ROOM: usize = 1;
/// The number of the form of whoever has the handle 0.
const FORMS: u32 = 0x100;

fn key(handle: u32) -> KeyData {
    KeyData::from_ffi((1 << 32) | u64::from(handle))
}

pub fn actor(who: usize) -> ActorKey {
    key(who as u32 + 1).into()
}

pub fn who(actor: ActorKey) -> usize {
    actor.data().as_ffi() as u32 as usize - 1
}

pub fn door(index: usize) -> ReferenceKey {
    key(FIRST_DOOR + index as u32).into()
}

pub fn door_index(door: ReferenceKey) -> usize {
    (door.data().as_ffi() as u32 - FIRST_DOOR) as usize
}

fn space(index: usize) -> Space {
    let id = FormId(SPACES[index]);
    if index == ROOM { Space::Room(Link::new(id)) } else { Space::World(Link::new(id)) }
}

pub fn space_of(index: usize) -> Option<Space> {
    Some(space(index))
}

/// Everything about somebody that does not depend on others.
#[derive(Clone, Debug)]
pub struct Person {
    pub position: Vec3,
    /// Which of the [`SPACES`] they are in, if any.
    pub space: Option<usize>,
    pub is_there: bool,
    /// 0 for those near the player, as in the game.
    pub level: u8,
    pub is_loaded: bool,
    pub is_active: bool,
    pub is_dead: bool,
    pub is_unconscious: bool,
    pub is_disabled: bool,
    pub is_deleted: bool,
    pub is_invulnerable: bool,
    pub is_fleeing: bool,
    pub is_sneaking: bool,
    pub is_invisible: bool,
    pub is_guard: bool,
    pub is_companion: bool,
    pub is_aggressor: bool,
    pub has_fighter: bool,
    pub is_initializing: bool,
    /// Whether the fighter flees, and whether they still have a reason to.
    pub flees: [bool; 2],
    pub group: Option<u32>,
    pub target: Option<usize>,
    pub health: f32,
    pub speed: f32,
    pub aim: (f32, bool),
    pub heading: f32,
    /// The stance, what the gun does, and where it is if it is known.
    pub stance: u32,
    pub gun_state: u32,
    pub gun: Option<Vec3>,
    /// Whether the last way failed, and whether they wait for one.
    pub way: [bool; 2],
    pub can_move: bool,
    pub is_noticed: bool,
}

impl Person {
    pub fn new(random: &mut Random) -> Self {
        let mut person = Self {
            position: Vec3::ZERO,
            space: None,
            is_there: true,
            level: 0,
            is_loaded: true,
            is_active: true,
            is_dead: false,
            is_unconscious: false,
            is_disabled: false,
            is_deleted: false,
            is_invulnerable: false,
            is_fleeing: false,
            is_sneaking: false,
            is_invisible: false,
            is_guard: false,
            is_companion: false,
            is_aggressor: false,
            has_fighter: false,
            is_initializing: false,
            flees: [false; 2],
            group: None,
            target: None,
            health: 100.0,
            speed: 300.0,
            aim: (0.0, false),
            heading: 0.0,
            stance: 0,
            gun_state: 0,
            gun: None,
            way: [false, true],
            can_move: true,
            is_noticed: false,
        };
        person.change(random);
        person
    }

    /// Makes everything different but whether they are there and how they fight.
    pub fn change(&mut self, random: &mut Random) {
        let mut one_in = |count| random.below(count) == 0;
        [self.is_loaded, self.is_active, self.can_move] = [!one_in(8), !one_in(8), !one_in(5)];
        [self.is_dead, self.is_unconscious, self.is_disabled, self.is_deleted] = [(); 4].map(|()| one_in(60));
        [self.is_fleeing, self.is_sneaking, self.is_invisible] = [one_in(8), one_in(3), one_in(8)];
        [self.is_invulnerable, self.is_guard, self.is_aggressor] = [one_in(3), one_in(5), one_in(2)];
        self.is_initializing = one_in(6);
        self.is_companion = one_in(2);
        self.flees = [one_in(4), !one_in(3)];
        self.way = [one_in(5), !one_in(3)];
        self.is_noticed = one_in(2);
        let is_far_away = one_in(6);
        self.level = if one_in(3) { 1 } else { 0 };
        let reach = if is_far_away { 6000.0 } else { 700.0 };
        let mut position = || Vec3::from_array([(); 3].map(|()| random.between(-reach, reach)));
        let (place, gun) = (position(), position());
        self.position = place * Vec3::new(1.0, 1.0, 0.2);
        self.gun = (random.below(4) != 0).then_some(gun);
        self.space = match random.below(14) {
            0 => None,
            1 => Some(ROOM),
            2 => Some(2),
            _ => Some(0),
        };
        self.target = Some(random.below(PEOPLE as u32 * 3 / 2) as usize).filter(|&target| target < PEOPLE);
        self.health = if random.below(9) == 0 { 0.0 } else { random.between(1.0, 300.0) };
        self.speed = random.between(50.0, 500.0);
        self.aim = (random.between(-6.0, 9.0), random.below(2) == 0);
        self.heading = random.between(-9.0, 9.0);
        [self.stance, self.gun_state] = [random.below(7), random.below(3) * 2 + 4];
    }

    pub fn place(&self) -> Place {
        Place { position: self.position, space: self.space.map(space) }
    }

    fn is_out(&self) -> bool {
        self.is_dead || self.is_unconscious || self.is_disabled || self.is_deleted
    }
}

/// Something that a group wants to have done.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    Join(usize, u32),
    Watch(usize, usize),
    Look(usize, usize),
    /// What a member is told: the level, when the target was noticed last, and five facts.
    Learn(usize, usize, bool, f32, [bool; 5]),
    Say(u32, usize, Option<usize>),
    SayIfSeen(u32, usize, usize, bool),
    Glance(usize, usize, f32, f32),
    Killed(usize, usize, Option<usize>),
    Merged(usize, u32, u32),
    BeginSearch(usize),
    EndSearch(usize),
    ForgetSeen(u32),
    WatchArea(u32, [f32; 3], f32),
    See(u32, f32, Vec<([f32; 3], f32)>),
    CopySeen(u32, u32),
}

/// Questions that are answered by chance, but always in the same way.
#[derive(Clone, Copy)]
#[repr(u32)]
pub enum Question {
    CanAttack = 1,
    AreFighting,
    Damage,
    Strength,
    IsEngaging,
    Nearness,
    IsBefore,
    IsAimingAt,
    IsPlaceLoaded,
    IsWalkable,
    HasGround,
    Ground,
    IsOpenGround,
    MayGo,
    CanReach,
    IsThreatened,
    CanFollow,
    HasWords,
}

#[derive(Clone, Debug)]
pub struct World {
    pub people: Vec<Person>,
    pub seed: u32,
    pub clock: Clock,
    pub deeds: Vec<Deed>,
    /// What members notice of each other when they are asked.
    pub looks: HashMap<(usize, usize), Option<Awareness>>,
    /// Where doors are, and whether they are still there.
    pub doors: Vec<(Place, bool)>,
    pub seen_part: f32,
    /// How many notes there were of what a group has seen.
    pub areas: u32,
    pub sights: HashMap<u32, f32>,
}

impl World {
    pub fn new(random: &mut Random) -> Self {
        let mut world = Self {
            people: (0..PEOPLE).map(|_| Person::new(random)).collect(),
            seed: random.number(),
            clock: Clock::default(),
            deeds: Vec::new(),
            looks: HashMap::new(),
            doors: vec![(Place { position: Vec3::ZERO, space: None }, true); DOORS],
            seen_part: 0.0,
            areas: 0,
            sights: HashMap::new(),
        };
        world.change(random);
        world
    }

    /// Changes some people and what they notice.
    pub fn change(&mut self, random: &mut Random) {
        for person in &mut self.people {
            if random.below(4) == 0 {
                person.change(random);
            }
        }
        for one in 0..PEOPLE {
            for other in 0..PEOPLE {
                let look = (random.below(6) != 0).then(|| awareness(random));
                self.looks.insert((one, other), look);
            }
        }
        for (place, is_there) in &mut self.doors {
            let position = Vec3::from_array([(); 3].map(|()| random.between(-900.0, 900.0)));
            *place = Place { position, space: Some(space(0)) };
            // What is gone never comes back.
            *is_there = *is_there && random.below(60) != 0;
        }
        self.seen_part = if random.below(4) == 0 { 1.0 } else { random.unit() * 0.9 };
    }

    fn dice(&self, question: Question, one: usize, other: u32) -> Random {
        let mixed = (self.seed ^ (question as u32).wrapping_mul(0x9e37_79b1))
            .wrapping_add((one as u32 + 1).wrapping_mul(0x85eb_ca6b))
            .wrapping_add(other.wrapping_mul(0xc2b2_ae35));
        Random::new(mixed ^ mixed >> 15)
    }

    /// Whether something is so, which it is once in so many times.
    pub fn is_so(&self, question: Question, one: usize, other: u32, one_in: u32) -> bool {
        self.dice(question, one, other).below(one_in) == 0
    }

    pub fn can_attack_each(&self, one: usize, other: usize) -> bool {
        !self.is_so(Question::CanAttack, one, other as u32, 7)
    }

    pub fn damage(&self, one: usize, other: usize) -> f32 {
        self.dice(Question::Damage, one, other as u32).between(0.0, 40.0)
    }

    pub fn strength(&self, one: usize, other: usize) -> f32 {
        self.dice(Question::Strength, one, other as u32).between(0.0, 4000.0)
    }

    pub fn nearness_of(&self, one: usize, other: usize) -> f32 {
        self.dice(Question::Nearness, one, other as u32).unit()
    }

    /// Whether something is so at a position.
    pub fn is_so_at(&self, question: Question, one: usize, position: Vec3, one_in: u32) -> bool {
        self.is_so(question, one, position.x.to_bits(), one_in)
    }

    pub fn may_go_near(&self, who: usize, position: Vec3, radius: f32) -> bool {
        !self.is_so(Question::MayGo, who, (position.x + radius).to_bits(), 3)
    }

    pub fn ground_at(&self, position: Vec3) -> Option<f32> {
        (!self.is_so_at(Question::HasGround, 0, position, 5))
            .then(|| self.dice(Question::Ground, 0, position.x.to_bits()).between(-50.0, 50.0))
    }

    /// The handles of people and doors that are gone.
    pub fn gone(&self) -> Vec<u32> {
        let people = (1..).zip(&self.people).filter(|(_, person)| !person.is_there).map(|(handle, _)| handle);
        let doors = (FIRST_DOOR..).zip(&self.doors).filter(|(_, (_, is_there))| !is_there).map(|(handle, _)| handle);
        people.chain(doors).collect()
    }

    pub fn next_area(&mut self) -> u32 {
        self.areas += 1;
        self.areas
    }
}

/// What somebody could notice of somebody.
pub fn awareness(random: &mut Random) -> Awareness {
    use f4_ai::detection::{BodyPart, Cause, Levels};

    let mut level = || match random.below(4) {
        0 => Levels::NONE,
        1 => 0,
        2 => random.below(100) as i16,
        _ => -(random.below(50) as i16),
    };
    let levels = if level() > 40 { Levels::NOTHING } else { Levels { sight: level(), sound: level() } };
    let mut place = || Vec3::from_array([(); 3].map(|()| random.between(-700.0, 700.0)));
    let places = [place(), place(), place(), place()];
    Awareness {
        levels,
        cause: [Cause::Target, Cause::Projectile, Cause::Noise][random.below(3) as usize],
        in_sight: random.below(2) == 0,
        unobstructed: random.below(2) == 0,
        visible_part: Some(BodyPart::Torso),
        unobstructed_place: places[0],
        visible_place: places[1],
        noticed_place: places[2],
        suspicious_place: places[3],
        ..Awareness::default()
    }
}

/// What belongs to all groups on our side, and what a save needs to know.
#[derive(Clone, Debug, Default)]
pub struct Store {
    pub clusters: Clusters,
    /// The handles of people and doors that are gone.
    pub gone: Vec<u32>,
}

fn seen_key(number: u32) -> SeenKey {
    key(number).into()
}

fn seen_number(seen: SeenKey) -> u32 {
    seen.data().as_ffi() as u32
}

impl Scene for World {
    fn is_there(&self, actor: ActorKey) -> bool {
        self.people[who(actor)].is_there
    }
    fn player(&self) -> ActorKey {
        actor(PLAYER)
    }
    fn place(&self, actor: ActorKey) -> Place {
        self.people[who(actor)].place()
    }
    fn is_near(&self, actor: ActorKey) -> bool {
        self.people[who(actor)].level == 0
    }
    fn is_loaded(&self, actor: ActorKey) -> bool {
        self.people[who(actor)].is_loaded
    }
    fn is_active(&self, actor: ActorKey) -> bool {
        self.people[who(actor)].is_active
    }
    fn is_dead(&self, actor: ActorKey) -> bool {
        self.people[who(actor)].is_dead
    }
    fn is_out(&self, actor: ActorKey) -> bool {
        self.people[who(actor)].is_out()
    }
    fn is_invulnerable(&self, actor: ActorKey) -> bool {
        self.people[who(actor)].is_invulnerable
    }
    fn is_fleeing(&self, actor: ActorKey) -> bool {
        self.people[who(actor)].is_fleeing
    }
    fn is_sneaking(&self, actor: ActorKey) -> bool {
        self.people[who(actor)].is_sneaking
    }
    fn is_invisible(&self, actor: ActorKey) -> bool {
        self.people[who(actor)].is_invisible
    }
    fn is_guard(&self, actor: ActorKey) -> bool {
        self.people[who(actor)].is_guard
    }
    fn is_companion(&self, actor: ActorKey) -> bool {
        self.people[who(actor)].is_companion
    }
    fn is_aggressor(&self, actor: ActorKey) -> bool {
        self.people[who(actor)].is_aggressor
    }
    fn condition(&self, one: ActorKey) -> Option<Condition> {
        let person = &self.people[who(one)];
        person.has_fighter.then(|| Condition {
            group: GroupId(person.group.unwrap_or(0)),
            target: person.target.map(actor),
            is_initializing: person.is_initializing,
            is_fleeing: person.flees == [true; 2],
        })
    }
    fn target(&self, one: ActorKey) -> Option<ActorKey> {
        self.people[who(one)].target.map(actor)
    }
    fn health(&self, actor: ActorKey) -> f32 {
        self.people[who(actor)].health
    }
    fn running_speed(&self, actor: ActorKey) -> f32 {
        self.people[who(actor)].speed
    }
    fn aim(&self, actor: ActorKey) -> Aim {
        let (heading, has_target) = self.people[who(actor)].aim;
        Aim { heading, has_target }
    }
    fn heading(&self, actor: ActorKey) -> f32 {
        self.people[who(actor)].heading
    }
    fn gun_out_of_cover(&self, actor: ActorKey) -> Option<Vec3> {
        let person = &self.people[who(actor)];
        // Behind cover, high or low, left or right, and aiming or shooting.
        person.gun.filter(|_| (2..=5).contains(&person.stance) && [6, 8].contains(&person.gun_state))
    }
    fn is_waiting_for_path(&self, actor: ActorKey) -> bool {
        self.people[who(actor)].way == [false, true]
    }
    fn can_attack(&self, actor: ActorKey, target: ActorKey) -> bool {
        self.can_attack_each(who(actor), who(target))
    }
    fn are_fighting(&self, actor: ActorKey, other: ActorKey) -> bool {
        self.is_so(Question::AreFighting, who(actor), who(other) as u32, 2)
    }
    fn damage_per_second(&self, actor: ActorKey, target: ActorKey) -> f32 {
        self.damage(who(actor), who(target))
    }
    fn combat_strength(&self, actor: ActorKey, target: ActorKey) -> f32 {
        self.strength(who(actor), who(target))
    }
    fn is_noticed_by_player(&self, actor: ActorKey) -> bool {
        self.people[who(actor)].is_noticed
    }
    fn is_engaging(&self, actor: ActorKey, target: ActorKey) -> bool {
        self.is_so(Question::IsEngaging, who(actor), who(target) as u32, 4)
    }
    fn nearness(&self, actor: ActorKey, observer: ActorKey) -> f32 {
        self.nearness_of(who(actor), who(observer))
    }
    fn is_before(&self, actor: ActorKey, position: Vec3) -> bool {
        self.is_so_at(Question::IsBefore, who(actor), position, 2)
    }
    fn is_aiming_at(&self, actor: ActorKey, position: Vec3, _angle: f32) -> bool {
        self.is_so_at(Question::IsAimingAt, who(actor), position, 4)
    }
    fn is_place_loaded(&self, place: &Place) -> bool {
        !self.is_so_at(Question::IsPlaceLoaded, 0, place.position, 4)
    }
    fn is_walkable(&self, place: &Place) -> bool {
        !self.is_so_at(Question::IsWalkable, 0, place.position, 4)
    }
    fn ground(&self, place: &Place) -> Option<f32> {
        self.ground_at(place.position)
    }
    fn is_open_ground(&self, actor: ActorKey, position: Vec3) -> bool {
        let from = self.people[who(actor)].position;
        self.is_so(Question::IsOpenGround, from.x.to_bits() as usize >> 4, position.x.to_bits(), 2)
    }
    fn may_go(&self, actor: ActorKey, place: &Place, radius: f32) -> bool {
        !self.people[who(actor)].has_fighter || self.may_go_near(who(actor), place.position, radius)
    }
    fn can_reach(&self, actor: ActorKey, place: &Place) -> bool {
        !self.people[who(actor)].has_fighter || !self.is_so_at(Question::CanReach, who(actor), place.position, 4)
    }
    fn can_move(&self, actor: ActorKey) -> bool {
        self.people[who(actor)].can_move
    }
    fn is_threatened(&self, actor: ActorKey, position: Vec3, seconds: f32) -> bool {
        self.is_so(Question::IsThreatened, who(actor), (position.x + seconds).to_bits(), 4)
    }
    fn doors(&self, place: &Place, radius: f32) -> Vec<ReferenceKey> {
        let is_near = |&index: &usize| {
            let (at, is_there) = self.doors[index];
            is_there && place.distance_squared(&at).is_some_and(|distance| distance < radius * radius / 4.0)
        };
        (0..DOORS).filter(is_near).map(door).collect()
    }
    fn other_side(&self, from: ReferenceKey) -> Option<ReferenceKey> {
        Some((door_index(from) + 1) % DOORS).filter(|&other| self.doors[other].1).map(door)
    }
    fn door_place(&self, door: ReferenceKey) -> Option<Place> {
        let (place, is_there) = self.doors[door_index(door)];
        is_there.then_some(place)
    }
    fn can_follow(&self, actor: ActorKey, door: ReferenceKey) -> bool {
        self.is_so(Question::CanFollow, who(actor), door_index(door) as u32, 2)
    }
    fn seen_part(&self, _: SeenKey) -> f32 {
        self.seen_part
    }
    fn forget_seen(&mut self, seen: SeenKey) {
        self.deeds.push(Deed::ForgetSeen(seen_number(seen)));
    }
    fn watch_area(&mut self, seen: Option<SeenKey>, middle: &Place, radius: f32, sight: f32) -> Option<SeenKey> {
        if self.ground(middle).is_none() {
            return seen;
        }
        let number = seen.map_or_else(|| self.next_area(), seen_number);
        self.deeds.push(Deed::WatchArea(number, middle.position.to_array(), radius));
        self.sights.insert(number, sight);
        Some(seen_key(number))
    }
    fn see(&mut self, seen: SeenKey, lookouts: &[Lookout]) {
        let number = seen_number(seen);
        let all = lookouts.iter().map(|lookout| (lookout.place.position.to_array(), lookout.heading)).collect();
        self.deeds.push(Deed::See(number, self.sights.get(&number).copied().unwrap_or(0.0), all));
    }
    fn copy_seen(&mut self, seen: SeenKey) -> SeenKey {
        let (old, new) = (seen_number(seen), self.next_area());
        self.deeds.push(Deed::CopySeen(old, new));
        if let Some(&sight) = self.sights.get(&old) {
            self.sights.insert(new, sight);
        }
        seen_key(new)
    }
    fn drop_seen(&mut self, _: SeenKey) {}
    fn watch(&mut self, Pair { observer, target }: Pair, _: GroupId) {
        self.deeds.push(Deed::Watch(who(observer), who(target)));
    }
    fn look(&mut self, member: ActorKey, target: ActorKey) -> Option<Awareness> {
        let pair = (who(member), who(target));
        self.deeds.push(Deed::Look(pair.0, pair.1));
        self.looks[&pair]
    }
    fn learn(&mut self, member: ActorKey, target: ActorKey, report: Report, _: &Awareness) {
        let Report { is_detected, is_lost, is_known, is_suspected, is_investigated, is_confirmed, detected_at } =
            report;
        let facts = [is_known, is_lost, is_suspected, is_investigated, is_confirmed];
        let at = detected_at.saved(Clock::default());
        self.deeds.push(Deed::Learn(who(member), who(target), is_detected, at, facts));
    }
    fn say(&mut self, line: Line, speaker: ActorKey, about: Option<ActorKey>, _: &mut Board) -> bool {
        self.deeds.push(Deed::Say(line as u32, who(speaker), about.map(who)));
        false
    }
    fn say_if_seen(&mut self, line: Line, speaker: ActorKey, about: ActorKey, _: &mut Board) -> bool {
        let (speaker, about) = (who(speaker), who(about));
        let is_said = self.is_so(Question::HasWords, speaker, about as u32, 2);
        self.deeds.push(Deed::SayIfSeen(line as u32, speaker, about, is_said));
        is_said
    }
    fn glance(&mut self, member: ActorKey, at: ActorKey, delay: f32, seconds: f32) {
        self.deeds.push(Deed::Glance(who(member), who(at), delay, seconds));
    }
    fn tell(&mut self, member: ActorKey, event: &Event) {
        self.deeds.push(match *event {
            Event::Killed { actor, attacker } => Deed::Killed(who(member), who(actor), attacker.map(who)),
            Event::GroupMerged { new, merged } => Deed::Merged(who(member), new.0, merged.0),
            _ => unreachable!("groups tell nothing else"),
        });
    }
    fn begin_search(&mut self, member: ActorKey) {
        self.deeds.push(Deed::BeginSearch(who(member)));
    }
    fn end_search(&mut self, member: ActorKey) {
        self.deeds.push(Deed::EndSearch(who(member)));
    }
    fn change_group(&mut self, member: ActorKey, group: GroupId) {
        self.deeds.push(Deed::Join(who(member), group.0));
        self.people[who(member)].group = Some(group.0);
    }
}

impl SavedSeen for Store {
    fn save_seen(&self, seen: SeenKey, writer: &mut Writer<'_>) {
        writer.bytes(seen_number(seen).to_le_bytes());
    }
    fn load_seen(&mut self, reader: &mut Reader<'_>) -> Result<SeenKey> {
        reader.read().map(seen_key)
    }
}

impl Things for Store {
    fn id(&self, reference: ReferenceKey) -> FormId {
        let handle = reference.data().as_ffi() as u32;
        let is_gone = self.gone.contains(&handle);
        FormId(if is_gone { 0 } else { FORMS + handle })
    }
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        id.0.checked_sub(FORMS).filter(|&handle| handle > 0).map(|handle| key(handle).into())
    }
    fn actor(&self, id: FormId) -> Option<ActorKey> {
        id.0.checked_sub(FORMS).filter(|&handle| handle > 0).map(|handle| key(handle).into())
    }
    fn space(&self, id: FormId) -> Option<Space> {
        SPACES.iter().position(|&number| number == id.0).map(space)
    }
    fn class(&self, thing: Thing) -> Class {
        assert!(matches!(thing, Thing::Cluster(_)));
        Class::named("CombatCluster")
    }
    fn save(&self, thing: Thing, _: &mut Saved, _: Clock, writer: &mut Writer<'_>) {
        let Thing::Cluster(cluster) = thing else { unreachable!("there is nothing else") };
        self.clusters[cluster].save(self, writer);
    }
    fn create(&mut self, class: Class) -> Option<Thing> {
        assert_eq!(class, Class::named("CombatCluster"));
        Some(Thing::Cluster(self.clusters.insert(Cluster::default())))
    }
    fn load(&mut self, thing: Thing, _: &mut Loaded, _: Clock, reader: &mut Reader<'_>) -> Result<()> {
        let Thing::Cluster(cluster) = thing else { unreachable!("there is nothing else") };
        self.clusters[cluster] = Cluster::load(self, reader)?;
        Ok(())
    }
}
