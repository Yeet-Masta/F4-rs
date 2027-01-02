//! A small world in which both sides show their shots: all that they ask has an answer here, and what they order is
//! written down. The world only changes between frames.

use f4_ai::{combat::attacks::AttackState, perks::Place, values::Action as Act};
use f4_core::random::Random;
use f4_forms::{
    Any, Link,
    camera::{CameraPath, CameraShot},
    equipment::{Weapon, WeaponKind},
};
use f4_gameplay::{
    projectile::ProjectileKey,
    vats::{
        command::{Aim, Bullets, Command, Hit},
        news::Mark,
        stage::{Action, Armed, Body, Flying, Handling, Menu, Order, Picture, Spot, Stage},
        time::WorldTime,
        warp::{Answer, Near, Search, Wanted},
    },
};
use f4_world::ReferenceKey;
use glam::Vec3;
use slotmap::{Key, KeyData};

use super::{owned::owned, perks::Perks};

/// Who is there: the player, the Mysterious Stranger, and targets, of which the last one is a thing.
pub const PLAYER: usize = 0;
pub const STRANGER: usize = 1;
pub const PEOPLE: usize = 5;
pub const THING: usize = PEOPLE - 1;
/// How many things can fly at once.
pub const SHOTS: usize = 6;
/// The limbs at which commands aim here.
pub const LIMBS: [u8; 3] = [0, 1, 6];

pub fn key(who: usize) -> ReferenceKey {
    KeyData::from_ffi(1 << 32 | (who as u64 + 1)).into()
}

pub fn person(key: ReferenceKey) -> usize {
    (key.data().as_ffi() as u32 - 1) as usize
}

pub fn shot_key(shot: usize) -> ProjectileKey {
    KeyData::from_ffi(1 << 32 | (shot as u64 + 1)).into()
}

pub fn shot(key: ProjectileKey) -> usize {
    (key.data().as_ffi() as u32 - 1) as usize
}

/// What one side does or asks, in its order.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Order(Order),
    Animate(usize, Option<usize>, Action, bool),
    ChoosePath(usize, Option<usize>),
    Foresee,
    BeginShot(u32, Option<usize>, Option<usize>, f32),
    /// To get from somebody to somebody, that near, or at least and at most so near.
    /// Looks whom the player aims at so far away, also if they are not quite in front.
    AimWithin(f32, bool),
    /// Lets something fly to see whether it hits somebody.
    TestFlight(usize),
    EndTest,
    LookForWay(usize, Option<usize>, [f32; 2]),
}

/// Somebody or something.
#[derive(Clone, Debug, Default)]
pub struct Person {
    pub body: Body,
    pub is_gone: bool,
    pub weapon: Option<Handling>,
    pub swing: u8,
    pub first_swing: u8,
    pub is_attacking: bool,
    /// How far they have drawn their weapon, and what they do with it, as the game counts.
    pub draw: u8,
    pub gun: u8,
    pub attack: Option<Action>,
    pub reach: f32,
    pub is_paired: bool,
    pub leader: Option<usize>,
    pub has_weapon_node: bool,
    pub has_torso: bool,
    pub blow_in: Option<f32>,
    pub kill_in: Option<f32>,
    pub bolt_age: Option<f32>,
    pub sneaks: bool,
    pub notice: i32,
}

/// Something that flies.
#[derive(Clone, Debug, Default)]
pub struct Projectile {
    pub flying: Flying,
}

/// How a way is found.
#[derive(Clone, Copy, Debug)]
pub enum Way {
    Pending,
    None,
    Found { length: f32, before_end: Option<Vec3>, goal: Option<Vec3> },
}

/// All that both sides can know.
#[derive(Clone, Debug)]
pub struct World {
    pub people: Vec<Person>,
    pub shots: Vec<Projectile>,
    pub bullets: Bullets,
    pub reload_cost: f32,
    pub perks: Perks,
    pub spell: Option<Link<Any>>,
    pub path: Option<Link<CameraPath>>,
    pub hit: Hit,
    /// Which actions have animations, as bits.
    pub animations: u32,
    pub eye: Vec3,
    pub stranger_chance: Option<f32>,
    pub time: WorldTime,
    pub may_go_on: bool,
    pub is_menu_open: bool,
    /// Of every 8 shots, how many have their model, by their number.
    pub loads_shots: u32,
    pub finds_ways: bool,
    pub way: Way,
    pub straight_way: Option<Vec3>,
    pub ground: Option<f32>,
}

