//! A made-up world for one fighter: what there is stands in a few numbers, and what is done in a list.
//!
//! Most questions are answered by their names. Whoever needs another answer adds it to [`Made::yes`] or
//! [`Made::numbers`].

use std::collections::{HashMap, HashSet};

use f4_core::{name::Name, random::Random};
use f4_formats::{Error, Result, plugin::Header};
use f4_forms::{
    Any, FormId, Forms, Link,
    actor_value::ActorValue,
    combat::{CombatChoices, CombatStyle, EquipSlot},
    equipment::{Ammo, Weapon, WeaponKind, WeaponStats},
    instance::{Assembly, MadeWeapon},
    keyword::Keyword,
    load_order::{Plugin, Slot},
    magic::{Casting, Delivery, MagicEffect},
    person::Attack,
    projectile::Projectile,
};
use f4_save::{Reader, Writer};
use f4_world::{
    ActorKey, ReferenceKey,
    time::{Clock, TimeStamp},
};
use glam::{Vec2, Vec3};
use slotmap::{Key, KeyData, SlotMap};

use super::super::{Body, Presence, Senses, Sorcery, World, of_combatant, of_mage, of_parts};
use crate::{
    combat::{
        aim::{GroupTraces, Node, Obstacle, Shot, Stand, Surroundings, motion::Act},
        area::{Grounds, HoldFacts, StandardFacts, TargetFacts, Way},
        attacks::{AttackState, CoverCall, EquipIndex, GunState, Shuffle, StrikeClip},
        board::{Board, SuppressionKey},
        controller::{
            Class, Condition, DangerReport, Fighter, GroupId, KeptKey, Line, Loaded, LookAt, Mood, PathKey,
            PlaceChecks, Readiness, Saved, StanceStep, StraightPath, Thing, Things,
        },
        events::{Event, PathState},
        formulas::{
            Injuries, Range, Temper,
            guns::{Gun, Shooter},
            melee::{Attacker, BashTarget, Guard, MeleeTarget, Striker},
        },
        group::{self, Lookout, Scene, SeenKey},
        magic::{Arms, KnownEffect, KnownMagic, Progress, Source, With},
        state::{Place, Report, Strengths, ThreatId, Weighing},
        target::{Noticed, Opponents, OwnFacts},
        weapons::{
            Appraisal, Holdings, Item, Object, Price, Purse, Situation, Stack, Wielder,
            magic::{Caster, Magic},
            rating::SpellReach,
        },
    },
    detection::{Awareness, BodyPart, Pair},
    life::LifeState,
    packages::places::Space,
};

pub const ME: u64 = 1;
pub const ENEMY: u64 = 2;
const PLAYER: u64 = 3;

const RIGHT: u32 = 0x801;
const LEFT: u32 = 0x802;
const BOTH: u32 = 0x803;
const BULLET: u32 = 0x811;
const BULLETS: u32 = 0x810;
const FISTS: u32 = 0x820;
pub const RIFLE: u32 = 0x822;
pub const SPELL: u32 = 0x830;

/// A key with a number.
pub fn key<K: From<KeyData>>(number: u64) -> K {
    KeyData::from_ffi(1 << 32 | number).into()
}

fn number(key: impl Key) -> u64 {
    key.data().as_ffi() & 0xffff_ffff
}

fn link<T>(number: u32) -> Link<T> {
    Link::new(FormId(number))
}

