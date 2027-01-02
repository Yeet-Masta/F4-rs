//! The ranks of a faction: their names and signs, and changes of them.

use super::{Faction, Rank};

impl Rank {
    /// The title for a woman or a man. Women have that of men if there is none for them.
    pub fn title(&self, is_female: bool) -> Option<&str> {
        let [of_men, of_women] = self.titles.each_ref().map(|title| title.as_deref().filter(|title| !title.is_empty()));
        if is_female { of_women.or(of_men) } else { of_men }
    }
}

impl Faction {
    /// Gives a rank another sign, if there is such a rank.
    pub fn set_insignia(&mut self, rank: usize, texture: &str) {
        if let Some(rank) = self.ranks.get_mut(rank) {
            rank.insignia = Some(texture.to_owned());
        }
    }

    /// Takes a rank out. Those above it are one lower then.
    pub fn remove_rank(&mut self, rank: usize) -> Option<Rank> {
        (rank < self.ranks.len()).then(|| self.ranks.remove(rank))
    }

    /// Puts a rank in at a place, or above all others if there are not so many.
    pub fn insert_rank(&mut self, place: usize, rank: Rank) {
        self.ranks.insert(place.min(self.ranks.len()), rank);
    }
}
