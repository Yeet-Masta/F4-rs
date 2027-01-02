//! Blows with what somebody has in their hands, or with the hands.

use f4_core::{name::Name, settings::settings};
use f4_forms::{Link, combat::EquipSlot, equipment::WeaponKind, person::Attack};
use f4_world::{
    ActorKey,
    time::{TimeStamp, Timer},
};
use glam::Vec3;

use super::{Combatant, EquipIndex, StrikeClip, Turn, aims, combatant::AttackState};
use crate::combat::{
    aim::{Aim, Rank, motion::Act},
    board::keys,
    controller::{AimKey, Line},
    formulas::{melee, stretch},
    tree::Next,
    weapons::{Item, Object},
};

settings! {
    /// How people in a fight strike.
    pub struct StrikeSettings {
        /// Within so many units beyond their reach they keep turned to the target above all.
        near: f32 = Game("fCombatMeleeTrackTargetDistanceMin", 128.0),
        /// They turn to a target that is at most so many units beyond their reach.
        far: f32 = Game("fCombatMeleeTrackTargetDistanceMax", 512.0),
        /// How far somebody strikes with a shield or a gun.
        bash_reach: f32 = Game("fCombatBashReach", 128.0),

        /// Who was moved by an attack does not begin another on the way for so many seconds.
        moved_pause: f32 = Game("fCombatAttackAnimationDrivenDelayTime", 1.5),
        /// Attacks are looked at for a target that is at most so many units out of their reach.
        look_distance: f32 = Game("fCombatAttackCheckTargetRangeDistance", 512.0),
        /// The part of the angle of a blow that counts.
        angle_part: f32 = Game("fCombatAttackStrikeAngleMult", 0.67),
        /// The same for blows to the side.
        side_angle_part: f32 = Game("fCombatAttackDirectionalStrikeAngleMult", 0.75),
        /// The same for blows that carry the fighter forward.
        moving_angle_part: f32 = Game("fCombatAttackMovingStrikeAngleMult", 1.5),
        /// The part of the reach that counts for blows that carry the fighter forward.
        moving_reach_part: f32 = Game("fCombatAttackMovingAttackReachMult", 0.9),
        /// A blow that carries the fighter no farther than this counts as one in place.
        standing_distance: f32 = Game("fCombatAttackStationaryAttackDistance", 5.0),
        /// For one that carries them farther than this the way has to be free.
        moving_distance: f32 = Game("fCombatAttackMovingAttackDistance", 32.0),
        /// By how much such a way may be too long for the room that there is.
        overrun: f32 = Game("fCombatAttackAllowedOverrunDistance", 128.0),
        /// Nobody charges for less than this, and so much of the way has to be free.
        charge_distance: f32 = Game("fCombatChargeAttackMinDistance", 192.0),
        /// For which part of a blow's time it is foreseen where the player goes.
        player_foresight: f32 = Game("fCombatAttackPlayerAnticipateMult", 0.5),

        /// Seconds from the beginning of a charge until the first try to hit.
        charge_start: f32 = Game("fCombatChargeAttackInitialUpdateTime", 0.5),
        /// Seconds between two tries.
        charge_interval: f32 = Game("fCombatChargeAttackUpdateTime", 0.1),
        /// Seconds after which an attack counts as a hit that goes on until it is stopped.
        lasting_time: f32 = Game("fCombatContinuousAttackTime", 1.5),
        /// Seconds from the beginning of an attack that goes on until the first look whether it still makes sense.
        lasting_start: f32 = Game("fCombatContinuousAttackInitialUpdateTime", 2.0),
        /// Seconds between two looks.
        lasting_interval: f32 = Game("fCombatContinuousAttackUpdateTime", 1.0),

        /// Seconds between two special attacks.
        special_pause: f32 = Game("fCombatSpecialAttackDelayTime", 5.0),
        /// Somebody else is attacked only if the group has so many targets.
        min_targets: i32 = Game("iCombatRetargetAttackMinimumTargetCount", 2),
    }
}

/// Flags of attacks.
mod flag {
    /// It is done with a shield or a gun.
    pub const BASH: u32 = 1 << 1;
    /// It is a strong one.
    pub const POWER: u32 = 1 << 2;
    /// The fighter runs at the target first.
    pub const CHARGE: u32 = 1 << 3;
    /// It goes on until it is stopped.
    pub const LASTING: u32 = 1 << 5;
}