/// Questions whose answer is yes at first.
const YES: &[&str] = &[
    "is_there",
    "is_near",
    "is_loaded",
    "is_active",
    "can_attack",
    "are_fighting",
    "is_noticed_by_player",
    "can_move",
    "can_reach",
    "is_mobile",
    "may_attack",
    "can_walk",
    "is_clear",
    "has_clear_view",
    "can_shoot",
    "can_throw",
    "can_strike",
    "has_drawn",
    "can_act",
    "can_hold_gun",
    "aims_toward",
    "faces",
    "can_use",
    "can_hold_weapons",
    "can_change_weapons",
    "knows_enough",
    "should_cast",
    "is_present",
    "suits",
    "can_cast",
    "can_reach_target",
    "is_unobstructed",
    "may_enter_zone_of",
    "can_follow_to",
    "is_opponent",
    "is_before",
    "is_in_range",
    "aims_at",
    "is_clever",
    "exists",
    "take",
    "act",
];
/// The numbers at first.
const NUMBERS: &[(&str, f32)] = &[
    ("scale", 1.0),
    ("width", 40.0),
    ("height", 120.0),
    ("eye_level", 110.0),
    ("depth", 30.0),
    ("extents", 60.0),
    ("loaded_part", 1.0),
    ("bullets", 8.0),
    ("count", 1.0),
    ("radius", 40.0),
    ("farthest_shot", 4000.0),
    ("health", 100.0),
    ("value", 100.0),
    ("part", 1.0),
    ("base_value", 100.0),
    ("permanent_value", 100.0),
    ("part_let_through", 1.0),
    ("range", 1500.0),
    ("nearness", 1.0),
    ("damage_per_second", 20.0),
    ("combat_strength", 100.0),
    ("predicted_damage", 20.0),
    ("confidence", 2.0),
    ("attack_range", 2000.0),
    ("running_speed", 300.0),
    ("level", 1.0),
    ("experience_level", 1.0),
    ("race_tolerance", 10.0),
    ("wanted_range", 500.0),
];

/// The world.
pub struct Made {
    /// Questions whose answer is yes.
    pub yes: HashSet<&'static str>,
    /// Questions that ask for a number.
    pub numbers: HashMap<&'static str, f32>,
    /// What was done.
    pub done: Vec<String>,
    pub presence: Presence,
    pub enemy_is_dead: bool,
    /// Where the enemy stands.
    pub enemy: Vec3,
    /// Where everybody else stands.
    pub here: Vec3,
    pub spells: Vec<u32>,
    pub held: Option<Object>,
    pub keys: SlotMap<KeptKey, ()>,
    pub clock: Clock,
    pub target: Option<ActorKey>,
    /// How far they are with a spell.
    pub progress: Progress,
    slots: [Link<EquipSlot>; 2],
    forms: Forms,
    style: CombatStyle,
    effect: MagicEffect,
}

impl Made {
    pub fn new() -> Self {
        let presence = Presence {
            is_suspended: false,
            is_dead: false,
            is_processed: true,
            is_only_ridden: false,
            is_restrained: false,
            is_seated: false,
            is_in_combat: true,
            is_near: true,
        };
        Self {
            yes: YES.iter().copied().collect(),
            numbers: NUMBERS.iter().copied().collect(),
            done: Vec::new(),
            presence,
            enemy_is_dead: false,
            enemy: Vec3::new(0.0, 600.0, 0.0),
            here: Vec3::ZERO,
            spells: Vec::new(),
            held: None,
            keys: SlotMap::with_key(),
            clock: Clock::default(),
            target: None,
            progress: Progress::Idle,
            slots: [link(RIGHT), link(LEFT)],
            forms: forms(),
            style: CombatStyle::default(),
            effect: MagicEffect::default(),
        }
    }

    fn did(&mut self, what: impl Into<String>) {
        let what = what.into();
        if what == "take" {
            // There is only one thing to take.
            self.held = Some(Object::plain(link::<Any>(RIFLE)));
        }
        self.done.push(what);
    }

    fn is_out(&self, actor: ActorKey) -> bool {
        number(actor) == ENEMY && self.enemy_is_dead
    }

    fn position(&self, person: impl Key) -> Vec3 {
        if number(person) == ENEMY { self.enemy } else { self.here }
    }

    pub fn awareness(&self) -> Awareness {
        Awareness {
            in_sight: true,
            unobstructed: true,
            visible_part: Some(BodyPart::Torso),
            unobstructed_place: self.enemy,
            visible_place: self.enemy,
            noticed_place: self.enemy,
            unobstructed_at: TimeStamp::now(self.clock),
            noticed_at: TimeStamp::now(self.clock),
            ..Awareness::default()
        }
    }
}