impl World {
    /// Whether an animation begins. `tries` counts, so that what was tried may still fail.
    pub fn animates(&self, action: Action, tries: bool) -> bool {
        self.animations >> (action as u32 * 2 + u32::from(tries)) & 1 != 0
    }

    pub fn has_model(&self, shot: Link<CameraShot>) -> bool {
        // The game never comes to an end if no shot of a circle has a model.
        shot.id.0 % 8 < self.loads_shots || owned().in_circles.contains(&shot.id)
    }

    /// Where something is that the camera or somebody can look at.
    pub fn place(&self, spot: Spot) -> Vec3 {
        let at = |key, offset: f32| self.people[person(key)].body.position + Vec3::new(offset, 0.0, 60.0 + offset);
        match spot {
            Spot::Attacker(who) => at(who, 1.0),
            Spot::Weapon(who) => at(who, 20.0),
            Spot::Projectile(projectile) => self.shots[shot(projectile)].flying.position,
            Spot::Aim(Aim { at: who, part }) => at(who, 2.0 + part.map_or(0.0, |part| 1.0 + f32::from(part))),
            Spot::Torso(who) => at(who, 10.0),
            Spot::Target(who) => at(who, 0.0),
        }
    }

    pub fn exists(&self, spot: Spot) -> bool {
        match spot {
            Spot::Attacker(_) | Spot::Aim(_) => true,
            Spot::Weapon(who) => self.people[person(who)].has_weapon_node,
            Spot::Projectile(projectile) => self.shots[shot(projectile)].flying.has_model,
            Spot::Torso(who) => self.people[person(who)].has_torso,
            Spot::Target(who) => self.people[person(who)].body.has_model,
        }
    }

