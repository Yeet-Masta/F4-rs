//! Shooting with guns, and loading them.

use f4_core::{maths, name::Name, settings::settings};
use f4_forms::equipment::{Weapon, WeaponStats};
use f4_world::time::{TimeStamp, Timer};
use glam::Vec3;

use super::{Combatant, EquipIndex, GunState, Turn, aims, combatant::AttackState, is_on_way};
use crate::{
    combat::{
        aim::{AimFlags, Rank, motion::Act},
        controller::{AimKey, PathKey, PlaceChecks, StraightPath},
        events::PathState,
        formulas::{Range, guns::Purpose},
        tree::Next,
        weapons::{Item, Object},
    },
    detection::cones,
};

settings! {
    /// How people in a fight use their guns.
    pub struct GunSettings {
        /// How badly everybody shoots: 0 would be somebody who never misses.
        inaccuracy: f32 = Game("fCombatRangedGunAimVariance", 0.9),
        /// Seconds between two looks at how one holds the gun.
        hold_interval: f32 = Game("fCombatRangedGunUpdateGunStateTime", 0.1),
        /// Who holds the gun low raises it if where they look is at most so many degrees from where they aim.
        raise_angle: f32 = Game("fCombatRangedGunReadyHeadingAngleMin", 30.0),
        /// Who has raised it keeps it up to so many degrees.
        ready_angle: f32 = Game("fCombatRangedGunReadyHeadingAngleMax", 45.0),
        /// Nobody looks through the sights who has not seen the target for so many seconds.
        sighted_memory: f32 = Game("fCombatRangedGunSightedLastSeenTime", 5.0),
        /// Who looks through the sights does so until the target is as near as this.
        sighted_near: f32 = Game("fCombatRangedGunSightedDistanceMin", 512.0),
        /// Others begin to do so if the target is farther away than this.
        sighted_far: f32 = Game("fCombatRangedGunSightedDistanceMax", 768.0),

        /// Seconds between two looks for something else to shoot at, such as a barrel.
        other_interval: f32 = Game("fCombatAlternateTargetUpdateTime", 1.0),
        /// Such a thing has to be farther away than this.
        other_distance: f32 = Game("fCombatAlternateTargetMinimumRange", 512.0),
        /// It does not count any more once something was in the way for so many seconds.
        other_blocked_time: f32 = Game("fCombatAlternateTargetCheckBlockedTime", 0.5),

        /// The arc in degrees in which the target has to be for a shot to hit it.
        arc: f32 = Game("fCombatRangedGunProjectileFiringArc", 30.0),
        /// The same for covering fire.
        covering_arc: f32 = Game("fCombatRangedGunSuppressionFiringArc", 45.0),
        /// The same for somebody who shoots from behind cover without a look.
        blind_arc: f32 = Game("fCombatRangedGunBlindFireFiringArc", 150.0),
        /// Who shot less than so many seconds ago needs no time to see a target that comes out.
        alert_time: f32 = Game("fCombatRangedGunTargetVisibleAttackThreshold", 0.5),
        /// The least time that others need, in seconds.
        min_reaction: f32 = Game("fCombatRangedGunTargetVisibleReactionTimeMin", 0.33),
        /// The most time that others need.
        max_reaction: f32 = Game("fCombatRangedGunTargetVisibleReactionTimeMax", 0.67),

        /// Covering fire goes on for so many seconds after the fighter saw the target.
        covering_memory: f32 = Game("fCombatRangedGunSuppressiveFireLastSeenTime", 4.0),
        /// It goes on for so many seconds after the last attack of a target that the group has lost.
        covering_attack_memory: f32 = Game("fCombatRangedGunSuppressiveFireLastAttackedTime", 5.0),
        /// The least time for a burst of covering fire, in seconds.
        covering_burst: f32 = Game("fCombatRangedGunSuppressiveFireBurstTimeMin", 1.0),
        /// By how many seconds the time for covering fire can be longer.
        covering_variance: f32 = Game("fCombatRangedGunSuppressiveFireBurstTimeVariance", 0.5),

        /// Seconds between two looks at how a burst goes.
        burst_interval: f32 = Game("fCombatRangedGunUpdateTime", 0.1),
        /// Seconds until somebody with a charged gun tries again to shoot.
        charge_interval: f32 = Game("fcombatRangedGunFireChargeUpdateTime", 0.1),
        /// The least part of its time for which a gun is charged.
        min_charge: f32 = Game("fCombatRangedGunFireChargeMultMin", 0.5),
        /// The greatest part.
        max_charge: f32 = Game("fCombatRangedGunFireChargeMultMax", 1.0),
        /// The least part for covering fire.
        min_covering_charge: f32 = Game("fCombatRangedGunFireChargeSuppressionMultMin", 0.1),
        /// The greatest part for covering fire.
        max_covering_charge: f32 = Game("fCombatRangedGunFireChargeSuppressionMultMax", 0.25),

        /// Who has less than this part of the bullets in the gun loads it, if there is time.
        reload_part: f32 = Game("fCombatRangedGunReloadClipPercent", 0.67),
        /// The same for a gun whose bullets are loaded one by one.
        single_reload_part: f32 = Game("fCombatRangedGunReloadChargingClipPercent", 1.0),
        /// There is time once the target has been out of sight for so many seconds.
        reload_memory: f32 = Game("fCombatRangedGunReloadTargetLastSeenTime", 1.0),
        /// How likely somebody loads one more of such bullets.
        single_reload_chance: f32 = Game("fCombatRangedGunReloadChargingChance", 0.75),
        /// How far somebody goes to hide while they load, in widths of their body.
        hiding_distance: f32 = Game("fCombatRangedGunReloadBehindCoverWidthMultMax", 3.0),
        /// How far they go at least.
        least_hiding_distance: f32 = Game("fCombatRangedGunReloadBehindCoverWidthMultMin", 1.0),
        /// How likely they go there with an animation, if there is one.
        shuffle_chance: f32 = Game("fCombatRangedGunReloadBehindCoverShuffleChance", 1.0),
    }
}