/// All forms that there are: hands, things to shoot with, and nothing else.
fn forms() -> Forms {
    fn record(tag: [u8; 4], id: u32, fields: &[(&[u8; 4], &[u32])]) -> Vec<u8> {
        let bytes = |numbers: &[u32]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>();
        let field = |&(tag, contents): &(&[u8; 4], &[u32])| {
            [&tag[..], &(contents.len() as u16 * 4).to_le_bytes(), &bytes(contents)].concat()
        };
        let data: Vec<u8> = fields.iter().flat_map(field).collect();
        [&tag[..], &bytes(&[data.len() as u32, 0, id, 0, 131]), &data].concat()
    }

    let bullet = [0, 0.0_f32.to_bits(), 9_000.0_f32.to_bits(), 5_000.0_f32.to_bits()];
    let records = [
        record(*b"TES4", 0, &[]),
        record(*b"EQUP", RIGHT, &[]),
        record(*b"EQUP", LEFT, &[]),
        record(*b"EQUP", BOTH, &[(b"PNAM", &[RIGHT, LEFT]), (b"DATA", &[1])]),
        record(*b"PROJ", BULLET, &[(b"DNAM", &bullet)]),
        record(*b"AMMO", BULLETS, &[(b"DNAM", &[BULLET, 0, 0, 0])]),
        record(*b"WEAP", FISTS, &[]),
        record(*b"WEAP", RIFLE, &[]),
        record(*b"SPEL", SPELL, &[(b"SPIT", &[0; 9])]),
    ];
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &records.concat(), None).unwrap();
    forms
}

fn stats(weapon: u32) -> Option<WeaponStats> {
    let (kind, damage, ammo) = match weapon {
        FISTS => (WeaponKind::HandToHand, 1, None),
        RIFLE => (WeaponKind::Gun, 20, Some(link(BULLETS))),
        _ => return None,
    };
    Some(WeaponStats {
        kind: Some(kind),
        ammo,
        damage,
        speed: 1.0,
        reload_speed: 1.0,
        reach: 1.0,
        attack_seconds: 1.0,
        capacity: 8,
        out_of_range_factor: 0.5,
        range: [1_000.0, 2_000.0],
        ..WeaponStats::default()
    })
}

/// An answer that follows from the name of the question.
trait Invented<'a> {
    fn invent(world: &'a Made, question: &str) -> Self;
}

impl Invented<'_> for () {
    fn invent(_: &Made, _: &str) {}
}
impl Invented<'_> for bool {
    fn invent(world: &Made, question: &str) -> Self {
        world.yes.contains(question)
    }
}
impl Invented<'_> for f32 {
    fn invent(world: &Made, question: &str) -> Self {
        world.numbers.get(question).copied().unwrap_or(0.0)
    }
}
impl<'a> Invented<'a> for &'a CombatStyle {
    fn invent(world: &'a Made, _: &str) -> Self {
        &world.style
    }
}
impl Invented<'_> for Option<Object> {
    fn invent(world: &Made, _: &str) -> Self {
        world.held
    }
}
impl Invented<'_> for Progress {
    fn invent(world: &Made, _: &str) -> Self {
        world.progress
    }
}
impl<'a> Invented<'a> for (Option<KnownMagic<'a>>, Progress) {
    fn invent(world: &'a Made, question: &str) -> Self {
        (Invented::invent(world, question), world.progress)
    }
}
impl<'a> Invented<'a> for Option<KnownMagic<'a>> {
    fn invent(world: &'a Made, _: &str) -> Self {
        let effect = KnownEffect {
            base: &world.effect,
            changes_value: false,
            value: None,
            second_value: None,
            resistance: None,
            magnitude: 10.0,
            area: 0,
            duration: 0,
            cost: 0.0,
        };
        Some(KnownMagic {
            form: link(SPELL),
            casting: Some(Casting::OnceStarted),
            delivery: Some(Delivery::Aimed),
            charge_seconds: 0.0,
            is_instant: false,
            ignores_walls: false,
            projectile: Some(link(BULLET)),
            effects: vec![effect],
        })
    }
}

/// Answers with a whole number, if there is one.
macro_rules! invent_whole {
    ($($type:ty),*) => {
        $(impl Invented<'_> for $type {
            fn invent(world: &Made, question: &str) -> Self {
                f32::invent(world, question) as Self
            }
        })*
    };
}
invent_whole!(u16, u32, u64, usize);

