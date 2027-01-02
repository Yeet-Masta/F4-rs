//! What attacks need from the rest of the program.

use f4_core::{name::Name, random::Random};
use f4_forms::{
    Any, Forms, Link,
    actor_value::ActorValue,
    combat::{CombatStyle, EquipSlot},
    equipment::{Ammo, WeaponStats},
    person::Attack,
};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use glam::Vec3;

use crate::combat::{
    aim::{Aim, Shot, motion::Act},
    board::{Board, SuppressionKey},
    controller::{AimKey, KeptKey, Line, PathKey, PlaceChecks, Stance, StraightPath},
    events::PathState,
    formulas::{
        Range, Temper,
        guns::{Gun, Shooter},
        melee::{Attacker, BashTarget, Guard, MeleeTarget, Striker},
    },
    state::State,
    weapons::{Item, Object, Ranges},
};

/// The place in which somebody holds something, as a number. Each slot of a race has its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EquipIndex(pub u32);

/// How far an attack has come, with whatever one attacks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum AttackState {
    /// Nobody attacks.
    #[default]
    None = 0,
    /// A blow begins.
    Draw = 1,
    /// A blow is on its way.
    Swing = 2,
    /// A blow hits.
    Hit = 3,
    /// The next blow can begin.
    NextAttack = 4,
    /// A blow comes to its end.
    FollowThrough = 5,
    /// Somebody strikes with a shield or a gun.
    Bash = 6,
    /// An arrow is taken.
    BowDraw = 8,
    /// An arrow is on the string.
    BowAttached = 9,
    /// A bow is drawn.
    BowDrawn = 10,
    /// An arrow is about to be let go.
    BowReleasing = 11,
    /// An arrow was let go.
    BowReleased = 12,
    /// The next arrow can be taken.
    BowNextAttack = 13,
    /// A shot with a bow comes to its end.
    BowFollowThrough = 14,
    /// Somebody begins to shoot or to throw.
    Fire = 15,
    /// Somebody shoots.
    Firing = 16,
    /// Somebody has shot.
    Fired = 17,
}

/// How somebody holds a gun.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum GunState {
    /// Nobody cares.
    #[default]
    None = 0,
    /// Without any care.
    Relaxed = 1,
    /// With the muzzle down.
    Down = 2,
    /// Ready to raise it.
    Alert = 3,
    /// It is being loaded.
    Reloading = 4,
    /// Raised.
    Ready = 5,
    /// Before the eyes.
    Sighted = 6,
    /// Shooting.
    Firing = 7,
    /// Shooting, with the gun before the eyes.
    FiringSighted = 8,
}

impl GunState {
    /// Whether the gun is before the eyes.
    pub(in crate::combat) fn is_sighted(self) -> bool {
        matches!(self, Self::Sighted | Self::FiringSighted)
    }

    /// Whether the gun is not raised.
    pub(super) fn is_lowered(self) -> bool {
        matches!(self, Self::Relaxed | Self::Down | Self::Alert)
    }
}

/// An animation with which somebody can strike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrikeClip {
    /// The event that plays it.
    pub event: Name,
    /// Whether the animation moves who plays it, and not the AI.
    pub moves_body: bool,
    /// How many seconds it takes.
    pub seconds: f32,
    /// The way from its start to its end, for somebody of ordinary size.
    pub way: Vec3,
    /// The moment in which it hits, if it has one.
    pub hit: Option<ClipHit>,
}

/// The moment in which an animation hits. Ways are as seen from who plays it, also if it is played as in a mirror.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipHit {
    /// After how many seconds, if it is played as fast as usual for it.
    pub seconds: f32,
    /// The way until then.
    pub way: Vec3,
    /// The way from the start to the end.
    pub whole_way: Vec3,
}

/// A step to the side with an animation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shuffle {
    /// Where it leads.
    pub goal: Vec3,
    /// How many seconds it takes.
    pub seconds: f32,
}

