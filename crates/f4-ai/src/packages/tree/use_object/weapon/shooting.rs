//! To shoot with a gun or a bow.

use super::{Action, Armed, AttackStep, Attacking, Fighter, Handling, Held, Order, is_aimed, near::Means};
use crate::life::Gun;

/// How many seconds somebody waits at most for the end of a shot.
const SHOT_SECONDS: f32 = 2.0;

impl<T> Armed<T> {
    /// Goes on with shooting at the target, at which they aim already.
    pub(super) fn shoot(
        &mut self,
        order: &Order,
        handling: &Handling,
        held: Held,
        Means { target, slot }: Means,
        person: &mut impl Fighter<Travel = T>,
    ) {
        let step = person.attack_step(person.me(), slot);
        if order.only_aims {
            if person.can_hold_gun(Gun::Aiming) && !is_aimed(person.gun()) {
                person.act(Action::Sight, Some(target), slot);
            }
            return;
        }
        if person.is_empty(slot) {
            if order.crouches && !person.is_sneaking() {
                person.sneak(true);
            } else {
                person.act(Action::Reload, Some(target), slot);
                self.attacking = Attacking::No;
            }
            return;
        }
        if held.winds_up || held.gains_power {
            self.hold_trigger(order, held, step, Means { target, slot }, person);
            return;
        }

        let is_gun_ready = match person.gun() {
            Gun::None => !person.can_hold_gun(Gun::Ready) && !person.can_hold_gun(Gun::Aiming),
            Gun::Ready | Gun::Aiming => true,
            _ => false,
        };
        if !is_gun_ready {
            self.attacking = Attacking::No;
        }
        let (action, next, seconds) = if is_gun_ready && person.can_shoot(slot) {
            stand_up_again(order, person);
            (Action::Attack, Attacking::Ending, SHOT_SECONDS)
        } else if step == AttackStep::Next && is_gun_ready {
            (Action::PlainAttack, Attacking::No, SHOT_SECONDS)
        } else if step == AttackStep::BowDrawn {
            (Action::Release, Attacking::Begun, handling.animation)
        } else {
            return;
        };
        self.attack(action, (next, seconds), Means { target, slot }, person);
    }

    /// Goes on with a weapon for which they hold the trigger.
    fn hold_trigger(
        &mut self,
        order: &Order,
        held: Held,
        step: AttackStep,
        means: Means,
        person: &mut impl Fighter<Travel = T>,
    ) {
        stand_up_again(order, person);
        let lets_go = if held.winds_up {
            self.shots_fired >= self.shots
        } else {
            step != AttackStep::None && person.is_charged(means.slot)
        };
        let begins = held.gains_power && step != AttackStep::Fire
            || held.winds_up && !matches!(step, AttackStep::Fire | AttackStep::Firing);
        if lets_go {
            self.attack(Action::Release, (Attacking::Ending, SHOT_SECONDS), means, person);
        } else if begins {
            person.act(Action::Attack, Some(means.target), means.slot);
        }
    }

    /// Begins an animation, and waits for so many seconds at most if that is possible.
    fn attack(
        &mut self,
        action: Action,
        (next, seconds): (Attacking, f32),
        Means { target, slot }: Means,
        person: &mut impl Fighter<Travel = T>,
    ) {
        if person.act(action, Some(target), slot) {
            (self.attacking, self.seconds_left) = (next, seconds);
        } else {
            self.attacking = Attacking::No;
        }
    }
}

/// Lets those who got down to reload stand up.
fn stand_up_again(order: &Order, person: &mut impl Fighter) {
    if order.crouches && person.is_sneaking() {
        person.sneak(false);
    }
}
