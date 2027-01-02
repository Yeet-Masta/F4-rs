//! Blocking, parrying, and striking with what one blocks with.

use f4_core::settings::settings;
use f4_world::time::Timer;

use super::{Combatant, Turn, combatant::AttackState, strikes::StrikeContext};
use crate::combat::{aim::motion::Act, controller::Line, tree::Next};

settings! {
    /// How people in a fight block.
    pub struct BlockSettings {
        /// The part of the angle of a blow that counts for somebody who wants to block it.
        angle_part: f32 = Game("fCombatBlockStrikeAngleMult", 0.9),
        /// Nobody blocks a target that goes away faster than this.
        retreat_speed: f32 = Game("fCombatBlockMaxTargetRetreatVelocity", 128.0),
        /// For how many seconds somebody looks ahead at where both will be.
        foresight: f32 = Game("fCombatAnticipateTime", 0.5),
        /// Seconds between two looks at dangers such as explosions.
        danger_interval: f32 = Game("fCombatBlockThreatUpdateTime", 0.5),
        /// The least time for which somebody goes on to block after the last danger, in seconds.
        min_calm: f32 = Game("fCombatBlockThreatCooldownTimeMin", 2.0),
        /// The most time.
        max_calm: f32 = Game("fCombatBlockThreatCooldownTimeMax", 4.0),
    }
}

/// Seconds between two thoughts of somebody who blocks about striking with the shield.
const BASH_INTERVAL: f32 = 0.25;

/// Somebody blocks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Blocking {
    /// Runs until they can stop.
    pub block_timer: Timer,
    /// Runs until they think about striking with the shield. It is stopped while they do so.
    pub bash_timer: Timer,
    /// Runs until the next look at how far away the target is. Only if they do not wait for a certain blow.
    pub distance_timer: Option<Timer>,
}

impl Blocking {
    /// Blocks a blow that is on its way.
    pub(super) fn enter_for_blow(turn: &mut Turn<'_, impl Combatant>) -> (Self, Next) {
        const SECONDS: [f32; 2] = [1.0, 2.0];

        let who = &*turn.who;
        let is_needed = who.target_strike_state() == AttackState::Draw
            && who.state().target.report.is_detected
            && who.target().is_some_and(|target| {
                who.strikes_toward(target, None, turn.rules.blocks.angle_part) && who.will_be_struck(target)
            });
        if !is_needed {
            return (Self::default(), Next::Fail);
        }
        turn.who.act(Act::Block, None);
        let [min, max] = SECONDS;
        let block_timer = Timer::start(turn.random.between(min, max), turn.clock);
        (Self { block_timer, bash_timer: Timer::start(BASH_INTERVAL, turn.clock), distance_timer: None }, Next::Stay)
    }

    /// Blocks because somebody is near who strikes.
    pub(super) fn enter(turn: &mut Turn<'_, impl Combatant>) -> (Self, Next) {
        if !should_block(turn) {
            return (Self::default(), Next::Fail);
        }
        turn.who.act(Act::Block, None);
        let block_timer = Timer::start(turn.rules.blocking.time(&turn.who.temper()), turn.clock);
        let bash_timer = Timer::start(BASH_INTERVAL, turn.clock);
        (
            Self { block_timer, bash_timer, distance_timer: Some(Timer::start(DISTANCE_INTERVAL, turn.clock)) },
            Next::Stay,
        )
    }

    /// Whether they were sent to strike with the shield. It does not matter how that ends.
    pub(super) fn is_bashing(&self) -> bool {
        !self.bash_timer.is_started()
    }

    pub(super) fn update(&mut self, turn: &mut Turn<'_, impl Combatant>) -> Next {
        let clock = turn.clock;
        if self.is_bashing() {
            self.bash_timer = Timer::start(BASH_INTERVAL, clock);
        }
        if self.bash_timer.is_over(clock) {
            self.bash_timer = Timer::STOPPED;
            return Next::Descend;
        }
        let may_stop = self.block_timer.is_over(clock)
            || match &mut self.distance_timer {
                None => turn.who.is_target_helpless(),
                Some(timer) if timer.is_over(clock) => {
                    *timer = Timer::start(DISTANCE_INTERVAL, clock);
                    is_target_far(turn)
                }
                Some(_) => false,
            };
        if may_stop && can_stop(turn.who) {
            return Next::Ascend;
        }
        Next::Stay
    }

    pub(super) fn exit(self, turn: &mut Turn<'_, impl Combatant>) {
        if self.block_timer.is_started() {
            turn.who.act(Act::StopBlock, None);
        }
    }
}

