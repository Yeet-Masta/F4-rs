//! A made-up fight. Both sides have one that is the same, ask it everything that is not about attacks themselves, and
//! tell it what they do.
//!
//! What it answers follows from a seed, the frame and what is asked about. So it does not matter in which order something
//! is asked, but what is done stands in a list, in order.

use f4_ai::combat::{
    aim::Shot as Flight,
    attacks::{AttackState, ClipHit, EquipIndex, GunState, Rules, StrikeClip},
    controller::Stance,
    events::PathState,
    formulas::{
        Injuries, Range, Temper,
        guns::{Aim as Precision, Gun, Shooter},
        melee::{Attacker, BashTarget, Guard, MeleeTarget, Striker},
    },
    state::{Report, TargetSight},
    weapons::{
        Category, Gun as Use_, Hand, Item, Kind, Object, Ranges, Shot, Use,
        magic::{Caster, Magic, Vessel},
        slots::{Place, Slots},
    },
};
use f4_core::{formulas::explosions::Falloff, name::Name, random::Random};
use f4_forms::{
    Any, FormId, Link,
    combat::{CombatStyle, EquipSlot},
    equipment::{Ammo, Weapon, WeaponKind, WeaponStats},
    person::Attack,
};
use f4_world::time::{Clock, TimeStamp};
use glam::{Mat3, Vec3};

/// Who is there, as numbers: the fighter, and four others, one of whom is the target.
pub const FIGHTER: usize = 1;
pub const OTHERS: [usize; 4] = [PLAYER, 3, 4, 5];
pub const PLAYER: usize = 2;

/// How many places somebody has in their hands at most.
pub const PLACES: usize = 2;
/// The numbers of forms.
pub const FIRST_ITEM: u32 = 0x800;
pub const FIRST_SLOT: u32 = 0x700;
pub const FIRST_AMMO: u32 = 0x900;
/// The weapon that stands for bare hands.
pub const FISTS: u32 = FIRST_ITEM;

/// Somebody asks for covering fire.
#[derive(Clone, Copy, Debug)]
pub struct CoverEvent {
    /// The fighter was chosen and shall begin.
    pub begins: bool,
    /// The fighter wants to be covered.
    pub is_own: bool,
    pub is_only_question: bool,
}

/// Something that somebody can use.
#[derive(Clone, Debug)]
pub struct MadeItem {
    /// As both sides know it.
    pub item: Item,
    /// The numbers of the weapon, if it is one.
    pub stats: Option<WeaponStats>,
    /// Seconds for a shot.
    pub shot_seconds: f32,
    /// What it shoots.
    pub flight: Option<Flight>,
    /// The radii of the explosion of that.
    pub explosion: Option<Falloff>,
    pub range: Range,
}