/// What somebody strikes with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Blow {
    /// With a weapon, or with bare hands.
    Weapon = 0,
    /// With a shield or a gun.
    Bash = 1,
}

/// An attack that somebody can make.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    /// The event that begins it.
    pub event: Name,
    /// What its record says.
    pub attack: Attack,
    /// The way of the fighter until it hits.
    pub way_to_hit: Vec3,
    /// The whole way of the fighter.
    pub whole_way: Vec3,
    /// How far that is until it hits. Negative if an animation moves the fighter, who decides themselves how far then.
    pub distance: f32,
    /// After how many seconds it hits. 0 if there is no animation for it.
    pub seconds: f32,
    /// Runs until the fighter can do it again.
    pub rest_timer: Timer,
}

impl Strike {
    fn new(event: Name, attack: Attack) -> Self {
        Self {
            event,
            attack,
            way_to_hit: Vec3::ZERO,
            whole_way: Vec3::ZERO,
            distance: 0.0,
            seconds: 0.0,
            rest_timer: Timer::STOPPED,
        }
    }

    fn has(&self, flag: u32) -> bool {
        self.attack.flags & flag != 0
    }

    fn is_usable(&self) -> bool {
        self.seconds > 0.0 && self.attack.chance > 0.0
    }

    /// The length of a way, or what stands for one that an animation decides about.
    fn distance_of(way: Vec3, clip: &StrikeClip) -> f32 {
        if clip.moves_body { -1.0 } else { way.length() }
    }

    /// Takes in the moment in which a clip hits.
    fn take_hit(&mut self, clip: &StrikeClip) {
        let hit = clip.hit.map_or((0.0, Vec3::ZERO, Vec3::ZERO), |hit| (hit.seconds, hit.way, hit.whole_way));
        (self.seconds, self.way_to_hit, self.whole_way) = hit;
        self.distance = Self::distance_of(self.way_to_hit, clip);
    }
}

/// What somebody has in mind who strikes.
#[derive(Clone, Debug, PartialEq)]
pub struct StrikeContext {
    /// What they strike with.
    pub blow: Blow,
    /// The thing in their hands. Nothing if a save had one that does not exist any more.
    pub object: Option<Object>,
    /// Where it is held.
    pub index: EquipIndex,
    /// How far they reach.
    pub reach: f32,
    /// What the seconds of animations are multiplied by.
    pub slowness: f32,
    /// Keeps them turned to the target.
    pub aim: Option<AimKey>,
    /// All attacks that they can make.
    pub strikes: Vec<Strike>,
    /// What those of them do at their end for which the fighter runs at the target first.
    pub charges: Vec<Strike>,
    /// The shortest way until an attack hits, and the longest one. Nothing until it is known.
    distances: Option<[f32; 2]>,
    /// The animations that the attacks were measured with.
    animations: Option<u64>,
    /// Runs until the next special attack.
    pub special_timer: Timer,
}

impl StrikeContext {
    /// Somebody begins to strike.
    pub(super) fn new(blow: Blow, item: &Item, turn: &mut Turn<'_, impl Combatant>) -> Self {
        let mut context = Self::empty(blow);
        context.index = turn.index_of(item);
        context.object = item.object;
        context.reach = match blow {
            Blow::Bash => turn.rules.strikes.bash_reach,
            Blow::Weapon => own_reach(item, turn),
        };
        if blow == Blow::Weapon {
            let speed = item.object.map_or(0.0, |object| turn.who.strike_speed(object, context.index));
            context.slowness = if speed > 0.0 { 1.0 / speed } else { 1.0 };
            let settings = &turn.rules.strikes;
            let aim = Aim::strike(context.reach + settings.near, context.reach + settings.far, Rank::Medium);
            let aim = turn.who.add_aim(aim);
            turn.who.update_aim(aim, turn.random, turn.clock);
            context.aim = Some(aim);
            // As in the original, somebody who blocks does not find out which attacks they have before a save is loaded.
            // Until then they never strike with their shield or gun.
            context.gather(turn.who, &turn.rules.strikes);
        }
        context
    }

    /// One of nothing, until a save was read.
    pub(super) fn empty(blow: Blow) -> Self {
        Self {
            blow,
            object: None,
            index: EquipIndex(u32::MAX),
            reach: -1.0,
            slowness: 1.0,
            aim: None,
            strikes: Vec::new(),
            charges: Vec::new(),
            distances: None,
            animations: None,
            special_timer: Timer::STOPPED,
        }
    }

