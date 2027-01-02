//! Somebody who fights in a group, on both sides. The made-up world of the tests for groups answers for everybody, and
//! what it does not know stands here.

use std::{
    ffi::c_void,
    ptr,
    sync::{Mutex, PoisonError},
};

use f4_ai::{
    combat::{
        board::{Board, keys},
        controller::{Entry, FightSettings, Fighter, GroupId, Line, Loaded, Saved, SavedParts, Stance},
        events::Event,
        group::{Aim, Condition, Lookout, Scene, SeenKey, Squad},
        state::{Place, Report},
        target::{Noticed, Opponents, OwnFacts, TurningLimits},
    },
    detection::{Awareness, Pair},
};
use f4_core::random::Random;
use f4_formats::Result;
use f4_forms::FormId;
use f4_oracle::game::Game;
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{
    ActorKey, ReferenceKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;

use super::{
    buffers::{Loading, prepare},
    names::{FORMS, NEWEST, written},
    original::{Original, at, play},
    stage::{Object, replaced, set_time},
    world::{PEOPLE, SPACES, Store, World, actor, who},
};

/// Who fights.
pub const FIGHTER: usize = 1;
const GROUP: GroupId = GroupId(7);

/// What is so between somebody and the fighter.
#[derive(Clone, Copy, Debug)]
pub struct Relation {
    pub uses_melee: bool,
    pub is_child: bool,
    pub is_mounted: bool,
    pub level: u16,
    pub has_clear_view: bool,
    /// How many seconds ago the fighter noticed them, and nothing was between them.
    pub noticed: Option<[f32; 2]>,
    pub attack_range: f32,
    pub extents: f32,
    pub may_enter_zone: bool,
    pub can_follow: bool,
    /// How near the fighter cannot come to them, or 0.
    pub unreachable: f32,
    pub view_angle: f32,
}

/// What is so for the fighter alone.
#[derive(Clone, Copy, Debug)]
pub struct Own {
    pub optimal_min_range: f32,
    pub offensive_range: f32,
    pub optimal_offensive_range: f32,
    pub max_range: f32,
    pub detection_range: f32,
    pub is_engaged: bool,
    pub intelligence: i32,
    pub heading: f32,
    pub turns: [f32; 2],
    pub accurate_range: f32,
    pub health: f32,
    pub is_flying: bool,
    /// When there was no place to attack from last.
    pub attack_failed_at: f32,
}

/// What the stand-ins look at.
pub struct Facts {
    people: Vec<usize>,
    states: [usize; 2],
    pub relations: Vec<Relation>,
    pub own: Own,
    now: f32,
    noticed: Box<Object>,
    health_functions: Box<[*const c_void; 8]>,
    /// What the game told others.
    pub told: Vec<Told>,
}

/// What an area told others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Told {
    Changed,
    GivenUp { area: u32, purpose: u32 },
}

// SAFETY: the addresses are only used while a test holds the game, and one does at a time.
unsafe impl Send for Facts {}

static FACTS: Mutex<Option<Facts>> = Mutex::new(None);

pub fn facts<R>(action: impl FnOnce(&mut Facts) -> R) -> R {
    action(FACTS.lock().unwrap_or_else(PoisonError::into_inner).as_mut().unwrap())
}

fn relation<R>(person: usize, question: impl FnOnce(&Relation) -> R) -> R {
    facts(|facts| {
        let who = facts.people.iter().position(|&address| address == person).unwrap();
        question(&facts.relations[who])
    })
}

impl Relation {
    fn new(random: &mut Random) -> Self {
        let mut one_in = |count| random.below(count) == 0;
        let [uses_melee, is_child, is_mounted] = [one_in(2), one_in(8), one_in(5)];
        let [has_clear_view, may_enter_zone, can_follow] = [one_in(2), !one_in(3), !one_in(3)];
        let (is_known, is_unreachable) = (!one_in(6), one_in(4));
        let mut noticed = [random.between(0.0, 4.0), random.between(0.0, 4.0)];
        if random.below(5) == 0 {
            noticed[0] = 2.0;
        }
        Self {
            uses_melee,
            is_child,
            is_mounted,
            level: random.below(50) as u16,
            has_clear_view,
            noticed: is_known.then_some(noticed),
            attack_range: random.between(0.0, 900.0),
            extents: random.between(0.0, 120.0),
            may_enter_zone,
            can_follow,
            unreachable: if is_unreachable { random.between(1.0, 900.0) } else { 0.0 },
            view_angle: random.between(0.0, 1.0),
        }
    }
}