/// How a gun shoots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(super) enum Fire {
    /// A shot each time.
    Single = 0,
    /// For as long as one wants.
    Burst = 1,
    /// A shot after it was charged.
    Charged = 2,
}

impl Fire {
    fn of(stats: &WeaponStats) -> Self {
        if stats.flags & Weapon::IS_AUTOMATIC != 0 {
            Self::Burst
        } else if stats.flags & Weapon::HOLD_FOR_POWER != 0 {
            Self::Charged
        } else {
            Self::Single
        }
    }
}

/// What somebody has in mind who fights with a gun.
#[derive(Clone, Debug, PartialEq)]
pub struct GunContext {
    /// The gun. Nothing if a save had one that does not exist any more.
    pub gun: Option<Object>,
    /// Where it is held.
    pub index: EquipIndex,
    /// Aims at the target. Nothing if the gun has no projectile.
    pub aim: Option<AimKey>,
    /// Aims at where the target vanished.
    pub covering_aim: Option<AimKey>,
    /// The one of both that is in use.
    pub current_aim: Option<AimKey>,
    /// Runs until the next look for something else to shoot at.
    pub other_timer: Timer,
    /// Runs until the next look at how the gun is held.
    pub hold_timer: Timer,
}

impl GunContext {
    /// Somebody begins to fight with a gun.
    pub(super) fn new(item: &Item, turn: &mut Turn<'_, impl Combatant>) -> Self {
        let gun = item.object;
        let index = turn.index_of(item);
        let mut context = Self {
            gun,
            index,
            aim: None,
            covering_aim: None,
            current_aim: None,
            other_timer: Timer::STOPPED,
            hold_timer: Timer::STOPPED,
        };
        if let Some(gun) = gun {
            context.add_aims(gun, item, turn);
        }
        if [GunState::Relaxed, GunState::Sighted].into_iter().any(|state| turn.who.can_hold_gun(state)) {
            context.hold_timer = Timer::start(0.0, turn.clock);
        } else {
            context.hold_timer = Timer::start(f32::MIN, turn.clock);
        }
        let seconds = if context.aim.is_some() && turn.who.is_clever() { 0.0 } else { f32::MIN };
        context.other_timer = Timer::start(seconds, turn.clock);
        context
    }

