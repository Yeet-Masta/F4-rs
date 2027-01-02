//! What somebody thinks of all that they know, at once.

use f4_world::ActorKey;

use super::knowledge::{Detection, FightReaction, Pair};

impl<L: Copy + PartialEq> Detection<L> {
    /// Makes somebody forget what they think of all others, as after a change of factions.
    /// [`judge`](Self::judge) works it out again.
    pub fn forget_reactions(&mut self, observer: ActorKey) {
        self.change_all(observer, |_| (FightReaction::default(), None));
    }

    /// Lets somebody think again about all others that they know.
    pub fn judge(&mut self, observer: ActorKey, mut think: impl FnMut(Pair) -> FightReaction) {
        self.change_all(observer, |pair| (think(pair), None));
    }

    fn change_all(&mut self, observer: ActorKey, mut change: impl FnMut(Pair) -> (FightReaction, Option<f32>)) {
        let pairs: Vec<_> = self.known_by(observer).map(|knowledge| knowledge.pair()).collect();
        for pair in pairs {
            if let Some(knowledge) = self.find(pair).and_then(|key| self.get_mut(key)) {
                (knowledge.reaction, knowledge.damage_per_second) = change(pair);
            }
        }
    }
}