/// Covering fire that somebody of the group asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoverCall {
    /// Somebody looks for the best one who can help.
    Asks {
        /// Whether that is the fighter, who would cover their own way.
        is_own: bool,
        /// Whether they only want to know if anybody could help. Nobody offers a grenade then.
        is_only_question: bool,
    },
    /// The fighter was the best, and shall begin now.
    Begins,
}

/// Somebody who attacks, as far as attacks look at them and let them do things. "The fighter" is always that one, and
/// "the target" whom they fight.
///
/// The methods stand in the order of the topics. What an object is, is said by [`Object`]; where it is held, by
/// [`EquipIndex`].
pub trait Combatant {
    /// Whom they fight: [`Fighter::target`](crate::combat::controller::Fighter::target).
    fn target(&self) -> Option<ActorKey>;
    /// Whom they fought in the last frame.
    fn last_target(&self) -> Option<ActorKey>;
    /// How the fight goes for them.
    fn state(&self) -> &State;
    /// What they keep in mind.
    fn board(&self) -> &Board;
    /// The same, to change it.
    fn board_mut(&mut self) -> &mut Board;
    /// What their group keeps in mind.
    fn group_board(&mut self) -> &mut Board;
    /// Seconds since they began to fight, or since the last update if they were far from the player.
    fn seconds_in_fight(&self, clock: Clock) -> f32;
    /// Whether somebody is the player.
    fn is_player(&self, who: ActorKey) -> bool;
    /// How many targets the group has, also if some are gone.
    fn target_count(&self) -> usize;
    /// The targets of the group that are there, in their order.
    fn targets(&self) -> Vec<ActorKey>;
    /// Whether the group knows where somebody is.
    fn knows(&self, target: ActorKey) -> bool;
    /// Seconds since the target attacked the group. `f32::MAX` if it is not one of theirs.
    fn seconds_since_target_attacked(&self, clock: Clock) -> f32;
    /// Lets them fight somebody else. This is [`Fighter::set_target`](crate::combat::controller::Fighter::set_target).
    fn set_target(&mut self, target: ActorKey);
    /// Notes that they shoot. This is [`Fighter::begin_shooting`](crate::combat::controller::Fighter::begin_shooting).
    fn begin_shooting(&mut self);
    /// Lets them say something, if it is time for that.
    fn say(&mut self, line: Line);

    /// How boldly they fight now.
    fn temper(&self) -> Temper;
    /// The way in which they fight.
    fn style(&self) -> &CombatStyle;
    /// What counts for how likely they strike.
    fn attacker(&self, clock: Clock) -> Attacker;
    /// What the target does, for a blow.
    fn melee_target(&self) -> MeleeTarget;
    /// What the target does, for a blow with a shield or a gun.
    fn bash_target(&self) -> BashTarget;
    /// How the target protects itself from the fighter.
    fn guard(&self, target: ActorKey) -> Guard;
    /// How far the blows of the target reach.
    fn striker(&self) -> Striker;
    /// Whether they have a shield.
    fn has_shield(&self) -> bool;

