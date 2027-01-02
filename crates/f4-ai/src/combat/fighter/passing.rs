//! What a fighter cannot answer by themselves, and passes on to the world around them.
//!
//! [`Combatant`](crate::combat::attacks::Combatant), [`Mage`] and [`Parts`](crate::combat::controller::Parts) ask for a lot. Some of it a [`Warrior`](super::Warrior) has: weapons, aims, areas,
//! the group. All else is about bodies, things and places, and the world has to know it. Each of the three has a smaller
//! trait here with only that, and each method does what the one of the same name does there.
//!
//! The lists of methods stand here once. They make the traits and pass the questions on.

use std::convert::Infallible;

use f4_core::{name::Name, random::Random};
use f4_forms::{
    Any, Link,
    actor_value::ActorValue,
    combat::{CombatStyle, EquipSlot},
    equipment::{Ammo, WeaponStats},
    magic::MagicEffect,
    person::Attack,
    projectile::Projectile,
};
use f4_world::{
    ActorKey, ReferenceKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;

use crate::{
    combat::{
        aim::{Aim, Shot, motion::Act},
        attacks::{AttackState, CoverCall, EquipIndex, GunState, Shuffle, StrikeClip},
        board::SuppressionKey,
        controller::{
            AimKey, Condition, DangerReport, Fighter, KeptKey, LookAt, Mood, PathKey, PlaceChecks, Readiness,
            StanceStep, StraightPath,
        },
        events::PathState,
        formulas::{
            Range, Temper,
            guns::{Gun, Shooter},
            melee::{Attacker, BashTarget, Guard, MeleeTarget, Striker},
        },
        magic::{KnownMagic, Mage, Progress, Source, With},
        state::{ThreatId, Weighing},
        weapons::{Item, Object, Purse},
    },
    life::LifeState,
};

/// Makes the methods of a trait out of a list of those of another one.
macro_rules! declare {
    (
        $of:ident
        asks { $(fn $ask:ident($($arg:ident: $type:ty),*) $(-> $answer:ty)?;)* }
        does { $(fn $deed:ident($($with:ident: $kind:ty),*) $(-> $result:ty)?;)* }
    ) => {
        $(
            #[doc = concat!("See `", stringify!($of), "::", stringify!($ask), "`.")]
            fn $ask(&self, $($arg: $type),*) $(-> $answer)?;
        )*
        $(
            #[doc = concat!("See `", stringify!($of), "::", stringify!($deed), "`.")]
            fn $deed(&mut self, $($with: $kind),*) $(-> $result)?;
        )*
    };
}

/// Lets nobody answer, as nobody is asked.
macro_rules! never {
    (
        $of:ident
        asks { $(fn $ask:ident($($arg:ident: $type:ty),*) $(-> $answer:ty)?;)* }
        does { $(fn $deed:ident($($with:ident: $kind:ty),*) $(-> $result:ty)?;)* }
    ) => {
        $(fn $ask(&self, $(_: $type),*) $(-> $answer)? { match *self {} })*
        $(fn $deed(&mut self, $(_: $kind),*) $(-> $result)? { match *self {} })*
    };
}

/// The methods of `Combatant` that are about the body of the fighter, what they hold, and the world.
macro_rules! of_combatant {
    ($then:ident) => {
        $then! {
            Combatant
            asks {
                fn seconds_in_fight(clock: Clock) -> f32;
                fn is_player(who: ActorKey) -> bool;
                fn temper() -> Temper;
                fn style() -> &CombatStyle;
                fn attacker(clock: Clock) -> Attacker;
                fn melee_target() -> MeleeTarget;
                fn bash_target() -> BashTarget;
                fn guard(target: ActorKey) -> Guard;
                fn striker() -> Striker;
                fn has_shield() -> bool;
                fn index_of_slot(slot: Link<EquipSlot>) -> Option<EquipIndex>;
                fn count(object: Object) -> u32;
                fn is_bare_hand(object: Object) -> bool;
                fn held_in(slot: Option<Link<EquipSlot>>) -> Option<Object>;
                fn is_equipping() -> bool;
                fn has_drawn() -> bool;
                fn stats(weapon: Object) -> Option<WeaponStats>;
                fn gun(weapon: Object) -> Gun;
                fn shooter(weapon: Object, index: EquipIndex) -> Shooter;
                fn shot(weapon: Object, ammo: Option<Link<Ammo>>, index: EquipIndex, range: f32) -> Option<Shot>;
                fn blast_distance(weapon: Object, ammo: Option<Link<Ammo>>, strength: f32) -> Option<f32>;
                fn farthest_shot(shot: &Shot) -> f32;
                fn spread_per_shot(index: EquipIndex) -> Option<f32>;
                fn bullets(index: EquipIndex) -> u32;
                fn loaded_part(index: EquipIndex) -> f32;
                fn spends(weapon: Object) -> bool;
                fn is_clever() -> bool;
                fn can_shoot(index: EquipIndex) -> bool;
                fn can_throw(index: EquipIndex) -> bool;
                fn can_strike() -> bool;
                fn can_bash() -> bool;
                fn can_parry() -> bool;
                fn attack_state(index: EquipIndex) -> AttackState;
                fn strike_state() -> AttackState;
                fn is_attacking(index: Option<EquipIndex>) -> bool;
                fn is_starting_attack() -> bool;
                fn is_firing_blindly() -> bool;
                fn is_kept_from_attacking() -> bool;
                fn is_bashing() -> bool;
                fn is_blocking() -> bool;
                fn is_in_cover() -> bool;
                fn is_covering() -> bool;
                fn gun_state() -> GunState;
                fn can_hold_gun(state: GunState) -> bool;
                fn can_act(act: Act) -> bool;
                fn seconds_until(act: Act, index: EquipIndex, event: Name) -> Option<f32>;
                fn find_alternative(range: Range) -> Option<ReferenceKey>;
                fn is_alternative(other: ReferenceKey, range: Range) -> bool;
                fn place() -> Vec3;
                fn place_of(target: ActorKey) -> Vec3;
                fn width() -> f32;
                fn scale() -> f32;
                fn heading() -> f32;
                fn look_heading() -> Option<f32>;
                fn aim_heading() -> f32;
                fn muzzle_heading() -> f32;
                fn turned(way: Vec3) -> Vec3;
                fn is_moved_by_animation() -> bool;
                fn is_pathing() -> bool;
                fn wants_to_run() -> bool;
                fn can_strafe() -> bool;
                fn is_lame() -> bool;
                fn minds_hurt_limbs() -> bool;
                fn is_hurt(limb: Link<ActorValue>) -> bool;
                fn speed() -> f32;
                fn speed_of(target: ActorKey) -> f32;
                fn side_speed(is_right: bool) -> f32;
                fn distance_squared(target: ActorKey) -> f32;
                fn blow_distance_squared(target: ActorKey) -> f32;
                fn blow_distance_squared_from(place: Vec3, target: ActorKey, target_place: Vec3) -> f32;
                fn expected_distance_squared(target: ActorKey, seconds: f32) -> f32;
                fn extents(target: ActorKey) -> f32;
                fn distance_wanted_by_target() -> f32;
                fn approach_speed(target: ActorKey) -> f32;
                fn goes_away(target: ActorKey) -> bool;
                fn expected_stand(seconds: f32) -> (Vec3, f32);
                fn expected_place(target: ActorKey, seconds: f32) -> Vec3;
                fn aims_toward(place: Vec3, cone: f32) -> bool;
                fn faces(place: Vec3, cone: f32) -> bool;
                fn strikes_toward(target: ActorKey, attack: Option<&Attack>, factor: f32) -> bool;
                fn would_strike_toward(stand: (Vec3, f32), target: ActorKey, place: Vec3, attack: &Attack, factor: f32) -> bool;
                fn is_struck_toward() -> bool;
                fn will_be_struck(by: ActorKey) -> bool;
                fn will_stagger(by: ActorKey) -> bool;
                fn seconds_until_struck(by: ActorKey) -> f32;
                fn target_strike_state() -> AttackState;
                fn is_target_blocking() -> bool;
                fn does_target_strike() -> bool;
                fn is_target_helpless() -> bool;
                fn is_danger_ahead(cone: f32) -> bool;
                fn attacks() -> Vec<(Name, Attack)>;
                fn animations() -> u64;
                fn strike_clips() -> Option<Vec<StrikeClip>>;
                fn reach_with(object: Object) -> f32;
                fn strike_speed(object: Object, index: EquipIndex) -> f32;
                fn has_action_points() -> bool;
                fn action_points_for(attack: &Attack, index: EquipIndex) -> f32;
                fn damage_per_second() -> f32;
                fn is_target_fleeing() -> bool;
                fn straight_goal(path: &StraightPath, checks: PlaceChecks) -> Option<Vec3>;
                fn can_go_straight(to: Vec3, speed: f32, min_distance: f32) -> bool;
                fn is_good_place(place: Vec3, seconds: f32, checks: PlaceChecks) -> bool;
                fn sees_target_from(place: Vec3) -> bool;
                fn can_strike_across(target: ActorKey, from: Vec3, to: Vec3) -> bool;
                fn blast_reaches(from: Vec3, target: ActorKey, place: Vec3) -> bool;
                fn takes_second_side(sides: [Vec3; 2], probability: f32, random: &mut Random) -> bool;
                fn path_state(path: PathKey) -> (PathState, bool);
                fn cover_call(call: SuppressionKey) -> Option<CoverCall>;
                fn cover_score(call: SuppressionKey, aim: Vec3) -> f32;
            }
            does {
                fn take(object: Object, slot: Option<Link<EquipSlot>>) -> bool;
                fn lay_down(slot: Option<Link<EquipSlot>>) -> bool;
                fn ready_spell(spell: Link<Any>, slot: Option<Link<EquipSlot>>);
                fn draw();
                fn set_attack_state(index: EquipIndex, state: AttackState);
                fn hold_gun(state: GunState);
                fn act(act: Act, index: Option<EquipIndex>) -> bool;
                fn strike(event: Name, index: EquipIndex) -> bool;
                fn strike_specially(index: EquipIndex) -> bool;
                fn renew_path();
                fn hurt_target(damage: f32);
                fn find_shuffle(way: Vec3, min_distance: f32, random: &mut Random) -> Option<Shuffle>;
                fn shuffle() -> bool;
                fn add_animated_path(goal: Vec3) -> PathKey;
                fn add_straight_path(goal: Vec3) -> PathKey;
                fn add_path_to_target() -> PathKey;
                fn update_path(path: PathKey);
                fn remove_path(path: PathKey);
                fn offer_cover(call: SuppressionKey, score: f32);
                fn begin_cover(call: SuppressionKey);
            }
        }
    };
}

/// The methods of `Mage` that are about people, magic and hands.
macro_rules! of_mage {
    ($then:ident) => {
        $then! {
            Mage
            asks {
                fn magic(object: Object) -> Option<KnownMagic<'_>>;
                fn cost(object: Object) -> f32;
                fn cost_for_both(cost: f32) -> f32;
                fn purse(object: Object, source: Source) -> Option<Purse>;
                fn is_paid_while_held(object: Object) -> bool;
                fn suits(object: Object, effect: u32, target: Option<ActorKey>) -> bool;
                fn is_under(person: ActorKey, magic: Link<Any>) -> bool;
                fn part_let_through(target: ActorKey, object: Object, effect: u32) -> f32;
                fn value(person: ActorKey, value: Link<ActorValue>) -> f32;
                fn part(person: ActorKey, value: Link<ActorValue>) -> f32;
                fn base_value(person: ActorKey, value: Link<ActorValue>) -> f32;
                fn permanent_value(value: Link<ActorValue>) -> f32;
                fn temper() -> Temper;
                fn is_player(person: ActorKey) -> bool;
                fn opponents() -> Vec<ActorKey>;
                fn target_of(person: ActorKey) -> Option<ActorKey>;
                fn neighbors() -> Vec<ActorKey>;
                fn player() -> Option<ActorKey>;
                fn is_searching() -> bool;
                fn is_in_cover() -> bool;
                fn can_reach_target(range: f32) -> bool;
                fn is_dark() -> bool;
                fn flies(danger: ThreatId) -> bool;
                fn life(person: ActorKey) -> LifeState;
                fn is_present(person: ActorKey) -> bool;
                fn level(person: ActorKey) -> u16;
                fn is_staggering(person: ActorKey) -> bool;
                fn is_crippled(person: ActorKey) -> bool;
                fn can_be_woken(person: ActorKey) -> bool;
                fn can_be_disarmed(person: ActorKey) -> bool;
                fn height(person: ActorKey) -> f32;
                fn place(person: ActorKey) -> Vec3;
                fn distance_squared(one: ActorKey, other: ActorKey) -> f32;
                fn distance_squared_to(person: ActorKey, place: Vec3) -> f32;
                fn extents(one: ActorKey, other: ActorKey) -> f32;
                fn blast_reaches(place: Vec3, person: ActorKey) -> bool;
                fn faces(person: ActorKey, place: Vec3, cone: f32) -> bool;
                fn aims_at(person: ActorKey, other: ActorKey, arc: f32) -> bool;
                fn range(attacker: ActorKey, victim: ActorKey, with: With) -> f32;
                fn wanted_range(attacker: ActorKey, victim: ActorKey) -> f32;
                fn is_in_range(attacker: ActorKey, victim: ActorKey, margin: f32) -> bool;
                fn flight_range(projectile: Link<Projectile>) -> f32;
                fn fights_hand_to_hand(person: ActorKey) -> bool;
                fn is_attacking(person: ActorKey) -> bool;
                fn is_striking(person: ActorKey) -> bool;
                fn begins_to_strike(person: ActorKey) -> bool;
                fn strikes_at(attacker: ActorKey, victim: ActorKey) -> bool;
                fn is_shooting(person: ActorKey) -> bool;
                fn attack_stages(person: ActorKey) -> Vec<u32>;
                fn is_blocking(person: ActorKey) -> bool;
                fn is_casting(person: ActorKey) -> bool;
                fn casts(person: ActorKey, source: Source) -> (Option<KnownMagic<'_>>, Progress);
                fn score(weapon: Link<Any>) -> f32;
                fn weapon_range(weapon: Link<Any>) -> f32;
                fn explosion_height(effect: &MagicEffect) -> Option<f32>;
                fn source_of(slot: Option<Link<EquipSlot>>) -> Source;
                fn has_in_right_hand(magic: Link<Any>) -> bool;
                fn cast_now(source: Source) -> Option<Link<Any>>;
                fn progress(source: Source) -> Progress;
                fn held_seconds(source: Source) -> f32;
                fn cost_now(source: Source) -> f32;
                fn can_cast(source: Source) -> bool;
                fn casts_with_both() -> bool;
                fn release_seconds(source: Source) -> Option<f32>;
                fn shot(projectile: Option<Link<Projectile>>, magic: Link<Any>, source: Source, range: f32) -> Shot;
                fn is_busy() -> bool;
            }
            does {
                fn begin_cast(source: Source, magic: Link<Any>, target: Option<ActorKey>) -> bool;
                fn begin_cast_with_both(target: Option<ActorKey>) -> bool;
                fn cast_at_once(magic: Link<Any>, target: Option<ActorKey>);
                fn release(source: Source);
                fn interrupt(source: Source);
                fn take_with_animation(potion: Object) -> bool;
                fn take(potion: Object) -> bool;
            }
        }
    };
}

/// The methods of `Parts` that are about the body and the voice of the fighter, and about dangers.
macro_rules! of_parts {
    ($then:ident) => {
        $then! {
            Parts
            asks {
                fn readiness(fighter: &Fighter) -> Readiness;
                fn condition(fighter: &Fighter) -> Condition;
                fn confidence(fighter: &Fighter) -> f32;
                fn is_pathing(fighter: &Fighter) -> bool;
                fn is_attacking(fighter: &Fighter) -> bool;
                fn is_striking(fighter: &Fighter) -> bool;
                fn is_in_active_combat(fighter: &Fighter) -> bool;
                fn is_crouching(fighter: &Fighter) -> bool;
                fn has_dangers() -> bool;
                fn dangers_changed_at() -> TimeStamp;
            }
            does {
                fn stop_moving(fighter: &mut Fighter);
                fn follow_path(fighter: &mut Fighter);
                fn change_stance(fighter: &mut Fighter, step: StanceStep) -> bool;
                fn turn_to(fighter: &Fighter, look_at: Option<LookAt>);
                fn announce(fighter: &Fighter, mood: Mood);
                fn announce_active(fighter: &Fighter, is_active: bool);
                fn weigh(fighter: &Fighter) -> Weighing;
                fn find_dangers(fighter: &Fighter) -> DangerReport;
                fn hold_view(fighter: &Fighter);
            }
        }
    };
}

pub(super) use {of_combatant, of_mage, of_parts};

/// What the world knows of the body of a fighter and of their target.
///
/// "The fighter" is always the one that the world [attends to](super::World::attend).
pub trait Body {
    of_combatant!(declare);
}

/// What the world knows of magic, and of whom it is for.
pub trait Sorcery {
    of_mage!(declare);
}

/// What the world knows of how a fighter is, and what it does for them.
pub trait Senses {
    of_parts!(declare);
}

/// Nobody. This is for a [`Thinker`](super::mind::Thinker) who has nothing to do with magic.
impl Mage for Infallible {
    of_mage!(never);

    fn new_key(&mut self) -> KeptKey {
        match *self {}
    }
    fn drop_key(&mut self, _: KeptKey) {
        match *self {}
    }
    fn item(&self, _: KeptKey) -> Option<Item> {
        match *self {}
    }
    fn add_aim(&mut self, _: Aim) -> AimKey {
        match *self {}
    }
    fn update_aim(&mut self, _: AimKey) {
        match *self {}
    }
    fn remove_aim(&mut self, _: AimKey) {
        match *self {}
    }
    fn aim_mut(&mut self, _: AimKey) -> Option<&mut Aim> {
        match *self {}
    }
    fn is_aim_in_range(&mut self, _: AimKey) -> bool {
        match *self {}
    }
    fn can_aim_hit(&mut self, _: AimKey, _: f32) -> bool {
        match *self {}
    }
}