impl Own {
    fn new(random: &mut Random, now: f32) -> Self {
        let mut range =
            || if random.below(3) == 0 { random.between(1000.0, 3000.0) } else { random.between(0.0, 900.0) };
        let ranges = [range(), range(), range(), range(), range(), range()];
        Self {
            optimal_min_range: ranges[0],
            offensive_range: ranges[1],
            optimal_offensive_range: ranges[2],
            max_range: ranges[3],
            detection_range: ranges[4],
            is_engaged: random.below(3) != 0,
            intelligence: random.below(4) as i32,
            heading: random.angle(),
            turns: [random.between(0.0, 2.0), random.between(0.0, 2.0)],
            accurate_range: ranges[5],
            health: random.unit(),
            is_flying: random.below(3) == 0,
            attack_failed_at: now - random.between(0.0, 20.0),
        }
    }
}

mod stand_ins {
    use super::{FIGHTER, Told, at, c_void, facts, relation};

    pub extern "win64" fn nothing() {}

    pub extern "win64" fn uses_melee(person: usize) -> bool {
        relation(person, |it| it.uses_melee)
    }
    pub extern "win64" fn is_child(person: usize) -> bool {
        relation(person, |it| it.is_child)
    }
    pub extern "win64" fn is_mounted(person: usize) -> bool {
        relation(person, |it| it.is_mounted)
    }
    pub extern "win64" fn level(person: usize) -> u16 {
        relation(person, |it| it.level)
    }
    pub extern "win64" fn has_clear_view(fighter: usize, person: usize, priority: u32) -> bool {
        const NORMAL: u32 = 3;
        assert_eq!((fighter, priority), (facts(|facts| facts.people[FIGHTER]), NORMAL));
        relation(person, |it| it.has_clear_view)
    }
    pub extern "win64" fn noticed(_: usize, person: usize) -> usize {
        let Some([at, unobstructed]) = relation(person, |it| it.noticed) else { return 0 };
        facts(|facts| {
            facts.noticed.set(0x40, facts.now - unobstructed);
            facts.noticed.set(0x48, facts.now - at);
            facts.noticed.address()
        })
    }
    pub extern "win64" fn attack_range(person: usize, _: usize) -> f32 {
        relation(person, |it| it.attack_range)
    }
    pub extern "win64" fn accurate_range(_: usize, _: usize) -> f32 {
        facts(|facts| facts.own.accurate_range)
    }
    /// The fighter comes first or second.
    pub extern "win64" fn extents(one: usize, other: usize) -> f32 {
        let fighter = facts(|facts| facts.people[FIGHTER]);
        relation(if one == fighter { other } else { one }, |it| it.extents)
    }
    /// The zone of somebody is whoever is in it.
    pub extern "win64" fn zone(person: usize) -> usize {
        person
    }
    pub extern "win64" fn may_enter(_: usize, zone: usize) -> bool {
        relation(zone, |it| it.may_enter_zone)
    }
    /// The place has to be that of somebody.
    pub unsafe extern "win64" fn can_exist(_: usize, place: &[f32; 3]) -> bool {
        // SAFETY: everybody has a position there.
        let is_there = |person: &usize| unsafe { *at::<[f32; 3]>(person + 0xd0) } == *place;
        let person = facts(|facts| facts.people.iter().copied().find(is_there));
        relation(person.unwrap(), |it| it.can_follow)
    }
    pub extern "win64" fn unreachable(_: usize, person: usize) -> f32 {
        if person == 0 { facts(|facts| facts.now_unreachable()) } else { relation(person, |it| it.unreachable) }
    }
    pub extern "win64" fn view_angle(person: usize, _: usize) -> f32 {
        relation(person, |it| it.view_angle)
    }
    pub extern "win64" fn is_engaged(_: usize) -> bool {
        facts(|facts| facts.own.is_engaged)
    }
    pub extern "win64" fn intelligence(_: usize) -> i32 {
        facts(|facts| facts.own.intelligence)
    }
    pub extern "win64" fn heading(_: usize) -> f32 {
        facts(|facts| facts.own.heading)
    }
    pub unsafe extern "win64" fn turns(_: usize, left: *mut f32, right: *mut f32) {
        // SAFETY: the game gives room for two angles.
        unsafe { [*left, *right] = facts(|facts| facts.own.turns) };
    }
    pub extern "win64" fn health_part(_: usize) -> f32 {
        facts(|facts| facts.own.health)
    }
    /// The game asks the part of somebody that has their values.
    pub unsafe extern "win64" fn health(values: usize, _: usize) -> f32 {
        // SAFETY: the test notes it behind all that the game looks at.
        unsafe { *at::<f32>(values - 0x58 + 0xdc0) }
    }
    pub unsafe extern "win64" fn attack_failed(_: usize, time: *mut f32, _: usize) -> *mut f32 {
        // SAFETY: the game gives room for it.
        unsafe { *time = facts(|facts| facts.own.attack_failed_at) };
        time
    }
    pub extern "win64" fn area_changed(_: usize, _: usize) {
        facts(|facts| facts.told.push(Told::Changed));
    }
    /// The event has the fighter, the area and what it is held for.
    pub unsafe extern "win64" fn tell_group(_: usize, event: &[u32; 4], except: usize) {
        facts(|facts| {
            let fighter = facts.people[FIGHTER];
            assert_eq!((event[0] as usize | (event[1] as usize) << 32, except), (fighter, fighter));
            facts.told.push(Told::GivenUp { area: event[2], purpose: event[3] });
        });
    }

