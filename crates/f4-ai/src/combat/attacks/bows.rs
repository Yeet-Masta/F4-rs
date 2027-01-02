//! Shooting with bows.

use f4_core::{name::Name, settings::settings};
use f4_world::time::{TimeStamp, Timer};

use super::{Combatant, EquipIndex, Turn, aims, combatant::AttackState};
use crate::combat::{
    aim::{AimFlags, Rank, motion::Act},
    controller::{AimKey, Line},
    tree::Next,
    weapons::Item,
};

settings! {
    /// How people in a fight use their bows.
    pub struct BowSettings {
        /// How badly everybody shoots: 0 would be somebody who never misses.
        inaccuracy: f32 = Game("fCombatRangedBowAimVariance", 0.9),
        /// Seconds after which somebody lowers a bow that they could not shoot with.
        max_hold: f32 = Game("fCombatRangedBowAttackMaximumHoldTime", 10.0),
        /// The arc in degrees in which the target has to be for an arrow to hit it.
        arc: f32 = Game("fCombatRangedBowProjectileFiringArc", 30.0),
    }
}

/// What somebody has in mind who fights with a bow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BowContext {
    /// Aims at the target. Nothing if there is no arrow.
    pub aim: Option<AimKey>,
    /// Where the bow is held.
    pub index: EquipIndex,
}

impl BowContext {
    /// Somebody begins to fight with a bow.
    pub(super) fn new(item: &Item, turn: &mut Turn<'_, impl Combatant>) -> Self {
        let index = turn.index_of(item);
        let shot = item.object.zip(item.ammo()).and_then(|(bow, ammo)| {
            let shot = turn.who.shot(bow, Some(ammo), index, aims::max_range(item))?;
            Some((bow, shot))
        });
        let aim = shot.map(|(bow, shot)| {
            let mut aim = aims::shooting(shot, bow, index, Rank::High, turn.rules);
            aims::change(&mut aim, |shooting| shooting.inaccuracy = turn.rules.bows.inaccuracy);
            let aim = turn.who.add_aim(aim);
            turn.who.update_aim(aim, turn.random, turn.clock);
            aim
        });
        Self { aim, index }
    }

    /// Lets go of everything.
    pub(super) fn exit(self, turn: &mut Turn<'_, impl Combatant>) {
        if let Some(aim) = self.aim {
            turn.who.remove_aim(aim);
        }
    }

    /// Notes that the bow is drawn, and finds out how long it takes to let the arrow go.
    fn note_drawn(&self, turn: &mut Turn<'_, impl Combatant>) {
        let Some(key) = self.aim else { return };
        let Some(aim) = turn.who.aim_mut(key) else { return };
        aim.flags.insert(AimFlags::READY);
        let mut is_known = true;
        aims::change(aim, |shooting| is_known = shooting.fire_time != 0.0);
        if is_known {
            return;
        }
        if let Some(seconds) = turn.who.seconds_until(Act::ReleaseBow, self.index, Name::new("arrowRelease"))
            && let Some(aim) = turn.who.aim_mut(key)
        {
            aims::change(aim, |shooting| shooting.fire_time = seconds);
        }
    }

    fn release(&self, turn: &mut Turn<'_, impl Combatant>) -> bool {
        let is_released = turn.who.act(Act::ReleaseBow, Some(self.index));
        if is_released && let Some(aim) = self.aim {
            turn.begin_firing(aim);
        }
        is_released
    }

    fn lower(&self, turn: &mut Turn<'_, impl Combatant>) {
        if let Some(aim) = self.aim.and_then(|aim| turn.who.aim_mut(aim)) {
            aim.flags.remove(AimFlags::FIRING | AimFlags::READY);
        }
        let state = turn.who.attack_state(self.index);
        if matches!(state, AttackState::BowDraw | AttackState::BowAttached | AttackState::BowDrawn) {
            turn.who.act(Act::LowerBow, Some(self.index));
        }
    }
}

/// A shot with a bow.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BowShot {
    /// Runs until the arrow is let go. It is stopped before the bow is drawn, and after the shot.
    pub hold_timer: Timer,
    /// When the bow was drawn.
    pub drawn_at: TimeStamp,
}

impl BowShot {
    pub(super) fn enter(context: &BowContext, turn: &mut Turn<'_, impl Combatant>) -> (Self, Next) {
        let has_started = turn.who.can_shoot(context.index)
            && turn.is_engaged()
            && context.aim.is_none_or(|aim| turn.is_in_range(aim))
            && turn.who.act(Act::DrawBow, Some(context.index));
        (Self::default(), if has_started { Next::Stay } else { Next::Fail })
    }

    pub(super) fn update(&mut self, context: &BowContext, turn: &mut Turn<'_, impl Combatant>) -> Next {
        /// Seconds until somebody who could not shoot tries again.
        const AGAIN: f32 = 0.25;

        let state = turn.who.attack_state(context.index);
        if matches!(state, AttackState::None | AttackState::BowNextAttack) {
            return Next::Ascend;
        }
        if !self.hold_timer.is_started() {
            if state == AttackState::BowDrawn {
                context.note_drawn(turn);
                self.hold_timer = Timer::start(hold_time(turn), turn.clock);
                self.drawn_at = TimeStamp::now(turn.clock);
            }
        } else if self.drawn_at.elapsed(turn.clock) > turn.rules.bows.max_hold {
            context.lower(turn);
            self.hold_timer = Timer::STOPPED;
        } else if self.hold_timer.is_over(turn.clock) {
            let arc = turn.rules.bows.arc;
            let is_aimed = turn.who.state().target.report.is_known
                && context.aim.is_none_or(|aim| turn.is_in_range(aim) && turn.can_hit(aim, arc));
            if is_aimed && context.release(turn) {
                turn.who.say(Line::Attack);
                self.hold_timer = Timer::STOPPED;
            } else {
                self.hold_timer = Timer::start(AGAIN, turn.clock);
            }
        }
        Next::Stay
    }

    pub(super) fn exit(context: &BowContext, turn: &mut Turn<'_, impl Combatant>) {
        context.lower(turn);
    }
}

fn hold_time(turn: &mut Turn<'_, impl Combatant>) -> f32 {
    let Some(target) = turn.who.target() else { return 0.0 };
    let (extents, distance_squared) = (turn.who.extents(target), turn.who.distance_squared(target));
    turn.rules.bow_attack.hold_time(turn.shooting_boldness(), extents, distance_squared, turn.random)
}