/// Always answers the same.
macro_rules! invent_same {
    ($($type:ty = $value:expr;)*) => {
        $(impl Invented<'_> for $type {
            fn invent(_: &Made, _: &str) -> Self {
                $value
            }
        })*
    };
}
invent_same! {
    Vec3 = Vec3::ZERO;
    Vec2 = Vec2::ZERO;
    (Vec3, f32) = (Vec3::ZERO, 0.0);
    Temper = Temper { offensive: 1.0, defensive: 0.5, restraint: 1.0 };
    Attacker = Attacker {
        is_blocking: false,
        injuries: Injuries::None,
        since_helpless: None,
        since_attack: None,
    };
    Option<WeaponStats> = stats(RIFLE);
    Option<Shot> = Some(made_shot());
    Shot = made_shot();
    AttackState = AttackState::None;
    GunState = GunState::Ready;
    LifeState = LifeState::Alive;
    TimeStamp = TimeStamp::NEVER;
    Readiness = Readiness {
        is_processed: true,
        is_present: true,
        is_seated: false,
        is_knocked_out: false,
        is_paralyzed: false,
        is_fading: false,
        is_held_by_scene: false,
    };
    MeleeTarget = MeleeTarget::Ready;
    BashTarget = BashTarget::Ready;
    Guard = Guard::Open;
    Striker = Striker { reach: 100.0, uses_magic: false };
    Shooter = Shooter { boldness: 1.0, recoil: 1.0, injuries: Injuries::None, speed: 0.0 };
    Gun = Gun {
        shot_seconds: 0.25,
        attack_delay: 0.0,
        speed: 1.0,
        shots_per_second: 4.0,
        capacity: 8,
        range: 1_000.0,
        is_automatic: false,
        charges: false,
        loads_each_shot: false,
        projectiles: 1,
        is_continuous: false,
        explosion_radius: 0.0,
        aim: None,
    };
    Stand = Stand::default();
    DangerReport = DangerReport::default();
    Weighing = Weighing { strengths: Strengths { own: 100.0, targets: 50.0 }, is_frenzied: false };
    crate::combat::controller::Condition = crate::combat::controller::Condition::default();
    (PathState, bool) = (PathState::None, false);
    Source = Source::Left;
    PathKey = key(1);
    Option<EquipIndex> = Some(EquipIndex(0));
}

/// Never answers.
macro_rules! invent_nothing {
    ($($type:ty),* $(,)?) => {
        $(impl Invented<'_> for $type {
            fn invent(_: &Made, _: &str) -> Self {
                Self::default()
            }
        })*
    };
}
invent_nothing!(
    Option<f32>,
    Option<Vec3>,
    Option<Link<EquipSlot>>,
    Option<Link<Keyword>>,
    Option<Price>,
    Option<ReferenceKey>,
    Option<Place>,
    Option<ActorKey>,
    Option<SeenKey>,
    Option<Link<Any>>,
    Option<Purse>,
    Option<CoverCall>,
    Option<Shuffle>,
    Option<Noticed>,
    Option<Obstacle>,
    Option<GroupTraces>,
    Option<Awareness>,
    Option<Vec<StrikeClip>>,
    Vec<(Name, Attack)>,
    Vec<ActorKey>,
    Vec<ReferenceKey>,
    Vec<u32>,
);

fn made_shot() -> Shot {
    Shot { projectile: Some(link(BULLET)), speed: 9_000.0, blast_radius: 0.0, range: 2_000.0, node: None::<Node> }
}

/// Answers all methods of a list by their names, and notes what is done.
macro_rules! invent {
    (
        $of:ident
        asks { $(fn $ask:ident($($arg:ident: $type:ty),*) $(-> $answer:ty)?;)* }
        does { $(fn $deed:ident($($with:ident: $kind:ty),*) $(-> $result:ty)?;)* }
    ) => {
        $(fn $ask(&self, $(_: $type),*) $(-> $answer)? { Invented::invent(self, stringify!($ask)) })*
        $(fn $deed(&mut self, $(_: $kind),*) $(-> $result)? {
            self.did(stringify!($deed));
            Invented::invent(self, stringify!($deed))
        })*
    };
}

impl Body for Made {
    of_combatant!(invent);
}