/// Seconds between two looks at how far away the target is.
const DISTANCE_INTERVAL: f32 = 1.0;

fn should_block(turn: &Turn<'_, impl Combatant>) -> bool {
    let (who, rules) = (&*turn.who, turn.rules);
    let Some(target) = who.target() else { return false };
    let is_threatened = who.state().target.is_in_sight
        && !who.is_target_blocking()
        && who.does_target_strike()
        && who.is_struck_toward()
        && who.approach_speed(target) > -rules.blocks.retreat_speed;
    let start = rules.blocking.start_distance(&who.temper(), who.striker());
    is_threatened && who.expected_distance_squared(target, rules.blocks.foresight) <= start * start
}

fn is_target_far(turn: &Turn<'_, impl Combatant>) -> bool {
    let (who, rules) = (&*turn.who, turn.rules);
    let Some(target) = who.target() else { return false };
    let stop = rules.blocking.stop_distance(&who.temper(), who.striker());
    who.distance_squared(target) > stop * stop
}

/// Whether a danger comes from the front, which a shield keeps away.
fn is_endangered(who: &impl Combatant) -> bool {
    who.is_danger_ahead(std::f32::consts::FRAC_PI_2)
}

/// Whether nothing would hit somebody who stops to block.
fn can_stop(who: &impl Combatant) -> bool {
    !who.is_bashing() && !who.target().is_some_and(|target| who.will_be_struck(target)) && !is_endangered(who)
}

/// Somebody blocks something dangerous, such as an explosion.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BlockingDanger {
    /// Runs until the next look at the dangers.
    pub look_timer: Timer,
    /// Runs until they stop, once there is no danger any more.
    pub calm_timer: Timer,
}

impl BlockingDanger {
    pub(super) fn enter(turn: &mut Turn<'_, impl Combatant>) -> (Self, Next) {
        if !is_endangered(turn.who) {
            return (Self::default(), Next::Fail);
        }
        turn.who.act(Act::Block, None);
        let look_timer = Timer::start(turn.rules.blocks.danger_interval, turn.clock);
        (Self { look_timer, calm_timer: Timer::STOPPED }, Next::Stay)
    }

    pub(super) fn update(&mut self, turn: &mut Turn<'_, impl Combatant>) -> Next {
        let (settings, clock) = (&turn.rules.blocks, turn.clock);
        if self.look_timer.is_over(clock) {
            if !can_stop(turn.who) {
                self.calm_timer = Timer::STOPPED;
            } else if !self.calm_timer.is_started() {
                let seconds = turn.random.between(settings.min_calm, settings.max_calm);
                self.calm_timer = Timer::start(seconds, clock);
            }
            self.look_timer = Timer::start(settings.danger_interval, clock);
        } else if self.calm_timer.is_started() && self.calm_timer.is_over(clock) {
            if can_stop(turn.who) {
                return Next::Ascend;
            }
            self.calm_timer = Timer::STOPPED;
        }
        Next::Stay
    }

    pub(super) fn exit(self, turn: &mut Turn<'_, impl Combatant>) {
        if self.look_timer.is_started() {
            turn.who.act(Act::StopBlock, None);
        }
    }
}

/// Strikes with a shield or a gun.
pub(super) fn begin_bash(context: &mut StrikeContext, turn: &mut Turn<'_, impl Combatant>) -> Next {
    let can_bash = turn.who.can_bash() && turn.who.state().target.report.is_detected;
    let Some(target) = turn.who.target().filter(|_| can_bash) else { return Next::Fail };
    if context.start(target, turn).is_none() {
        return Next::Fail;
    }
    turn.who.say(Line::Bash);
    Next::Stay
}

/// Waits for the end of such a blow.
pub(super) fn update_bash(turn: &Turn<'_, impl Combatant>) -> Next {
    if turn.who.strike_state() == AttackState::None { Next::Ascend } else { Next::Stay }
}

/// Blocks a blow at the right moment.
pub(super) fn begin_parry(turn: &mut Turn<'_, impl Combatant>) -> Next {
    let who = &*turn.who;
    let can_parry = who.can_parry()
        && who.target_strike_state() == AttackState::Swing
        && who.state().target.report.is_detected
        && who.target().is_some_and(|target| {
            who.strikes_toward(target, None, turn.rules.blocks.angle_part) && who.will_be_struck(target)
        });
    if can_parry && turn.who.act(Act::Parry, None) { Next::Stay } else { Next::Fail }
}

/// Waits until the parry is over.
pub(super) fn update_parry(turn: &Turn<'_, impl Combatant>) -> Next {
    if turn.who.is_blocking() { Next::Stay } else { Next::Ascend }
}