    /// An item that they could use.
    fn item(&self, item: KeptKey) -> Option<&Item>;
    /// The item that they should have in a place now: [`Weapons::in_slots`](crate::combat::weapons::Weapons::in_slots)
    /// of what is best at the moment.
    fn item_for(&self, place: usize) -> Option<KeptKey>;
    /// At which distances they want to be because of their weapons.
    fn ranges(&self) -> &Ranges;
    /// The slot that belongs to a place.
    fn slot_of_place(&self, place: usize) -> Option<Link<EquipSlot>>;
    /// The number of a slot, if they have it.
    fn index_of_slot(&self, slot: Link<EquipSlot>) -> Option<EquipIndex>;
    /// All forms, in which slots are.
    fn forms(&self) -> &Forms;
    /// Whether it is time to take an item into their hands, or nothing:
    /// [`Weapons::can_equip`](crate::combat::weapons::Weapons::can_equip).
    fn can_equip(&self, item: Option<KeptKey>, place: usize, clock: Clock) -> bool;
    /// Notes what is in their hands from now on: [`Weapons::equip`](crate::combat::weapons::Weapons::equip).
    fn note_equipped(&mut self, item: Option<KeptKey>, place: usize, clock: Clock);
    /// Whether an item was noted to be in their hands.
    fn is_noted(&self, item: KeptKey) -> bool;
    /// Whether an object was noted to be in their hands: [`Weapons::holds`](crate::combat::weapons::Weapons::holds).
    fn notes_object(&self, object: Object) -> bool;
    /// How many of an object they have.
    fn count(&self, object: Object) -> u32;
    /// Whether an object only stands for bare hands.
    fn is_bare_hand(&self, object: Object) -> bool;
    /// What they really hold in a slot.
    fn held_in(&self, slot: Option<Link<EquipSlot>>) -> Option<Object>;
    /// Lets them take an object into a slot. Says whether they do.
    fn take(&mut self, object: Object, slot: Option<Link<EquipSlot>>) -> bool;
    /// Lets them lay down what is in a slot. Says whether they do.
    fn lay_down(&mut self, slot: Option<Link<EquipSlot>>) -> bool;
    /// Lets them have a spell ready in a slot.
    fn ready_spell(&mut self, spell: Link<Any>, slot: Option<Link<EquipSlot>>);
    /// Whether they are still about to take something into their hands.
    fn is_equipping(&self) -> bool;
    /// Lets them draw their weapons.
    fn draw(&mut self);
    /// Whether they have drawn their weapons.
    fn has_drawn(&self) -> bool;

    /// The numbers of a weapon with its parts. Nothing if it is no weapon.
    fn stats(&self, weapon: Object) -> Option<WeaponStats>;
    /// What counts of a gun for how somebody shoots.
    fn gun(&self, weapon: Object) -> Gun;
    /// How they shoot with a gun.
    fn shooter(&self, weapon: Object, index: EquipIndex) -> Shooter;
    /// What a weapon shoots with some bullets, over a `range`. Nothing if it has no projectile. The node is that of the
    /// weapon in their hands.
    fn shot(&self, weapon: Object, ammo: Option<Link<Ammo>>, index: EquipIndex, range: f32) -> Option<Shot>;
    /// How far from an explosion of a projectile it still has a part of its strength: nothing if there is none.
    fn blast_distance(&self, weapon: Object, ammo: Option<Link<Ammo>>, strength: f32) -> Option<f32>;
    /// How far a shot gets until it ends.
    fn farthest_shot(&self, shot: &Shot) -> f32;
    /// How much shots spread more with each one, in degrees, if they hold something with a spread.
    fn spread_per_shot(&self, index: EquipIndex) -> Option<f32>;
    /// How many bullets there are for the weapon at hand.
    fn bullets(&self, index: EquipIndex) -> u32;
    /// Which part of the weapon at hand is loaded, from 0 to 1.
    fn loaded_part(&self, index: EquipIndex) -> f32;
    /// Whether bullets or things to throw run out for them, as they do not for most people.
    fn spends(&self, weapon: Object) -> bool;
    /// Whether they are at least of average intelligence, and so shoot at things beside the target.
    fn is_clever(&self) -> bool;

    /// Whether they can shoot now.
    fn can_shoot(&self, index: EquipIndex) -> bool;
    /// Whether they can throw something now.
    fn can_throw(&self, index: EquipIndex) -> bool;
    /// Whether they can strike now.
    fn can_strike(&self) -> bool;
    /// Whether they can strike with a shield or a gun now.
    fn can_bash(&self) -> bool;
    /// Whether they can parry now.
    fn can_parry(&self) -> bool;
    /// How far an attack with the weapon at hand is.
    fn attack_state(&self, index: EquipIndex) -> AttackState;
    /// Changes that.
    fn set_attack_state(&mut self, index: EquipIndex, state: AttackState);
    /// How far a blow is, whatever they strike with.
    fn strike_state(&self) -> AttackState;
    /// Whether they attack with the weapon at hand, or with anything.
    fn is_attacking(&self, index: Option<EquipIndex>) -> bool;
    /// Whether any attack has just begun.
    fn is_starting_attack(&self) -> bool;
    /// Whether they shoot from behind cover without a look.
    fn is_firing_blindly(&self) -> bool;
    /// Whether they have been forbidden to attack.
    fn is_kept_from_attacking(&self) -> bool;
    /// Whether they strike with a shield or a gun.
    fn is_bashing(&self) -> bool;
    /// Whether they block.
    fn is_blocking(&self) -> bool;
    /// How they stand for the fight: [`Fighter::stances`](crate::combat::controller::Fighter::stances).
    fn stance(&self) -> Stance;
    /// Whether their body is in cover.
    fn is_in_cover(&self) -> bool;
    /// Whether they cover somebody with their shots.
    fn is_covering(&self) -> bool;
    /// How they hold a gun.
    fn gun_state(&self) -> GunState;
    /// Whether they have animations to hold a gun in a way.
    fn can_hold_gun(&self, state: GunState) -> bool;
    /// Lets them hold a gun in another way.
    fn hold_gun(&mut self, state: GunState);

