//! Ranks of perks that are perks of their own.

use std::iter;

use f4_forms::{Form, Forms, Link, perk::Perk};

use super::Player;

/// The ranks of a perk.
///
/// In this game each rank is a perk of its own, which names the next one. The last names the first again.
#[derive(Clone, Debug)]
pub struct Chain<'a> {
    /// The perks from the lowest rank on. There is always one.
    ranks: Vec<&'a Form<Perk>>,
}

impl<'a> Chain<'a> {
    /// The most perks that the original follows. Longer chains are none.
    const MOST: usize = 100;

    /// The chain that a perk belongs to.
    ///
    /// Its lowest rank is the first one after `perk` that needs no higher level than `perk`. If several need the same
    /// level, as all that train an attribute do, it is the next one.
    pub fn of(perk: &'a Form<Perk>, forms: &'a Forms) -> Self {
        let mut ranks = circle(perk, forms).unwrap_or_else(|| vec![perk]);
        // The perk itself is looked at last.
        let next = 1 % ranks.len();
        ranks.rotate_left(next);
        let lowest = ranks.iter().position(|rank| needed_level(rank) <= needed_level(perk)).unwrap_or(0);
        ranks.rotate_left(lowest);
        Self { ranks }
    }

    /// The perk of the lowest rank.
    pub fn lowest(&self) -> &'a Form<Perk> {
        self.ranks[0]
    }

    /// The perks from the lowest rank on.
    pub fn ranks(&self) -> &[&'a Form<Perk>] {
        &self.ranks
    }

    /// The perk that comes `ranks` after one of the chain. After the last comes the first again. A perk alone has none.
    pub(super) fn after(&self, perk: &Form<Perk>, ranks: u32) -> Option<&'a Form<Perk>> {
        let start = self.ranks.iter().position(|rank| rank.id == perk.id)?;
        if ranks != 0 && self.is_alone() {
            return None;
        }
        self.ranks.iter().cycle().nth(start + ranks as usize % self.ranks.len()).copied()
    }

    /// Whether it is a perk that no other follows. Then it says itself how many ranks it has.
    fn is_alone(&self) -> bool {
        matches!(self.ranks[..], [perk] if perk.data.next != Some(Link::new(perk.id)))
    }

    /// How many ranks there are.
    pub fn len(&self) -> u32 {
        if self.is_alone() { self.lowest().data.ranks.into() } else { self.ranks.len() as u32 }
    }

    /// Whether it has no ranks, as a perk alone can say.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The highest rank that the player has, or 0.
    pub fn held(&self, player: &impl Player) -> u32 {
        let rank = |perk: &Form<Perk>| player.rank(Link::new(perk.id));
        if self.is_alone() {
            return rank(self.lowest()).into();
        }
        self.ranks.iter().rposition(|perk| rank(perk) != 0).map_or(0, |place| place as u32 + 1)
    }
}

/// The level that a perk needs. It is a signed byte in the original, so that 128 and more count as below 0.
pub(super) fn needed_level(perk: &Form<Perk>) -> i8 {
    perk.data.level.cast_signed()
}

/// A perk and those that follow, if they lead back to it.
fn circle<'a>(perk: &'a Form<Perk>, forms: &'a Forms) -> Option<Vec<&'a Form<Perk>>> {
    let next = |perk: &&Form<Perk>| perk.data.next.and_then(|next| forms.get(next));
    let ranks: Vec<_> = iter::once(perk)
        .chain(iter::successors(next(&perk), next).take_while(|rank| rank.id != perk.id))
        .take(Chain::MOST + 1)
        .collect();
    let is_closed = ranks.last().and_then(next).is_some_and(|after| after.id == perk.id);
    (is_closed && ranks.len() <= Chain::MOST).then_some(ranks)
}
