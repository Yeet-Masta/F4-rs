//! Questions about what a group thinks of others. Factions and races have such lists.

use super::Reaction;

impl Reaction {
    /// The one with the lowest number of those that are `wanted`, and of several the first.
    ///
    /// Like the original, this leaves out one with the greatest number that there is.
    pub fn lowest(reactions: &[Self], wanted: impl Fn(&Self) -> bool) -> Option<&Self> {
        let known = reactions.iter().filter(|reaction| reaction.reaction != i32::MAX && wanted(reaction));
        known.min_by_key(|reaction| reaction.reaction)
    }

    /// The one with the highest number of those that are `wanted`, and of several the first.
    ///
    /// Like the original, this leaves out one with the least number that there is.
    pub fn highest(reactions: &[Self], wanted: impl Fn(&Self) -> bool) -> Option<&Self> {
        let known = reactions.iter().filter(|reaction| reaction.reaction != i32::MIN && wanted(reaction));
        known.reduce(|highest, other| if other.reaction > highest.reaction { other } else { highest })
    }

    /// Takes the one at a place out of the list, if there is one.
    pub fn remove(reactions: &mut Vec<Self>, place: usize) {
        if place < reactions.len() {
            reactions.remove(place);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_several_the_first_counts() {
        let reaction = |reaction, in_fight| Reaction { to: None, reaction, in_fight };
        let reactions = [reaction(5, 0), reaction(-5, 1), reaction(-5, 2), reaction(5, 3)];
        assert_eq!(Reaction::lowest(&reactions, |_| true), Some(&reactions[1]));
        assert_eq!(Reaction::highest(&reactions, |_| true), Some(&reactions[0]));
        assert_eq!(Reaction::highest(&reactions, |one| one.in_fight > 0), Some(&reactions[3]));
        assert_eq!(Reaction::lowest(&[], |_| true), None);
    }
}
