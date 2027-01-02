//! Somebody who attacks in a test: what they know is plain data, and what they do stands in a list.

use f4_core::{name::Name, random::Random};
use f4_forms::{
    Any, FormId, Forms, Link,
    actor_value::ActorValue,
    combat::{CombatStyle, EquipSlot},
    equipment::{Ammo, WeaponKind, WeaponStats},
    person::Attack,
};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use glam::Vec3;
use slotmap::{KeyData, SlotMap};

use crate::combat::{
    aim::{Aim, Shot, motion::Act},
    attacks::{AttackState, ClipHit, Combatant, CoverCall, EquipIndex, GunState, Rules, Shuffle, StrikeClip, Turn},
    board::{Board, SuppressionKey},
    controller::{AimKey, KeptKey, Line, PathKey, PlaceChecks, Stance, StraightPath},
    events::PathState,
    formulas::{
        Injuries, Range, Temper,
        guns::{Gun, Shooter},
        melee::{Attacker, BashTarget, Guard, MeleeTarget, Striker},
    },
    state::{CourageSettings, State},
    weapons::{self, Category, Item, Kind, Object, Ranges, Use, slots::Place},
};

/// The number of the target.
pub const TARGET: u64 = 1;

/// A key with a number.
pub fn key<K: From<KeyData>>(number: u64) -> K {
    KeyData::from_ffi(1 << 32 | number).into()
}

/// Somebody who attacks.
pub struct Fighter {
    pub state: State,
    pub board: Board,
    pub group: Board,
    pub style: CombatStyle,
    pub others: Vec<ActorKey>,
    pub item: Item,
    pub wanted: Option<KeptKey>,
    pub held: Option<Object>,
    pub ranges: Ranges,
    pub forms: Forms,
    pub stats: Option<WeaponStats>,
    pub gun: Gun,
    pub shot: Option<Shot>,
    pub bullets: u32,
    pub loaded: f32,
    pub attack: AttackState,
    pub strike: AttackState,
    pub target_strike: AttackState,
    pub gun_state: GunState,
    pub is_shooting: bool,
    pub aims: SlotMap<AimKey, Aim>,
    pub can_hit: bool,
    pub distance: f32,
    pub will_be_struck: bool,
    pub seconds_until_struck: f32,
    pub is_danger_ahead: bool,
    pub attacks: Vec<(Name, Attack)>,
    pub clips: Vec<StrikeClip>,
    pub path: PathState,
    pub done: Vec<String>,
    pub random: Random,
    pub clock: Clock,
    pub rules: Rules,
}

impl Fighter {
    /// Somebody with a weapon, who knows where the target is and could hit it.
    pub fn new(kind: WeaponKind, flags: u32) -> Self {
        let object = Object { form: Link::new(FormId(0x800)), parts: None };
        let ammo = Some(Link::new(FormId(0x900)));
        let range = Range { min: 0.0, max: 2000.0 };
        let usage = match kind {
            WeaponKind::Gun | WeaponKind::Bow => weapons::Shot::Fired,
            _ => weapons::Shot::Grenade,
        };
        let stats = WeaponStats { kind: Some(kind), flags, ammo, capacity: 8, speed: 1.0, ..WeaponStats::default() };
        let mut random = Random::new(1);
        let clock = Clock::default();
        let mut state = State::new(&CourageSettings::default(), &mut random, clock);
        state.target.report.is_known = true;
        state.target.report.is_detected = true;
        state.target.is_in_sight = true;
        state.target.is_unobstructed = true;
        state.target.is_obstructed = false;
        Self {
            state,
            board: Board::default(),
            group: Board::default(),
            style: CombatStyle::default(),
            others: Vec::new(),
            item: Item {
                object: Some(object),
                score: 1.0,
                place: Place { slot: Some(Link::new(FormId(0x700))), ..Place::default() },
                usage: Use::Far(weapons::Gun { shot: usage, ammo, range, optimal: 1000.0 }),
                category: Category::Offensive,
                roles: [Some(Kind::Ranged), None],
            },
            wanted: Some(key(1)),
            held: None,
            ranges: Ranges::default(),
            forms: Forms::default(),
            stats: Some(stats),
            gun: Gun {
                shot_seconds: 0.5,
                attack_delay: 0.0,
                speed: 1.0,
                shots_per_second: 4.0,
                capacity: 8,
                range: 2000.0,
                is_automatic: false,
                charges: false,
                loads_each_shot: false,
                projectiles: 1,
                is_continuous: false,
                explosion_radius: 0.0,
                aim: None,
            },
            shot: Some(Shot { projectile: None, speed: 4000.0, blast_radius: 0.0, range: 2000.0, node: None }),
            bullets: 8,
            loaded: 1.0,
            attack: AttackState::None,
            strike: AttackState::None,
            target_strike: AttackState::None,
            gun_state: GunState::Ready,
            is_shooting: false,
            aims: SlotMap::with_key(),
            can_hit: true,
            distance: 600.0,
            will_be_struck: false,
            seconds_until_struck: f32::MAX,
            is_danger_ahead: false,
            attacks: Vec::new(),
            clips: Vec::new(),
            path: PathState::Following,
            done: Vec::new(),
            random,
            clock,
            rules: Rules::default(),
        }
    }