    fn add_aims(&mut self, gun: Object, item: &Item, turn: &mut Turn<'_, impl Combatant>) {
        let Some(shot) = turn.who.shot(gun, item.ammo(), self.index, aims::max_range(item)) else { return };
        let Some(stats) = turn.who.stats(gun) else { return };
        let mut aim = aims::shooting(shot, gun, self.index, Rank::High, turn.rules);
        // A burst is no single moment that one could wait for.
        if stats.flags & Weapon::IS_AUTOMATIC != 0 {
            aim.flags.insert(AimFlags::CONTINUOUS);
        } else if let Some(seconds) = turn.who.seconds_until(Act::Fire, self.index, Name::new("WeaponFire")) {
            aims::change(&mut aim, |shooting| shooting.fire_time = seconds);
        }
        aims::change(&mut aim, |shooting| shooting.inaccuracy = turn.rules.guns.inaccuracy);
        let key = turn.who.add_aim(aim);
        turn.who.update_aim(key, turn.random, turn.clock);

        let farthest = turn.who.farthest_shot(&shot);
        let covering = turn.who.aim(key).cloned().map(|mut covering| {
            (covering.rank, covering.current_rank) = (Rank::Medium, Rank::Medium);
            covering.flags.insert(AimFlags::ONLY_COVERING_FIRE | AimFlags::DISABLED);
            aims::change(&mut covering, |shooting| shooting.range.max = farthest);
            covering.clear();
            covering
        });
        self.aim = Some(key);
        self.covering_aim = covering.map(|covering| turn.who.add_aim(covering));
        self.current_aim = self.aim;
    }

    /// Lets somebody hold their gun as it fits, and looks for something else to shoot at.
    pub(super) fn update(&mut self, turn: &mut Turn<'_, impl Combatant>) {
        let has_new_target = turn.who.last_target() != turn.who.target();
        if self.hold_timer.is_started() && (self.hold_timer.is_over(turn.clock) || has_new_target) {
            let is_busy = matches!(turn.who.gun_state(), GunState::Down | GunState::Reloading);
            if !turn.who.is_in_cover() && !is_busy {
                let state = self.wanted_hold(turn);
                turn.who.hold_gun(state);
            }
            self.hold_timer = Timer::start(turn.rules.guns.hold_interval, turn.clock);
        }
        if self.other_timer.is_started() && self.other_timer.is_over(turn.clock) {
            if let Some(aim) = self.aim {
                look_for_other(aim, turn);
            }
            self.other_timer = Timer::start(turn.rules.guns.other_interval, turn.clock);
        }
    }

    /// How somebody should hold their gun.
    fn wanted_hold(&self, turn: &Turn<'_, impl Combatant>) -> GunState {
        let Turn { who, rules, clock, .. } = turn;
        let Some(look) = who.look_heading() else { return GunState::Alert };
        let (state, settings) = (who.gun_state(), &rules.guns);
        let angle = cones::turn(who.aim_heading(), look).abs();
        let (angle, limit) = if state.is_lowered() {
            (cones::turn(who.muzzle_heading(), look).abs().min(angle), settings.raise_angle)
        } else {
            (angle, settings.ready_angle)
        };
        if angle > limit.to_radians() {
            return GunState::Alert;
        }
        // Who wields something that hardly spreads has no need of sights.
        const NEEDS_SIGHTS: f32 = 1.0;
        let was_seen = who.state().target.seen_at.elapsed(*clock) < settings.sighted_memory;
        let distance = if state.is_sighted() { settings.sighted_near } else { settings.sighted_far };
        let is_far = || who.target().is_some_and(|it| who.distance_squared(it) > distance * distance);
        let can_aim_well = was_seen
            && who.spread_per_shot(self.index).is_some_and(|spread| spread >= NEEDS_SIGHTS)
            && is_far()
            && !who.wants_to_run();
        if can_aim_well { GunState::Sighted } else { GunState::Ready }
    }

    /// Lets go of everything.
    pub(super) fn exit(self, turn: &mut Turn<'_, impl Combatant>) {
        if !turn.who.is_in_cover() && turn.who.gun_state().is_sighted() {
            turn.who.hold_gun(GunState::None);
        }
        [self.covering_aim, self.aim].into_iter().flatten().for_each(|aim| turn.who.remove_aim(aim));
    }

    fn stats(&self, turn: &Turn<'_, impl Combatant>) -> Option<WeaponStats> {
        turn.who.stats(self.gun?)
    }

    /// How the gun shoots.
    pub(super) fn fire(&self, turn: &Turn<'_, impl Combatant>) -> Fire {
        self.stats(turn).map_or(Fire::Single, |stats| Fire::of(&stats))
    }

    /// Whether they shoot at where the target vanished.
    fn is_covering(&self) -> bool {
        self.current_aim != self.aim
    }

    fn purpose(&self) -> Purpose {
        if self.is_covering() { Purpose::Suppress } else { Purpose::Hit }
    }