impl Sorcery for Made {
    of_mage!(invent);
}

impl Senses for Made {
    of_parts!(invent);
}

impl Surroundings for Made {
    type Stance = ();

    fn person(&self, reference: ReferenceKey) -> Option<ActorKey> {
        Some(key(number(reference)))
    }
    fn place(&self, reference: ReferenceKey) -> Option<Vec3> {
        Some(self.position(reference))
    }
    fn distance_squared(&self, reference: ReferenceKey) -> f32 {
        self.position(reference).length_squared()
    }
    fn is_player(&self, person: ActorKey) -> bool {
        number(person) == PLAYER
    }
    fn anticipate(&self, reference: ReferenceKey, _: f32) -> Vec3 {
        self.position(reference)
    }
    fn stance(&self) {}
    fn eye_level_in(&self, (): ()) -> f32 {
        110.0
    }
    fn head_in(&self, (): (), _: Vec3) -> Option<Vec3> {
        None
    }
    fn muzzle_in(&self, (): (), _: u8, _: Vec2) -> Option<Vec3> {
        None
    }
    fn look(&mut self, _: ActorKey) -> Option<Awareness> {
        Some(self.awareness())
    }
    fn is_opponent(&self, _: ActorKey) -> bool {
        true
    }

    invent! {
        Surroundings
        asks {
            fn noticed(person: ActorKey) -> Option<Awareness>;
            fn traces(person: ActorKey) -> Option<GroupTraces>;
            fn spot(reference: ReferenceKey, part: Option<BodyPart>) -> Vec3;
            fn width(person: ActorKey) -> f32;
            fn height(person: ActorKey) -> f32;
            fn eye_level(person: ActorKey) -> f32;
            fn direction(person: ActorKey) -> Vec2;
            fn heading() -> f32;
            fn looks_at(person: ActorKey) -> Option<Vec3>;
            fn face(reference: ReferenceKey) -> Option<Vec3>;
            fn extents() -> f32;
            fn anticipate_stand(seconds: f32) -> Stand;
            fn is_mobile() -> bool;
            fn may_attack() -> bool;
            fn is_attacking() -> bool;
            fn place_ahead(distances: [f32; 2], seconds: f32) -> Option<Vec3>;
            fn node(name: Name, slot: u8) -> Option<Vec3>;
            fn depth() -> f32;
            fn fall(projectile: Link<Projectile>) -> f32;
            fn obstacle(projectile: Option<Link<Projectile>>, speed: f32, way: [Vec3; 2]) -> Option<Obstacle>;
            fn blast_reaches(place: Vec3, person: ActorKey) -> bool;
            fn breaking_damage(reference: ReferenceKey, distance: f32, least: f32) -> Option<f32>;
            fn can_walk(way: [Vec3; 2]) -> bool;
            fn is_clear(way: [Vec3; 2]) -> bool;
        }
        does {
            fn is_unobstructed(person: ActorKey) -> bool;
            fn allow_attacks(are_allowed: bool);
        }
    }
}

impl Scene for Made {
    fn is_there(&self, _: ActorKey) -> bool {
        true
    }
    fn player(&self) -> ActorKey {
        key(PLAYER)
    }
    fn place(&self, actor: ActorKey) -> Place {
        Place { position: self.position(actor), space: None }
    }
    fn is_dead(&self, actor: ActorKey) -> bool {
        self.is_out(actor)
    }
    fn is_out(&self, actor: ActorKey) -> bool {
        Self::is_out(self, actor)
    }
    fn condition(&self, _: ActorKey) -> Option<group::Condition> {
        None
    }
    fn target(&self, _: ActorKey) -> Option<ActorKey> {
        self.target
    }
    fn aim(&self, _: ActorKey) -> group::Aim {
        group::Aim { heading: 0.0, has_target: true }
    }
    fn look(&mut self, _: ActorKey, _: ActorKey) -> Option<Awareness> {
        Some(self.awareness())
    }
    fn copy_seen(&mut self, seen: SeenKey) -> SeenKey {
        seen
    }

