//! Which attacks somebody has.

use f4_forms::person::{Attack, Attacks};

/// The attacks of somebody whose own ones are for a [race](Attacks::default_race), each with the name of its event.
///
/// The race says which attacks there are, and what they are if the person does not say it. So attacks that only the
/// person has do not count.
pub fn with_those_of_race(own: &Attacks, race: &Attacks) -> Vec<(String, Attack)> {
    let replaced = own.attacks.iter().filter(|(event, _)| find(&race.attacks, event).is_some());
    let others = race.attacks.iter().filter(|(event, _)| find(&own.attacks, event).is_none());
    replaced.chain(others).cloned().collect()
}

/// The attack that an event of the movements begins.
pub fn find<'a>(attacks: &'a [(String, Attack)], event: &str) -> Option<&'a Attack> {
    attacks.iter().find(|(name, _)| name.eq_ignore_ascii_case(event)).map(|(_, attack)| attack)
}

/// The attack that does the most damage, for a strike that should kill.
///
/// If several do the same, it is the first one. In the original it is any of them, as its table has no order.
pub fn strongest(attacks: &[(String, Attack)]) -> Option<&(String, Attack)> {
    attacks.iter().reduce(|best, other| if other.1.damage_factor > best.1.damage_factor { other } else { best })
}

/// What an event of the movements begins, as far as fights are concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttackEvent {
    /// A strike with a weapon or a fist.
    Strike,
    /// An attack that moves both people together.
    Paired,
}

impl AttackEvent {
    /// The one that the name of an event tells, if it is one.
    pub fn of(event: &str) -> Option<Self> {
        let begins_with = |start: &str| {
            event.as_bytes().get(..start.len()).is_some_and(|begin| begin.eq_ignore_ascii_case(start.as_bytes()))
        };
        if begins_with("melee") {
            Some(Self::Strike)
        } else if begins_with("syncAttack") {
            Some(Self::Paired)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::person::{Attack, Attacks};

    use super::{AttackEvent, strongest, with_those_of_race};

    /// Attacks with these names and factors for their damage.
    fn attacks(list: &[(&str, f32)]) -> Attacks {
        let attack =
            |&(event, damage_factor): &(&str, f32)| (event.to_owned(), Attack { damage_factor, ..Attack::default() });
        let mut attacks = Attacks::default();
        attacks.attacks = list.iter().map(attack).collect();
        attacks
    }

    #[test]
    fn the_race_says_which_attacks_there_are() {
        let own = attacks(&[("attackBite", 2.0), ("attackSting", 9.0)]);
        let race = attacks(&[("ATTACKBITE", 1.0), ("attackTail", 1.5)]);
        let all = with_those_of_race(&own, &race);
        assert_eq!(all, attacks(&[("attackBite", 2.0), ("attackTail", 1.5)]).attacks);
        assert_eq!(strongest(&all).unwrap().0, "attackBite");
    }

    #[test]
    fn the_first_of_equal_attacks_is_taken() {
        assert_eq!(strongest(&[]), None);
        let equal = attacks(&[("a", 1.0), ("b", 2.0), ("c", 2.0)]);
        assert_eq!(strongest(&equal.attacks).unwrap().0, "b");
    }

    #[test]
    fn the_case_of_events_does_not_matter() {
        assert_eq!(AttackEvent::of("MeleeStart"), Some(AttackEvent::Strike));
        assert_eq!(AttackEvent::of("SyncAttackBear"), Some(AttackEvent::Paired));
        assert_eq!(AttackEvent::of("mele"), None);
        assert_eq!(AttackEvent::of("mele\u{e9}"), None);
    }
}