    fn start_firing(&self, turn: &mut Turn<'_, impl Combatant>) -> bool {
        /// The flag of guns that are charged while one holds the trigger.
        const CHARGES: u32 = 1 << 9;

        let Some(stats) = self.stats(turn) else { return false };
        let act = match Fire::of(&stats) {
            Fire::Burst if stats.flags & CHARGES != 0 => Act::Charge,
            Fire::Burst => Act::StartFiring,
            Fire::Charged => Act::ReleaseCharge,
            Fire::Single => Act::Fire,
        };
        let has_started = turn.who.act(act, Some(self.index));
        if has_started && let Some(aim) = self.current_aim {
            turn.who.begin_shooting();
            turn.begin_firing(aim);
        }
        has_started
    }

    fn stop_firing(&self, turn: &mut Turn<'_, impl Combatant>) {
        if self.fire(turn) != Fire::Single {
            turn.who.act(Act::StopFiring, Some(self.index));
        }
        if let Some(aim) = self.current_aim {
            turn.end_firing(aim);
        }
    }

    /// Whether there is anything to shoot with.
    fn has_bullets(&self, turn: &Turn<'_, impl Combatant>) -> bool {
        let needs_bullets = self.stats(turn).is_some_and(|stats| stats.ammo.is_some());
        !needs_bullets || turn.who.bullets(self.index) != 0
    }

    /// Whether they know enough of the target to shoot at it.
    fn sees_enough(&self, turn: &mut Turn<'_, impl Combatant>) -> bool {
        let (rules, clock) = (&turn.rules.guns, turn.clock);
        let state = &turn.who.state();
        let (sight, attacked_at) = (state.target, state.past.attacked_at);
        let looks_out = !turn.who.is_in_cover() || turn.who.gun_state().is_sighted();
        let reaction = if looks_out && attacked_at.elapsed(clock) >= rules.alert_time {
            turn.random.between(rules.min_reaction, rules.max_reaction)
        } else {
            0.0
        };
        let has_reacted = sight.obstructed_at.elapsed(clock) >= reaction;
        if !self.is_covering() {
            return sight.report.is_known && has_reacted;
        }
        if !sight.report.is_confirmed {
            return false;
        }
        if sight.is_unobstructed {
            let is_open =
                has_reacted && self.aim.is_some_and(|aim| turn.is_in_range(aim) && turn.is_in_arc(aim, rules.arc));
            if !is_open {
                return false;
            }
        }
        let is_firing = self.current_aim.and_then(|aim| turn.who.aim(aim));
        is_firing.is_some_and(|aim| aim.flags.contains(AimFlags::FIRING)) || self.covering_time(turn) > 0.0
    }

    fn is_in_range(&self, turn: &mut Turn<'_, impl Combatant>) -> bool {
        self.current_aim.is_none_or(|aim| turn.is_in_range(aim))
    }

    /// Whether they would hit what they aim at.
    fn is_aimed(&self, turn: &mut Turn<'_, impl Combatant>) -> bool {
        let settings = &turn.rules.guns;
        let arc = if turn.who.is_in_cover() && !turn.who.gun_state().is_sighted() {
            settings.blind_arc
        } else if self.is_covering() {
            settings.covering_arc
        } else {
            settings.arc
        };
        self.current_aim.is_none_or(|aim| turn.can_hit(aim, arc))
    }

    /// Whether they should load the gun now.
    pub(super) fn should_reload(&self, turn: &Turn<'_, impl Combatant>) -> bool {
        /// The flag of guns whose bullets are loaded one by one.
        const LOADS_EACH_SHOT: u32 = 1 << 3;

        let who = &*turn.who;
        if who.is_attacking(None) || who.gun_state() == GunState::Reloading || who.is_moved_by_animation() {
            return false;
        }
        let loaded = who.loaded_part(self.index);
        if loaded <= 0.0 {
            return true;
        }
        let settings = &turn.rules.guns;
        let loads_each = self.stats(turn).is_some_and(|stats| stats.flags & LOADS_EACH_SHOT != 0);
        let limit = if loads_each { settings.single_reload_part } else { settings.reload_part };
        let unseen = who.state().target.seen_at.elapsed(turn.clock);
        loaded < limit && !who.is_in_cover() && unseen > settings.reload_memory
    }

    /// Whether they should shoot at where the target vanished, and not wait for it.
    fn should_start_covering(&self, turn: &mut Turn<'_, impl Combatant>) -> bool {
        let Some(covering) = self.covering_aim else { return false };
        !self.is_covering()
            && !turn.who.state().target.is_in_sight
            && self.covering_time(turn) > 0.0
            && turn.is_in_range(covering)
            && turn.can_hit(covering, turn.rules.guns.covering_arc)
    }