    /// Lets a frame pass: most things stay as they are for some frames.
    #[expect(clippy::too_many_lines, reason = "one line for each thing that can change")]
    pub fn change(&mut self, random: &mut Random, paths: &[Link<CameraPath>]) {
        fn part(random: &mut Random, least: f32, most: f32) -> f32 {
            least + random.unit() * (most - least)
        }
        fn one_in(random: &mut Random, count: u32) -> bool {
            random.below(count) == 0
        }
        fn vector(random: &mut Random, size: f32) -> Vec3 {
            Vec3::new(part(random, -size, size), part(random, -size, size), part(random, -size, size) * 0.2)
        }
        fn maybe<T>(random: &mut Random, value: T) -> Option<T> {
            (random.below(3) != 0).then_some(value)
        }

        for (who, person) in self.people.iter_mut().enumerate() {
            let body = &mut person.body;
            if body.position == Vec3::ZERO || one_in(random, 40) {
                body.position = vector(random, 1500.0);
            }
            body.position += vector(random, 10.0);
            if who >= 2 {
                body.is_actor = who != THING;
                if one_in(random, 200) {
                    body.is_dead = body.is_actor && !body.is_dead;
                }
                if one_in(random, 150) {
                    person.is_gone = !person.is_gone;
                }
            } else {
                body.is_actor = true;
            }
            body.floats = who == 2;
            body.has_model = !one_in(random, 50);
            body.half_length = part(random, 10.0, 60.0);
            if one_in(random, 10) {
                body.health = part(random, 0.0, 200.0);
                body.health_part = random.unit();
                body.alpha = if one_in(random, 2) { 1.0 } else { random.unit() };
                person.reach = part(random, 50.0, 300.0);
                person.has_weapon_node = !one_in(random, 5);
                person.has_torso = !one_in(random, 5);
                person.leader = maybe(random, 0).map(|_: usize| random.below(PEOPLE as u32) as usize);
                person.sneaks = one_in(random, 2);
                person.notice = random.below(3) as i32 - 1;
                person.draw = random.below(6) as u8;
                person.blow_in = maybe(random, 0.0).map(|_| part(random, 0.0, 2.0));
                person.kill_in = maybe(random, 0.0).map(|_| part(random, 0.0, 2.0));
                person.bolt_age = maybe(random, 0.0).map(|_| part(random, 0.0, 2.0));
                const ATTACKS: [Action; 4] = [Action::Attack, Action::FireCharged, Action::HoldCharge, Action::Fire];
                person.attack = maybe(random, 0).map(|_| ATTACKS[random.below(4) as usize]);
            }
            if one_in(random, 4) {
                person.swing = random.below(7) as u8;
                person.first_swing = if one_in(random, 2) { 4 } else { random.below(7) as u8 };
                person.is_attacking = one_in(random, 2);
                person.gun = [0, 2, 4, 6, 8][random.below(5) as usize];
            }
            if one_in(random, 20) {
                person.is_paired = one_in(random, 3);
            }
            if one_in(random, 60) {
                const KINDS: [WeaponKind; 5] = [
                    WeaponKind::HandToHand,
                    WeaponKind::OneHandSword,
                    WeaponKind::TwoHandAxe,
                    WeaponKind::Gun,
                    WeaponKind::Grenade,
                ];
                const FLAGS: [u32; 5] =
                    [Weapon::IS_AUTOMATIC, Weapon::HAS_SCOPE, Weapon::HAS_BOLT, Weapon::HOLD_FOR_POWER, 1 << 9];
                let flags = FLAGS.iter().filter(|_| one_in(random, 2)).fold(0, |all, flag| all | flag);
                person.weapon = maybe(random, 0).map(|_| Handling {
                    flags,
                    kind: Some(KINDS[random.below(5) as usize]),
                    shot_seconds: part(random, 0.0, 1.0),
                    shots_per_second: if one_in(random, 8) { 0.0 } else { part(random, 0.5, 10.0) },
                    bolt_seconds: part(random, 0.0, 3.0),
                });
            }
        }
        for projectile in &mut self.shots {
            let flying = &mut projectile.flying;
            if flying.speed == 0.0 || one_in(random, 30) {
                *flying = Flying {
                    position: vector(random, 1500.0),
                    speed: if one_in(random, 10) { -1.0 } else { part(random, 10.0, 5000.0) },
                    is_near: one_in(random, 6),
                    has_ended: one_in(random, 6),
                    is_line: one_in(random, 8),
                    hides_trail: one_in(random, 2),
                    has_model: !one_in(random, 3),
                };
            }
            let target = self.people[2].body.position;
            flying.position = flying.position.lerp(target, random.unit() * 0.5);
        }
        if one_in(random, 12) {
            self.bullets = Bullets {
                loaded: if one_in(random, 3) { 0 } else { random.below(8) },
                total: match random.below(4) {
                    0 => None,
                    1 => Some(u32::MAX),
                    _ => Some(random.below(20)),
                },
            };
            self.reload_cost = part(random, 1.0, 30.0);
            self.spell = maybe(random, 0).map(|_| Link::new(f4_forms::FormId(0x123 + random.below(4))));
            self.perks = Perks { factor: 1.0, bonus: if one_in(random, 2) { 0.0 } else { random.unit() } };
            self.is_menu_open = one_in(random, 2);
            self.loads_shots = 4 + random.below(5);
            self.finds_ways = !one_in(random, 4);
            self.time = WorldTime { factor: part(random, 0.01, 1.0), next: part(random, 0.01, 1.0) };
            self.animations = random.number() | random.number();
            self.stranger_chance = maybe(random, 0.0).map(|_| random.unit());
            self.ground = maybe(random, 0.0).map(|_| part(random, -50.0, 50.0));
        }
        self.path = (!one_in(random, 12)).then(|| paths[random.below(paths.len() as u32) as usize]);
        self.hit = Hit::from_bits_truncate(random.below(8) << 3);
        self.eye =
            if one_in(random, 4) { self.people[2].body.position + Vec3::Z * 62.0 } else { vector(random, 900.0) };
        self.may_go_on = !one_in(random, 200);
        self.straight_way = maybe(random, 0).map(|_| vector(random, 800.0));
        self.way = match random.below(4) {
            0 => Way::Pending,
            1 => Way::None,
            _ => Way::Found {
                length: part(random, 0.0, 500.0),
                before_end: maybe(random, 0).map(|_| vector(random, 800.0)),
                goal: maybe(random, 0).map(|_| vector(random, 800.0)),
            },
        };
    }

