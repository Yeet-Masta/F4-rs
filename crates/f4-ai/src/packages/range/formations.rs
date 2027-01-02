//! Who walks where if several people range around the same leader.
//!
//! They walk in rows of one or two behind the leader, the lowest group first. Who says nothing for two seconds is out.

use f4_forms::FormId;
use f4_save::people;
use f4_world::ActorKey;

use super::Moment;

/// How long somebody counts after they said that they follow.
const SECONDS: f32 = 2.0;

/// All formations.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Formations {
    followers: Vec<(ActorKey, Follower)>,
    leaders: Vec<(ActorKey, Leader)>,
}

/// Somebody in a formation.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Follower {
    until: Moment,
    group: i32,
    /// How far their row is behind the one before.
    spacing: f32,
    place: Place,
}

/// A place in a formation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// How far it is behind the leader.
    pub behind: f32,
    /// On which side it is: 1 for the right one, -1 for the left one, and 0 for the middle.
    pub side: f32,
}

impl Place {
    /// That of somebody who is alone.
    pub const ALONE: Self = Self { behind: 0.0, side: 1.0 };
}

#[derive(Clone, Debug, PartialEq)]
struct Leader {
    until: Moment,
    followers: Vec<ActorKey>,
}

impl Follower {
    const NEW: Self = Self { until: Moment::LONG_AGO, group: 0, spacing: 0.0, place: Place::ALONE };
}

/// The entry of somebody, which is made if there is none.
fn entry<T>(all: &mut Vec<(ActorKey, T)>, key: ActorKey, new: T) -> &mut T {
    let at = all.iter().position(|(other, _)| *other == key).unwrap_or_else(|| {
        all.push((key, new));
        all.len() - 1
    });
    &mut all[at].1
}

impl Formations {
    /// The place of somebody, if they are in a formation with others.
    pub fn place(&self, follower: ActorKey) -> Option<Place> {
        self.follower(follower).map(|follower| follower.place).filter(|&place| place != Place::ALONE)
    }

    fn follower(&self, key: ActorKey) -> Option<&Follower> {
        self.followers.iter().find(|(other, _)| *other == key).map(|(_, follower)| follower)
    }

    /// Notes that somebody follows a leader, in a group and with a distance to the row before. People say this in each
    /// frame.
    ///
    /// `is_there` tells whether somebody is in the world.
    pub fn follow(
        &mut self,
        follower: ActorKey,
        leader: ActorKey,
        group: i32,
        spacing: f32,
        now: f32,
        is_there: impl Fn(ActorKey) -> bool,
    ) {
        let info = entry(&mut self.followers, follower, Follower::NEW);
        info.until = Moment::after(now, SECONDS);
        let is_same = info.group == group && info.spacing == spacing;
        (info.group, info.spacing) = (group, spacing);

        let led = entry(&mut self.leaders, leader, Leader { until: Moment::LONG_AGO, followers: Vec::new() });
        led.until = Moment::after(now, SECONDS);
        let is_known = led.followers.contains(&follower);
        if !is_known {
            led.followers.push(follower);
        }
        if !is_known || !is_same {
            led.regroup(&mut self.followers, now, is_there);
        }
    }

    /// Forgets the place of somebody. They leave their leader with the next [update](Self::update).
    pub fn leave(&mut self, follower: ActorKey) {
        self.followers.retain(|(other, _)| *other != follower);
    }

    /// Takes out everybody who said nothing for too long, and who is not in the world any more.
    ///
    /// `is_there` tells whether somebody is in the world and enabled.
    pub fn update(&mut self, now: f32, is_there: impl Fn(ActorKey) -> bool) {
        let Self { followers, leaders } = self;
        leaders.retain_mut(|(key, leader)| {
            let stays = is_there(*key) && leader.until.seconds_left(now) > 0.0;
            let before = leader.followers.len();
            leader.followers.retain(|&follower| {
                let info = followers.iter().position(|(other, _)| *other == follower);
                let has_time = info.is_some_and(|at| followers[at].1.until.seconds_left(now) > 0.0);
                let is_in = stays && is_there(follower) && has_time;
                if let Some(at) = info.filter(|_| !is_in) {
                    followers.remove(at);
                }
                is_in
            });
            if stays && leader.followers.len() != before {
                leader.regroup(followers, now, &is_there);
            }
            stays
        });
    }

    /// The formations for a save. `id` gives the number of somebody, or 0 if they are not there any more.
    pub fn saved(&self, now: f32, id: impl Fn(ActorKey) -> FormId) -> people::Formations {
        let follower = |&(key, follower): &(ActorKey, Follower)| people::Follower {
            actor: id(key),
            expiration: follower.until.saved(now),
            group: follower.group,
            relative_spacing: follower.spacing,
            absolute_spacing: follower.place.behind,
            side_offset: follower.place.side,
        };
        let leader = |(key, leader): &(ActorKey, Leader)| people::Leader {
            actor: id(*key),
            expiration: leader.until.saved(now),
            followers: leader.followers.iter().map(|&follower| id(follower)).collect(),
        };
        people::Formations {
            followers: self.followers.iter().map(follower).collect(),
            leaders: self.leaders.iter().map(leader).collect(),
        }
    }

