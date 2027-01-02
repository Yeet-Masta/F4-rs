//! Throwing grenades and weapons.

use f4_core::settings::settings;
use f4_world::{ActorKey, time::TimeStamp};
use glam::Vec3;

use super::{Combatant, CoverCall, EquipIndex, Turn, aims, combatant::AttackState};
use crate::combat::{
    aim::{AimFlags, Rank, Shot, motion::Act},
    board::{SuppressionKey, keys},
    controller::{AimKey, Line},
    formulas::stretch,
    tree::Next,
    weapons::{Item, Object},
};

settings! {
    /// When people in a fight throw grenades.
    pub struct GrenadeSettings {
        /// The part of its strength that an explosion still has at the edge of what counts as its radius.
        edge_strength: f32 = Game("fCombatRangedGrenadeExplosionRadiusPower", 0.25),
        /// Nobody throws one at a target that is nearer than this.
        min_range: f32 = Game("fCombatRangedGrenadeThrowMinimumRange", 512.0),
        /// Seconds between the throw and the moment in which the grenade lies still.
        delay: f32 = Game("fCombatRangedGrenadeProjectileDelay", 0.5),
        /// The arc in degrees in which the target has to be.
        arc: f32 = Game("fCombatRangedGrenadeProjectileFiringArc", 30.0),

        /// Seconds between two grenades of somebody.
        pause: f32 = Game("fCombatRangedGrenadeThrowDelay", 7.5),
        /// The same if they cannot come to the target.
        unreachable_pause: f32 = Game("fCombatRangedGrenadeThrowUnreachableDelay", 2.5),
        /// Seconds between two grenades of a group, if that is less.
        group_pause: f32 = Game("fCombatRangedGrenadeThrowGroupDelay", 5.0),

        /// So many seconds after the last one the factor for the chance begins to grow.
        min_rest: f32 = Game("fCombatRangedGrenadeThrowChanceMultTimeMin", 7.5),
        /// After so many seconds it is greatest.
        max_rest: f32 = Game("fCombatRangedGrenadeThrowChanceMultTimeMax", 30.0),
        /// The least factor for somebody who has thrown one.
        least_factor: f32 = Game("fCombatRangedGrenadeThrowChanceMultMin", 1.0),
        /// The least factor for somebody who has thrown none.
        first_factor: f32 = Game("fCombatRangedGrenadeThrowChanceMultInitial", 2.0),
        /// The greatest factor.
        most_factor: f32 = Game("fCombatRangedGrenadeThrowChanceMultMax", 10.0),
        /// The factor in cover.
        cover_factor: f32 = Game("fCombatRangedGrenadeThrowChanceMultCover", 0.5),
        /// The factor for somebody who covers others.
        covering_factor: f32 = Game("fCombatRangedGrenadeThrowChanceMultSuppressing", 10.0),
        /// The factor for somebody whose grenades run out.
        spending_factor: f32 = Game("fCombatRangedGrenadeThrowChanceMultLimited", 0.25),

        /// Who hides is driven out if the last grenade was longer ago than so many seconds.
        flush_pause: f32 = Game("fCombatRangedGrenadeFlushTargetDelay", 15.0),
        /// The same for the last one of the group.
        flush_group_pause: f32 = Game("fCombatRangedGrenadeFlushTargetGroupDelay", 5.0),
        /// That makes sense for so many seconds after the fighter saw the target.
        flush_memory: f32 = Game("fCombatRangedGrenadeFlushTargetLastSeenTime", 5.0),

        /// Only a grenade with a larger radius than this is for several targets.
        group_radius: f32 = Game("fCombatRangedGrenadeThrowAtGroupMinExplosionRadius", 192.0),
        /// It has to reach so many targets.
        group_count: i32 = Game("iCombatRangedGrenadeThrowAtGroupTargetCountMin", 2),
        /// The same if the player is among them, or somebody who keeps their distance.
        wary_group_count: i32 = Game("iCombatRangedGrenadeThrowAtGroupTargetCountMax", 3),

        /// How likely somebody offers to cover others with a grenade.
        cover_chance: f32 = Game("fCombatRangedGrenadeSuppressChance", 0.75),
        /// How likely somebody covers themselves with one.
        own_cover_chance: f32 = Game("fCombatRangedGrenadeSuppressChanceSelf", 0.5),
        /// How good that is, compared with shots.
        cover_score: f32 = Game("fCombatRangedGrenadeSuppressScoreMult", 0.25),
    }

    /// When people in a fight throw weapons.
    pub struct ThrowSettings {
        /// Nobody throws one at a target that is nearer than this.
        min_range: f32 = Game("fCombatRangedThrowMinimumRange", 384.0),
        /// The arc in degrees in which the target has to be.
        arc: f32 = Game("fCombatRangedThrowProjectileFiringArc", 90.0),
        /// Seconds between two of them.
        pause: f32 = Game("fCombatRangedThrowDelay", 5.0),
        /// The same if they cannot come to the target.
        unreachable_pause: f32 = Game("fCombatRangedThrowUnreachableDelay", 2.5),
        /// So many seconds after the last one the factor for the chance begins to grow.
        min_rest: f32 = Game("fCombatRangedThrowChanceMultTimeMin", 2.5),
        /// After so many seconds it is greatest.
        max_rest: f32 = Game("fCombatRangedThrowChanceMultTimeMax", 15.0),
        /// The least factor.
        least_factor: f32 = Game("fCombatRangedThrowChanceMultMin", 1.0),
        /// The factor for the first one.
        first_factor: f32 = Game("fCombatRangedThrowChanceMultInitial", 8.0),
        /// The greatest factor.
        most_factor: f32 = Game("fCombatRangedThrowChanceMultMax", 10.0),
        /// The factor for somebody whose weapons run out.
        spending_factor: f32 = Game("fCombatRangedThrowChanceMultLimited", 0.5),
    }
}