    /// Lets go of everything.
    pub(super) fn exit(self, turn: &mut Turn<'_, impl Combatant>) {
        if let Some(aim) = self.aim {
            turn.who.remove_aim(aim);
        }
    }

    /// Whether what they hold is no weapon that could be in the way, so that they parry and do not block.
    pub(super) fn should_parry(&self, who: &impl Combatant) -> bool {
        self.object.is_none_or(|object| who.stats(object).is_some())
    }

    /// Finds out which attacks somebody can make with what they hold.
    pub(super) fn gather(&mut self, who: &impl Combatant, settings: &StrikeSettings) {
        for (event, attack) in who.attacks() {
            let fits = match attack.weapon_slot {
                Some(slot) => who.index_of_slot(slot) == Some(self.index),
                None => true,
            };
            let strike = Strike::new(event, attack);
            if fits && strike.has(flag::BASH) == (self.blow == Blow::Bash) {
                self.strikes.push(strike);
                if strike.has(flag::CHARGE) {
                    self.charges.push(strike);
                }
            }
        }
        self.measure(who, settings);
    }

    /// Finds out how long attacks take and how far they carry the fighter, if the animations are others than before.
    fn measure(&mut self, who: &impl Combatant, settings: &StrikeSettings) {
        let animations = who.animations();
        if self.animations == Some(animations) && self.distances.is_some() {
            return;
        }
        let Some(clips) = who.strike_clips() else { return };
        self.animations = Some(animations);
        let scale = who.scale();
        let [mut shortest, mut longest] = [f32::MAX, -1.0];
        for strike in &mut self.strikes {
            let mut found = clips.iter().filter(|clip| clip.event == strike.event);
            let first = found.next();
            (strike.seconds, strike.distance) = (0.0, 0.0);
            (strike.way_to_hit, strike.whole_way) = (Vec3::ZERO, Vec3::ZERO);
            if strike.has(flag::CHARGE) {
                // The first clip is the run, and the second one the blow at its end.
                let charge = self.charges.iter_mut().find(|charge| charge.event == strike.event);
                if let (Some(run), Some(blow), Some(charge)) = (first, found.next(), charge) {
                    strike.seconds = run.seconds;
                    (strike.way_to_hit, strike.whole_way) = (run.way, run.way);
                    strike.distance = Strike::distance_of(run.way, run);
                    charge.take_hit(blow);
                }
            } else if let Some(clip) = first {
                strike.take_hit(clip);
                if strike.has(flag::LASTING) {
                    strike.seconds = settings.lasting_time;
                }
            }
            strike.way_to_hit *= scale;
            strike.whole_way *= scale;
            if strike.is_usable() {
                let least = if strike.has(flag::CHARGE) { settings.charge_distance } else { 0.0 };
                shortest = shortest.min(strike.distance.max(least));
                longest = longest.max(strike.distance.max(0.0));
            }
        }
        self.distances = Some([shortest, longest]);
    }

    /// Begins an attack at somebody, whichever fits and chance decides for. Gives its place among the
    /// [strikes](Self::strikes).
    pub(super) fn start(&mut self, target: ActorKey, turn: &mut Turn<'_, impl Combatant>) -> Option<usize> {
        self.measure(turn.who, &turn.rules.strikes);
        let [_, longest] = self.distances?;
        if longest < 0.0 {
            return None;
        }
        let (settings, clock) = (&turn.rules.strikes, turn.clock);
        let moved_at = turn.who.board().value(keys::ANIMATED_ATTACK);
        if moved_at.elapsed(clock) <= settings.moved_pause && turn.who.is_pathing() {
            return None;
        }
        let range = self.reach + longest + turn.who.ranges().extent + settings.look_distance;
        if turn.who.distance_squared(target) >= range * range {
            return None;
        }

        let mut choices = self.choices(target, turn);
        // Kept beside the list, as it does not become exactly 0 in the original either.
        let mut total: f32 = choices.iter().map(|&(_, chance)| chance).sum();
        while !choices.is_empty() {
            let mut left = turn.random.between(0.0, total);
            let chosen = choices.iter().position(|&(_, chance)| {
                left -= chance;
                left < 0.0
            });
            // Nothing is left over if the greatest number was drawn.
            let (place, chance) = choices.swap_remove(chosen.unwrap_or(choices.len() - 1));
            if turn.random.unit() <= chance && self.try_strike(place, target, turn) {
                return Some(place);
            }
            total -= chance;
        }
        None
    }