    pub fn all() -> [(usize, *const c_void); 28] {
        [
            (0x1_410b_1e70, uses_melee as _),
            (0x1_4002_4370, is_mounted as _),
            (0x1_40d7_9e90, level as _),
            (0x1_40da_a4c0, has_clear_view as _),
            (0x1_40da_a310, noticed as _),
            (0x1_410b_82a0, attack_range as _),
            (0x1_410b_82e0, accurate_range as _),
            (0x1_410a_ea20, extents as _),
            (0x1_410a_e940, extents as _),
            (0x1_4047_f500, zone as _),
            (0x1_410b_7960, may_enter as _),
            (0x1_410b_23b0, can_exist as _),
            (0x1_4108_e920, unreachable as _),
            (0x1_40da_b4d0, view_angle as _),
            (0x1_4108_d8d0, is_engaged as _),
            (0x1_40d7_a670, intelligence as _),
            (0x1_40db_76c0, turns as _),
            (0x1_40d7_a290, health_part as _),
            (0x1_4088_a390, attack_failed as _),
            (0x1_408a_5d40, area_changed as _),
            (0x1_40ff_f390, tell_group as _),
            (0x1_4102_e5f0, nothing as _),
            (0x1_4089_e960, nothing as _),
            (0x1_4087_a350, nothing as _),
            (0x1_4108_85f0, nothing as _),
            (0x1_4102_c530, nothing as _),
            (0x1_40da_b700, aims_at as _),
            (0x1_408a_1120, may_go as _),
        ]
    }

    /// Asks the area that counts, as the game does. The world for groups has an answer of its own.
    pub unsafe extern "win64" fn may_go(controller: usize, place: usize, radius: f32) -> bool {
        // SAFETY: an area of the game, or none.
        unsafe {
            let area = *at::<usize>(controller + 0xf8);
            let functions = || *at::<usize>(area);
            area == 0
                || (*at::<unsafe extern "win64" fn(usize, usize, f32) -> bool>(functions() + 0x30))(area, place, radius)
        }
    }

    /// Whether somebody aims at a place. The angle counts too.
    pub extern "win64" fn aims_at(person: usize, place: &[f32; 3], angle: f32) -> bool {
        let who = facts(|facts| facts.people.iter().position(|&address| address == person).unwrap());
        super::is_aiming(who, place[0], angle)
    }
}

