//! Our trees with our attacks, for somebody in a made-up fight.

use std::{cell::RefCell, convert::Infallible};

use f4_ai::combat::{
    aim::{Aim, AimFlags, Manner, Shot, motion::Act},
    attacks::{
        Archive, AttackState, Combatant, CoverCall, EquipIndex, GunState, Memory, Question, Rules, Shuffle, StrikeClip,
        Task,
    },
    board::{Board, SuppressionKey, keys},
    controller::{AimKey, KeptKey, Line, PathKey, PlaceChecks, Stance, StraightPath, Thing},
    events::{Event, PathState},
    formulas::{
        Range, Temper,
        guns::{Gun, Shooter},
        melee::{self, BashTarget, Guard, MeleeTarget, Striker},
    },
    state::{CourageSettings, Place, State},
    tree::{
        Claiming, Forest, Here, Holds, Kind, Machine, Mind, Moment, Next, Node, Priority, Thread, Together,
        outline::{self, Outline, Words},
    },
    weapons::{Item, Object, Ranges},
};
use f4_core::{name::Name, random::Random};
use f4_formats::{Result, plugin::Header};
use f4_forms::{
    Any, FormId, Forms, Link,
    actor_value::ActorValue,
    combat::{CombatStyle, EquipSlot},
    equipment::{Ammo, WeaponStats},
    load_order::{Plugin, Slot},
    person::Attack,
};
use f4_save::{Reader, Writer};
use f4_world::{
    ActorKey, ReferenceKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;
use slotmap::{Key, KeyData};

use crate::{
    buffers::{our_load, our_save},
    scene::{CoverEvent, FIGHTER, FIRST_LIMB, FIRST_SLOT, FISTS, OTHERS, PLAYER, SLOTS, Scene, slot},
};

/// The trees that this is about. The others are only waiting.
pub const TREES: [&str; 9] =
    ["Action", "ActionEquipmentSelector", "Gun", "Bow", "Grenade", "Throw", "Melee", "Block", "LowCombat"];

/// Made-up trees in which somebody attacks while something else uses their legs, and how much that matters.
pub const WALKING: [(&str, Priority); 2] = [("WalkSlowly", Priority::Low), ("WalkFast", Priority::Medium)];
/// The name of the legs, for those who want to use them.
pub const LEGS: &str = "Movement";

/// A task of a tree: one of ours, or one that nobody comes to.
pub enum AnyTask {
    Attack(Task),
    Other(&'static str),
}

/// A question of a tree: one of ours, or one of another slice.
pub enum AnyQuestion {
    Attack(Question),
    Other(&'static str),
}

/// Keys that say which number something has.
fn key<K: From<KeyData>>(number: usize) -> K {
    KeyData::from_ffi(1 << 32 | number as u64).into()
}

fn number(key: impl Key) -> usize {
    key.data().as_ffi() as u32 as usize
}

/// The one who attacks.
pub fn fighter() -> ActorKey {
    key(FIGHTER)
}

/// Somebody in the fight.
pub struct Person {
    pub scene: Scene,
    state: State,
    board: Board,
    group: Board,
    ranges: Ranges,
    /// All aims that there were, in the order in which they came.
    pub aims: Vec<Option<Aim>>,
    paths: usize,
    forms: Forms,
}

impl Person {
    /// Takes in what the scene says now.
    pub fn renew(&mut self) {
        let clock = self.scene.clock();
        self.state.target = self.scene.sight();
        self.state.past.attacked_at = self.scene.attacked_at();
        let nowhere = Place { position: Vec3::ZERO, space: None };
        self.state.reach.forget_targets();
        let distance = self.scene.unreachable_distance();
        for other in OTHERS {
            self.state.reach.set(key(other), nowhere, distance, clock);
        }
        self.ranges = self.scene.ranges();
        for (number, aim) in self.aims.iter_mut().enumerate() {
            if let Some(Aim { manner: Manner::Shoot(shooting), .. }) = aim {
                shooting.blocked_at = self.scene.blocked_at(number + 1);
            }
        }
    }
}

fn index(index: Option<EquipIndex>) -> u32 {
    index.map_or(0, |EquipIndex(index)| index)
}

impl Combatant for Person {
    fn target(&self) -> Option<ActorKey> {
        Some(key(self.scene.target))
    }
    fn last_target(&self) -> Option<ActorKey> {
        Some(key(self.scene.last_target))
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
    fn seconds_in_fight(&self, clock: Clock) -> f32 {
        TimeStamp::now(Clock::default()).elapsed(clock)
    }
    fn is_player(&self, who: ActorKey) -> bool {
        number(who) == PLAYER
    }
    fn target_count(&self) -> usize {
        self.scene.targets().len()
    }
    fn targets(&self) -> Vec<ActorKey> {
        self.scene.targets().into_iter().map(key).collect()
    }
    fn knows(&self, target: ActorKey) -> bool {
        self.scene.yes(80, "knows", &[number(target) as u64])
    }
    fn seconds_since_target_attacked(&self, _: Clock) -> f32 {
        self.scene.number([0.0, 8.0], "target attacked", &[])
    }
    fn set_target(&mut self, target: ActorKey) {
        self.scene.target = number(target);
        self.scene.did(format!("fights {}", number(target)));
    }
    fn begin_shooting(&mut self) {
        self.scene.did("shoots");
    }
    fn say(&mut self, line: Line) {
        self.scene.did(format!("says {}", line as u32));
    }

    fn temper(&self) -> Temper {
        self.scene.temper
    }
    fn style(&self) -> &CombatStyle {
        &self.scene.style
    }
    fn attacker(&self, _: Clock) -> melee::Attacker {
        self.scene.attacker()
    }
    fn melee_target(&self) -> MeleeTarget {
        self.scene.melee_target()
    }
    fn bash_target(&self) -> BashTarget {
        self.scene.bash_target()
    }
    fn guard(&self, target: ActorKey) -> Guard {
        self.scene.guard(number(target))
    }
    fn striker(&self) -> Striker {
        self.scene.striker()
    }
    fn has_shield(&self) -> bool {
        self.scene.yes(50, "has shield", &[])
    }

    fn item(&self, item: KeptKey) -> Option<&Item> {
        Some(&self.scene.items[number(item) - 1].item)
    }
    fn item_for(&self, place: usize) -> Option<KeptKey> {
        self.scene.item_for(place).map(|item| key(item + 1))
    }
    fn ranges(&self) -> &Ranges {
        &self.ranges
    }
    fn slot_of_place(&self, place: usize) -> Option<Link<EquipSlot>> {
        Some(slot(place))
    }
    fn index_of_slot(&self, slot: Link<EquipSlot>) -> Option<EquipIndex> {
        Some(EquipIndex(slot.id.0 - FIRST_SLOT))
    }
    fn forms(&self) -> &Forms {
        &self.forms
    }
    fn can_equip(&self, item: Option<KeptKey>, place: usize, _: Clock) -> bool {
        self.scene.can_equip(item.map(|item| number(item) - 1), place)
    }
    fn note_equipped(&mut self, item: Option<KeptKey>, place: usize, _: Clock) {
        let item = item.map_or(0, number);
        self.scene.did(format!("has {item} in {place}"));
    }
    fn is_noted(&self, item: KeptKey) -> bool {
        self.scene.is_noted(number(item) - 1)
    }
    fn notes_object(&self, object: Object) -> bool {
        self.scene.yes(50, "notes", &[object.form.id.0.into()])
    }
    fn count(&self, object: Object) -> u32 {
        1 + u32::from(self.scene.yes(50, "count", &[object.form.id.0.into()]))
    }
    fn is_bare_hand(&self, object: Object) -> bool {
        object.form.id.0 == FISTS && self.stats(object).is_some()
    }
    fn held_in(&self, slot: Option<Link<EquipSlot>>) -> Option<Object> {
        self.scene.held_in((slot?.id.0 - FIRST_SLOT) as usize)
    }
    fn take(&mut self, object: Object, slot: Option<Link<EquipSlot>>) -> bool {
        let id = object.form.id.0;
        self.scene.did(format!("takes {id:#x} into {:#x}", slot.unwrap().id.0));
        self.scene.yes(90, "takes", &[id.into()])
    }
    fn lay_down(&mut self, slot: Option<Link<EquipSlot>>) -> bool {
        self.scene.did(format!("lays down {:#x}", slot.unwrap().id.0));
        self.scene.yes(90, "lays down", &[])
    }
    fn ready_spell(&mut self, spell: Link<Any>, slot: Option<Link<EquipSlot>>) {
        self.scene.did(format!("readies {:#x} in {:#x}", spell.id.0, slot.unwrap().id.0));
    }
    fn is_equipping(&self) -> bool {
        self.scene.yes(20, "is equipping", &[]) || self.scene.yes(20, "is loading weapons", &[])
    }
    fn draw(&mut self) {
        self.scene.did("draws");
    }
    fn has_drawn(&self) -> bool {
        self.scene.number([0.0, 7.99], "weapon state", &[]) >= 3.0
    }

    fn stats(&self, weapon: Object) -> Option<WeaponStats> {
        self.scene.made(weapon.form)?.stats
    }
    fn gun(&self, weapon: Object) -> Gun {
        self.scene.gun(weapon.form)
    }
    fn shooter(&self, _: Object, _: EquipIndex) -> Shooter {
        self.scene.shooter()
    }
    fn shot(&self, weapon: Object, _: Option<Link<Ammo>>, _: EquipIndex, range: f32) -> Option<Shot> {
        Some(Shot { range, ..self.scene.made(weapon.form)?.flight? })
    }
    fn blast_distance(&self, weapon: Object, _: Option<Link<Ammo>>, strength: f32) -> Option<f32> {
        Some(self.scene.made(weapon.form)?.explosion?.distance_of_power(strength))
    }
    fn farthest_shot(&self, shot: &Shot) -> f32 {
        self.scene.number([2000.0, 5000.0], "farthest shot", &[shot.projectile.unwrap().id.0.into()])
    }
    fn spread_per_shot(&self, index: EquipIndex) -> Option<f32> {
        self.scene.spread_per_shot(index)
    }
    fn bullets(&self, index: EquipIndex) -> u32 {
        self.scene.bullets(index)
    }
    fn loaded_part(&self, index: EquipIndex) -> f32 {
        self.scene.loaded_part(index)
    }
    fn spends(&self, weapon: Object) -> bool {
        self.scene.yes(50, "spends", &[weapon.form.id.0.into()])
    }
    fn is_clever(&self) -> bool {
        self.scene.yes(80, "is clever", &[])
    }

    fn can_shoot(&self, EquipIndex(index): EquipIndex) -> bool {
        self.scene.yes(92, "can shoot", &[index.into()])
    }
    fn can_throw(&self, EquipIndex(index): EquipIndex) -> bool {
        self.scene.yes(92, "can throw", &[index.into()])
    }
    fn can_strike(&self) -> bool {
        self.scene.yes(92, "can strike", &[])
    }
    fn can_bash(&self) -> bool {
        self.scene.yes(92, "can bash", &[])
    }
    fn can_parry(&self) -> bool {
        self.scene.yes(92, "can parry", &[])
    }
    fn attack_state(&self, index: EquipIndex) -> AttackState {
        self.scene.attack_state(index)
    }
    fn set_attack_state(&mut self, EquipIndex(index): EquipIndex, state: AttackState) {
        self.scene.did(format!("attack state {} of {index}", state as u32));
    }
    fn strike_state(&self) -> AttackState {
        self.scene.strike_state(FIGHTER)
    }
    fn is_attacking(&self, index: Option<EquipIndex>) -> bool {
        match index {
            Some(EquipIndex(index)) => self.scene.yes(92, "is attacking with", &[index.into()]),
            None => self.scene.yes(20, "is attacking", &[]),
        }
    }
    fn is_starting_attack(&self) -> bool {
        self.scene.yes(8, "is starting", &[])
    }
    fn is_firing_blindly(&self) -> bool {
        self.scene.yes(15, "is blind", &[])
    }
    fn is_kept_from_attacking(&self) -> bool {
        self.scene.yes(5, "is kept", &[])
    }
    fn is_bashing(&self) -> bool {
        self.scene.yes_for_long(20, "is bashing", &[])
    }
    fn is_blocking(&self) -> bool {
        self.scene.yes(60, "is blocking", &[FIGHTER as u64])
    }
    fn stance(&self) -> Stance {
        self.scene.stance_of_fight()
    }
    fn is_in_cover(&self) -> bool {
        (2..=5).contains(&self.scene.stance())
    }
    fn is_covering(&self) -> bool {
        self.scene.yes(30, "is covering", &[])
    }
    fn gun_state(&self) -> GunState {
        self.scene.gun_state()
    }
    fn can_hold_gun(&self, state: GunState) -> bool {
        self.scene.yes(60, "can hold", &[state as u64])
    }
    fn hold_gun(&mut self, state: GunState) {
        self.scene.did(format!("holds the gun as {}", state as u32));
    }

    fn act(&mut self, act: Act, place: Option<EquipIndex>) -> bool {
        self.scene.act(act as u32, index(place))
    }
    fn can_act(&self, act: Act) -> bool {
        self.scene.yes(85, "can act", &[act as u64])
    }
    fn strike(&mut self, event: Name, EquipIndex(index): EquipIndex) -> bool {
        self.scene.strike(&event, index)
    }
    fn strike_specially(&mut self, EquipIndex(index): EquipIndex) -> bool {
        self.scene.did(format!("strikes specially with {index}"));
        self.scene.yes(80, "strikes specially", &[])
    }
    fn seconds_until(&self, act: Act, _: EquipIndex, _: Name) -> Option<f32> {
        let about = [act as u64];
        let found = self.scene.yes(85, "has animation", &about) && self.scene.yes(80, "has event", &about);
        found.then(|| self.scene.event_seconds(act as u32))
    }

    fn add_aim(&mut self, aim: Aim) -> AimKey {
        self.aims.push(Some(aim));
        key(self.aims.len())
    }
    fn remove_aim(&mut self, aim: AimKey) {
        self.scene.did(format!("aim {} ends", number(aim)));
        self.aims[number(aim) - 1] = None;
    }
    fn aim(&self, aim: AimKey) -> Option<&Aim> {
        self.aims[number(aim) - 1].as_ref()
    }
    fn aim_mut(&mut self, aim: AimKey) -> Option<&mut Aim> {
        self.aims[number(aim) - 1].as_mut()
    }
    fn update_aim(&mut self, aim: AimKey, _: &mut Random, _: Clock) {
        let about = number(aim) as u64;
        self.scene.did(format!("aim {about} is updated"));
        let (place, goal) = (self.scene.vector(900.0, "aim", &[about]), self.scene.vector(900.0, "goal", &[about]));
        let seconds = self.scene.number([0.0, 2.0], "flight", &[about]);
        let aim = self.aim_mut(aim).unwrap();
        aim.place = place;
        aim.flags.insert(AimFlags::ACTIVE);
        if let Manner::Shoot(shooting) = &mut aim.manner {
            (shooting.target_place, shooting.flight_time) = (goal, seconds);
        }
    }
    fn can_hit(&mut self, aim: AimKey, degrees: f32, _: &mut Random, _: Clock) -> bool {
        self.scene.can_hit(number(aim), degrees)
    }
    fn can_hit_other(&mut self, aim: AimKey, other: ReferenceKey, _: &mut Random, _: Clock) -> bool {
        self.scene.yes(80, "can hit other", &[number(aim) as u64, number(other) as u64])
    }
    fn is_in_range(&mut self, aim: AimKey, _: &mut Random, _: Clock) -> bool {
        self.scene.yes(90, "in range", &[number(aim) as u64])
    }
    fn is_in_arc(&mut self, aim: AimKey, degrees: f32, _: &mut Random, _: Clock) -> bool {
        self.scene.yes(80, "in arc", &[number(aim) as u64, degrees.to_bits().into()])
    }
    fn find_alternative(&self, range: Range) -> Option<ReferenceKey> {
        let other = self.scene.alternative()?;
        let bits = [range.min, range.max].map(|limit| limit.to_bits().into());
        self.scene.yes(80, "range", &bits).then(|| key(other))
    }
    fn is_alternative(&self, other: ReferenceKey, range: Range) -> bool {
        let bits = [range.min, range.max].map(|limit| limit.to_bits().into());
        self.scene.yes(80, "is alternative", &[number(other) as u64, bits[0], bits[1]])
    }

    fn place(&self) -> Vec3 {
        self.scene.place_of(FIGHTER)
    }
    fn place_of(&self, target: ActorKey) -> Vec3 {
        self.scene.place_of(number(target))
    }
    fn believed_place(&self) -> Vec3 {
        self.scene.vector(900.0, "believed", &[])
    }
    fn width(&self) -> f32 {
        self.scene.number([20.0, 80.0], "width", &[])
    }
    fn scale(&self) -> f32 {
        self.scene.number([0.5, 2.0], "scale", &[])
    }
    fn heading(&self) -> f32 {
        self.scene.number([0.0, 6.0], "heading", &[])
    }
    fn look_heading(&self) -> Option<f32> {
        self.scene.look_heading()
    }
    fn aim_heading(&self) -> f32 {
        self.scene.number([0.0, 1.5], "aim heading", &[])
    }
    fn muzzle_heading(&self) -> f32 {
        self.scene.number([0.0, 1.5], "muzzle heading", &[])
    }
    fn turned(&self, way: Vec3) -> Vec3 {
        self.scene.turned(way)
    }
    fn is_moved_by_animation(&self) -> bool {
        self.scene.yes(25, "is animated", &[FIGHTER as u64])
    }
    fn is_pathing(&self) -> bool {
        self.scene.yes(50, "is pathing", &[])
    }
    fn wants_to_run(&self) -> bool {
        self.scene.number([0.0, 7.99], "wanted speed", &[]) >= 4.0
    }
    fn can_strafe(&self) -> bool {
        self.scene.yes(92, "can strafe", &[])
    }
    fn is_lame(&self) -> bool {
        self.scene.yes(8, "is lame", &[])
    }
    fn minds_hurt_limbs(&self) -> bool {
        self.scene.yes(60, "race minds", &[])
    }
    fn is_hurt(&self, limb: Link<ActorValue>) -> bool {
        self.scene.yes(50, "is hurt", &[limb.id.0.into()])
    }
    fn speed(&self) -> f32 {
        self.speed_of(key(FIGHTER))
    }
    fn speed_of(&self, target: ActorKey) -> f32 {
        self.scene.number([0.0, 200.0], "speed", &[number(target) as u64])
    }
    fn side_speed(&self, is_right: bool) -> f32 {
        self.scene.number([50.0, 200.0], "side speed", &[if is_right { 3 } else { 2 }])
    }
    fn renew_path(&mut self) {
        self.scene.did("looks for a new path");
    }

    fn distance_squared(&self, target: ActorKey) -> f32 {
        self.scene.distance_squared(number(target))
    }
    fn blow_distance_squared(&self, target: ActorKey) -> f32 {
        self.scene.blow_distance_squared(number(target))
    }
    fn blow_distance_squared_from(&self, place: Vec3, target: ActorKey, target_place: Vec3) -> f32 {
        ASKED.with_borrow_mut(|asked| {
            asked.push(("blow distance", [place.to_array(), target_place.to_array()].concat()));
        });
        self.scene.number([0.0, 250.0], "expected blow distance", &[number(target) as u64]).powi(2)
    }
    fn expected_distance_squared(&self, _: ActorKey, seconds: f32) -> f32 {
        self.scene.number([0.0, 500.0], "expected distance", &[seconds.to_bits().into()]).powi(2)
    }
    fn extents(&self, target: ActorKey) -> f32 {
        self.scene.number([20.0, 90.0], "extents", &[number(target) as u64])
    }
    fn distance_wanted_by_target(&self) -> f32 {
        self.scene.number([0.0, 1500.0], "wanted", &[])
    }
    fn approach_speed(&self, _: ActorKey) -> f32 {
        self.scene.number([-300.0, 300.0], "approach", &[])
    }
    fn goes_away(&self, target: ActorKey) -> bool {
        self.scene.yes(50, "goes away", &[number(target) as u64])
    }
    fn expected_stand(&self, seconds: f32) -> (Vec3, f32) {
        ask("stand", [seconds]);
        (self.place() + self.scene.vector(90.0, "stand", &[]), self.scene.number([0.0, 6.0], "stand heading", &[]))
    }
    fn expected_place(&self, target: ActorKey, seconds: f32) -> Vec3 {
        ask("expected place", [seconds]);
        self.scene.vector(200.0, "expected place", &[number(target) as u64])
    }
    fn aims_toward(&self, _: Vec3, cone: f32) -> bool {
        self.scene.yes(92, "aims toward", &[cone.to_bits().into()])
    }
    fn faces(&self, _: Vec3, cone: f32) -> bool {
        self.scene.yes(40, "faces", &[cone.to_bits().into()])
    }

    fn strikes_toward(&self, target: ActorKey, attack: Option<&Attack>, factor: f32) -> bool {
        let angle = attack.map_or(0, |attack| attack.recovery_seconds.to_bits());
        self.scene.yes(85, "strikes toward", &[1, number(target) as u64, angle.into(), factor.to_bits().into()])
    }
    fn would_strike_toward(
        &self,
        (place, heading): (Vec3, f32),
        target: ActorKey,
        target_place: Vec3,
        attack: &Attack,
        factor: f32,
    ) -> bool {
        let places = [place.to_array(), [0.0, 0.0, heading], target_place.to_array()].concat();
        ASKED.with_borrow_mut(|asked| asked.push(("would strike", places)));
        let about = [number(target) as u64, attack.recovery_seconds.to_bits().into(), factor.to_bits().into()];
        self.scene.yes(85, "would strike", &about)
    }
    fn is_struck_toward(&self) -> bool {
        self.scene.yes(85, "strikes toward", &[self.scene.target as u64, 1, 0, 1.0_f32.to_bits().into()])
    }
    fn will_be_struck(&self, by: ActorKey) -> bool {
        self.scene.yes_for_long(50, "will be struck", &[number(by) as u64])
    }
    fn will_stagger(&self, by: ActorKey) -> bool {
        self.scene.yes(50, "will stagger", &[number(by) as u64])
    }
    fn seconds_until_struck(&self, by: ActorKey) -> f32 {
        self.scene.number([0.1, 1.2], "until struck", &[number(by) as u64])
    }
    fn target_strike_state(&self) -> AttackState {
        self.scene.strike_state(self.scene.target)
    }
    fn is_target_blocking(&self) -> bool {
        self.scene.yes(60, "is blocking", &[self.scene.target as u64])
    }
    fn does_target_strike(&self) -> bool {
        self.scene.yes(85, "target strikes", &[])
    }
    fn is_target_helpless(&self) -> bool {
        self.scene.yes(20, "target helpless", &[])
    }
    fn is_danger_ahead(&self, cone: f32) -> bool {
        assert_eq!(cone, std::f32::consts::FRAC_PI_2);
        self.scene.dangers().contains(&true)
    }

    fn attacks(&self) -> Vec<(Name, Attack)> {
        self.scene.attacks.clone()
    }
    fn animations(&self) -> u64 {
        self.scene.animations()
    }
    fn strike_clips(&self) -> Option<Vec<StrikeClip>> {
        self.scene.strike_clips()
    }
    fn reach_with(&self, object: Object) -> f32 {
        self.scene.number([50.0, 300.0], "reach with", &[object.form.id.0.into()])
    }
    fn strike_speed(&self, object: Object, _: EquipIndex) -> f32 {
        // For what is no weapon, the original asks about nothing.
        let id = if self.stats(object).is_some() { object.form.id.0 } else { 0 };
        self.scene.number([-0.2, 2.0], "strike speed", &[id.into()])
    }
    fn has_action_points(&self) -> bool {
        self.scene.yes(70, "has points", &[])
    }
    fn action_points_for(&self, attack: &Attack, _: EquipIndex) -> f32 {
        let about = attack.recovery_seconds.to_bits().into();
        if self.scene.yes(50, "costs points", &[about]) { 5.0 } else { 0.0 }
    }
    fn damage_per_second(&self) -> f32 {
        self.scene.number([1.0, 50.0], "damage", &[])
    }
    fn hurt_target(&mut self, damage: f32) {
        self.scene.did(format!("hurts for {damage}"));
    }
    fn is_target_fleeing(&self) -> bool {
        self.scene.yes(50, "target flees", &[])
    }

    fn may_be_at(&self, place: Vec3) -> bool {
        ask("may be at", place.to_array());
        self.scene.yes(92, "may be at", &[])
    }
    fn straight_goal(&self, path: &StraightPath, checks: PlaceChecks) -> Option<Vec3> {
        let StraightPath { start, end, speed, min_distance } = *path;
        assert_eq!(start, self.place());
        ask("straight", end.to_array().into_iter().chain([speed, min_distance, checks.bits() as f32]));
        self.scene.straight_goal(end)
    }
    fn can_go_straight(&self, to: Vec3, speed: f32, min_distance: f32) -> bool {
        ask("go straight", to.to_array().into_iter().chain([speed, min_distance]));
        self.scene.yes(85, "can go", &[])
    }
    fn is_good_place(&self, place: Vec3, seconds: f32, checks: PlaceChecks) -> bool {
        ask("good place", place.to_array().into_iter().chain([seconds, checks.bits() as f32]));
        self.scene.yes(80, "is good", &[])
    }
    fn sees_target_from(&self, place: Vec3) -> bool {
        ask("sees from", place.to_array());
        // Another answer for each time, so that both sides are tried.
        self.scene.yes(30, "sees from", &[ASKED.with_borrow(Vec::len) as u64])
    }
    fn can_strike_across(&self, target: ActorKey, from: Vec3, to: Vec3) -> bool {
        let torso = |who: usize| self.scene.vector(50.0, "torso", &[who as u64]);
        let ends = [from + torso(FIGHTER), to + torso(number(target))];
        ask("across", ends.iter().flat_map(|end| end.to_array()));
        self.scene.yes(85, "across", &[])
    }
    fn blast_reaches(&self, from: Vec3, target: ActorKey, place: Vec3) -> bool {
        ask("blast", [from, place].iter().flat_map(|end| end.to_array()));
        self.scene.yes(85, "blast", &[number(target) as u64])
    }
    fn takes_second_side(&self, [first, second]: [Vec3; 2], probability: f32, random: &mut Random) -> bool {
        ask("sides", [first, second].iter().flat_map(|side| side.to_array()));
        random.unit() <= probability
    }

    fn find_shuffle(&mut self, way: Vec3, min_distance: f32, random: &mut Random) -> Option<Shuffle> {
        ask("shuffle", way.to_array().into_iter().chain([min_distance, way.length()]));
        // An idle is chosen.
        random.unit();
        let goal = self.scene.vector(300.0, "shuffle", &[]);
        let seconds = self.scene.number([0.1, 2.0], "shuffle seconds", &[]);
        self.scene.yes(80, "finds shuffle", &[]).then_some(Shuffle { goal, seconds })
    }
    fn shuffle(&mut self) -> bool {
        self.scene.did("shuffles");
        self.scene.yes(85, "shuffles", &[])
    }
    fn add_animated_path(&mut self, goal: Vec3) -> PathKey {
        ask("animated path", goal.to_array());
        self.paths += 2;
        key(self.paths + 1)
    }
    fn add_straight_path(&mut self, goal: Vec3) -> PathKey {
        ask("straight path", goal.to_array());
        self.paths += 2;
        self.scene.did(format!("path {} starts", self.paths));
        key(self.paths)
    }
    fn add_path_to_target(&mut self) -> PathKey {
        self.paths += 2;
        self.scene.did(format!("path {} starts", self.paths));
        key(self.paths)
    }
    fn update_path(&mut self, path: PathKey) {
        self.scene.did(format!("path {} goes on", number(path)));
    }
    fn path_state(&self, path: PathKey) -> (PathState, bool) {
        (self.scene.path_state(number(path)), number(path) % 2 == 1)
    }
    fn remove_path(&mut self, path: PathKey) {
        self.scene.did(format!("path {} ends", number(path)));
    }

    fn cover_call(&self, _: SuppressionKey) -> Option<CoverCall> {
        let CoverEvent { begins, is_own, is_only_question } = self.scene.cover_event();
        Some(if begins { CoverCall::Begins } else { CoverCall::Asks { is_own, is_only_question } })
    }
    fn cover_score(&self, _: SuppressionKey, aim: Vec3) -> f32 {
        ask("score", aim.to_array());
        self.scene.number([-1.0, 3.0], "score", &[])
    }
    fn offer_cover(&mut self, _: SuppressionKey, score: f32) {
        self.scene.did(format!("offers {score}"));
    }
    fn begin_cover(&mut self, _: SuppressionKey) {
        self.scene.did("begins to cover");
    }
}

thread_local! {
    /// What was asked about, as questions do not change who is asked.
    pub static ASKED: RefCell<Vec<(&'static str, Vec<f32>)>> = const { RefCell::new(Vec::new()) };
}

fn ask(what: &'static str, about: impl IntoIterator<Item = f32>) {
    ASKED.with_borrow_mut(|asked| asked.push((what, about.into_iter().collect())));
}

/// Writes the numbers of things and forms.
pub struct Numbers;

impl Archive for Numbers {
    fn save_thing(&mut self, thing: Option<Thing>, writer: &mut Writer<'_>) {
        let number = match thing {
            None => 0,
            Some(Thing::Aim(aim)) => 1000 + number(aim),
            Some(Thing::Kept(item)) => 2000 + number(item),
            Some(Thing::Path(path)) => 3000 + number(path),
            Some(_) => unreachable!("attacks have nothing else"),
        };
        writer.bytes((number as u64).to_le_bytes());
    }
    fn save_object(&mut self, object: Option<Object>, writer: &mut Writer<'_>) {
        let object = object.map_or([0; 2], |object| [object.form.id.0.into(), object.parts.unwrap_or(0)]);
        object.iter().for_each(|part: &u64| writer.bytes(part.to_le_bytes()));
    }
    fn load_thing(&mut self, reader: &mut Reader<'_>) -> Result<Option<Thing>> {
        let number = reader.read::<u64>()? as usize;
        Ok(match number / 1000 {
            0 => None,
            1 => Some(Thing::Aim(key(number - 1000))),
            2 => Some(Thing::Kept(key(number - 2000))),
            _ => Some(Thing::Path(key(number - 3000))),
        })
    }
    fn load_object(&mut self, reader: &mut Reader<'_>) -> Result<Option<Object>> {
        let [form, parts]: [u64; 2] = [reader.read()?, reader.read()?];
        let object = Object { form: Link::new(FormId(form as u32)), parts: Some(parts).filter(|parts| *parts != 0) };
        Ok((form != 0).then_some(object))
    }
}

/// Lets the trees ask and do things.
pub struct Fighting {
    pub person: Person,
    rules: Rules,
}

impl Mind for Fighting {
    type Task = AnyTask;
    type Question = AnyQuestion;
    type Memory = Memory;
    type Event = Event;

    fn test(&mut self, question: &AnyQuestion, here: &mut Here<'_, Self>) -> bool {
        match question {
            AnyQuestion::Attack(question) => question.test(&self.rules, &mut self.person, here),
            AnyQuestion::Other(name) => self.person.scene.yes(20, name, &[]),
        }
    }
    fn choice(&mut self, question: &AnyQuestion, here: &mut Here<'_, Self>) -> u32 {
        match question {
            AnyQuestion::Attack(question) => question.choice(&self.rules, &mut self.person, here),
            AnyQuestion::Other("CombatInventory::GetEquipSlotCount") => self.person.scene.place_count(),
            AnyQuestion::Other(name) => panic!("nobody asks for {name}"),
        }
    }
    fn amount(&mut self, question: &AnyQuestion, here: &mut Here<'_, Self>) -> f32 {
        match question {
            AnyQuestion::Attack(question) => question.amount(&self.rules, &mut self.person, here),
            AnyQuestion::Other(name) => panic!("nobody asks for {name}"),
        }
    }
    fn enter(&mut self, task: &AnyTask, here: &mut Here<'_, Self>) -> (Memory, Next) {
        ours(task).enter(&self.rules, &mut self.person, here)
    }
    fn update(&mut self, task: &AnyTask, memory: &mut Memory, here: &mut Here<'_, Self>) -> Next {
        ours(task).update(memory, &self.rules, &mut self.person, here)
    }
    fn exit(&mut self, task: &AnyTask, memory: Memory, here: &mut Here<'_, Self>) {
        ours(task).exit(memory, &self.rules, &mut self.person, here);
    }
    fn enter_context(&mut self, task: &AnyTask, here: &mut Here<'_, Self>) -> (Memory, Holds) {
        ours(task).enter_context(&self.rules, &mut self.person, here)
    }
    fn update_context(&mut self, task: &AnyTask, memory: &mut Memory, here: &mut Here<'_, Self>) -> Holds {
        ours(task).update_context(memory, &self.rules, &mut self.person, here)
    }
    fn hear(&mut self, task: &AnyTask, memory: &mut Memory, event: &Event, here: &mut Here<'_, Self>) {
        ours(task).hear(memory, event, &self.rules, &mut self.person, here);
    }
    fn save(&self, _: &AnyTask, memory: &Memory, clock: Clock, writer: &mut Writer<'_>) {
        memory.save(&mut Numbers, clock, writer);
    }
    fn load(&mut self, task: &AnyTask, reader: &mut Reader<'_>, here: &mut Here<'_, Self>) -> Result<Memory> {
        let clock = here.clock;
        ours(task).load(here.context().map(|memory| &*memory), &self.person, &self.rules, &mut Numbers, clock, reader)
    }
}

fn ours(task: &AnyTask) -> Task {
    match task {
        AnyTask::Attack(task) => *task,
        AnyTask::Other(name) => panic!("nobody comes to {name}"),
    }
}

fn forest() -> Forest<AnyTask, AnyQuestion> {
    let of_the_game = outline::all().into_iter().map(|(name, tree)| {
        let is_ours = TREES.iter().any(|ours| Name::new(ours) == name);
        (name, if is_ours { tree } else { waiting(&name) })
    });
    let made_up = WALKING.map(|(name, priority)| (Name::new(name), walking(name, priority)));
    let trees = of_the_game.chain(made_up).map(|(name, tree)| {
        let mut task = |_: Name, words: Words| {
            Ok::<_, Infallible>(Task::from_words(&words).map_or(AnyTask::Other(words.name), AnyTask::Attack))
        };
        let mut question = |_: Name, words: Words| {
            Ok(Question::from_words(&words).map_or(AnyQuestion::Other(words.name), AnyQuestion::Attack))
        };
        let Ok(tree) = tree.try_map(&mut task, &mut question);
        (name, tree)
    });
    Forest::new(trees.collect::<Vec<_>>()).unwrap()
}

fn node(name: &str, kind: Kind<Words, Words>, children: Vec<Outline>) -> Outline {
    Node { name: Name::new(name), value: None, kind, children }
}

/// A tree that does nothing, in the place of one that is not for attacks.
pub fn waiting(name: &str) -> Outline {
    node(&format!("Root - {name}"), Kind::Root, vec![node("Wait", Kind::Pause, Vec::new())])
}

/// Attacks while the legs are in use.
pub fn walking(name: &str, priority: Priority) -> Outline {
    let attack = node("Attack", Kind::Link(Name::new("Action")), Vec::new());
    let manner = Claiming::empty();
    let walk = vec![node("Walk", Kind::Pause, Vec::new())];
    let claim = node("Use Legs", Kind::Claim { resource: Name::new(LEGS), priority, manner }, walk);
    let both = node("Attack and Walk", Kind::Parallel(Together::empty()), vec![attack, claim]);
    node(&format!("Root - {name}"), Kind::Root, vec![both])
}

/// The forms of a made-up plugin: all slots.
fn slots(needs_both: bool) -> Forms {
    let bytes = |numbers: &[u32]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>();
    let field = |tag: &[u8; 4], numbers: &[u32]| {
        [&tag[..], &(numbers.len() as u16 * 4).to_le_bytes(), &bytes(numbers)].concat()
    };
    let record =
        |tag: &[u8; 4], id, data: &[u8]| [&tag[..], &bytes(&[data.len() as u32, 0, id, 0, 131]), data].concat();
    let mut records = record(b"TES4", 0, &[]);
    for place in 0..SLOTS {
        let data = if place == 2 {
            let parents = [3, 4].map(|parent| slot(parent).id.0);
            [field(b"PNAM", &parents), field(b"DATA", &[needs_both.into()])].concat()
        } else {
            field(b"ANAM", &[FIRST_LIMB + place as u32])
        };
        records.extend(record(b"EQUP", slot(place).id.0, &data));
    }
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &records, None).unwrap();
    forms
}

/// Everything of a case.
pub struct Ours {
    machine: Machine<Fighting>,
    forest: Forest<AnyTask, AnyQuestion>,
    pub mind: Fighting,
}

impl Ours {
    pub fn new(scene: Scene) -> Self {
        let state = State::new(&CourageSettings::default(), &mut Random::new(1), Clock::default());
        let (rules, ranges, forms) = (scene.rules, scene.ranges(), slots(scene.needs_both));
        let person = Person {
            scene,
            state,
            board: Board::default(),
            group: Board::default(),
            ranges,
            aims: Vec::new(),
            paths: 0,
            forms,
        };
        Self { machine: Machine::default(), forest: forest(), mind: Fighting { person, rules } }
    }

    fn with<R>(&mut self, action: impl FnOnce(&mut Machine<Fighting>, &mut Moment<'_, Fighting>) -> R) -> R {
        let Self { machine, forest, mind } = self;
        mind.person.renew();
        let mut random = mind.person.scene.random.clone();
        let clock = mind.person.scene.clock();
        let result = action(machine, &mut Moment { forest, clock, random: &mut random, mind });
        let scene = &mut mind.person.scene;
        scene.random = random;
        scene.asked = ASKED.take();
        let seconds = |at: TimeStamp| -at.elapsed(Clock::default());
        scene.group_threw_at = seconds(mind.person.group.value(keys::GRENADE_THROWN));
        scene.moved_at = seconds(mind.person.board.value(keys::ANIMATED_ATTACK));
        result
    }

    pub fn start(&mut self, tree: &str) {
        let root = self.forest.root(Name::new(tree)).unwrap();
        self.with(|machine, moment| machine.start(root, moment));
    }

    pub fn update(&mut self) {
        self.with(Machine::update);
    }

    pub fn stop(&mut self) {
        self.with(Machine::stop);
    }

    pub fn tell(&mut self, event: &Event) {
        self.with(|machine, moment| machine.tell(event, moment));
    }

    pub fn save(&self) -> Vec<u8> {
        let clock = self.mind.person.scene.clock();
        our_save(|writer| self.machine.save(&self.mind, &self.forest, clock, writer))
    }

    pub fn load(&mut self, data: &[u8]) {
        our_load(data, |reader| {
            self.machine = self.with(|_, moment| Machine::load(reader, moment))?;
            Ok(())
        });
    }

    /// The node that each thread is in, to show where somebody is.
    pub fn place(&self) -> Vec<Name> {
        let node = |thread: &Thread<_>| thread.path().last().map(|id| self.forest.node(id).name);
        self.machine.threads().filter_map(node).collect()
    }
}

/// What an aim of ours is now, as numbers: in the order of [`aim_numbers`](crate::original::aim_numbers).
pub fn aim_numbers(aim: &Aim) -> (Vec<u32>, Vec<f32>) {
    let purpose = format!("{:?}", aim.purpose);
    let purpose = purpose.trim_matches(|other: char| !other.is_ascii_digit()).parse().unwrap();
    let target = aim.target.map_or(0, |target| number(target) as u32);
    let mut whole = vec![target, aim.rank as u32, aim.current_rank as u32, purpose, aim.flags.bits()];
    let mut numbers = aim.place.to_array().to_vec();
    match &aim.manner {
        Manner::Shoot(shooting) => {
            whole.push(shooting.node.is_some().into());
            numbers.extend(shooting.target_place.to_array());
            numbers.extend([shooting.range.min, shooting.range.max, shooting.speed, shooting.delay]);
            numbers.extend([shooting.flight_time, shooting.fire_time, shooting.inaccuracy]);
        }
        Manner::Strike(following, near) => numbers.extend([*near, following.max_distance]),
        _ => panic!("attacks have no such aims"),
    }
    (whole, numbers)
}