    /// Lets them do something with an animation. Says whether they do.
    fn act(&mut self, act: Act, index: Option<EquipIndex>) -> bool;
    /// Whether they could do something.
    fn can_act(&self, act: Act) -> bool;
    /// Lets them strike with the animation of an event. Says whether they do.
    fn strike(&mut self, event: Name, index: EquipIndex) -> bool;
    /// Lets them strike specially at the target. Says whether they do.
    fn strike_specially(&mut self, index: EquipIndex) -> bool;
    /// After how many seconds of an animation something happens. Nothing if they cannot play it.
    fn seconds_until(&self, act: Act, index: EquipIndex, event: Name) -> Option<f32>;

    /// Adds something that says where they aim: [`Aims::insert`](crate::combat::aim::Aims::insert) and
    /// [`Fighter::aims`](crate::combat::controller::Fighter::aims).
    fn add_aim(&mut self, aim: Aim) -> AimKey;
    /// Takes one away.
    fn remove_aim(&mut self, aim: AimKey);
    /// One of theirs.
    fn aim(&self, aim: AimKey) -> Option<&Aim>;
    /// One of theirs, to change it.
    fn aim_mut(&mut self, aim: AimKey) -> Option<&mut Aim>;
    /// [`Aim::update_if_due`].
    fn update_aim(&mut self, aim: AimKey, random: &mut Random, clock: Clock);
    /// [`Aim::can_hit`].
    fn can_hit(&mut self, aim: AimKey, degrees: f32, random: &mut Random, clock: Clock) -> bool;
    /// [`Aim::can_hit_from`] where they stand, for something else than the target.
    fn can_hit_other(&mut self, aim: AimKey, other: ReferenceKey, random: &mut Random, clock: Clock) -> bool;
    /// [`Aim::is_in_range`].
    fn is_in_range(&mut self, aim: AimKey, random: &mut Random, clock: Clock) -> bool;
    /// [`Aim::is_in_arc`].
    fn is_in_arc(&mut self, aim: AimKey, degrees: f32, random: &mut Random, clock: Clock) -> bool;
    /// Something else within a range that would hurt the target if it was shot.
    fn find_alternative(&self, range: Range) -> Option<ReferenceKey>;
    /// Whether something still is such a thing.
    fn is_alternative(&self, other: ReferenceKey, range: Range) -> bool;