/// What somebody throws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Missile {
    /// It explodes after a while.
    Grenade,
    /// It hurts whom it hits.
    Weapon,
}

/// What somebody has in mind who throws something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThrowContext {
    /// What kind of thing it is.
    pub missile: Missile,
    /// Aims at the target. Nothing if the thing has no projectile.
    pub aim: Option<AimKey>,
    /// The thing. Nothing if a save had one that does not exist any more.
    pub weapon: Option<Object>,
    /// Where it is held.
    pub index: EquipIndex,
    /// How far its explosion reaches. Only for grenades.
    pub radius: f32,
    /// When they threw one last.
    pub thrown_at: TimeStamp,
}

impl ThrowContext {
    /// Somebody gets ready to throw something.
    pub(super) fn new(missile: Missile, item: &Item, turn: &mut Turn<'_, impl Combatant>) -> Self {
        let index = turn.index_of(item);
        let weapon = item.object;
        let mut context = Self { missile, aim: None, weapon, index, radius: 0.0, thrown_at: TimeStamp::NEVER };
        let Some(weapon) = weapon else { return context };
        let Some(shot) = turn.who.shot(weapon, item.ammo(), index, aims::max_range(item)) else { return context };

        let (rules, gun) = (turn.rules, turn.who.gun(weapon));
        // It leaves the hand, and not a muzzle.
        let shot = Shot { node: None, ..shot };
        let mut aim = aims::shooting(shot, weapon, index, Rank::None, rules);
        aim.flags.insert(AimFlags::COVERING_FIRE);
        let min_range = match missile {
            Missile::Grenade => rules.grenades.min_range,
            Missile::Weapon => rules.throws.min_range,
        };
        aims::change(&mut aim, |shooting| {
            shooting.fire_time = gun.shot_seconds / gun.speed;
            shooting.range.min = aims::item_range(item).min.max(min_range);
            if missile == Missile::Grenade {
                shooting.delay = rules.grenades.delay;
            }
        });
        let aim = turn.who.add_aim(aim);
        turn.who.update_aim(aim, turn.random, turn.clock);
        context.aim = Some(aim);
        if missile == Missile::Grenade {
            let radius = turn.who.blast_distance(weapon, item.ammo(), rules.grenades.edge_strength);
            context.radius = radius.unwrap_or(0.0);
        }
        context
    }

    /// Lets go of everything.
    pub(super) fn exit(self, turn: &mut Turn<'_, impl Combatant>) {
        if let Some(aim) = self.aim {
            turn.who.remove_aim(aim);
        }
    }

    fn arc(&self, turn: &Turn<'_, impl Combatant>) -> f32 {
        match self.missile {
            Missile::Grenade => turn.rules.grenades.arc,
            Missile::Weapon => turn.rules.throws.arc,
        }
    }

    fn throw(&mut self, turn: &mut Turn<'_, impl Combatant>) -> bool {
        let is_thrown = turn.who.act(Act::Throw, Some(self.index));
        if is_thrown && let Some(aim) = self.aim {
            turn.begin_firing(aim);
            self.thrown_at = TimeStamp::now(turn.clock);
            if self.missile == Missile::Grenade {
                turn.who.say(Line::ThrowGrenade);
                turn.who.group_board().set(keys::GRENADE_THROWN, TimeStamp::now(turn.clock));
            }
        }
        is_thrown
    }