    /// Whether the target has come out again and they should shoot at it.
    fn should_stop_covering(&self, turn: &mut Turn<'_, impl Combatant>) -> bool {
        let Some(aim) = self.aim else { return false };
        self.is_covering()
            && turn.who.state().target.is_in_sight
            && turn.is_in_range(aim)
            && turn.can_hit(aim, turn.rules.guns.arc)
    }

    /// For how many seconds covering fire still makes sense.
    fn covering_time(&self, turn: &Turn<'_, impl Combatant>) -> f32 {
        let settings = &turn.rules.guns;
        let sight = &turn.who.state().target;
        let after_attack = if sight.report.is_lost {
            settings.covering_attack_memory - turn.who.seconds_since_target_attacked(turn.clock)
        } else {
            0.0
        };
        let after_sight = settings.covering_memory - sight.seen_at.elapsed(turn.clock);
        after_sight.max(after_attack).max(0.0)
    }

    fn burst_time(&self, turn: &mut Turn<'_, impl Combatant>) -> f32 {
        let Some(weapon) = self.gun else { return 0.0 };
        let settings = &turn.rules.guns;
        let longest = self.is_covering().then(|| {
            let variance = turn.random.between(0.0, settings.covering_variance);
            (self.covering_time(turn) + variance).max(settings.covering_burst)
        });
        let (gun, shooter) = (turn.who.gun(weapon), turn.who.shooter(weapon, self.index));
        let distance_squared = turn.who.target().map_or(f32::MAX, |target| turn.who.distance_squared(target));
        let time = turn.rules.gunfire.burst(&gun, &shooter, self.purpose(), distance_squared, turn.random);
        longest.map_or(time, |longest| time.min(longest))
    }

    fn pause(&self, turn: &mut Turn<'_, impl Combatant>) -> f32 {
        let Some(weapon) = self.gun else { return 0.0 };
        let (gun, shooter) = (turn.who.gun(weapon), turn.who.shooter(weapon, self.index));
        turn.rules.gunfire.pause(&gun, &shooter, turn.random)
    }

    fn wait(&self, turn: &mut Turn<'_, impl Combatant>) -> f32 {
        let Some(weapon) = self.gun else { return 0.0 };
        let (gun, shooter) = (turn.who.gun(weapon), turn.who.shooter(weapon, self.index));
        turn.rules.gunfire.wait(&gun, &shooter, self.purpose(), turn.random)
    }

    fn charge_time(&self, turn: &mut Turn<'_, impl Combatant>) -> f32 {
        let settings = &turn.rules.guns;
        let [min, max] = if self.is_covering() {
            [settings.min_covering_charge, settings.max_covering_charge]
        } else {
            [settings.min_charge, settings.max_charge]
        };
        let part = turn.random.between(min, max);
        self.stats(turn).map_or(0.0, |stats| stats.full_power_seconds) * part
    }

    /// Changes to covering fire. Says whether that is possible: somebody who shoots at something else than the target
    /// does not.
    pub(super) fn begin_covering(&mut self, turn: &mut Turn<'_, impl Combatant>) -> bool {
        let Some((aim, covering)) = self.aim.zip(self.covering_aim) else { return false };
        let target = turn.who.target().map(Into::into);
        let Some(main) = turn.who.aim_mut(aim) else { return false };
        if main.target.is_some() && main.target != target {
            return false;
        }
        main.flags.insert(AimFlags::INACTIVE);
        if let Some(covering) = turn.who.aim_mut(covering) {
            covering.flags.remove(AimFlags::DISABLED);
        }
        self.current_aim = self.covering_aim;
        true
    }

    /// Changes back to shots that should hit.
    pub(super) fn end_covering(&mut self, turn: &mut Turn<'_, impl Combatant>) {
        let Some((aim, covering)) = self.aim.zip(self.covering_aim) else { return };
        if let Some(aim) = turn.who.aim_mut(aim) {
            aim.flags.remove(AimFlags::INACTIVE);
        }
        if let Some(covering) = turn.who.aim_mut(covering) {
            covering.flags.insert(AimFlags::DISABLED);
            covering.clear();
        }
        self.current_aim = self.aim;
    }
}