    /// The attacks that fit the moment, and how likely each is.
    fn choices(&self, target: ActorKey, turn: &Turn<'_, impl Combatant>) -> Vec<(usize, f32)> {
        let who = &*turn.who;
        // Only what hits first makes sense against somebody whose blow would stagger the fighter.
        let is_late = who.will_be_struck(target) && who.will_stagger(target);
        let time_left = if is_late { who.seconds_until_struck(target) } else { f32::MAX };
        let has_points = who.has_action_points();
        let fitting = self.strikes.iter().enumerate().filter(|(_, strike)| {
            strike.seconds > 0.0
                && strike.rest_timer.is_over(turn.clock)
                && strike.seconds < time_left
                && (has_points || who.action_points_for(&strike.attack, self.index) <= 0.0)
        });
        let choices = fitting.map(|(place, strike)| {
            let (style, guard) = (&who.style().melee, who.guard(target));
            (place, melee::choice_chance(style, strike.attack.chance, strike.has(flag::POWER), guard))
        });
        choices.filter(|&(_, chance)| chance > 0.0).collect()
    }

    fn try_strike(&mut self, place: usize, target: ActorKey, turn: &mut Turn<'_, impl Combatant>) -> bool {
        let Some(strike) = self.strikes.get(place) else { return false };
        let attack = &strike.attack;
        let is_crippled = turn.who.minds_hurt_limbs()
            && attack.required_slot.is_some_and(|slot| needs_hurt_limb(slot, turn.who, DEEPEST));
        let is_to_side = attack.attack_angle != 0.0;
        let can_strike = !is_crippled
            && (is_to_side || turn.who.strikes_toward(target, Some(attack), turn.rules.strikes.angle_part))
            && self.will_hit(strike, target, turn)
            && turn.who.strike(strike.event, self.index);
        if can_strike {
            let strike = &mut self.strikes[place];
            strike.rest_timer = Timer::start(strike.attack.recovery_seconds, turn.clock);
        }
        can_strike
    }

    /// Strikes at the end of a run at the target, if it is near enough by now.
    fn finish_charge(&self, strike: &Strike, target: ActorKey, turn: &mut Turn<'_, impl Combatant>) -> bool {
        let Some(charge) = self.charges.iter().find(|charge| charge.event == strike.event) else { return false };
        let settings = &turn.rules.strikes;
        let range = charge.distance + self.reach + turn.who.ranges().extent + settings.look_distance;
        turn.who.distance_squared(target) < range * range
            && turn.who.strikes_toward(target, Some(&charge.attack), settings.angle_part)
            && self.will_hit(charge, target, turn)
            && turn.who.strike(charge.event, self.index)
    }

    /// Whether an attack would hit somebody, by where both will be then.
    fn will_hit(&self, strike: &Strike, target: ActorKey, turn: &Turn<'_, impl Combatant>) -> bool {
        let (who, settings) = (&*turn.who, &turn.rules.strikes);
        let seconds = self.slowness * strike.seconds;
        let distance = if strike.distance < 0.0 { who.speed() * seconds } else { strike.distance };
        let extent = who.ranges().extent;
        let is_charge = strike.has(flag::CHARGE);

        let farthest = distance + self.reach + extent + who.speed_of(target) * seconds;
        if who.blow_distance_squared(target) > farthest * farthest {
            return false;
        }
        let own = who.place();
        if !who.may_be_at(who.turned(strike.whole_way) + own) {
            return false;
        }

        let stand = if strike.distance < 0.0 {
            who.expected_stand(seconds)
        } else if distance > settings.standing_distance {
            let end = own + who.turned(strike.way_to_hit);
            if distance > settings.moving_distance {
                let least = self.least_way(distance, is_charge, turn);
                if !who.can_go_straight(end, distance / seconds, least) {
                    return false;
                }
            }
            (end, who.heading())
        } else {
            (own, who.heading())
        };

        let moved = stand.0 - own;
        let mut foresight = if is_charge && distance > 0.0 { moved.length() * seconds / distance } else { seconds };
        if who.is_player(target) && !who.goes_away(target) {
            foresight *= settings.player_foresight;
        }
        let target_place = who.expected_place(target, foresight);

        let is_moving = moved.length_squared() > settings.moving_distance * settings.moving_distance;
        let reach = if is_moving { settings.moving_reach_part } else { 1.0 } * self.reach + extent;
        if who.blow_distance_squared_from(stand.0, target, target_place) > reach * reach {
            return false;
        }
        let is_to_side = strike.attack.attack_angle != 0.0;
        let part = if is_to_side { settings.side_angle_part } else { settings.moving_angle_part };
        if (is_moving || is_to_side) && !who.would_strike_toward(stand, target, target_place, &strike.attack, part) {
            return false;
        }
        who.can_strike_across(target, stand.0, target_place)
    }