    invent! {
        Scene
        asks {
            fn is_near(actor: ActorKey) -> bool;
            fn is_loaded(actor: ActorKey) -> bool;
            fn is_active(actor: ActorKey) -> bool;
            fn is_invulnerable(actor: ActorKey) -> bool;
            fn is_fleeing(actor: ActorKey) -> bool;
            fn is_sneaking(actor: ActorKey) -> bool;
            fn is_invisible(actor: ActorKey) -> bool;
            fn is_companion(actor: ActorKey) -> bool;
            fn is_guard(actor: ActorKey) -> bool;
            fn is_aggressor(actor: ActorKey) -> bool;
            fn health(actor: ActorKey) -> f32;
            fn running_speed(actor: ActorKey) -> f32;
            fn heading(actor: ActorKey) -> f32;
            fn gun_out_of_cover(actor: ActorKey) -> Option<Vec3>;
            fn is_waiting_for_path(actor: ActorKey) -> bool;
            fn can_attack(actor: ActorKey, target: ActorKey) -> bool;
            fn are_fighting(actor: ActorKey, other: ActorKey) -> bool;
            fn damage_per_second(actor: ActorKey, target: ActorKey) -> f32;
            fn combat_strength(actor: ActorKey, target: ActorKey) -> f32;
            fn is_noticed_by_player(actor: ActorKey) -> bool;
            fn is_engaging(actor: ActorKey, target: ActorKey) -> bool;
            fn nearness(actor: ActorKey, observer: ActorKey) -> f32;
            fn is_before(actor: ActorKey, position: Vec3) -> bool;
            fn is_aiming_at(actor: ActorKey, position: Vec3, angle: f32) -> bool;
            fn is_place_loaded(place: &Place) -> bool;
            fn is_walkable(place: &Place) -> bool;
            fn ground(place: &Place) -> Option<f32>;
            fn is_open_ground(actor: ActorKey, position: Vec3) -> bool;
            fn may_go(actor: ActorKey, place: &Place, radius: f32) -> bool;
            fn can_reach(actor: ActorKey, place: &Place) -> bool;
            fn can_move(actor: ActorKey) -> bool;
            fn is_threatened(actor: ActorKey, position: Vec3, seconds: f32) -> bool;
            fn doors(place: &Place, radius: f32) -> Vec<ReferenceKey>;
            fn other_side(door: ReferenceKey) -> Option<ReferenceKey>;
            fn door_place(door: ReferenceKey) -> Option<Place>;
            fn can_follow(actor: ActorKey, door: ReferenceKey) -> bool;
            fn seen_part(seen: SeenKey) -> f32;
        }
        does {
            fn forget_seen(seen: SeenKey);
            fn watch_area(seen: Option<SeenKey>, middle: &Place, radius: f32, sight: f32) -> Option<SeenKey>;
            fn see(seen: SeenKey, lookouts: &[Lookout]);
            fn drop_seen(seen: SeenKey);
            fn watch(pair: Pair, group: GroupId);
            fn learn(member: ActorKey, target: ActorKey, report: Report, awareness: &Awareness);
            fn say(line: Line, speaker: ActorKey, about: Option<ActorKey>, board: &mut Board) -> bool;
            fn say_if_seen(line: Line, speaker: ActorKey, about: ActorKey, board: &mut Board) -> bool;
            fn glance(member: ActorKey, at: ActorKey, delay: f32, seconds: f32);
            fn tell(member: ActorKey, event: &Event);
            fn begin_search(member: ActorKey);
            fn end_search(member: ActorKey);
            fn change_group(member: ActorKey, group: GroupId);
        }
    }
}

impl Opponents for Made {
    fn own_facts(&self, _: &Fighter) -> OwnFacts {
        OwnFacts {
            optimal_min_range: 0.0,
            offensive_range: 2_000.0,
            optimal_offensive_range: 1_000.0,
            detection_range: 4_000.0,
            uses_melee: false,
            turning: None,
            is_engaged: true,
            is_clever: true,
        }
    }