    /// Where the fighter stands.
    fn place(&self) -> Vec3;
    /// Where somebody stands.
    fn place_of(&self, target: ActorKey) -> Vec3;
    /// Where the fighter believes the target to be: [`TargetSight::place`](crate::combat::state::TargetSight::place).
    fn believed_place(&self) -> Vec3;
    /// How wide they are.
    fn width(&self) -> f32;
    /// How large they are. 1 is ordinary.
    fn scale(&self) -> f32;
    /// The compass heading of their body, in radians.
    fn heading(&self) -> f32;
    /// The compass heading of where they should look, if that is anywhere.
    fn look_heading(&self) -> Option<f32>;
    /// The compass heading of where they aim.
    fn aim_heading(&self) -> f32;
    /// The compass heading of where their gun really points.
    fn muzzle_heading(&self) -> f32;
    /// Turns a way as seen from the fighter into one in the world.
    fn turned(&self, way: Vec3) -> Vec3;
    /// Whether an animation moves them.
    fn is_moved_by_animation(&self) -> bool;
    /// Whether they follow a way.
    fn is_pathing(&self) -> bool;
    /// Whether the way that they follow lets them run.
    fn wants_to_run(&self) -> bool;
    /// Whether they can go sideways.
    fn can_strafe(&self) -> bool;
    /// Whether their legs are hurt.
    fn is_lame(&self) -> bool;
    /// Whether their race cannot strike with limbs that are hurt.
    fn minds_hurt_limbs(&self) -> bool;
    /// Whether a limb is hurt. `limb` is the value for its state.
    fn is_hurt(&self, limb: Link<ActorValue>) -> bool;
    /// How fast the fighter moves.
    fn speed(&self) -> f32;
    /// How fast somebody moves.
    fn speed_of(&self, target: ActorKey) -> f32;
    /// How fast the fighter would step to the side: to the right, or to the left.
    fn side_speed(&self, is_right: bool) -> f32;
    /// Searches for a new way where they walk.
    fn renew_path(&mut self);

    /// The square of the distance between the fighter and somebody.
    fn distance_squared(&self, target: ActorKey) -> f32;
    /// The same for blows: from body to body.
    fn blow_distance_squared(&self, target: ActorKey) -> f32;
    /// The same if the fighter and somebody stood elsewhere.
    fn blow_distance_squared_from(&self, place: Vec3, target: ActorKey, target_place: Vec3) -> f32;
    /// The square of the distance that both will have after some seconds.
    fn expected_distance_squared(&self, target: ActorKey, seconds: f32) -> f32;
    /// How much of the distance to somebody both bodies take up.
    fn extents(&self, target: ActorKey) -> f32;
    /// The distance from which the target would like to attack.
    fn distance_wanted_by_target(&self) -> f32;
    /// How fast the target comes nearer. Negative if it goes away.
    fn approach_speed(&self, target: ActorKey) -> f32;
    /// Whether somebody goes away from the fighter.
    fn goes_away(&self, target: ActorKey) -> bool;
    /// Where the fighter will be after some seconds, and the compass heading of their body then.
    fn expected_stand(&self, seconds: f32) -> (Vec3, f32);
    /// Where somebody will be after some seconds.
    fn expected_place(&self, target: ActorKey, seconds: f32) -> Vec3;
    /// Whether somebody is within half of a cone to either side of where the fighter aims, in radians.
    fn aims_toward(&self, place: Vec3, cone: f32) -> bool;
    /// The same for where their body points.
    fn faces(&self, place: Vec3, cone: f32) -> bool;

    /// Whether a blow of the fighter would hit somebody, by the angle only. Without an attack it is an ordinary one, and
    /// the angle counts `factor` times.
    fn strikes_toward(&self, target: ActorKey, attack: Option<&Attack>, factor: f32) -> bool;
    /// The same if the fighter stood elsewhere and faced a compass heading, and somebody stood elsewhere too.
    fn would_strike_toward(
        &self,
        stand: (Vec3, f32),
        target: ActorKey,
        place: Vec3,
        attack: &Attack,
        factor: f32,
    ) -> bool;
    /// Whether an ordinary blow of the target would hit the fighter, by the angle only.
    fn is_struck_toward(&self) -> bool;
    /// Whether a blow of somebody that has begun will hit the fighter.
    fn will_be_struck(&self, by: ActorKey) -> bool;
    /// Whether that would stagger the fighter.
    fn will_stagger(&self, by: ActorKey) -> bool;
    /// In how many seconds somebody hits. `f32::MAX` if that is not known.
    fn seconds_until_struck(&self, by: ActorKey) -> f32;
    /// How far a blow of the target is.
    fn target_strike_state(&self) -> AttackState;
    /// Whether the target blocks.
    fn is_target_blocking(&self) -> bool;
    /// Whether the target strikes, and does not shoot.
    fn does_target_strike(&self) -> bool;
    /// Whether the target can do nothing.
    fn is_target_helpless(&self) -> bool;
    /// Whether a danger comes from where the fighter aims, within half of a cone to either side, in radians.
    fn is_danger_ahead(&self, cone: f32) -> bool;