    /// Gives them an attack with its animation, which hits after some seconds in place.
    pub fn add_attack(&mut self, event: &str, flags: u32, seconds: f32) {
        let event = Name::new(event);
        self.attacks.push((event, Attack { chance: 1.0, flags, recovery_seconds: 2.0, ..Attack::default() }));
        let hit = ClipHit { seconds, way: Vec3::ZERO, whole_way: Vec3::ZERO };
        self.clips.push(StrikeClip { event, moves_body: false, seconds: 1.0, way: Vec3::ZERO, hit: Some(hit) });
    }

    /// Lets time pass, and something happen then.
    pub fn after<R>(&mut self, seconds: f32, action: impl FnOnce(&mut Turn<'_, Self>) -> R) -> R {
        self.clock.advance(seconds);
        let (mut random, clock, rules) = (self.random.clone(), self.clock, self.rules);
        let result = action(&mut Turn { who: self, rules: &rules, random: &mut random, clock });
        self.random = random;
        result
    }

    /// What they did since the last time.
    pub fn done(&mut self) -> Vec<String> {
        std::mem::take(&mut self.done)
    }

    fn did(&mut self, what: impl Into<String>) {
        self.done.push(what.into());
    }
}

impl Combatant for Fighter {
    fn target(&self) -> Option<ActorKey> {
        Some(key(TARGET))
    }
    fn last_target(&self) -> Option<ActorKey> {
        Some(key(TARGET))
    }
    fn state(&self) -> &State {
        &self.state
    }
    fn board(&self) -> &Board {
        &self.board
    }
    fn board_mut(&mut self) -> &mut Board {
        &mut self.board
    }
    fn group_board(&mut self) -> &mut Board {
        &mut self.group
    }
    fn seconds_in_fight(&self, _: Clock) -> f32 {
        100.0
    }
    fn is_player(&self, _: ActorKey) -> bool {
        false
    }
    fn target_count(&self) -> usize {
        self.others.len() + 1
    }
    fn targets(&self) -> Vec<ActorKey> {
        [key(TARGET)].into_iter().chain(self.others.iter().copied()).collect()
    }
    fn knows(&self, _: ActorKey) -> bool {
        true
    }
    fn seconds_since_target_attacked(&self, _: Clock) -> f32 {
        100.0
    }
    fn set_target(&mut self, target: ActorKey) {
        self.did(format!("fights {target:?}"));
    }
    fn begin_shooting(&mut self) {
        self.did("shoots");
    }
    fn say(&mut self, line: Line) {
        self.did(format!("says {line:?}"));
    }
    fn temper(&self) -> Temper {
        Temper { offensive: 0.5, defensive: 0.5, restraint: 0.0 }
    }
    fn style(&self) -> &CombatStyle {
        &self.style
    }
    fn attacker(&self, _: Clock) -> Attacker {
        Attacker { is_blocking: false, injuries: Injuries::None, since_helpless: None, since_attack: None }
    }
    fn melee_target(&self) -> MeleeTarget {
        MeleeTarget::Ready
    }
    fn bash_target(&self) -> BashTarget {
        BashTarget::Ready
    }
    fn guard(&self, _: ActorKey) -> Guard {
        Guard::Open
    }
    fn striker(&self) -> Striker {
        Striker { reach: 100.0, uses_magic: false }
    }
    fn has_shield(&self) -> bool {
        false
    }
    fn item(&self, _: KeptKey) -> Option<&Item> {
        Some(&self.item)
    }
    fn item_for(&self, _: usize) -> Option<KeptKey> {
        self.wanted
    }
    fn ranges(&self) -> &Ranges {
        &self.ranges
    }
    fn slot_of_place(&self, _: usize) -> Option<Link<EquipSlot>> {
        self.item.place.slot
    }
    fn index_of_slot(&self, _: Link<EquipSlot>) -> Option<EquipIndex> {
        Some(EquipIndex(0))
    }
    fn forms(&self) -> &Forms {
        &self.forms
    }
    fn can_equip(&self, _: Option<KeptKey>, _: usize, _: Clock) -> bool {
        true
    }
    fn note_equipped(&mut self, _: Option<KeptKey>, _: usize, _: Clock) {
        self.did("has it");
    }
    fn is_noted(&self, _: KeptKey) -> bool {
        true
    }
    fn notes_object(&self, _: Object) -> bool {
        false
    }
    fn count(&self, _: Object) -> u32 {
        1
    }
    fn is_bare_hand(&self, _: Object) -> bool {
        false
    }
    fn held_in(&self, _: Option<Link<EquipSlot>>) -> Option<Object> {
        self.held
    }
    fn take(&mut self, object: Object, _: Option<Link<EquipSlot>>) -> bool {
        self.held = Some(object);
        self.did("takes it");
        true
    }
    fn lay_down(&mut self, _: Option<Link<EquipSlot>>) -> bool {
        self.held = None;
        true
    }
    fn ready_spell(&mut self, _: Link<Any>, _: Option<Link<EquipSlot>>) {
        self.did("readies a spell");
    }
    fn is_equipping(&self) -> bool {
        false
    }
    fn draw(&mut self) {
        self.did("draws");
    }
    fn has_drawn(&self) -> bool {
        true
    }
    fn stats(&self, _: Object) -> Option<WeaponStats> {
        self.stats
    }
    fn gun(&self, _: Object) -> Gun {
        self.gun
    }
    fn shooter(&self, _: Object, _: EquipIndex) -> Shooter {
        Shooter { boldness: 0.5, recoil: 1.0, injuries: Injuries::None, speed: 0.0 }
    }
    fn shot(&self, _: Object, _: Option<Link<Ammo>>, _: EquipIndex, _: f32) -> Option<Shot> {
        self.shot
    }
    fn blast_distance(&self, _: Object, _: Option<Link<Ammo>>, _: f32) -> Option<f32> {
        Some(400.0)
    }
    fn farthest_shot(&self, _: &Shot) -> f32 {
        5000.0
    }
    fn spread_per_shot(&self, _: EquipIndex) -> Option<f32> {
        None
    }
    fn bullets(&self, _: EquipIndex) -> u32 {
        self.bullets
    }
    fn loaded_part(&self, _: EquipIndex) -> f32 {
        self.loaded
    }
    fn spends(&self, _: Object) -> bool {
        false
    }
    fn is_clever(&self) -> bool {
        false
    }
    fn can_shoot(&self, _: EquipIndex) -> bool {
        true
    }
    fn can_throw(&self, _: EquipIndex) -> bool {
        true
    }
    fn can_strike(&self) -> bool {
        true
    }
    fn can_bash(&self) -> bool {
        true
    }
    fn can_parry(&self) -> bool {
        true
    }
    fn attack_state(&self, _: EquipIndex) -> AttackState {
        self.attack
    }
    fn set_attack_state(&mut self, _: EquipIndex, state: AttackState) {
        self.attack = state;
    }
    fn strike_state(&self) -> AttackState {
        self.strike
    }
    fn is_attacking(&self, index: Option<EquipIndex>) -> bool {
        index.is_some() && self.is_shooting
    }
    fn is_starting_attack(&self) -> bool {
        false
    }
    fn is_firing_blindly(&self) -> bool {
        false
    }
    fn is_kept_from_attacking(&self) -> bool {
        false
    }
    fn is_bashing(&self) -> bool {
        false
    }
    fn is_blocking(&self) -> bool {
        false
    }
    fn stance(&self) -> Stance {
        Stance::Normal
    }
    fn is_in_cover(&self) -> bool {
        false
    }
    fn is_covering(&self) -> bool {
        false
    }
    fn gun_state(&self) -> GunState {
        self.gun_state
    }
    fn can_hold_gun(&self, _: GunState) -> bool {
        true
    }
    fn hold_gun(&mut self, state: GunState) {
        self.gun_state = state;
    }
    fn act(&mut self, act: Act, _: Option<EquipIndex>) -> bool {
        self.did(format!("{act:?}"));
        true
    }
    fn can_act(&self, _: Act) -> bool {
        true
    }
    fn strike(&mut self, event: Name, _: EquipIndex) -> bool {
        self.did(format!("strikes {event}"));
        true
    }
    fn strike_specially(&mut self, _: EquipIndex) -> bool {
        self.did("strikes specially");
        true
    }
    fn seconds_until(&self, _: Act, _: EquipIndex, _: Name) -> Option<f32> {
        Some(0.25)
    }
    fn add_aim(&mut self, aim: Aim) -> AimKey {
        self.aims.insert(aim)
    }
    fn remove_aim(&mut self, aim: AimKey) {
        self.aims.remove(aim);
    }
    fn aim(&self, aim: AimKey) -> Option<&Aim> {
        self.aims.get(aim)
    }
    fn aim_mut(&mut self, aim: AimKey) -> Option<&mut Aim> {
        self.aims.get_mut(aim)
    }
    fn update_aim(&mut self, _: AimKey, _: &mut Random, _: Clock) {}
    fn can_hit(&mut self, _: AimKey, _: f32, _: &mut Random, _: Clock) -> bool {
        self.can_hit
    }
    fn can_hit_other(&mut self, _: AimKey, _: ReferenceKey, _: &mut Random, _: Clock) -> bool {
        true
    }
    fn is_in_range(&mut self, _: AimKey, _: &mut Random, _: Clock) -> bool {
        true
    }
    fn is_in_arc(&mut self, _: AimKey, _: f32, _: &mut Random, _: Clock) -> bool {
        true
    }
    fn find_alternative(&self, _: Range) -> Option<ReferenceKey> {
        None
    }
    fn is_alternative(&self, _: ReferenceKey, _: Range) -> bool {
        false
    }
    fn place(&self) -> Vec3 {
        Vec3::ZERO
    }
    fn place_of(&self, _: ActorKey) -> Vec3 {
        Vec3::Y * self.distance
    }
    fn believed_place(&self) -> Vec3 {
        Vec3::Y * self.distance
    }
    fn width(&self) -> f32 {
        40.0
    }
    fn scale(&self) -> f32 {
        1.0
    }
    fn heading(&self) -> f32 {
        0.0
    }
    fn look_heading(&self) -> Option<f32> {
        Some(0.0)
    }
    fn aim_heading(&self) -> f32 {
        0.0
    }
    fn muzzle_heading(&self) -> f32 {
        0.0
    }
    fn turned(&self, way: Vec3) -> Vec3 {
        way
    }
    fn is_moved_by_animation(&self) -> bool {
        false
    }
    fn is_pathing(&self) -> bool {
        false
    }
    fn wants_to_run(&self) -> bool {
        false
    }
    fn can_strafe(&self) -> bool {
        true
    }
    fn is_lame(&self) -> bool {
        false
    }
    fn minds_hurt_limbs(&self) -> bool {
        false
    }
    fn is_hurt(&self, _: Link<ActorValue>) -> bool {
        false
    }
    fn speed(&self) -> f32 {
        0.0
    }
    fn speed_of(&self, _: ActorKey) -> f32 {
        0.0
    }
    fn side_speed(&self, _: bool) -> f32 {
        100.0
    }
    fn renew_path(&mut self) {
        self.did("looks for a new path");
    }
    fn distance_squared(&self, _: ActorKey) -> f32 {
        self.distance * self.distance
    }
    fn blow_distance_squared(&self, _: ActorKey) -> f32 {
        self.distance * self.distance
    }
    fn blow_distance_squared_from(&self, place: Vec3, _: ActorKey, target_place: Vec3) -> f32 {
        (target_place - place).length_squared()
    }
    fn expected_distance_squared(&self, _: ActorKey, _: f32) -> f32 {
        self.distance * self.distance
    }
    fn extents(&self, _: ActorKey) -> f32 {
        50.0
    }
    fn distance_wanted_by_target(&self) -> f32 {
        0.0
    }
    fn approach_speed(&self, _: ActorKey) -> f32 {
        0.0
    }
    fn goes_away(&self, _: ActorKey) -> bool {
        false
    }
    fn expected_stand(&self, _: f32) -> (Vec3, f32) {
        (Vec3::ZERO, 0.0)
    }
    fn expected_place(&self, target: ActorKey, _: f32) -> Vec3 {
        self.place_of(target)
    }
    fn aims_toward(&self, _: Vec3, _: f32) -> bool {
        true
    }
    fn faces(&self, _: Vec3, _: f32) -> bool {
        true
    }
    fn strikes_toward(&self, _: ActorKey, _: Option<&Attack>, _: f32) -> bool {
        true
    }
    fn would_strike_toward(&self, _: (Vec3, f32), _: ActorKey, _: Vec3, _: &Attack, _: f32) -> bool {
        true
    }
    fn is_struck_toward(&self) -> bool {
        true
    }
    fn will_be_struck(&self, _: ActorKey) -> bool {
        self.will_be_struck
    }
    fn will_stagger(&self, _: ActorKey) -> bool {
        self.will_be_struck
    }
    fn seconds_until_struck(&self, _: ActorKey) -> f32 {
        self.seconds_until_struck
    }
    fn target_strike_state(&self) -> AttackState {
        self.target_strike
    }
    fn is_target_blocking(&self) -> bool {
        false
    }
    fn does_target_strike(&self) -> bool {
        true
    }
    fn is_target_helpless(&self) -> bool {
        false
    }
    fn is_danger_ahead(&self, _: f32) -> bool {
        self.is_danger_ahead
    }
    fn attacks(&self) -> Vec<(Name, Attack)> {
        self.attacks.clone()
    }
    fn animations(&self) -> u64 {
        1
    }
    fn strike_clips(&self) -> Option<Vec<StrikeClip>> {
        Some(self.clips.clone())
    }
    fn reach_with(&self, _: Object) -> f32 {
        100.0
    }
    fn strike_speed(&self, _: Object, _: EquipIndex) -> f32 {
        1.0
    }
    fn has_action_points(&self) -> bool {
        true
    }
    fn action_points_for(&self, _: &Attack, _: EquipIndex) -> f32 {
        0.0
    }
    fn damage_per_second(&self) -> f32 {
        8.0
    }
    fn hurt_target(&mut self, damage: f32) {
        self.did(format!("hurts for {damage}"));
    }
    fn is_target_fleeing(&self) -> bool {
        false
    }
    fn may_be_at(&self, _: Vec3) -> bool {
        true
    }
    fn straight_goal(&self, path: &StraightPath, _: PlaceChecks) -> Option<Vec3> {
        Some(path.end)
    }
    fn can_go_straight(&self, _: Vec3, _: f32, _: f32) -> bool {
        true
    }
    fn is_good_place(&self, _: Vec3, _: f32, _: PlaceChecks) -> bool {
        true
    }
    fn sees_target_from(&self, _: Vec3) -> bool {
        false
    }
    fn can_strike_across(&self, _: ActorKey, _: Vec3, _: Vec3) -> bool {
        true
    }
    fn blast_reaches(&self, _: Vec3, _: ActorKey, _: Vec3) -> bool {
        true
    }
    fn takes_second_side(&self, _: [Vec3; 2], _: f32, _: &mut Random) -> bool {
        false
    }
    fn find_shuffle(&mut self, _: Vec3, _: f32, _: &mut Random) -> Option<Shuffle> {
        None
    }
    fn shuffle(&mut self) -> bool {
        false
    }
    fn add_animated_path(&mut self, _: Vec3) -> PathKey {
        key(1)
    }
    fn add_straight_path(&mut self, _: Vec3) -> PathKey {
        self.did("walks");
        key(1)
    }
    fn add_path_to_target(&mut self) -> PathKey {
        self.did("pursues");
        key(1)
    }
    fn update_path(&mut self, _: PathKey) {}
    fn path_state(&self, _: PathKey) -> (PathState, bool) {
        (self.path, false)
    }
    fn remove_path(&mut self, _: PathKey) {
        self.did("stops walking");
    }
    fn cover_call(&self, _: SuppressionKey) -> Option<CoverCall> {
        Some(CoverCall::Asks { is_own: false, is_only_question: false })
    }
    fn cover_score(&self, _: SuppressionKey, _: Vec3) -> f32 {
        1.0
    }
    fn offer_cover(&mut self, _: SuppressionKey, score: f32) {
        self.did(format!("offers {score}"));
    }
    fn begin_cover(&mut self, _: SuppressionKey) {
        self.did("covers");
    }
}