    /// Whether the last one was long enough ago.
    fn is_due(&self, turn: &mut Turn<'_, impl Combatant>) -> bool {
        let state = &turn.who.state();
        let is_unreachable = turn.who.target().is_some_and(|target| state.reach.distance(target) > 0.0);
        let (grenades, throws) = (&turn.rules.grenades, &turn.rules.throws);
        let pause = match (self.missile, is_unreachable) {
            (Missile::Grenade, false) => grenades.pause,
            (Missile::Grenade, true) => grenades.unreachable_pause,
            (Missile::Weapon, false) => throws.pause,
            (Missile::Weapon, true) => throws.unreachable_pause,
        };
        if self.thrown_at.elapsed(turn.clock) < pause {
            return false;
        }
        match self.missile {
            Missile::Grenade => seconds_since_group_threw(turn) >= pause.min(grenades.group_pause),
            Missile::Weapon => true,
        }
    }

    /// How likely they throw one now.
    pub(super) fn chance(&self, turn: &Turn<'_, impl Combatant>) -> f32 {
        let (who, rules, clock) = (&*turn.who, turn.rules, turn.clock);
        let has_thrown = self.thrown_at != TimeStamp::NEVER;
        let spends = self.weapon.is_some_and(|weapon| who.spends(weapon));
        match self.missile {
            Missile::Grenade => {
                let settings = &rules.grenades;
                let (rest, least) = if has_thrown {
                    (self.thrown_at.elapsed(clock), settings.least_factor)
                } else {
                    (who.seconds_in_fight(clock), settings.first_factor)
                };
                let for_rest = stretch(rest, [settings.min_rest, settings.max_rest], [least, settings.most_factor]);
                let for_cover = if who.is_in_cover() { settings.cover_factor } else { 1.0 };
                let for_covering = if who.is_covering() { settings.covering_factor } else { 1.0 };
                let for_spending = if spends { settings.spending_factor } else { 1.0 };
                let chance = rules.throwing.grenade_chance(&who.temper());
                for_spending * (for_rest * chance * for_cover * for_covering)
            }
            Missile::Weapon => {
                let settings = &rules.throws;
                let for_rest = if has_thrown {
                    let onto = [settings.least_factor, settings.most_factor];
                    stretch(self.thrown_at.elapsed(clock), [settings.min_rest, settings.max_rest], onto)
                } else {
                    settings.first_factor
                };
                let for_spending = if spends { settings.spending_factor } else { 1.0 };
                for_spending * (for_rest * rules.throwing.chance(&who.temper()))
            }
        }
    }

    fn is_in_range(&self, turn: &mut Turn<'_, impl Combatant>) -> bool {
        self.aim.is_none_or(|aim| turn.is_in_range(aim))
    }

    fn is_aimed(&self, turn: &mut Turn<'_, impl Combatant>) -> bool {
        let arc = self.arc(turn);
        self.aim.is_none_or(|aim| turn.can_hit(aim, arc))
    }

    /// Throws one at the target.
    pub(super) fn throw_at_target(&mut self, turn: &mut Turn<'_, impl Combatant>) -> Next {
        let is_thrown = !turn.who.is_starting_attack()
            && turn.who.can_throw(self.index)
            && self.is_due(turn)
            && turn.who.state().target.report.is_known
            && self.is_in_range(turn)
            && self.is_aimed(turn)
            && self.throw(turn);
        if is_thrown { Next::Stay } else { Next::Fail }
    }

    /// Throws one at where the target hides, to drive it out.
    pub(super) fn flush_target(&mut self, turn: &mut Turn<'_, impl Combatant>) -> Next {
        let (settings, clock) = (&turn.rules.grenades, turn.clock);
        let sight = turn.who.state().target;
        // Who saw the target before the last grenade does not throw another one at the same place.
        let was_seen_since = self.thrown_at.elapsed(clock) > sight.seen_at.elapsed(clock);
        let is_thrown = sight.is_obstructed
            && self.thrown_at.elapsed(clock) > settings.flush_pause
            && sight.seen_at.elapsed(clock) < settings.flush_memory
            && was_seen_since
            && seconds_since_group_threw(turn) >= settings.flush_group_pause
            && turn.who.can_throw(self.index)
            && self.is_in_range(turn)
            && self.is_aimed(turn)
            && self.throw(turn);
        if is_thrown { Next::Stay } else { Next::Fail }
    }