/// Something that is decided by chance, but always in the same way.
pub fn is_aiming(who: usize, x: f32, angle: f32) -> bool {
    Random::new(x.to_bits() ^ angle.to_bits().rotate_left(9) ^ who as u32).below(2) == 0
}

impl Facts {
    /// How near the fighter cannot come to their own target.
    fn now_unreachable(&self) -> f32 {
        // SAFETY: the handle of the target in a controller of the test.
        let target = unsafe { *at::<u32>(self.states[1] + 0x6c) };
        target.checked_sub(1).map_or(0.0, |who| self.relations[who as usize].unreachable)
    }
}

/// Both sides of a fight.
pub struct Fight {
    pub world: Judge,
    pub theirs: Original,
    /// The group of the game.
    pub group: usize,
    pub squad: Squad,
    pub fighter: Fighter,
    pub random: Random,
    pub now: f32,
    weapons: Object,
}

fn number(numbers: &[f32], writer: &mut Writer<'_>) {
    numbers.iter().for_each(|number| writer.bytes(number.to_le_bytes()));
}

/// A group in a save, with some of the people as targets.
fn group_data(targets: &[usize], random: &mut Random) -> Vec<u8> {
    const MARKS: [u32; 3] = [1 << 16, 1 << 17, 1 << 20];

    let form = |who: usize| FormId(FORMS + who as u32 + 1);
    written(|writer| {
        writer.count(targets.len() as u32);
        for &target in targets {
            writer.form(form(target));
            number(&[random.between(0.0, 60.0), random.between(0.0, 900.0)], writer);
            let marks = MARKS.iter().filter(|_| random.below(2) == 0).sum::<u32>();
            writer.bytes(marks.to_le_bytes());
            let levels = [random.below(60) as i16 - 30, random.below(60) as i16 - 30];
            levels.iter().for_each(|level| writer.bytes(level.to_le_bytes()));
            number(&[if random.below(2) == 0 { 0.0 } else { random.between(0.0, 50.0) }], writer);
            writer.bytes((random.below(5) as u16).to_le_bytes());
            writer.form(FormId(0));
            for _ in 0..6 {
                number(&[(); 3].map(|()| random.between(-700.0, 700.0)), writer);
                writer.form(FormId(SPACES[random.below(2) as usize]));
            }
            for _ in 0..7 {
                let most = [1.0, 6.0, 40.0][random.below(3) as usize];
                number(&[if random.below(5) == 0 { f32::MIN } else { -random.between(0.0, most) }], writer);
            }
        }
        let members: Vec<_> = (1..PEOPLE).filter(|who| !targets.contains(who)).collect();
        writer.count(members.len() as u32);
        for member in members {
            writer.form(form(member));
            number(&[0.0, 0.0], writer);
            writer.bytes(0_u32.to_le_bytes());
            writer.bytes(0_u64.to_le_bytes());
        }
        // No clusters, two timers, and no search.
        writer.count(0);
        number(&[f32::MIN; 4], writer);
        writer.bytes(0_u32.to_le_bytes());
        // Both sides are worked out again only much later.
        number(&[0.0, 1.0e6], writer);
        let sides = [random.between(0.0, 900.0), 1.0, 1.0, 1.0, random.between(0.0, 200.0), 1.0];
        number(&sides, writer);
        number(&[f32::MIN; 2], writer);
        writer.bytes([0xff]);
        // A board has its flags behind the values.
        writer.count(0);
        writer.bytes(0_u32.to_le_bytes());
    })
}

