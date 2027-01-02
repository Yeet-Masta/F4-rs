//! Which of many things are near each other.

/// Things in clusters, as [`clusters`] finds them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clusters {
    /// How many clusters there are.
    pub count: usize,
    /// Where each thing is, in the order of the things.
    pub places: Vec<Place>,
}

/// Where a thing is among [`Clusters`], which are numbered from 0 in the order of their first members.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// It belongs to a cluster.
    In(usize),
    /// It belongs to none, but this one is the nearest.
    Near(usize),
    /// It is far from all clusters.
    Alone,
}

/// Puts things into clusters. Two belong together if they are at most `reach` apart, or if others between them are. A
/// cluster has at least two members.
///
/// What is left is near a cluster if a member is at most `farthest` away. `distance` can be a squared one, if both limits
/// are too. Of two things, it gets the later one first.
pub fn clusters<T>(things: &[T], distance: impl Fn(&T, &T) -> f32, reach: f32, farthest: f32) -> Clusters {
    let apart = |one: usize, other: usize| distance(&things[one.max(other)], &things[one.min(other)]);

    // Each thing has the number of the first one that it belongs together with.
    let mut firsts: Vec<_> = (0..things.len()).collect();
    for one in 1..things.len() {
        for other in 0..one {
            let (low, high) = (firsts[one].min(firsts[other]), firsts[one].max(firsts[other]));
            if apart(one, other) <= reach && low != high {
                for first in firsts[..=one].iter_mut().filter(|first| **first == high) {
                    *first = low;
                }
            }
        }
    }

    let mut heads: Vec<_> = (0..things.len()).filter(|&one| firsts[one] != one).map(|one| firsts[one]).collect();
    heads.sort_unstable();
    heads.dedup();
    let cluster_of = |thing: usize| heads.binary_search(&firsts[thing]).ok();
    let place_of = |thing: usize| {
        if let Some(cluster) = cluster_of(thing) {
            return Place::In(cluster);
        }
        (0..things.len())
            .filter_map(|other| Some((apart(thing, other), cluster_of(other)?)))
            .filter(|(distance, _)| *distance <= farthest)
            .min_by(|(one, _), (other, _)| one.total_cmp(other))
            .map_or(Place::Alone, |(_, cluster)| Place::Near(cluster))
    };
    Clusters { count: heads.len(), places: (0..things.len()).map(place_of).collect() }
}

#[cfg(test)]
mod tests {
    use super::{
        Clusters,
        Place::{Alone, In, Near},
        clusters,
    };

    #[test]
    fn neighbors_of_neighbors_belong_together() {
        // 0, 2, 4 and 6 are a chain. 20 and 21 are the other cluster, 9 and 17 are beside, and 40 is far away.
        let places = [0.0, 20.0, 40.0, 4.0, 2.0, 9.0, 21.0, 6.0, 17.0_f32];
        let found = clusters(&places, |one, other| (one - other).abs(), 2.0, 5.0);
        let expected = [In(0), In(1), Alone, In(0), In(0), Near(0), In(1), In(0), Near(1)];
        assert_eq!(found, Clusters { count: 2, places: expected.to_vec() });
    }

    #[test]
    fn nothing_has_no_clusters() {
        assert_eq!(clusters(&[], |(): &(), ()| 0.0, 1.0, 1.0), Clusters { count: 0, places: vec![] });
    }
}
