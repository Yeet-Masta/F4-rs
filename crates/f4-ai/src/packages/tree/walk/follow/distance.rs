//! How far people are from a leader, and how far they want to be.

use f4_world::ReferenceKey;

use super::{Follow, FollowSettings, Follower, Leader};

/// Somebody who follows a leader, whom others follow as well.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Other {
    /// The person.
    pub person: ReferenceKey,
    /// How far they are from the leader, squared.
    pub distance_squared: f32,
    /// How far they want to be from the leader.
    pub wanted: f32,
    /// How large they are around their middle.
    pub radius: f32,
}

/// How much further away from the leader somebody stays because others come first: those who want to be closer, or who want
/// the same and are closer now.
///
/// `others` are all who follow the leader, with this person.
pub fn behind_others(mut others: Vec<Other>, person: ReferenceKey, settings: &FollowSettings) -> f32 {
    others.sort_by(|one, other| {
        let by_wish = one.wanted.total_cmp(&other.wanted);
        by_wish.then(one.distance_squared.total_cmp(&other.distance_squared))
    });
    let mut distance = 0.0_f32;
    let mut before: Option<&Other> = None;
    for other in &others {
        if let Some(before) = before {
            distance += before.radius + other.radius + settings.between;
        }
        distance = distance.max(other.wanted);
        if other.person == person {
            return distance - other.wanted;
        }
        before = Some(other);
    }
    0.0
}

/// How far somebody is from the leader, and how far they want to be, in game units.
#[derive(Clone, Copy, Debug)]
pub(super) struct Zones {
    /// How far they are, squared. On a way it counts how long that still is.
    pub squared: f32,
    /// At least so far.
    pub least: f32,
    /// At most so far.
    pub most: f32,
}

impl Zones {
    /// From here on, somebody begins to move.
    pub fn outset(&self) -> f32 {
        self.least * 0.75 + self.most * 0.25
    }

    pub fn distance(&self) -> f32 {
        self.squared.sqrt()
    }
}

impl Follow {
    /// Makes the distances so large that both bodies have room.
    pub(super) fn make_room(&mut self, follower: &Follower, leader: &Leader, settings: &FollowSettings) {
        let [least, most] = &mut self.range;
        *least = least.max((leader.room + follower.room) * 0.5 + settings.least_padding);
        *most = most.max(settings.most_padding + *least);
    }

    /// How far somebody is from the leader now, who still has so much of a way to go. Who accompanies the leader does not care how long their way is.
    pub(super) fn zones(
        &self,
        follower: &Follower,
        leader: &Leader,
        way_left: Option<f32>,
        accompanies: bool,
    ) -> Zones {
        let mut squared = leader.distance_squared.unwrap_or(f32::MAX);
        if squared < f32::MAX
            && !accompanies
            && let Some(left) = way_left
        {
            squared = squared.max(left * left);
        }
        let [least, most] = self.range.map(|distance| follower.behind_others + distance);
        Zones { squared, least, most }
    }
}

#[cfg(test)]
mod tests {
    use slotmap::KeyData;

    use super::{FollowSettings, Other, ReferenceKey, behind_others};

    /// Somebody who follows, where others do as well.
    #[test]
    fn others_come_first() {
        let key = |number: u64| ReferenceKey::from(KeyData::from_ffi(1 << 32 | number));
        let other =
            |number, distance_squared, wanted| Other { person: key(number), distance_squared, wanted, radius: 10.0 };
        let others = vec![other(3, 0.0, 300.0), other(2, 2.0, 100.0), other(1, 1.0, 100.0)];
        let behind = |number| behind_others(others.clone(), key(number), &FollowSettings::default());
        assert_eq!([1, 2, 3].map(behind), [0.0, 120.0, 40.0]);
        assert_eq!(behind_others(others[2..].to_vec(), key(1), &FollowSettings::default()), 0.0);
    }
}