    /// How much of its way has to be free for an attack.
    fn least_way(&self, distance: f32, is_charge: bool, turn: &Turn<'_, impl Combatant>) -> f32 {
        let settings = &turn.rules.strikes;
        if is_charge {
            let is_running = turn.who.strike_state() == AttackState::Draw;
            return if is_running { 0.0 } else { settings.charge_distance + turn.who.ranges().extent };
        }
        let shortest = self.distances.map_or(f32::MIN, |[shortest, _]| shortest);
        let excess = (distance - shortest).max(0.0);
        if excess > settings.overrun * 2.0 {
            excess - settings.overrun
        } else {
            stretch(excess, [settings.moving_distance, settings.overrun * 2.0], [0.0, settings.overrun])
        }
    }

    /// Whether the target is within reach.
    fn is_in_reach(&self, turn: &Turn<'_, impl Combatant>) -> bool {
        let Some(target) = turn.who.target() else { return false };
        let reach = turn.who.extents(target) + self.reach;
        turn.who.blow_distance_squared(target) <= reach * reach
    }

    /// Notes the end of an attack, which `strike` was, if it is known.
    fn finish(strike: Option<&Strike>, turn: &mut Turn<'_, impl Combatant>) {
        let is_moved = turn.who.is_moved_by_animation();
        if is_moved {
            turn.who.renew_path();
        }
        if is_moved || strike.is_none_or(|strike| strike.distance >= 0.0) {
            turn.who.board_mut().set(keys::ANIMATED_ATTACK, TimeStamp::now(turn.clock));
        }
    }
}

/// How deep slots are looked at that are made of others. A mod could have some that are made of themselves.
const DEEPEST: u32 = 16;

/// Whether something in a slot needs a limb that is hurt. If the slot is made of others of which it takes one, all of
/// them have to be hurt.
fn needs_hurt_limb(slot: Link<EquipSlot>, who: &impl Combatant, depth: u32) -> bool {
    let Some(form) = who.forms().get(slot).filter(|_| depth > 0) else { return false };
    let slot = &form.data;
    if slot.parents.is_empty() {
        return slot.condition.is_some_and(|limb| who.is_hurt(limb));
    }
    let mut parents = slot.parents.iter().flatten().map(|parent| needs_hurt_limb(*parent, who, depth - 1));
    if slot.uses_all_parents { parents.any(|is_hurt| is_hurt) } else { parents.all(|is_hurt| is_hurt) }
}

/// How far somebody reaches with an item.
fn own_reach(item: &Item, turn: &Turn<'_, impl Combatant>) -> f32 {
    let kind = item.object.and_then(|object| Some((object, turn.who.stats(object)?.kind?)));
    match kind {
        // Who strikes with something that is made to shoot.
        Some((object, WeaponKind::Bow | WeaponKind::Staff | WeaponKind::Gun)) => turn.who.reach_with(object),
        _ => aims::max_range(item),
    }
}

/// An attack that goes on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Striking {
    /// The [event](Strike::event) of the attack. Nothing if none fits, or if it is gone since a save.
    pub strike: Option<Name>,
    /// Runs until the next look at how it goes. It is stopped if there is nothing to look at.
    pub look_timer: Timer,
}

impl Striking {
    /// Strikes at the target.
    pub(super) fn enter(context: &mut StrikeContext, turn: &mut Turn<'_, impl Combatant>) -> (Self, Next) {
        let can_strike = turn.who.can_strike() && turn.who.state().target.report.is_known;
        let Some(target) = turn.who.target().filter(|_| can_strike) else {
            return (Self::default(), Next::Fail);
        };
        let Some(place) = context.start(target, turn) else { return (Self::default(), Next::Fail) };
        let strike = context.strikes[place];
        say_strike(&strike, turn);
        let look_timer = if strike.has(flag::CHARGE) {
            Timer::start(turn.rules.strikes.charge_start, turn.clock)
        } else if strike.has(flag::LASTING) {
            Timer::start(turn.rules.strikes.lasting_start, turn.clock)
        } else {
            Timer::start(f32::MIN, turn.clock)
        };
        (Self { strike: Some(strike.event), look_timer }, Next::Stay)
    }

