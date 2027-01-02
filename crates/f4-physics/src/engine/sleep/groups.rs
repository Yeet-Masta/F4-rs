//! Which motions belong together.

/// Things that are known by their places, in groups.
#[derive(Clone, Debug)]
pub struct Groups {
    /// For each place a lower one of the same group, or itself if it is the lowest one.
    lower: Vec<usize>,
}

impl Groups {
    /// So many things, each in a group of its own.
    pub fn new(count: usize) -> Self {
        Self { lower: (0..count).collect() }
    }

    /// The lowest place in the group of one.
    pub fn first(&mut self, mut place: usize) -> usize {
        while self.lower[place] != place {
            // So the way gets shorter for whoever comes next.
            self.lower[place] = self.lower[self.lower[place]];
            place = self.lower[place];
        }
        place
    }

    /// Puts the groups of two together.
    pub fn join(&mut self, one: usize, other: usize) {
        let [one, other] = [self.first(one), self.first(other)];
        self.lower[one.max(other)] = one.min(other);
    }

    /// The places of each group, the lowest first. Groups go by their lowest place.
    pub fn all(mut self) -> Vec<Vec<usize>> {
        let mut all = vec![Vec::new(); self.lower.len()];
        for place in 0..all.len() {
            all[self.first(place)].push(place);
        }
        all.retain(|group| !group.is_empty());
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_go_by_their_lowest_place() {
        let mut groups = Groups::new(7);
        for (one, other) in [(6, 4), (5, 1), (4, 5), (3, 2), (1, 6)] {
            groups.join(one, other);
        }
        assert_eq!((groups.first(6), groups.first(3), groups.first(0)), (1, 2, 0));
        assert_eq!(groups.all(), [vec![0], vec![1, 4, 5, 6], vec![2, 3]]);
        assert!(Groups::new(0).all().is_empty());
    }
}