impl SavedParts for Store {
    fn save_weapons(&self, _: &mut Saved, _: Clock, _: &mut Writer<'_>) {}
    fn load_weapons(&mut self, _: &mut Loaded, _: Clock, _: &mut Reader<'_>) -> Result<()> {
        Ok(())
    }
}

/// A fighter with a target, which only saves and the whole frame of a fight can give them.
fn fighter(target: Option<usize>, clock: Clock) -> Fighter {
    /// As long as the number of a form is that a save does not know.
    const FORM: usize = 3;

    let entry = Entry { stance: Stance::Normal, is_ignoring_combat: false, can_tunnel: false };
    let settings = FightSettings::default();
    let fighter = Fighter::new(actor(FIGHTER), GROUP, entry, &settings, &mut Random::new(1), clock);
    let mut store = Store::default();
    let mut data = written(|writer| fighter.save(&store, &mut Saved::default(), clock, writer));
    if let Some(target) = target {
        let form = written(|writer| writer.form(FormId(FORMS + target as u32 + 1)));
        data[FORM..2 * FORM].copy_from_slice(&form);
    }
    let forms = FormNumbers::default();
    let mut reader = Reader::new(&data, &forms, NEWEST);
    Fighter::load(actor(FIGHTER), &mut store, &mut Loaded::default(), clock, &mut reader).unwrap()
}

impl Fight {
    pub fn new(game: &mut Game, seed: u32) -> Self {
        prepare(game);
        let mut random = Random::new(seed);
        let mut world = Judge(World::new(&mut random));
        let now = 100.0;
        world.clock = set_time(game, now);
        for (who, person) in world.people.iter_mut().enumerate() {
            person.has_fighter = true;
            person.group = (who != 0).then_some(GROUP.0);
            person.is_there = who == FIGHTER || random.below(12) != 0;
        }
        let others: Vec<_> = (0..PEOPLE).filter(|&who| who != FIGHTER).collect();
        let count = [0, 1, 2, 3, 4, 5, 6][random.below(7) as usize];
        let first = random.below(others.len() as u32) as usize;
        let targets: Vec<_> = others.iter().cycle().skip(first).take(count).copied().collect();
        world.people[FIGHTER].target =
            targets.get(random.below(count as u32 + 1) as usize).copied().filter(|&it| world.people[it].is_there);

        let mut theirs = Original::new(game, &world);
        theirs.arrange(game, &world);
        let mut functions = Box::new([ptr::null(); 8]);
        functions[3] = stand_ins::health as *const c_void;
        let own = Own::new(&mut random, now);
        *FACTS.lock().unwrap_or_else(PoisonError::into_inner) = Some(Facts {
            people: (0..PEOPLE).map(|who| theirs.person(who)).collect(),
            states: [0, theirs.controller(FIGHTER)],
            relations: (0..PEOPLE).map(|_| Relation::new(&mut random)).collect(),
            own,
            now,
            noticed: Box::new(Object::new(0x60)),
            health_functions: functions,
            told: Vec::new(),
        });

        let data = group_data(&targets, &mut random);
        let (group, position) = load_group(game, &data);
        assert_eq!(position, data.len());
        let mut store = Store { gone: world.gone(), ..Store::default() };
        let forms = FormNumbers::default();
        let mut reader = Reader::new(&data, &forms, NEWEST);
        let mut seen = Store::default();
        let squad =
            Squad::load(GROUP, &mut store, &mut seen, &mut Loaded::default(), world.clock, &mut reader).unwrap();
        assert_eq!(reader.left(), 0);
        let fighter = fighter(world.people[FIGHTER].target, world.clock);
        // SAFETY: nobody else uses the game's random numbers now.
        let numbers = game.random(random.number());
        let mut this = Self { world, theirs, group, squad, fighter, random: numbers, now, weapons: Object::new(0x200) };
        this.arrange(&mut random);
        this
    }