/// Lets an aim go to something else than the target that would hurt it, or back to the target if that is gone.
fn look_for_other(key: AimKey, turn: &mut Turn<'_, impl Combatant>) {
    let settings = &turn.rules.guns;
    let target = turn.who.target().map(Into::into);
    let Some(aim) = turn.who.aim(key) else { return };
    let (range, blocked_at) = aims::range_and_block(aim);
    let least = settings.other_distance;
    let range = Range { min: range.min.max(least), max: range.max.max(least) };
    let mut current = aim.target.filter(|other| Some(*other) != target);
    if let Some(other) = current {
        let blocked_time = if blocked_at == TimeStamp::NEVER { 0.0 } else { blocked_at.elapsed(turn.clock) };
        let is_blocked = blocked_time > settings.other_blocked_time;
        if is_blocked || !turn.who.is_alternative(other, range) {
            current = None;
            if let Some(aim) = turn.who.aim_mut(key) {
                aim.target = None;
            }
        }
    }
    if current.is_none()
        && let Some(other) = turn.who.find_alternative(range)
        && turn.who.can_hit_other(key, other, turn.random, turn.clock)
        && let Some(aim) = turn.who.aim_mut(key)
    {
        aim.target = Some(other);
    }
}

/// A burst that goes on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Burst {
    /// Runs until the next look.
    pub look_timer: Timer,
    /// Runs until the end of the burst. It is stopped after that.
    pub fire_timer: Timer,
    /// Runs until the next burst.
    pub pause_timer: Timer,
}

impl Burst {
    pub(super) fn enter(context: &GunContext, turn: &mut Turn<'_, impl Combatant>) -> (Self, Next) {
        let can_start = turn.who.can_shoot(context.index)
            && context.has_bullets(turn)
            && context.sees_enough(turn)
            && context.is_in_range(turn)
            && context.is_aimed(turn)
            && context.start_firing(turn);
        if !can_start {
            return (Self::default(), Next::Fail);
        }
        let fire_timer = Timer::start(context.burst_time(turn), turn.clock);
        let look_timer = Timer::start(turn.rules.guns.burst_interval, turn.clock);
        (Self { look_timer, fire_timer, pause_timer: Timer::STOPPED }, Next::Stay)
    }

    pub(super) fn update(&mut self, context: &GunContext, turn: &mut Turn<'_, impl Combatant>) -> Next {
        if !self.look_timer.is_over(turn.clock) {
            return Next::Stay;
        }
        let next = if self.fire_timer.is_started() {
            self.go_on(context, turn)
        } else if self.pause_timer.is_over(turn.clock) {
            Next::Restart
        } else {
            Next::Stay
        };
        self.look_timer = Timer::start(turn.rules.guns.burst_interval, turn.clock);
        next
    }

    fn go_on(&mut self, context: &GunContext, turn: &mut Turn<'_, impl Combatant>) -> Next {
        let is_blind = turn.who.is_firing_blindly();
        if self.fire_timer.is_over(turn.clock) && !is_blind {
            context.stop_firing(turn);
            self.fire_timer = Timer::STOPPED;
            self.pause_timer = Timer::start(context.pause(turn), turn.clock);
            let can_go_on = context.sees_enough(turn) && context.is_in_range(turn);
            return if can_go_on { Next::Stay } else { Next::Fail };
        }
        let is_interrupted = turn.who.is_kept_from_attacking()
            || !turn.who.is_attacking(Some(context.index))
            || !is_blind && !context.is_aimed(turn);
        if is_interrupted {
            Next::Fail
        } else if context.should_stop_covering(turn) {
            Next::Ascend
        } else {
            Next::Stay
        }
    }

    pub(super) fn exit(self, context: &GunContext, turn: &mut Turn<'_, impl Combatant>) {
        if self.fire_timer.is_started() {
            context.stop_firing(turn);
        }
    }
}

/// Single shots, one after the other.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shots {
    /// Runs until the next shot.
    pub wait_timer: Timer,
}

impl Shots {
    pub(super) fn enter(context: &GunContext, turn: &mut Turn<'_, impl Combatant>) -> (Self, Next) {
        let has_started = turn.who.can_shoot(context.index)
            && context.has_bullets(turn)
            && context.sees_enough(turn)
            && context.is_in_range(turn)
            && context.is_aimed(turn)
            && context.start_firing(turn);
        (Self::default(), if has_started { Next::Stay } else { Next::Fail })
    }