    invent! {
        Opponents
        asks {
            fn may_enter_zone_of(actor: ActorKey, target: ActorKey) -> bool;
            fn is_child(actor: ActorKey) -> bool;
            fn uses_melee(actor: ActorKey) -> bool;
            fn is_mounted(actor: ActorKey) -> bool;
            fn experience_level(actor: ActorKey) -> u16;
            fn has_clear_view(actor: ActorKey, target: ActorKey) -> bool;
            fn noticed(actor: ActorKey, target: ActorKey) -> Option<Noticed>;
            fn attack_range(actor: ActorKey, target: ActorKey) -> f32;
            fn extents(actor: ActorKey, target: ActorKey) -> f32;
            fn can_follow_to(actor: ActorKey, target: ActorKey) -> bool;
        }
        does {

        }
    }
}

impl Grounds for Made {
    fn place(&self, reference: ReferenceKey) -> Option<Place> {
        Some(Place { position: self.position(reference), space: None })
    }
    fn standard_facts(&self, _: &Fighter) -> StandardFacts {
        let place = Place { position: self.enemy, space: None };
        StandardFacts {
            is_near: true,
            is_flying: false,
            fighter: Place { position: Vec3::ZERO, space: None },
            target: Some(TargetFacts { place, view_angle: 0.0, extents: 60.0 }),
        }
    }
    fn hold_facts(&self, _: &Fighter) -> HoldFacts {
        HoldFacts {
            target: None,
            target_range: 0.0,
            own_range: 0.0,
            offensive_range: 0.0,
            max_range: 0.0,
            detection_range: 0.0,
            health: 1.0,
            is_searching: false,
        }
    }
}

impl Things for Made {
    fn id(&self, reference: ReferenceKey) -> FormId {
        FormId(number(reference) as u32)
    }
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        (id.0 != 0).then(|| key(id.0.into()))
    }
    fn actor(&self, id: FormId) -> Option<ActorKey> {
        (id.0 != 0).then(|| key(id.0.into()))
    }
    fn space(&self, _: FormId) -> Option<Space> {
        None
    }
    fn class(&self, _: Thing) -> Class {
        Class(0)
    }
    fn save(&self, _: Thing, _: &mut Saved, _: Clock, _: &mut Writer<'_>) {}
    fn create(&mut self, _: Class) -> Option<Thing> {
        None
    }
    fn load(&mut self, thing: Thing, _: &mut Loaded, _: Clock, _: &mut Reader<'_>) -> Result<()> {
        Err(Error::Invalid { position: 0, problem: format!("there is no {thing:?}") })
    }
}

impl Holdings for Made {
    fn stack(&self, _: Object) -> Option<u32> {
        None
    }
    fn parts(&self, _: Link<Any>, _: u32) -> Option<u64> {
        None
    }
    fn exists(&self, _: Link<Any>) -> bool {
        true
    }
}