    /// Makes the fighter the same for both, and gives them another state.
    pub fn arrange(&mut self, random: &mut Random) {
        let controller = self.theirs.controller(FIGHTER);
        for who in 1..PEOPLE {
            self.theirs.enter(who, self.group);
        }
        let own = facts(|facts| facts.own);
        self.weapons.set(0x1b0, own.max_range);
        self.weapons.set(0x1b4, own.optimal_min_range);
        self.weapons.set(0x1cc, [own.offensive_range, own.optimal_offensive_range]);
        self.weapons.set(0x1dc, own.detection_range);
        let target = &mut self.fighter.state.target;
        target.report.is_known = random.below(2) == 0;
        target.is_unobstructed = random.below(4) == 0;
        target.is_obstructed = random.below(2) == 0;
        target.seen_at = TimeStamp::from_now(-random.between(0.0, 20.0), self.world.clock);
        self.fighter.state.is_fleeing = random.below(9) == 0;
        self.fighter.state.past.was_attacked_at =
            if random.below(3) == 0 { self.world.clock_time(-3.0) } else { TimeStamp::NEVER };
        self.fighter
            .board
            .set(keys::ATTACK_LOCATION_FAILED, TimeStamp::from_now(own.attack_failed_at - self.now, self.world.clock));
        for (who, relation) in facts(|facts| facts.relations.clone()).into_iter().enumerate() {
            self.fighter.state.reach.set(
                actor(who),
                self.world.people[who].place(),
                relation.unreachable,
                self.world.clock,
            );
        }
        // SAFETY: people, a controller and its state from the test, which are large enough.
        unsafe {
            let state = *at::<usize>(controller + 0x48);
            let sight = &self.fighter.state;
            *at::<usize>(state + 0x18) = controller;
            *at::<bool>(state + 0x22) = sight.target.report.is_known;
            *at::<[bool; 2]>(state + 0x27) = [sight.target.is_unobstructed, sight.target.is_obstructed];
            *at::<f32>(state + 0x48) = self.now + sight.target.seen_at.saved(self.world.clock);
            *at::<f32>(state + 0x5c) =
                if sight.past.was_attacked_at == TimeStamp::NEVER { f32::MIN } else { self.now - 3.0 };
            *at::<bool>(state + 0x6d) = sight.is_fleeing;
            *at::<usize>(controller + 0x50) = self.weapons.address();
            *at::<u32>(controller + 0x6c) = self.world.people[FIGHTER].target.map_or(0, |target| target as u32 + 1);
            for who in 0..PEOPLE {
                let person = self.theirs.person(who);
                *at::<usize>(person + 0x58) = facts(|facts| facts.health_functions.as_ptr().expose_provenance());
                *at::<f32>(person + 0xdc0) = self.world.people[who].health;
                let functions = *at::<usize>(person);
                *at::<*const c_void>(functions + 0x3f0) = stand_ins::is_child as *const c_void;
                *at::<*const c_void>(functions + 0x638) = stand_ins::heading as *const c_void;
                *at::<u8>(person + 0x1a) = 0x41;
            }
            let fighter = self.theirs.person(FIGHTER);
            let flags = at::<u32>(fighter + 0x130);
            *flags = *flags & !(7 << 14) | if own.is_flying { 2 << 14 } else { 0 };
        }
    }

