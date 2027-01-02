//! What a faction thinks of others, when the game changes it.

use crate::{Any, Link, faction::Reaction};

/// What a list says about somebody, or nothing.
fn about(reactions: &[Reaction], to: Link<Any>) -> Option<&Reaction> {
    reactions.iter().find(|reaction| reaction.to == Some(to))
}

/// How much those with this list like somebody: 0 if it does not say so.
pub fn liking(reactions: &[Reaction], to: Link<Any>) -> i32 {
    about(reactions, to).map_or(0, |reaction| reaction.reaction)
}

/// What those with this list do about somebody in a fight: 0, which is nothing, if it does not say so.
pub fn in_fight(reactions: &[Reaction], to: Link<Any>) -> i32 {
    about(reactions, to).map_or(0, |reaction| reaction.in_fight)
}

/// Changes how much those with this list like somebody. What says nothing any more is taken out.
pub fn set_liking(reactions: &mut Vec<Reaction>, to: Link<Any>, liking: i32) {
    match place(reactions, to) {
        Some(place) if liking == 0 && reactions[place].in_fight == 0 => {
            reactions.remove(place);
        }
        Some(place) => reactions[place].reaction = liking,
        None if liking != 0 => reactions.push(Reaction { to: Some(to), reaction: liking, in_fight: 0 }),
        None => {}
    }
}

/// Adds to how much those with this list like somebody.
///
/// As in the original, they forget all about somebody if the sum is 0, also what they do in a fight.
pub fn change_liking(reactions: &mut Vec<Reaction>, to: Link<Any>, change: i32) {
    if change == 0 {
        return;
    }
    match place(reactions, to) {
        Some(place) => {
            let liking = reactions[place].reaction.wrapping_add(change);
            reactions[place].reaction = liking;
            if liking == 0 {
                reactions.remove(place);
            }
        }
        None => reactions.push(Reaction { to: Some(to), reaction: change, in_fight: 0 }),
    }
}

/// Changes what those with this list do about somebody in a fight.
pub fn set_in_fight(reactions: &mut Vec<Reaction>, to: Link<Any>, in_fight: i32) {
    match place(reactions, to) {
        Some(place) => reactions[place].in_fight = in_fight,
        None if in_fight != 0 => reactions.push(Reaction { to: Some(to), reaction: 0, in_fight }),
        None => {}
    }
}

fn place(reactions: &[Reaction], to: Link<Any>) -> Option<usize> {
    reactions.iter().position(|reaction| reaction.to == Some(to))
}

#[cfg(test)]
mod tests {
    use super::{change_liking, in_fight, liking, set_in_fight, set_liking};
    use crate::{FormId, Link};

    #[test]
    fn what_says_nothing_is_forgotten() {
        let [one, other] = [1, 2].map(|id| Link::new(FormId(id)));
        let mut list = Vec::new();
        set_liking(&mut list, one, 0);
        set_in_fight(&mut list, one, 0);
        assert_eq!(list, []);
        set_liking(&mut list, one, 5);
        set_in_fight(&mut list, one, 2);
        set_liking(&mut list, one, 0);
        assert_eq!((liking(&list, one), in_fight(&list, one), in_fight(&list, other)), (0, 2, 0));
        change_liking(&mut list, one, 3);
        change_liking(&mut list, one, -3);
        assert_eq!(list, []);
    }
}