    /// The formations of a save. `find` gives somebody by their number. Who is not there is left out.
    pub fn load(now: f32, find: impl Fn(FormId) -> Option<ActorKey>, saved: &people::Formations) -> Self {
        let follower = |saved: &people::Follower| {
            let follower = Follower {
                until: Moment::from_saved(saved.expiration, now),
                group: saved.group,
                spacing: saved.relative_spacing,
                place: Place { behind: saved.absolute_spacing, side: saved.side_offset },
            };
            Some((find(saved.actor)?, follower))
        };
        let leader = |saved: &people::Leader| {
            let until = Moment::from_saved(saved.expiration, now);
            let followers = saved.followers.iter().filter_map(|&follower| find(follower)).collect();
            Some((find(saved.actor)?, Leader { until, followers }))
        };
        Self {
            followers: saved.followers.iter().filter_map(follower).collect(),
            leaders: saved.leaders.iter().filter_map(leader).collect(),
        }
    }
}

impl Leader {
    /// Gives all followers their places.
    ///
    /// Two neighbors of the same group share a row. The first always gets the right side. The original seems to want to
    /// look who is further right as seen from the leader, but it takes the position of the follower for the leader's, so
    /// this never counts.
    fn regroup(&mut self, infos: &mut [(ActorKey, Follower)], now: f32, is_there: impl Fn(ActorKey) -> bool) {
        let find = |infos: &[(ActorKey, Follower)], key| infos.iter().position(|(other, _)| *other == key);
        if let [only] = *self.followers {
            if let Some(at) = find(infos, only) {
                (infos[at].1.place, infos[at].1.until) = (Place::ALONE, Moment::after(now, SECONDS));
            }
            return;
        }
        // Who is in no group comes last.
        sort_up(&mut self.followers, &|key| find(infos, key).map_or(u32::MAX, |at| infos[at].1.group as u32));

        let mut behind = 0.0;
        let mut rest = self.followers.iter().copied();
        while let Some(follower) = rest.next() {
            let Some(at) = find(infos, follower).filter(|_| is_there(follower)) else { continue };
            behind += infos[at].1.spacing;
            let next = rest.clone().next().filter(|&next| is_there(next));
            let neighbor = next
                .and_then(|next| find(infos, next))
                .filter(|&neighbor| infos[neighbor].1.group == infos[at].1.group);
            if let Some(neighbor) = neighbor {
                infos[at].1.place = Place { behind, side: 1.0 };
                infos[neighbor].1.place = Place { behind, side: -1.0 };
                rest.next();
            } else {
                infos[at].1.place = Place { behind, side: 0.0 };
            }
        }
    }
}

/// Sorts from the lowest rank to the highest.
///
/// This is how the original sorts. It decides who is first of those with the same rank, and so who walks on which side.
fn sort_up(followers: &mut [ActorKey], rank: &impl Fn(ActorKey) -> u32) {
    let Some(mut high) = followers.len().checked_sub(1).filter(|&last| last > 0) else { return };
    let pivot = rank(followers[0]);
    let mut low = 0;
    while low < high {
        while low < high && rank(followers[high]) > pivot {
            high -= 1;
        }
        while low < high && rank(followers[low]) <= pivot {
            low += 1;
        }
        followers.swap(low, high);
    }
    followers.swap(0, high);
    let (before, after) = followers.split_at_mut(high);
    sort_up(before, rank);
    sort_up(&mut after[1..], rank);
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;
    use f4_world::{ActorKey, Reference, References};

    use super::{Formations, Place};

    fn people<const COUNT: usize>() -> [ActorKey; COUNT] {
        let mut references = References::default();
        std::array::from_fn(|number| {
            let reference = references.add(Reference::actor(FormId(number as u32 + 1))).unwrap();
            references.actor(reference).unwrap()
        })
    }

    #[test]
    fn two_of_a_group_share_a_row() {
        let [leader, first, second, third] = people();
        let mut formations = Formations::default();
        for (follower, group, spacing) in [(first, 1, 50.0), (second, 0, 30.0), (third, 1, 50.0)] {
            formations.follow(follower, leader, group, spacing, 10.0, |_| true);
        }
        let place = |behind, side| Some(Place { behind, side });
        assert_eq!(formations.place(second), place(30.0, 0.0));
        let mut row = [first, third].map(|follower| formations.place(follower));
        row.sort_unstable_by_key(|place| place.map(|place| place.side as i32));
        assert_eq!(row, [place(80.0, -1.0), place(80.0, 1.0)]);
    }

    #[test]
    fn who_says_nothing_for_two_seconds_is_out() {
        let [leader, first, second] = people();
        let mut formations = Formations::default();
        formations.follow(first, leader, 0, 50.0, 10.0, |_| true);
        formations.follow(second, leader, 0, 50.0, 11.5, |_| true);
        assert!(formations.place(first).is_some() || formations.place(second).is_some());
        formations.update(12.0, |_| true);
        assert_eq!([first, second].map(|follower| formations.place(follower)), [None; 2]);
        assert_eq!(formations.followers.len(), 1);
        formations.update(13.5, |_| true);
        assert_eq!(formations, Formations::default());
    }
}