impl Wielder for Made {
    fn new_key(&mut self) -> KeptKey {
        self.keys.insert(())
    }
    fn drop_key(&mut self, key: KeptKey) {
        self.keys.remove(key).expect("a key that was given");
    }
    fn forms(&self) -> &Forms {
        &self.forms
    }
    fn slots(&self) -> &[Link<EquipSlot>] {
        &self.slots
    }
    fn optional_slots(&self) -> &[Link<EquipSlot>] {
        &[]
    }
    fn stacks(&self) -> Vec<Stack> {
        let stack = |(thing, count)| Stack {
            object: Object::plain(link::<Any>(thing)),
            count,
            is_fixed: false,
            charge: 0.0,
            is_needed: false,
        };
        // Who knows a spell has no gun.
        let things: &[(u32, u32)] = if self.spells.is_empty() { &[(RIFLE, 1), (BULLETS, 50)] } else { &[] };
        things.iter().copied().map(stack).collect()
    }
    fn spells(&self) -> Vec<Link<Any>> {
        self.spells.iter().map(|&spell| link(spell)).collect()
    }
    fn main_slot(&self) -> Option<Link<EquipSlot>> {
        Some(link(RIGHT))
    }
    fn slot_of(&self, object: Object) -> Option<Link<EquipSlot>> {
        Some(link(if object.form.id.0 == SPELL { LEFT } else { BOTH }))
    }
    fn unarmed(&self) -> Object {
        Object::plain(link::<Any>(FISTS))
    }
    fn weapon(&self, object: Object) -> Option<MadeWeapon<'_>> {
        let form = self.forms.get(link::<Weapon>(object.form.id.0))?;
        let mut weapon = MadeWeapon::new(form, &Assembly::default(), &self.forms);
        weapon.stats = stats(form.id.0)?;
        Some(weapon)
    }
    fn style(&self) -> CombatChoices {
        CombatChoices { melee: 1.0, ranged: 1.0, unarmed: 1.0, magic: 1.0, ..CombatChoices::default() }
    }
    fn situation(&self) -> Situation {
        let distance = self.enemy.length();
        Situation {
            can_move: true,
            extent: 50.0,
            collision_extent: 60.0,
            distance: Range { min: distance, max: distance },
            range_factor: 1.0,
            range_preference: 1.0,
            needed_range: distance,
            sight: 4_000.0,
            ..Situation::default()
        }
    }
    fn appraise(&self, magic: Object) -> Option<Appraisal> {
        (magic.form.id.0 == SPELL).then(|| Appraisal {
            caster: Caster::Offensive,
            effect: 0,
            duration: 0.0,
            magnitude: 1000.0,
            cost: 0.0,
            is_affordable: true,
            worth: 1000.0,
            reach: SpellReach::Flies(Some(link(BULLET))),
        })
    }

    invent! {
        Wielder
        asks {
            fn block_slot() -> Option<Link<EquipSlot>>;
            fn potion_slot() -> Option<Link<EquipSlot>>;
            fn can_use(weapon: Object) -> bool;
            fn can_hold_weapons() -> bool;
            fn blocking_fists() -> Option<Link<Keyword>>;
            fn is_shield(armor: Object) -> bool;
            fn armor_rating(armor: Object) -> u16;
            fn charge_cost(staff: Object) -> f32;
            fn scale() -> f32;
            fn blocking_skill() -> f32;
            fn predicted_damage(weapon: Object, ammo: Option<Link<Ammo>>) -> f32;
            fn damage_per_second(object: Object, ammo: Option<Link<Ammo>>, target: Option<f4_world::ActorKey>) -> f32;
            fn knows_enough(spell: Link<Any>) -> bool;
            fn lasts_for_good(object: Object, magic: &Magic) -> bool;
            fn should_cast(item: &Item, arms: &Arms) -> bool;
            fn price(item: &Item) -> Option<Price>;
            fn value(value: Link<ActorValue>) -> f32;
            fn recovery(value: Link<ActorValue>) -> f32;
            fn charge_in_other_hand(value: Link<ActorValue>) -> f32;
            fn is_fleeing() -> bool;
            fn is_dark() -> bool;
            fn can_change_weapons() -> bool;
            fn has_drawn() -> bool;
            fn is_attacking_with(slot: Link<EquipSlot>) -> bool;
            fn is_casting_with(slot: Link<EquipSlot>) -> bool;
            fn is_blocking() -> bool;
            fn is_bashing() -> bool;
            fn held_in(slot: Link<EquipSlot>) -> Option<Object>;
        }
        does {
            fn lay_down(item: &Item);
            fn unlock(object: Link<Any>);
        }
    }
}

impl World for Made {
    type Words = Line;

    fn attend(&mut self, fighter: &Fighter) {
        self.target = fighter.target();
    }
    fn presence(&self) -> Presence {
        self.presence
    }
    fn is_target_out_of_it(&self) -> bool {
        false
    }
    fn get_up(&mut self) {
        self.did("gets up");
    }
    fn show(&mut self, target: Option<ActorKey>, is_searching: bool) {
        self.did(format!("shows {:?} {is_searching}", target.map(number)));
    }
    fn arm_reach(&self) -> Option<[f32; 2]> {
        None
    }
    fn race_tolerance(&self) -> f32 {
        10.0
    }
    fn radius(&self) -> f32 {
        40.0
    }
    fn way(&self, from: PathState, to: PathState) -> Way {
        Way { from, to, destination: None, is_part: false, lacks_part: false, is_animated: false }
    }
    fn hearing(&self) -> [f32; 2] {
        [0.0, 1_000.0]
    }
    fn find_words(&mut self, line: Line) -> Option<Line> {
        Some(line)
    }
    fn speak(&mut self, words: Line, _: bool) -> bool {
        self.did(format!("says {words:?}"));
        true
    }
}
