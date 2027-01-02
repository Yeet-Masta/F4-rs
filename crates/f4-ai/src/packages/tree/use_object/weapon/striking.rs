//! To strike with fists or with a weapon for the hand.

use super::{Action, Armed, AttackStep, Attacking, Blow, Deed, Fighter, Handling, Order, near::Means};
use crate::packages::places::Kind;

/// For how many blows they decide at once how many are power attacks.
const BLOWS: u8 = 20;
/// How likely a blow is chosen against something that is nobody, compared to others.
const CHANCE_AGAINST_OBJECTS: f32 = 10.0;
/// For how many seconds somebody blocks.
const BLOCK_SECONDS: f32 = 1.2;
/// From here on, a blow moves somebody, as the square of the distance.
const MOTION: f32 = 0.001;

impl<T> Armed<T> {
    /// Chooses a blow and begins it, or blocks.
    pub(super) fn strike(
        &mut self,
        order: &Order,
        handling: &Handling,
        means: Means,
        person: &mut impl Fighter<Travel = T>,
    ) {
        if person.is_walking() || order.only_aims || !person.can_strike() {
            return;
        }
        let Means { target, slot } = means;
        let is_person = person.presence(target).is_some_and(|presence| presence.kind == Kind::Actor);
        let victim = is_person.then_some(target);
        if let Some(victim) = victim
            && order.block_chance > 0.0
            && matches!(person.attack_step(victim, slot), AttackStep::Hit | AttackStep::FollowThrough)
            && person.random().unit() * 100.0 <= order.block_chance
        {
            self.seconds_left = BLOCK_SECONDS;
            self.attacking = Attacking::No;
            return;
        }

        let is_power = self.chooses_power_attack(order, person);
        let mut choices: Vec<(usize, f32)> = person
            .blows(slot)
            .iter()
            .filter(|blow| is_possible(blow, is_power, order, means, person))
            .filter_map(|blow| {
                let chance = victim.map_or(CHANCE_AGAINST_OBJECTS, |victim| person.choice_chance(blow.number, victim));
                (chance > 0.0).then_some((blow.number, chance))
            })
            .collect();
        let has_begun = if is_power && choices.is_empty() {
            person.act(Action::PowerAttack, Some(target), slot)
        } else {
            strike_one(&mut choices, is_power, handling, means, person)
        };
        if has_begun {
            let left = if is_power { &mut self.power_attacks } else { &mut self.plain_attacks };
            *left = left.saturating_sub(1);
            (self.attacking, self.seconds_left) = (Attacking::Begun, handling.animation);
        } else {
            self.attacking = Attacking::No;
            if person.is_blocking() {
                person.act_for_weapon(Deed::StopBlocking);
            }
        }
    }

    /// Whether the next blow is a power attack. As with cards, so many of all blows are as the package says.
    fn chooses_power_attack(&mut self, order: &Order, person: &mut impl Fighter<Travel = T>) -> bool {
        if self.plain_attacks == 0 && self.power_attacks == 0 {
            let percent = order.power_attacks.clamp(0.0, 100.0);
            let count = percent * 0.2;
            self.power_attacks = count.floor() as u8;
            if count != count.floor() && person.random().between(0.0, 100.0) < percent {
                self.power_attacks += 1;
            }
            self.plain_attacks = BLOWS - self.power_attacks;
        }
        let all = i32::from(self.plain_attacks) + i32::from(self.power_attacks);
        person.random().integer_between(0, all) < i32::from(self.power_attacks)
    }
}

/// Whether somebody can choose a blow now.
fn is_possible(blow: &Blow, is_power: bool, order: &Order, means: Means, person: &impl Fighter) -> bool {
    !blow.is_bash
        && blow.is_power == is_power
        && blow.chance > 0.0
        && (!order.stays || blow.is_charge || blow.motion.length_squared() <= MOTION)
        && (person.has_action_points() || person.blow_cost(blow.number, means.slot) <= 0.0)
}

/// Tries one blow after the other, in an order by chance, until one can begin.
fn strike_one(
    choices: &mut Vec<(usize, f32)>,
    is_power: bool,
    handling: &Handling,
    Means { target, slot }: Means,
    person: &mut impl Fighter,
) -> bool {
    let mut all: f32 = choices.iter().map(|&(_, chance)| chance).sum();
    while !choices.is_empty() {
        let mut rest = person.random().between(0.0, all);
        let place = choices
            .iter()
            .position(|&(_, chance)| {
                rest -= chance;
                rest < 0.0
            })
            .unwrap_or(0);
        let (number, chance) = choices[place];
        // Blows with a small chance are often left out, also if there is no other one.
        if chance >= person.random().unit()
            && person.would_hit(number, target, handling.strike_angle)
            && person.act(Action::Blow { number, is_power }, Some(target), slot)
        {
            return true;
        }
        all -= chance;
        choices.swap_remove(place);
    }
    false
}