/// What somebody is that the fight is about, and what was done so far.
#[derive(Clone)]
pub struct Scene {
    seed: u64,
    pub frame: u64,
    pub seconds: f32,
    pub random: Random,
    pub rules: Rules,
    pub items: Vec<MadeItem>,
    pub attacks: Vec<(Name, Attack)>,
    pub temper: Temper,
    /// Whether something in the third slot needs both of those that it is made of.
    pub needs_both: bool,
    pub style: CombatStyle,
    /// Whom the fighter fights now, and whom in the last frame.
    pub target: usize,
    pub last_target: usize,
    /// The attack that the fighter has begun last, by its place among all.
    pub attack: Option<usize>,
    /// When the group threw a grenade last, and when an attack moved the fighter.
    pub group_threw_at: f32,
    pub moved_at: f32,
    /// What was done, in order.
    pub log: Vec<String>,
    /// Numbers that were asked about, in order. They may differ a little.
    pub asked: Vec<(&'static str, Vec<f32>)>,
}

/// Mixes a number, as `SplitMix64` does.
fn mix(mut number: u64) -> u64 {
    number = number.wrapping_add(0x9e37_79b9_7f4a_7c15);
    number = (number ^ (number >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    number = (number ^ (number >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    number ^ (number >> 31)
}

fn pick<T: Copy>(random: &mut Random, all: &[T]) -> T {
    all[random.below(all.len() as u32) as usize]
}

/// What an item is for.
#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Gun,
    Bow,
    Grenade,
    Thrown,
    Melee,
    Shield,
    GunAsClub,
    Spell,
}

/// What a fight is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fight {
    /// Shooting and throwing.
    Far,
    /// Blows.
    Near,
    /// Blocking, and striking with what one blocks with.
    Guarded,
}

impl Fight {
    pub const ALL: [Self; 3] = [Self::Far, Self::Near, Self::Guarded];

    fn sorts(self) -> &'static [Sort] {
        match self {
            Self::Far => &[Sort::Gun, Sort::Gun, Sort::Gun, Sort::Bow, Sort::Grenade, Sort::Thrown, Sort::Spell],
            Self::Near => &[Sort::Melee, Sort::Melee, Sort::Melee, Sort::Shield, Sort::GunAsClub],
            Self::Guarded => &[Sort::Shield, Sort::Shield, Sort::Shield, Sort::Melee],
        }
    }
}

impl MadeItem {
    fn new(sort: Sort, number: u32, place: usize, random: &mut Random) -> Self {
        let object = Object {
            form: Link::new(FormId(FIRST_ITEM + number)),
            parts: (random.below(2) == 0).then_some(u64::from(number) + 1),
        };
        let range = Range { min: pick(random, &[0.0, 600.0]), max: random.between(300.0, 3000.0) };
        let ammo = (sort == Sort::Bow || random.below(3) != 0)
            .then(|| Link::<Ammo>::new(FormId(FIRST_AMMO + number)))
            .filter(|_| random.below(12) != 0);
        let far = |shot| Use::Far(Use_ { shot, ammo, range, optimal: range.max * 0.5 });
        let (usage, role, kind) = match sort {
            Sort::Gun => (far(Shot::Fired), Kind::Ranged, WeaponKind::Gun),
            Sort::Bow => (far(Shot::Fired), Kind::Ranged, WeaponKind::Bow),
            Sort::Grenade => (far(Shot::Grenade), Kind::Ranged, WeaponKind::Grenade),
            Sort::Thrown => (far(Shot::Thrown), Kind::Ranged, WeaponKind::Grenade),
            Sort::Melee => {
                let kinds = [WeaponKind::HandToHand, WeaponKind::OneHandSword, WeaponKind::TwoHandAxe];
                (Use::Near(Hand::Weapon, range.max), Kind::Melee, pick(random, &kinds))
            }
            Sort::Shield if random.below(2) == 0 => {
                (Use::Near(Hand::WeaponBlock, range.max), Kind::Block, WeaponKind::Mace)
            }
            Sort::Shield => (Use::Near(Hand::Shield, range.max), Kind::Block, WeaponKind::Mace),
            Sort::GunAsClub => (far(Shot::Fired), Kind::Melee, WeaponKind::Gun),
            Sort::Spell => (
                Use::Magic(Magic {
                    vessel: Vessel::Spell,
                    caster: Caster::ALL[0],
                    effect: None,
                    duration: 0.0,
                    magnitude: 0.0,
                    cost: 0.0,
                    range,
                }),
                Kind::Spell,
                WeaponKind::HandToHand,
            ),
        };
        let is_weapon = !matches!(usage, Use::Near(Hand::Shield, _) | Use::Magic(_));
        let flags = [Weapon::IS_AUTOMATIC, Weapon::HOLD_FOR_POWER, 1 << 9, 1 << 3];
        let flags = flags.into_iter().filter(|_| random.below(2) == 0).fold(0, |all, flag| all | flag);
        let stats = WeaponStats {
            ammo,
            speed: pick(random, &[0.5, 1.0, 1.25]),
            kind: Some(kind),
            flags,
            capacity: pick(random, &[1, 5, 30]),
            full_power_seconds: random.between(0.1, 2.0),
            ..WeaponStats::default()
        };
        // Without a projectile, something that is thrown is no grenade for the game.
        let has_flight = is_weapon && (random.below(8) != 0 || sort == Sort::Grenade);
        let explosion = (random.below(4) != 0)
            .then(|| Falloff { inner_radius: random.between(50.0, 300.0), outer_radius: random.between(300.0, 900.0) });
        let node = matches!(sort, Sort::Gun | Sort::Bow) && random.below(3) != 0;
        let flight = has_flight.then(|| Flight {
            projectile: Some(Link::new(FormId(0xa00 + number))),
            speed: random.between(500.0, 9000.0),
            blast_radius: 0.0,
            range: range.max,
            node: node.then(|| Name::new("ProjectileNode")),
        });
        Self {
            item: Item {
                object: Some(object),
                score: 1.0,
                place: Place { slot: Some(slot(place)), used: Slots::at(place), required: Slots::at(place) },
                usage,
                category: Category::Offensive,
                roles: [Some(role), None],
            },
            stats: is_weapon.then_some(stats),
            shot_seconds: random.between(0.1, 1.0),
            flight,
            explosion,
            range,
        }
    }

    /// How near and how far a target can be for it, as the item says it.
    pub fn item_range(&self) -> Range {
        match self.item.usage {
            Use::Near(_, reach) => Range { min: 0.0, max: reach },
            Use::Far(_) | Use::Magic(_) => self.range,
        }
    }

    /// Whether it explodes after a while, as grenades do.
    pub fn explodes(&self) -> bool {
        matches!(self.item.usage, Use::Far(Use_ { shot: Shot::Grenade, .. }))
    }
}

/// How many slots there are. The third one is made of the two that follow.
pub const SLOTS: usize = 5;
/// The number of the value for the limb that the first slot needs.
pub const FIRST_LIMB: u32 = 0x710;

pub fn slot(place: usize) -> Link<EquipSlot> {
    Link::new(FormId(FIRST_SLOT + place as u32))
}

fn attacks(fight: Fight, random: &mut Random) -> Vec<(Name, Attack)> {
    (0..1 + random.below(6))
        .map(|number| {
            let bashes = u32::from(fight == Fight::Guarded && random.below(2) == 0);
            let attack = Attack {
                chance: pick(random, &[0.0, 0.3, 1.0, 1.0, 2.0]),
                // What the bits mean is in `strikes`.
                flags: (0..6).filter(|_| random.below(4) == 0).fold(bashes << 1, |flags, bit| flags | 1 << bit),
                attack_angle: pick(random, &[0.0, 0.0, 90.0, -90.0]),
                strike_angle: pick(random, &[0.0, 35.0]),
                recovery_seconds: random.between(0.0, 1.5),
                weapon_slot: (random.below(4) == 0).then(|| slot(random.below(3) as usize)),
                required_slot: (random.below(3) == 0).then(|| slot(2 + random.below(3) as usize)),
                ..Attack::default()
            };
            (Name::new(&format!("meleeStart{number}")), attack)
        })
        .collect()
}

impl Scene {
    pub fn new(seed: u32, rules: Rules, fight: Fight) -> Self {
        let mut random = Random::new(seed);
        let random = &mut random;
        // The first one of each place is its usual one.
        let items = (0..PLACES as u32 * 3)
            .map(|number| MadeItem::new(pick(random, fight.sorts()), number, number as usize % PLACES, random))
            .collect();
        let (target, needs_both) = (pick(random, &OTHERS), random.below(2) == 0);
        let mut part = || random.between(0.0, 1.0);
        let temper = Temper { offensive: part(), defensive: part(), restraint: part() };
        // Only people with this flag attack anybody who is near.
        let style = CombatStyle { flags: random.below(2) << 4, ..CombatStyle::default() };
        Self {
            seed: u64::from(seed),
            frame: 0,
            seconds: 0.0,
            attacks: attacks(fight, random),
            random: Random::new(random.number()),
            rules,
            items,
            temper,
            needs_both,
            style,
            target,
            last_target: target,
            attack: None,
            group_threw_at: f32::MIN,
            moved_at: f32::MIN,
            log: Vec::new(),
            asked: Vec::new(),
        }
    }

    pub fn clock(&self) -> Clock {
        let mut clock = Clock::default();
        clock.advance(self.seconds);
        clock
    }

    fn hash(&self, what: &str, about: &[u64], frame: u64) -> u64 {
        let name = what.bytes().fold(self.seed, |hash, byte| mix(hash ^ u64::from(byte)));
        about.iter().fold(mix(name ^ frame), |hash, part| mix(hash ^ part))
    }

    /// Yes in so many percent of all cases.
    pub fn yes(&self, percent: u64, what: &str, about: &[u64]) -> bool {
        self.hash(what, about, self.frame) % 100 < percent
    }

    /// The same for something that stays so for a while.
    pub fn yes_for_long(&self, percent: u64, what: &str, about: &[u64]) -> bool {
        self.hash(what, about, self.frame / 10) % 100 < percent
    }

    pub fn number(&self, [min, max]: [f32; 2], what: &str, about: &[u64]) -> f32 {
        let part = (self.hash(what, about, self.frame) % 4097) as f32 / 4096.0;
        min + (max - min) * part
    }

    fn one_of<T: Copy>(&self, all: &[T], what: &str, about: &[u64]) -> T {
        all[(self.hash(what, about, self.frame) % all.len() as u64) as usize]
    }

    pub fn vector(&self, size: f32, what: &str, about: &[u64]) -> Vec3 {
        let part = |axis| self.number([-size, size], what, &[&[axis], about].concat());
        Vec3::new(part(1), part(2), part(3) * 0.125)
    }

    pub fn did(&mut self, what: impl Into<String>) {
        self.log.push(what.into());
    }

    pub fn ask(&mut self, what: &'static str, about: impl IntoIterator<Item = f32>) {
        self.asked.push((what, about.into_iter().collect()));
    }

    // Who is there, and the fight.

    pub fn targets(&self) -> Vec<usize> {
        let count = 1 + self.hash("targets", &[], self.frame / 8) as usize % OTHERS.len();
        OTHERS[..count].to_vec()
    }

    pub fn sight(&self) -> TargetSight {
        let clock = self.clock();
        let yes = |percent, what| self.yes(percent, what, &[]);
        let ago = |what: &str| match self.hash(what, &[7], self.frame) % 8 {
            0 => TimeStamp::NEVER,
            _ => TimeStamp::from_now(-self.number([0.0, 9.0], what, &[]), clock),
        };
        TargetSight {
            report: Report {
                is_detected: yes(90, "detected"),
                is_lost: yes(30, "lost"),
                is_known: yes(92, "known"),
                is_suspected: false,
                is_investigated: false,
                is_confirmed: yes(85, "confirmed"),
                detected_at: TimeStamp::NEVER,
            },
            is_in_sight: yes(60, "in sight"),
            is_unobstructed: yes(70, "unobstructed"),
            is_obstructed: yes(50, "obstructed"),
            visible_part: None,
            seen_place: self.place_of(self.target) + Vec3::X * self.number([0.0, 300.0], "moved", &[]),
            visible_place: Vec3::ZERO,
            seen_at: ago("seen"),
            obstructed_at: ago("obstructed at"),
            visibility: 1.0,
        }
    }

    pub fn attacked_at(&self) -> TimeStamp {
        TimeStamp::from_now(-self.number([0.0, 2.0], "attacked", &[]), self.clock())
    }

    /// How near the fighter cannot come to the target. 0 if they can.
    pub fn unreachable_distance(&self) -> f32 {
        if self.yes(20, "unreachable", &[]) { 100.0 } else { 0.0 }
    }

    pub fn ranges(&self) -> Ranges {
        let nearest = self.number([0.0, 2500.0], "nearest", &[]);
        Ranges {
            extent: self.number([20.0, 90.0], "extent", &[]),
            target: Range { min: nearest, max: nearest + 100.0 },
            farthest: self.number([100.0, 2500.0], "farthest", &[]),
            ..Ranges::default()
        }
    }

    pub fn attacker(&self) -> Attacker {
        Attacker {
            is_blocking: self.yes(20, "attacker blocks", &[]),
            injuries: self.injuries(),
            since_helpless: self.yes(80, "was helpless", &[]).then(|| self.number([0.0, 3.0], "since helpless", &[])),
            since_attack: self.yes(80, "has attacked", &[]).then(|| self.number([0.0, 9.0], "since attack", &[])),
        }
    }

    fn injuries(&self) -> Injuries {
        self.one_of(&[Injuries::None, Injuries::None, Injuries::One, Injuries::Several], "injuries", &[])
    }

    pub fn melee_target(&self) -> MeleeTarget {
        let all = [MeleeTarget::Helpless, MeleeTarget::Swinging, MeleeTarget::UsingMagic, MeleeTarget::Ready];
        self.one_of(&all, "melee target", &[])
    }

    pub fn bash_target(&self) -> BashTarget {
        let all = [
            BashTarget::Recoiling,
            BashTarget::PowerAttacking,
            BashTarget::Attacking,
            BashTarget::Blocking,
            BashTarget::Ready,
        ];
        self.one_of(&all, "bash target", &[])
    }

    pub fn guard(&self, whose: usize) -> Guard {
        self.one_of(&[Guard::Helpless, Guard::Blocking, Guard::Open, Guard::Open], "guard", &[whose as u64])
    }

    pub fn striker(&self) -> Striker {
        Striker { reach: self.number([50.0, 300.0], "reach", &[]), uses_magic: self.yes(20, "magic", &[]) }
    }

    // What they have.

    pub fn place_count(&self) -> u32 {
        1 + (self.hash("places", &[], 0) % PLACES as u64) as u32
    }

    /// Which item belongs into a place, by its number. That changes only now and then.
    pub fn item_for(&self, place: usize) -> Option<usize> {
        let choice = self.hash("item", &[place as u64], self.frame / 24) % 7;
        (choice < 6).then(|| place + PLACES * (choice as usize % 3))
    }

    pub fn can_equip(&self, item: Option<usize>, place: usize) -> bool {
        self.yes(90, "can equip", &[item.map_or(99, |item| item as u64), place as u64])
    }

    pub fn is_noted(&self, item: usize) -> bool {
        self.yes(98, "is noted", &[item as u64])
    }

    pub fn held_in(&self, place: usize) -> Option<Object> {
        match self.hash("held", &[place as u64], self.frame) % 4 {
            0 => None,
            1 => self.items[(place + PLACES) % self.items.len()].item.object,
            _ => self.item_for(place).and_then(|item| self.items[item].item.object),
        }
    }

    pub fn made(&self, form: Link<Any>) -> Option<&MadeItem> {
        self.items.get(form.id.0.checked_sub(FIRST_ITEM)? as usize)
    }

    pub fn gun(&self, form: Link<Any>) -> Gun {
        let made = self.made(form).expect("an item of the scene");
        let stats = made.stats.expect("a weapon");
        Gun {
            shot_seconds: made.shot_seconds,
            attack_delay: 0.2,
            speed: stats.speed,
            shots_per_second: 3.0,
            capacity: stats.capacity,
            range: made.range.max,
            is_automatic: stats.flags & Weapon::IS_AUTOMATIC != 0,
            charges: stats.flags & 1 << 9 != 0,
            loads_each_shot: stats.flags & 1 << 3 != 0,
            projectiles: 1,
            is_continuous: false,
            explosion_radius: 0.0,
            aim: Some(Precision { min_cone: 1.0, sights_cone_factor: 0.5, recoil: 2.0, hip_recoil_factor: 1.5 }),
        }
    }

    pub fn shooter(&self) -> Shooter {
        Shooter {
            boldness: self.number([0.0, 1.0], "boldness", &[]),
            recoil: self.number([0.0, 8.0], "recoil", &[]),
            injuries: self.injuries(),
            speed: self.number([0.0, 300.0], "shooter speed", &[]),
        }
    }

    pub fn bullets(&self, EquipIndex(index): EquipIndex) -> u32 {
        self.one_of(&[0, 1, 3, 5, 10, 30], "bullets", &[index.into()])
    }

    pub fn loaded_part(&self, EquipIndex(index): EquipIndex) -> f32 {
        self.one_of(&[0.0, 0.3, 0.9, 1.0], "loaded", &[index.into()])
    }

    pub fn spread_per_shot(&self, EquipIndex(index): EquipIndex) -> Option<f32> {
        self.one_of(&[None, Some(0.5), Some(1.0), Some(2.0)], "spread", &[index.into()])
    }

    // What they do.

    pub fn attack_state(&self, EquipIndex(index): EquipIndex) -> AttackState {
        let all = [
            AttackState::None,
            AttackState::BowDraw,
            AttackState::BowAttached,
            AttackState::BowDrawn,
            AttackState::BowDrawn,
            AttackState::BowDrawn,
            AttackState::BowReleasing,
            AttackState::BowNextAttack,
            AttackState::Fire,
            AttackState::Fire,
            AttackState::Firing,
            AttackState::Fired,
        ];
        self.one_of(&all, "attack state", &[index.into()])
    }

    pub fn strike_state(&self, who: usize) -> AttackState {
        let all = [
            AttackState::None,
            AttackState::Draw,
            AttackState::Draw,
            AttackState::Swing,
            AttackState::Swing,
            AttackState::Swing,
            AttackState::Hit,
            AttackState::NextAttack,
            AttackState::FollowThrough,
            AttackState::Bash,
        ];
        self.one_of(&all, "strike state", &[who as u64])
    }

    pub fn gun_state(&self) -> GunState {
        let all = [
            GunState::None,
            GunState::Relaxed,
            GunState::Down,
            GunState::Alert,
            GunState::Reloading,
            GunState::Reloading,
            GunState::Ready,
            GunState::Sighted,
            GunState::Firing,
            GunState::FiringSighted,
        ];
        self.one_of(&all, "gun state", &[])
    }

    /// How the fighter wants to be seen standing, which their body need not do yet.
    pub fn stance_of_fight(&self) -> Stance {
        let all = [Stance::Any, Stance::Normal, Stance::Crouched, Stance::Cover, Stance::Idle, Stance::CoverIdle];
        self.one_of(&all, "stance of fight", &[])
    }

    /// The number of the stance: 2 to 5 are in cover.
    pub fn stance(&self) -> u32 {
        self.one_of(&[0, 0, 0, 1, 2, 3, 4, 5], "stance", &[])
    }

    pub fn act(&mut self, act: u32, index: u32) -> bool {
        self.did(format!("act {act} with {index}"));
        self.yes(88, "act", &[act.into(), index.into()])
    }

    pub fn strike(&mut self, event: &str, index: u32) -> bool {
        self.did(format!("strike {} with {index}", event.to_lowercase()));
        let has_begun = self.yes(85, "strike", &[index.into()]);
        if has_begun {
            self.attack = self.attacks.iter().position(|attack| attack.0.eq_ignore_ascii_case(event));
        }
        has_begun
    }

    /// After how many seconds of an animation its event comes.
    pub fn event_seconds(&self, act: u32) -> f32 {
        self.number([0.1, 1.0], "event", &[act.into()])
    }

    // Aims, by their numbers.

    pub fn can_hit(&self, aim: usize, degrees: f32) -> bool {
        self.yes(85, "can hit", &[aim as u64, degrees.to_bits().into()])
    }

    pub fn blocked_at(&self, aim: usize) -> TimeStamp {
        if self.yes(60, "blocked", &[aim as u64]) {
            return TimeStamp::NEVER;
        }
        TimeStamp::from_now(-self.number([0.0, 1.5], "blocked at", &[aim as u64]), self.clock())
    }

    pub fn alternative(&self) -> Option<usize> {
        self.yes(70, "alternative", &[]).then(|| self.one_of(&OTHERS, "which alternative", &[]))
    }

    // Places.

    pub fn place_of(&self, who: usize) -> Vec3 {
        self.vector(900.0, "place", &[who as u64])
    }

    pub fn turned(&self, way: Vec3) -> Vec3 {
        self.orientation() * way
    }

    pub fn orientation(&self) -> Mat3 {
        Mat3::from_rotation_z(self.number([0.0, 6.0], "orientation", &[]))
    }

    pub fn look_heading(&self) -> Option<f32> {
        self.yes(85, "looks", &[]).then(|| self.number([0.0, 1.0], "look", &[]))
    }

    pub fn distance_squared(&self, who: usize) -> f32 {
        let is_far = self.yes(15, "is far", &[who as u64]);
        let limits = if is_far { [1500.0, 3000.0] } else { [0.0, 1500.0] };
        self.number(limits, "distance", &[who as u64]).powi(2)
    }

    pub fn blow_distance_squared(&self, who: usize) -> f32 {
        self.number([0.0, 500.0], "blow distance", &[who as u64]).powi(2)
    }

    /// Where the fighter can go if they want to go somewhere.
    pub fn straight_goal(&self, end: Vec3) -> Option<Vec3> {
        self.yes(80, "straight", &[]).then(|| end + self.vector(8.0, "shortened", &[]))
    }

    pub fn dangers(&self) -> Vec<bool> {
        let count = self.hash("dangers", &[], self.frame / 10) % 4;
        (0..count).map(|number| self.yes_for_long(40, "danger", &[number])).collect()
    }

    // Blows.

    pub fn animations(&self) -> u64 {
        1 + self.hash("animations", &[], self.frame / 12) % 3
    }

    pub fn strike_clips(&self) -> Option<Vec<StrikeClip>> {
        if !self.yes(95, "clips", &[]) {
            return None;
        }
        let set = self.animations();
        let number = |range, what: &str, clip: u64| {
            let part = (self.hash(what, &[clip], set) % 4097) as f32 / 4096.0;
            let [min, max]: [f32; 2] = range;
            min + (max - min) * part
        };
        let way = |what: &str, clip| {
            if number([0.0, 1.0], what, clip + 50) < 0.4 {
                return Vec3::ZERO;
            }
            Vec3::new(number([-40.0, 40.0], what, clip), number([0.0, 250.0], what, clip + 100), 0.0)
        };
        let clips = (0..12).filter(|clip| number([0.0, 1.0], "is there", *clip) < 0.9).map(|clip| StrikeClip {
            event: Name::new(&format!("meleeStart{}", clip % 6)),
            moves_body: number([0.0, 1.0], "moves", clip) < 0.2,
            seconds: number([0.2, 2.0], "length", clip),
            way: way("way", clip),
            hit: (number([0.0, 1.0], "hits", clip) < 0.95).then(|| ClipHit {
                seconds: number([0.1, 1.0], "hit", clip),
                way: way("way to hit", clip),
                whole_way: way("whole way", clip),
            }),
        });
        Some(clips.collect())
    }

    // Ways.

    pub fn path_state(&self, path: usize) -> PathState {
        let all = [
            PathState::Building,
            PathState::Following,
            PathState::Following,
            PathState::Retrying,
            PathState::Paused,
            PathState::Completed,
            PathState::Completed,
            PathState::Failed,
        ];
        self.one_of(&all, "path", &[path as u64])
    }

    pub fn cover_event(&self) -> CoverEvent {
        CoverEvent {
            begins: self.yes(40, "begins", &[]),
            is_own: self.yes(30, "is own", &[]),
            is_only_question: self.yes(10, "question", &[]),
        }
    }
}
