//! What two people who are not in the world think of each other, by the factions in their records.

use f4_forms::{Forms, Link, faction::Faction};

use super::liking;

/// What the factions of somebody think of somebody else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Liking {
    /// More is better. It is never 0.
    pub amount: i32,
    /// The rank of the other one in the faction that decided it.
    pub rank: i8,
}

/// What the factions of somebody think of the members of `others`, whose ranks are there too.
///
/// What a faction of both thinks of itself counts first, if that is good: the best one of these. Otherwise the worst
/// of all others counts. `is_player` says whether the others are those of the player, whom some factions do not know.
pub fn liking_between(
    own: &[(Link<Faction>, i8)],
    others: &[(Link<Faction>, i8)],
    is_player: bool,
    forms: &Forms,
) -> Option<Liking> {
    /// As much as this counts as nothing.
    const MOST: i32 = 10_000;
    /// The flag of a faction that nobody knows the player to be in.
    const HIDES_PLAYER: u32 = 1 << 2;
    let counts = |&&(faction, rank): &&(Link<Faction>, i8)| {
        let flags = forms.get(faction).map_or(0, |faction| faction.data.flags);
        rank >= 0 && !(is_player && flags & HIDES_PLAYER != 0)
    };
    let mut best: Option<Liking> = None;
    let mut worst: Option<Liking> = None;
    for &(faction, _) in own {
        for &(other, rank) in others.iter().filter(counts) {
            let amount = liking(faction, other, forms);
            let new = Some(Liking { amount, rank });
            if faction == other && amount > best.map_or(0, |best| best.amount) {
                best = new;
            } else if amount != 0 && amount < worst.map_or(MOST, |worst| worst.amount) {
                worst = new;
            }
        }
    }
    best.or(worst)
}