    /// Strikes at another target of the group that is near, and fights that one from then on.
    pub(super) fn enter_at_other(context: &mut StrikeContext, turn: &mut Turn<'_, impl Combatant>) -> (Self, Next) {
        // As in the original, a negative number is a very large one.
        let needed = turn.rules.strikes.min_targets as u32 as usize;
        if turn.who.target_count() < needed {
            return (Self::default(), Next::Fail);
        }
        let current = turn.who.target();
        for other in turn.who.targets().into_iter().filter(|other| Some(*other) != current) {
            if turn.who.can_strike()
                && turn.who.knows(other)
                && let Some(place) = context.start(other, turn)
            {
                turn.who.set_target(other);
                let strike = context.strikes[place];
                say_strike(&strike, turn);
                let seconds = if strike.has(flag::CHARGE) { turn.rules.strikes.charge_start } else { f32::MIN };
                return (
                    Self { strike: Some(strike.event), look_timer: Timer::start(seconds, turn.clock) },
                    Next::Stay,
                );
            }
        }
        (Self::default(), Next::Fail)
    }

    fn strike<'a>(&self, context: &'a StrikeContext) -> Option<&'a Strike> {
        let event = self.strike?;
        context.strikes.iter().find(|strike| strike.event == event)
    }

    pub(super) fn update(&mut self, context: &StrikeContext, turn: &mut Turn<'_, impl Combatant>) -> Next {
        use std::f32::consts::PI;

        let strike = self.strike(context);
        if matches!(turn.who.strike_state(), AttackState::None | AttackState::NextAttack) {
            StrikeContext::finish(strike, turn);
            return Next::Ascend;
        }
        if !self.look_timer.is_started() || !self.look_timer.is_over(turn.clock) {
            return Next::Stay;
        }
        let Some(target) = turn.who.target() else { return Next::Stay };
        let settings = &turn.rules.strikes;
        if let Some(strike) = strike.filter(|strike| strike.has(flag::LASTING)) {
            self.look_timer = turn.extended(self.look_timer, settings.lasting_interval);
            if !context.will_hit(strike, target, turn) {
                turn.who.act(Act::StopStrike, None);
            }
        } else if strike.is_some_and(|strike| context.finish_charge(strike, target, turn)) {
            self.look_timer = turn.stopped(self.look_timer);
        } else if !turn.who.faces(turn.who.place_of(target), PI) {
            turn.who.act(Act::InterruptStrike, None);
            self.look_timer = turn.stopped(self.look_timer);
        } else {
            self.look_timer = turn.extended(self.look_timer, settings.charge_interval);
        }
        Next::Stay
    }

    pub(super) fn exit(self, context: &StrikeContext, turn: &mut Turn<'_, impl Combatant>) {
        let is_lasting = self.strike(context).is_some_and(|strike| strike.has(flag::LASTING));
        if is_lasting && turn.who.strike_state() != AttackState::None {
            turn.who.act(Act::StopStrike, None);
        }
    }
}

fn say_strike(strike: &Strike, turn: &mut Turn<'_, impl Combatant>) {
    turn.who.say(if strike.has(flag::POWER) { Line::PowerAttack } else { Line::Attack });
}

/// Strikes specially at the target.
pub(super) fn begin_special(context: &StrikeContext, turn: &mut Turn<'_, impl Combatant>) -> Next {
    let can_start = context.blow == Blow::Weapon
        && context.special_timer.is_over(turn.clock)
        && turn.who.can_strike()
        && turn.who.state().target.report.is_known
        && context.is_in_reach(turn)
        && turn.who.strike_specially(context.index);
    if !can_start {
        return Next::Fail;
    }
    turn.who.set_attack_state(context.index, AttackState::Swing);
    Next::Stay
}

/// Waits for the end of a special attack.
pub(super) fn update_special(context: &mut StrikeContext, turn: &mut Turn<'_, impl Combatant>) -> Next {
    if !matches!(turn.who.strike_state(), AttackState::None | AttackState::NextAttack) {
        return Next::Stay;
    }
    StrikeContext::finish(None, turn);
    context.special_timer = Timer::start(turn.rules.strikes.special_pause, turn.clock);
    Next::Ascend
}