    /// The attacks of the fighter, in the order in which the original goes through them, with their events.
    fn attacks(&self) -> Vec<(Name, Attack)>;
    /// A number for the animations of what they have in their hands. Another one means other animations.
    fn animations(&self) -> u64;
    /// The animations with which they can strike. Nothing if they are not loaded.
    fn strike_clips(&self) -> Option<Vec<StrikeClip>>;
    /// How far they reach with an object that is not made for blows.
    fn reach_with(&self, object: Object) -> f32;
    /// How fast animations of blows are with an object. 1 is ordinary.
    fn strike_speed(&self, object: Object, index: EquipIndex) -> f32;
    /// Whether they have any action points.
    fn has_action_points(&self) -> bool;
    /// How many action points an attack takes.
    fn action_points_for(&self, attack: &Attack, index: EquipIndex) -> f32;
    /// How much they hurt the target in a second.
    fn damage_per_second(&self) -> f32;
    /// Hurts the target, as if something had hit it.
    fn hurt_target(&mut self, damage: f32);
    /// Whether the target flees.
    fn is_target_fleeing(&self) -> bool;

    /// Whether they may be at a place, because of the area in which they stay.
    fn may_be_at(&self, place: Vec3) -> bool;
    /// Where they can go straight ahead: [`StraightPath::goal`].
    fn straight_goal(&self, path: &StraightPath, checks: PlaceChecks) -> Option<Vec3>;
    /// Whether nothing is in the way from where they stand to a place for so many units of it at least.
    fn can_go_straight(&self, to: Vec3, speed: f32, min_distance: f32) -> bool;
    /// Whether a place is good that they reach after so many seconds: [`PlaceChecks::allow`].
    fn is_good_place(&self, place: Vec3, seconds: f32, checks: PlaceChecks) -> bool;
    /// Whether they would see the target from a place.
    fn sees_target_from(&self, place: Vec3) -> bool;
    /// Whether they could walk from one place to another, and hit somebody there.
    fn can_strike_across(&self, target: ActorKey, from: Vec3, to: Vec3) -> bool;
    /// Whether an explosion at a place would reach somebody who stands at another.
    fn blast_reaches(&self, from: Vec3, target: ActorKey, place: Vec3) -> bool;
    /// Whether they go to the second of two sides:
    /// [`SideSettings::takes_second`](crate::combat::controller::SideSettings::takes_second).
    fn takes_second_side(&self, sides: [Vec3; 2], probability: f32, random: &mut Random) -> bool;

    /// An animation for a step to the side, whose length is in a range. The longest one is as long as the way.
    fn find_shuffle(&mut self, way: Vec3, min_distance: f32, random: &mut Random) -> Option<Shuffle>;
    /// Plays the animation that was found last. Says whether that worked.
    fn shuffle(&mut self) -> bool;
    /// A way that the animation takes which was played last.
    fn add_animated_path(&mut self, goal: Vec3) -> PathKey;
    /// A way straight ahead, on which they set out.
    fn add_straight_path(&mut self, goal: Vec3) -> PathKey;
    /// A way to the target, on which they set out.
    fn add_path_to_target(&mut self) -> PathKey;
    /// Goes on with a way.
    fn update_path(&mut self, path: PathKey);
    /// What is done with a way, and whether an animation takes it.
    fn path_state(&self, path: PathKey) -> (PathState, bool);
    /// Lets go of a way.
    fn remove_path(&mut self, path: PathKey);

    /// What somebody asks for who wants covering fire.
    fn cover_call(&self, call: SuppressionKey) -> Option<CoverCall>;
    /// How good the fighter is for that, if they aim at a place.
    fn cover_score(&self, call: SuppressionKey, aim: Vec3) -> f32;
    /// Offers to help.
    fn offer_cover(&mut self, call: SuppressionKey, score: f32);
    /// Takes part as the one who shoots or throws, and has begun.
    fn begin_cover(&mut self, call: SuppressionKey);
}