    pub(super) fn update(&mut self, context: &GunContext, is_first: bool, turn: &mut Turn<'_, impl Combatant>) -> Next {
        let has_shot = turn.who.attack_state(context.index) != AttackState::Fire;
        if !self.wait_timer.is_started() && !is_first && has_shot && !turn.who.is_firing_blindly() {
            let seconds = if context.has_bullets(turn) { context.wait(turn) } else { 0.0 };
            self.wait_timer = Timer::start(seconds, turn.clock);
        }
        if !self.wait_timer.is_started() || !self.wait_timer.is_over(turn.clock) {
            Next::Stay
        } else if context.should_stop_covering(turn) {
            Next::Ascend
        } else {
            Next::Restart
        }
    }

    pub(super) fn exit(context: &GunContext, turn: &mut Turn<'_, impl Combatant>) {
        context.stop_firing(turn);
    }
}

/// A shot with a gun that has to be charged first.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChargedShot {
    /// What follows after the shot.
    pub shots: Shots,
    /// Runs until the gun is charged. It is stopped after the shot.
    pub charge_timer: Timer,
}

impl ChargedShot {
    pub(super) fn enter(context: &GunContext, turn: &mut Turn<'_, impl Combatant>) -> (Self, Next) {
        let can_start = turn.who.can_shoot(context.index)
            && context.has_bullets(turn)
            && (context.is_covering() || turn.who.state().target.is_unobstructed)
            && context.sees_enough(turn)
            && context.is_in_range(turn);
        if !can_start {
            return (Self::default(), Next::Fail);
        }
        let has_started = turn.who.act(Act::HoldCharge, Some(context.index));
        let charge_timer = Timer::start(context.charge_time(turn), turn.clock);
        let next = if has_started { Next::Stay } else { Next::Fail };
        (Self { shots: Shots::default(), charge_timer }, next)
    }

    pub(super) fn update(&mut self, context: &GunContext, is_first: bool, turn: &mut Turn<'_, impl Combatant>) -> Next {
        if !self.charge_timer.is_started() {
            return self.shots.update(context, is_first, turn);
        }
        if !self.charge_timer.is_over(turn.clock) {
            return Next::Stay;
        }
        if context.sees_enough(turn) && context.is_in_range(turn) && context.is_aimed(turn) {
            if !context.start_firing(turn) {
                return Next::Fail;
            }
            self.charge_timer = Timer::STOPPED;
        } else if context.should_start_covering(turn) {
            return Next::Fail;
        } else {
            self.charge_timer = turn.extended(self.charge_timer, turn.rules.guns.charge_interval);
        }
        Next::Stay
    }
}

/// Loads the gun where somebody stands.
pub(super) fn begin_reload(turn: &mut Turn<'_, impl Combatant>) -> Next {
    if turn.who.act(Act::Reload, None) { Next::Stay } else { Next::Fail }
}

/// Waits until the gun is loaded.
pub(super) fn update_reload(is_first: bool, turn: &Turn<'_, impl Combatant>) -> Next {
    if is_first || turn.who.gun_state() == GunState::Reloading { Next::Stay } else { Next::Ascend }
}

/// Loads one more bullet after an animation has said that one is in, if the gun loads them one by one.
pub(super) fn reload_on(event: Name, context: &GunContext, turn: &mut Turn<'_, impl Combatant>) {
    const LOADED: &str = "ReloadComplete";
    /// The flag of guns whose bullets are loaded one by one.
    const LOADS_EACH_SHOT: u32 = 1 << 3;

    if event != Name::new(LOADED) || turn.random.unit() > turn.rules.guns.single_reload_chance {
        return;
    }
    let Some(stats) = context.stats(turn) else { return };
    if stats.flags & LOADS_EACH_SHOT != 0 && turn.who.bullets(context.index) < u32::from(stats.capacity) {
        turn.who.act(Act::Reload, None);
    }
}

/// Somebody hides beside something while they load their gun, and comes back.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HiddenReload {
    /// The way to the place, or back.
    pub path: Option<PathKey>,
    /// Where they came from. Nothing once they go back.
    pub start: Option<Vec3>,
}

/// Where somebody can hide to load their gun.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct HidingPlace {
    place: Vec3,
    least_distance: f32,
}