    /// Lets time pass, and changes how things are.
    pub fn go_on(&mut self, game: &Game, random: &mut Random) {
        self.now += [0.0, 0.5, 2.0, 30.0][random.below(4) as usize] + random.unit();
        self.world.clock = set_time(game, self.now);
        let there: Vec<_> = self.world.people.iter().map(|person| (person.target, person.is_there)).collect();
        self.world.change(random);
        for (person, (target, is_there)) in self.world.people.iter_mut().zip(there) {
            (person.target, person.is_there) = (target, is_there);
        }
        self.theirs.arrange(game, &self.world);
        facts(|facts| {
            facts.now = self.now;
            facts.relations = (0..PEOPLE).map(|_| Relation::new(random)).collect();
            facts.own = Own::new(random, self.now);
        });
        self.arrange(random);
    }
}

/// The world, which also looks at the angle within which somebody aims at something.
#[derive(Clone, Debug)]
pub struct Judge(pub World);

impl std::ops::Deref for Judge {
    type Target = World;
    fn deref(&self) -> &World {
        &self.0
    }
}

impl std::ops::DerefMut for Judge {
    fn deref_mut(&mut self) -> &mut World {
        &mut self.0
    }
}

macro_rules! as_in_the_world {
    ($($name:ident($($argument:ident: $type:ty),*) $(-> $result:ty)?;)*) => {
        $(fn $name(&self, $($argument: $type),*) $(-> $result)? {
            self.0.$name($($argument),*)
        })*
    };
}

macro_rules! changing_the_world {
    ($($name:ident($($argument:ident: $type:ty),*) $(-> $result:ty)?;)*) => {
        $(fn $name(&mut self, $($argument: $type),*) $(-> $result)? {
            self.0.$name($($argument),*)
        })*
    };
}

impl Scene for Judge {
    fn is_aiming_at(&self, actor: ActorKey, position: Vec3, angle: f32) -> bool {
        is_aiming(who(actor), position.x, angle)
    }
    as_in_the_world! {
        is_there(actor: ActorKey) -> bool;
        player() -> ActorKey;
        place(actor: ActorKey) -> Place;
        is_near(actor: ActorKey) -> bool;
        is_loaded(actor: ActorKey) -> bool;
        is_active(actor: ActorKey) -> bool;
        is_dead(actor: ActorKey) -> bool;
        is_out(actor: ActorKey) -> bool;
        is_invulnerable(actor: ActorKey) -> bool;
        is_fleeing(actor: ActorKey) -> bool;
        is_sneaking(actor: ActorKey) -> bool;
        is_invisible(actor: ActorKey) -> bool;
        is_companion(actor: ActorKey) -> bool;
        is_guard(actor: ActorKey) -> bool;
        is_aggressor(actor: ActorKey) -> bool;
        condition(actor: ActorKey) -> Option<Condition>;
        target(actor: ActorKey) -> Option<ActorKey>;
        health(actor: ActorKey) -> f32;
        running_speed(actor: ActorKey) -> f32;
        aim(actor: ActorKey) -> Aim;
        heading(actor: ActorKey) -> f32;
        gun_out_of_cover(actor: ActorKey) -> Option<Vec3>;
        is_waiting_for_path(actor: ActorKey) -> bool;
        can_attack(actor: ActorKey, target: ActorKey) -> bool;
        are_fighting(actor: ActorKey, other: ActorKey) -> bool;
        damage_per_second(actor: ActorKey, target: ActorKey) -> f32;
        combat_strength(actor: ActorKey, target: ActorKey) -> f32;
        is_noticed_by_player(actor: ActorKey) -> bool;
        is_engaging(actor: ActorKey, target: ActorKey) -> bool;
        nearness(actor: ActorKey, observer: ActorKey) -> f32;
        is_before(actor: ActorKey, position: Vec3) -> bool;
        is_place_loaded(place: &Place) -> bool;
        is_walkable(place: &Place) -> bool;
        ground(place: &Place) -> Option<f32>;
        is_open_ground(actor: ActorKey, position: Vec3) -> bool;
        may_go(actor: ActorKey, place: &Place, radius: f32) -> bool;
        can_reach(actor: ActorKey, place: &Place) -> bool;
        can_move(actor: ActorKey) -> bool;
        is_threatened(actor: ActorKey, position: Vec3, seconds: f32) -> bool;
        doors(place: &Place, radius: f32) -> Vec<ReferenceKey>;
        other_side(door: ReferenceKey) -> Option<ReferenceKey>;
        door_place(door: ReferenceKey) -> Option<Place>;
        can_follow(actor: ActorKey, door: ReferenceKey) -> bool;
        seen_part(seen: SeenKey) -> f32;
    }
    changing_the_world! {
        forget_seen(seen: SeenKey);
        watch_area(seen: Option<SeenKey>, middle: &Place, radius: f32, sight: f32) -> Option<SeenKey>;
        see(seen: SeenKey, lookouts: &[Lookout]);
        copy_seen(seen: SeenKey) -> SeenKey;
        drop_seen(seen: SeenKey);
        watch(pair: Pair, group: GroupId);
        look(member: ActorKey, target: ActorKey) -> Option<Awareness>;
        learn(member: ActorKey, target: ActorKey, report: Report, awareness: &Awareness);
        say(line: Line, speaker: ActorKey, about: Option<ActorKey>, board: &mut Board) -> bool;
        say_if_seen(line: Line, speaker: ActorKey, about: ActorKey, board: &mut Board) -> bool;
        glance(member: ActorKey, at: ActorKey, delay: f32, seconds: f32);
        tell(member: ActorKey, event: &Event);
        begin_search(member: ActorKey);
        end_search(member: ActorKey);
        change_group(member: ActorKey, group: GroupId);
    }
}

impl World {
    fn clock_time(&self, seconds: f32) -> TimeStamp {
        TimeStamp::from_now(seconds, self.clock)
    }
}

fn load_group(game: &mut Game, data: &[u8]) -> (usize, usize) {
    /// Where the end of each list in a hash table points to.
    const END: usize = 0x1_4378_9d2c;
    const SHARED: usize = 0x1_45a7_3640;
    const OWN: usize = 0x8e8;

    let mut lists = [Object::new(0x40), Object::new(0x40)];
    lists[0].set(0x18, END);
    lists[1].set(8 + 0x18, END);
    // SAFETY: a variable of the thread and a pointer in the image: which things the save has already.
    unsafe {
        *game.thread_local::<usize>(OWN) = lists[0].address();
        *game.global::<usize>(SHARED) = lists[1].address();
    }
    let memory = Box::leak(Box::new([0_u128; 0x13])).as_ptr().expose_provenance();
    let mut buffer = Loading::new(data, NEWEST);
    // SAFETY: the constructor and `LoadGame` of `CombatGroup`.
    unsafe {
        play(game, |game| {
            game.function::<unsafe extern "win64" fn(usize, u32)>(0x1_4102_5660)(memory, GROUP.0);
            game.function::<unsafe extern "win64" fn(usize, *mut Loading<'_>)>(0x1_4102_f4a0)(memory, &mut buffer);
        });
    }
    (memory, buffer.position as usize)
}

/// Lets the game do something in this world.
///
/// # Safety
///
/// As for [`Game::with_replaced`], with a [`Fight`] that lives meanwhile.
pub unsafe fn fight<R>(game: &mut Game, action: impl FnOnce(&Game) -> R) -> R {
    let pointer = ptr::from_mut(game);
    // SAFETY: the signatures are those of what each replaces. Both change the image and nothing in the `Game`, and
    // `play` does not look at it again before `action` is over.
    unsafe { play(&mut *pointer, |_| replaced(&mut *pointer, &stand_ins::all(), || action(&*pointer))) }
}

impl Opponents for Judge {
    fn own_facts(&self, fighter: &Fighter) -> OwnFacts {
        let own = facts(|facts| facts.own);
        let can_move = self.can_move(fighter.actor);
        OwnFacts {
            optimal_min_range: own.optimal_min_range,
            offensive_range: own.offensive_range,
            optimal_offensive_range: own.optimal_offensive_range,
            detection_range: own.detection_range,
            uses_melee: self.uses_melee(fighter.actor),
            turning: (!can_move).then_some(TurningLimits {
                heading: own.heading,
                left: own.turns[0],
                right: own.turns[1],
            }),
            is_engaged: own.is_engaged,
            is_clever: own.intelligence >= 2,
        }
    }
    fn may_enter_zone_of(&self, _: ActorKey, target: ActorKey) -> bool {
        facts(|facts| facts.relations[who(target)].may_enter_zone)
    }
    fn is_child(&self, actor: ActorKey) -> bool {
        facts(|facts| facts.relations[who(actor)].is_child)
    }
    fn uses_melee(&self, actor: ActorKey) -> bool {
        facts(|facts| facts.relations[who(actor)].uses_melee)
    }
    fn is_mounted(&self, actor: ActorKey) -> bool {
        facts(|facts| facts.relations[who(actor)].is_mounted)
    }
    fn experience_level(&self, actor: ActorKey) -> u16 {
        facts(|facts| facts.relations[who(actor)].level)
    }
    fn has_clear_view(&self, _: ActorKey, target: ActorKey) -> bool {
        facts(|facts| facts.relations[who(target)].has_clear_view)
    }
    fn noticed(&self, _: ActorKey, target: ActorKey) -> Option<Noticed> {
        let [at, unobstructed_at] = facts(|facts| facts.relations[who(target)].noticed)?;
        Some(Noticed { at: self.clock_time(-at), unobstructed_at: self.clock_time(-unobstructed_at) })
    }
    fn attack_range(&self, actor: ActorKey, _: ActorKey) -> f32 {
        facts(|facts| facts.relations[who(actor)].attack_range)
    }
    fn extents(&self, _: ActorKey, target: ActorKey) -> f32 {
        facts(|facts| facts.relations[who(target)].extents)
    }
    fn can_follow_to(&self, _: ActorKey, target: ActorKey) -> bool {
        facts(|facts| facts.relations[who(target)].can_follow)
    }
}