    /// Throws one that reaches several targets.
    pub(super) fn throw_at_group(&mut self, turn: &mut Turn<'_, impl Combatant>) -> Next {
        if self.should_throw_at_group(turn) && self.throw(turn) { Next::Stay } else { Next::Fail }
    }

    fn should_throw_at_group(&self, turn: &mut Turn<'_, impl Combatant>) -> bool {
        let settings = &turn.rules.grenades;
        // As in the original, a negative number is a very large one.
        let has = |count: usize, needed: i32| count >= needed as u32 as usize;
        let count = turn.who.target_count();
        if !has(count, settings.group_count) || self.radius <= settings.group_radius {
            return false;
        }
        let is_wary = turn.who.target().is_some_and(|target| turn.who.is_player(target))
            || turn.who.distance_wanted_by_target() > settings.min_range;
        let needed = if is_wary { settings.wary_group_count } else { settings.group_count };
        let Some(aim) = self.aim else { return false };
        let can_throw = has(count, needed)
            && !turn.who.is_starting_attack()
            && turn.who.can_throw(self.index)
            && self.is_due(turn)
            && turn.who.state().target.report.is_known
            && self.is_in_range(turn);
        if !can_throw {
            return false;
        }
        let Some((place, seconds)) = turn.who.aim(aim).and_then(aims::target_place_and_time) else { return false };
        // The target itself counts as one of them.
        let others = (needed as u32 as usize).wrapping_sub(1);
        let reached = self.others_near(place, seconds, turn.who);
        reached.len() >= others
            && reached.iter().filter(|(other, at)| turn.who.blast_reaches(place, *other, *at)).take(others).count()
                >= others
            && self.is_aimed(turn)
    }

    /// The other targets of the group who will be near a place after some seconds, and where.
    fn others_near(&self, place: Vec3, seconds: f32, who: &impl Combatant) -> Vec<(ActorKey, Vec3)> {
        let target = who.target();
        let others = who.targets().into_iter().filter(|other| Some(*other) != target);
        others
            .map(|other| (other, who.expected_place(other, seconds)))
            .filter(|(_, at)| (place - *at).length_squared() < self.radius * self.radius)
            .collect()
    }

    /// Covers somebody with a grenade, or offers to.
    pub(super) fn hear_cover_call(&mut self, call: SuppressionKey, turn: &mut Turn<'_, impl Combatant>) {
        let settings = &turn.rules.grenades;
        match turn.who.cover_call(call) {
            None => {}
            Some(CoverCall::Begins) => {
                let is_thrown =
                    turn.who.can_throw(self.index) && self.is_in_range(turn) && self.is_aimed(turn) && self.throw(turn);
                if is_thrown {
                    turn.who.begin_cover(call);
                }
            }
            Some(CoverCall::Asks { is_own, is_only_question }) => {
                let chance = if is_own { settings.own_cover_chance } else { settings.cover_chance };
                let can_help = turn.random.unit() <= chance
                    && !is_only_question
                    && turn.who.can_throw(self.index)
                    && self.is_due(turn)
                    && turn.who.state().target.report.is_known;
                if can_help {
                    let aim = self.aim.and_then(|aim| turn.who.aim(aim)).and_then(aims::target_place);
                    let place = aim.unwrap_or_else(|| turn.who.believed_place());
                    let score = turn.who.cover_score(call, place) * settings.cover_score;
                    if score > 0.0 {
                        turn.who.offer_cover(call, score);
                    }
                }
            }
        }
    }

    /// Waits until the thing has left the hand.
    pub(super) fn update(&self, is_first: bool, turn: &Turn<'_, impl Combatant>) -> Next {
        let is_throwing = is_first || turn.who.attack_state(self.index) == AttackState::Fire;
        if is_throwing { Next::Stay } else { Next::Ascend }
    }

    /// The aim can go on with the target.
    pub(super) fn finish(&self, turn: &mut Turn<'_, impl Combatant>) {
        if let Some(aim) = self.aim {
            turn.end_firing(aim);
        }
    }
}

fn seconds_since_group_threw(turn: &mut Turn<'_, impl Combatant>) -> f32 {
    turn.who.group_board().value(keys::GRENADE_THROWN).elapsed(turn.clock)
}

/// Whether somebody is still too far away to throw anything, and goes on towards the target.
pub(super) fn is_advancing(turn: &Turn<'_, impl Combatant>) -> bool {
    let ranges = turn.who.ranges();
    ranges.farthest.max(turn.rules.grenades.min_range) < ranges.target.min
}