impl HidingPlace {
    /// Looks for one to either side, where the target cannot be seen from.
    pub(super) fn find(turn: &mut Turn<'_, impl Combatant>) -> Option<Self> {
        let target = turn.who.place_of(turn.who.target()?);
        let own = turn.who.place();
        let to_left = maths::direction((own - target).cross(Vec3::Z));
        /// How likely each side is taken first.
        const EVEN: f32 = 0.5;
        let is_left = turn.who.takes_second_side([to_left, -to_left], EVEN, turn.random);
        let width = turn.who.width();
        [is_left, !is_left].into_iter().find_map(|is_second| {
            let side = if is_second { 1.0 } else { -1.0 };
            let end = own + to_left * width * turn.rules.guns.hiding_distance * side;
            let least_distance = width * turn.rules.guns.least_hiding_distance;
            let speed = turn.who.side_speed(!is_second);
            let path = StraightPath { start: own, end, speed, min_distance: least_distance };
            let place = turn.who.straight_goal(&path, WAY)?;
            (!turn.who.sees_target_from(place)).then_some(Self { place, least_distance })
        })
    }

    /// Whether somebody is in such a position that hiding makes sense.
    pub(super) fn is_needed(turn: &Turn<'_, impl Combatant>) -> bool {
        use std::f32::consts::FRAC_PI_4;

        let who = &*turn.who;
        let target = who.target().map(|target| who.place_of(target));
        who.state().target.is_unobstructed
            && who.can_strafe()
            && target.is_some_and(|target| who.aims_toward(target, FRAC_PI_4))
            && !who.is_lame()
    }
}

/// What matters on the way to a hiding place.
const WAY: PlaceChecks = PlaceChecks::NO_THREATS.union(PlaceChecks::NO_ALLY_LINE_OF_FIRE);
/// What matters where somebody comes back to.
const BACK: PlaceChecks = PlaceChecks::NO_THREATS.union(PlaceChecks::NO_LINE_OF_FIRE).union(PlaceChecks::AIM);

impl HiddenReload {
    /// Sets out to a hiding place.
    pub(super) fn enter(hiding: HidingPlace, turn: &mut Turn<'_, impl Combatant>) -> (Self, Next) {
        let own = turn.who.place();
        let mut path = None;
        if turn.random.unit() <= turn.rules.guns.shuffle_chance
            && let Some(step) = turn.who.find_shuffle(hiding.place - own, hiding.least_distance, turn.random)
            && turn.who.is_good_place(step.goal, step.seconds, WAY)
            && !turn.who.sees_target_from(step.goal)
            && turn.who.shuffle()
        {
            path = Some(turn.who.add_animated_path(step.goal));
        }
        if path.is_none() && turn.who.act(Act::Reload, None) {
            path = Some(turn.who.add_straight_path(hiding.place));
        }
        (Self { path, start: Some(own) }, if path.is_some() { Next::Stay } else { Next::Fail })
    }

    pub(super) fn update(&mut self, turn: &mut Turn<'_, impl Combatant>) -> Next {
        if let Some(path) = self.path {
            turn.who.update_path(path);
            let (state, is_animated) = turn.who.path_state(path);
            if is_on_way(state) {
                return Next::Stay;
            }
            let next = if self.start.is_none() {
                Next::Ascend
            } else if state == PathState::Failed || is_animated && !turn.who.act(Act::Reload, None) {
                Next::Fail
            } else {
                Next::Stay
            };
            turn.who.remove_path(path);
            self.path = None;
            return next;
        }
        if turn.who.gun_state() == GunState::Reloading { Next::Stay } else { self.go_back(turn) }
    }

    fn go_back(&mut self, turn: &mut Turn<'_, impl Combatant>) -> Next {
        /// They have to go all the way.
        const ALL: f32 = -1.0;

        let own = turn.who.place();
        let Some((start, target)) = self.start.zip(turn.who.target()) else { return Next::Ascend };
        let to_left = (own - turn.who.place_of(target)).cross(Vec3::Z);
        let speed = turn.who.side_speed((start - own).dot(to_left) <= 0.0);
        let way = StraightPath { start: own, end: start, speed, min_distance: ALL };
        let Some(start) = turn.who.straight_goal(&way, WAY) else { return Next::Ascend };
        if turn.random.unit() <= turn.rules.guns.shuffle_chance
            && let Some(step) = turn.who.find_shuffle(start - own, 0.0, turn.random)
            && turn.who.is_good_place(step.goal, step.seconds, BACK)
            && turn.who.shuffle()
        {
            self.path = Some(turn.who.add_animated_path(step.goal));
        }
        if self.path.is_none() {
            self.path = Some(turn.who.add_straight_path(start));
        }
        self.start = None;
        Next::Stay
    }

    pub(super) fn exit(self, turn: &mut Turn<'_, impl Combatant>) {
        if let Some(path) = self.path {
            turn.who.remove_path(path);
        }
    }
}