    pub fn new(random: &mut Random, paths: &[Link<CameraPath>]) -> Self {
        let mut this = Self {
            people: vec![Person::default(); PEOPLE],
            shots: vec![Projectile::default(); SHOTS],
            bullets: Bullets { loaded: 5, total: Some(20) },
            reload_cost: 10.0,
            perks: Perks { factor: 1.0, bonus: 0.0 },
            spell: None,
            path: None,
            hit: Hit::empty(),
            animations: u32::MAX,
            eye: Vec3::ZERO,
            stranger_chance: None,
            time: WorldTime { factor: 1.0, next: 1.0 },
            may_go_on: true,
            is_menu_open: false,
            loads_shots: 8,
            finds_ways: true,
            way: Way::None,
            straight_way: None,
            ground: None,
        };
        for _ in 0..60 {
            this.change(random, paths);
        }
        this
    }
}

/// Our side of the world.
pub struct Ours<'w> {
    pub world: &'w World,
    pub said: Vec<Said>,
    pub random: Random,
    pub looked_at: Option<Spot>,
    /// Whether somebody looks for a way.
    pub searches: bool,
    /// Who was last in the middle of a changed picture.
    pub center: Option<usize>,
    pub marks: Vec<(usize, Mark)>,
}

impl<'w> Ours<'w> {
    pub fn new(world: &'w World, random: Random, looked_at: Option<Spot>, searches: bool) -> Self {
        Self { world, said: Vec::new(), random, looked_at, searches, center: None, marks: Vec::new() }
    }

    fn person(&self, key: ReferenceKey) -> &'w Person {
        &self.world.people[person(key)]
    }
}

/// An attack state by its number.
pub fn swing(number: u8) -> AttackState {
    const STATES: [AttackState; 7] = [
        AttackState::None,
        AttackState::Draw,
        AttackState::Swing,
        AttackState::Hit,
        AttackState::NextAttack,
        AttackState::FollowThrough,
        AttackState::Bash,
    ];
    STATES[usize::from(number)]
}

impl Stage for Ours<'_> {
    fn order(&mut self, order: Order) {
        match order {
            Order::LookAt(spot) => self.looked_at = spot,
            Order::EndShot => self.looked_at = None,
            // These two change what the other side just has in its memory.
            Order::Picture(Picture::Center(who)) => return self.center = Some(person(who)),
            Order::Mark(projectile, mark) => return self.marks.push((shot(projectile), mark)),
            _ => {}
        }
        self.said.push(Said::Order(order));
        assert!(self.said.len() < 1000, "there is no end: {:?}", &self.said[950..]);
    }
    fn player(&self) -> ReferenceKey {
        key(PLAYER)
    }
    fn body(&self, key: ReferenceKey) -> Option<Body> {
        let person = self.person(key);
        (!person.is_gone).then_some(person.body)
    }
    fn projectile(&self, key: ProjectileKey) -> Option<Flying> {
        Some(self.world.shots[shot(key)].flying)
    }
    fn weapon(&self, who: ReferenceKey) -> Armed {
        let person = self.person(who);
        Armed {
            weapon: person.weapon,
            swing: swing(person.swing),
            first_swing: swing(person.first_swing),
            is_attacking: person.is_attacking,
            is_reloading: person.gun == 4,
            is_drawn: person.draw >= 3,
            is_sighted: [6, 8].contains(&person.gun),
            attack: person.attack,
            reach: person.reach,
        }
    }
    fn bullets(&self, _: ReferenceKey) -> Bullets {
        self.world.bullets
    }
    fn reload_cost(&self) -> f32 {
        self.world.reload_cost
    }
    fn perks(&mut self, place: Place, value: f32, _: Option<ReferenceKey>) -> f32 {
        self.world.perks.change(place, value)
    }
    fn spell_of_blow(&mut self, _: ReferenceKey, _: Option<ReferenceKey>) -> Option<Link<Any>> {
        self.world.spell
    }
    fn random(&mut self) -> f32 {
        self.random.unit()
    }
    fn choose_path(&mut self, attacker: ReferenceKey, target: Option<ReferenceKey>) -> Option<Link<CameraPath>> {
        self.said.push(Said::ChoosePath(person(attacker), target.map(person)));
        self.world.path
    }
    fn foresee(&mut self, _: &Command) -> Hit {
        self.said.push(Said::Foresee);
        self.world.hit
    }
    fn animate(&mut self, who: ReferenceKey, target: Option<ReferenceKey>, action: Action, tries: bool) -> bool {
        self.said.push(Said::Animate(person(who), target.map(person), action, tries));
        self.world.animates(action, tries)
    }
    fn time_until_blow(&self, attacker: ReferenceKey, paired_with: Option<ReferenceKey>) -> Option<f32> {
        match paired_with {
            Some(target) => self.person(target).kill_in,
            None => self.person(attacker).blow_in,
        }
    }
    fn bolt_animation_time(&self, who: ReferenceKey) -> Option<f32> {
        self.person(who).bolt_age
    }
    fn leader(&self, who: ReferenceKey) -> Option<ReferenceKey> {
        self.person(who).leader.map(key)
    }
    fn is_paired(&self, who: ReferenceKey) -> bool {
        self.person(who).is_paired
    }
    fn is_unnoticed(&mut self, who: ReferenceKey, by: ReferenceKey) -> bool {
        self.person(who).sneaks && self.person(by).notice <= 0
    }
    fn eye(&self) -> Vec3 {
        self.world.eye
    }
    fn spot(&self, spot: Spot) -> Option<Vec3> {
        self.world.exists(spot).then(|| self.world.place(spot))
    }
    fn looked_at(&self) -> Option<Vec3> {
        self.looked_at.map(|spot| self.world.place(spot))
    }
    fn stranger_chance(&self) -> Option<f32> {
        self.world.stranger_chance
    }
    fn time(&self) -> WorldTime {
        self.world.time
    }
    fn may_go_on(&self) -> bool {
        self.world.may_go_on
    }
    fn is_open(&self, _: Menu) -> bool {
        self.world.is_menu_open
    }
    fn begin_shot(
        &mut self,
        shot: Link<CameraShot>,
        attacker: Option<ReferenceKey>,
        target: Option<ReferenceKey>,
        seconds: f32,
    ) -> bool {
        self.said.push(Said::BeginShot(shot.id.0, attacker.map(person), target.map(person), seconds));
        self.world.has_model(shot)
    }
    fn look_for_way(&mut self, way: Wanted, goal: Vec3) -> Search {
        let near = match way.near {
            Near::Reach(reach) => [reach, goal.z],
            Near::Between { least, most } => [least, most],
        };
        self.said.push(Said::LookForWay(person(way.who), Some(person(way.target)), near));
        self.searches |= self.world.finds_ways;
        if self.world.finds_ways { Search::Begun } else { Search::Failed }
    }
    fn found_way(&mut self) -> Answer {
        if !self.searches {
            return Answer::None;
        }
        self.searches = matches!(self.world.way, Way::Pending);
        match self.world.way {
            Way::Pending => Answer::Pending,
            Way::None => Answer::None,
            Way::Found { length, before_end, goal } => Answer::Way { length, before_end, goal },
        }
    }
    fn straight_way(&self, _: ReferenceKey, _: ReferenceKey, _: Option<f32>) -> Option<Vec3> {
        self.world.straight_way
    }
    fn ground_near(&self, _: ReferenceKey, _: [f32; 2]) -> Option<f32> {
        self.world.ground
    }
}

/// The number of an action in the original.
pub fn action_number(deed: f4_gameplay::vats::command::Deed) -> u32 {
    use f4_gameplay::vats::command::Deed;
    match deed {
        Deed::Act(Act::Unarmed) => 0,
        Deed::Act(Act::OneHanded) => 1,
        Deed::Act(Act::TwoHanded) => 2,
        Deed::Act(Act::Spell) => 3,
        Deed::Act(Act::Shot) => 4,
        Deed::Act(Act::Reload) => 5,
        Deed::Act(Act::SwitchWeapon) => 6,
        Deed::Act(Act::DrawWeapon) => 7,
        Deed::Act(Act::Heal) => 8,
        Deed::Die => 9,
        Deed::Sight => 11,
        Deed::Nothing => 12,
    }
}
