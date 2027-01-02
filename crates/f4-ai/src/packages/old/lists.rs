//! Who follows whom, as the game remembers it between frames, and who is a companion of the player.
//!
//! Everybody who is followed has a list. People enter it themselves, whenever they [follow](super::follow) somebody, and
//! are taken out when the lists are [tidied up](FollowerLists::keep_only).

use f4_save::Extra;
use f4_world::ReferenceKey;
use slotmap::SecondaryMap;

use crate::packages::rules::kind::Kind;

/// Somebody in the list of one whom they follow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListedFollower {
    /// Who it is.
    pub person: ReferenceKey,
    /// How far behind they want to be, in game units.
    pub distance: f32,
}

/// The followers of everybody who has any.
#[derive(Clone, Debug, Default)]
pub struct FollowerLists {
    /// A list can be empty. Saves tell that from having none.
    lists: SecondaryMap<ReferenceKey, Vec<ListedFollower>>,
}

impl FollowerLists {
    /// Those who follow somebody, in the order of the list.
    pub fn of(&self, leader: ReferenceKey) -> &[ListedFollower] {
        self.lists.get(leader).map_or(&[], Vec::as_slice)
    }

    /// Whether somebody is in the list of `leader`.
    pub fn has(&self, leader: ReferenceKey, person: ReferenceKey) -> bool {
        self.of(leader).iter().any(|follower| follower.person == person)
    }

    /// Lets somebody follow `leader`, or changes how far behind they want to be. The player follows nobody.
    pub fn add(&mut self, leader: ReferenceKey, follower: ListedFollower, player: ReferenceKey) {
        if follower.person == player {
            return;
        }
        let Some(list) = self.lists.entry(leader).map(|entry| entry.or_default()) else { return };
        match list.iter_mut().find(|known| known.person == follower.person) {
            Some(known) => known.distance = follower.distance,
            None => list.push(follower),
        }
    }

    /// Lets everybody who follows `from` follow `to` as well. Who does so already is in the list twice then.
    pub fn copy(&mut self, from: ReferenceKey, to: ReferenceKey) {
        let Some(followers) = self.lists.get(from).cloned() else { return };
        if let Some(list) = self.lists.entry(to).map(|entry| entry.or_default()) {
            list.extend(followers);
        }
    }

    /// Takes somebody out of the list of `leader`. The last one takes their place.
    pub fn remove(&mut self, leader: ReferenceKey, person: ReferenceKey) {
        let Some(list) = self.lists.get_mut(leader) else { return };
        if let Some(place) = list.iter().position(|follower| follower.person == person) {
            list.swap_remove(place);
        }
    }

    /// Takes somebody out of all lists, and out of that of the player twice. That matters to who is in it
    /// [twice](Self::copy).
    pub fn remove_everywhere(&mut self, person: ReferenceKey, player: ReferenceKey) {
        let leaders: Vec<_> = self.lists.keys().collect();
        leaders.into_iter().chain([player]).for_each(|leader| self.remove(leader, person));
    }

    /// Keeps only those who still follow `leader`, in the same order. Without any, the list itself is gone.
    pub fn keep_only(&mut self, leader: ReferenceKey, mut follows: impl FnMut(ReferenceKey) -> bool) {
        let Some(list) = self.lists.get_mut(leader) else { return };
        list.retain(|follower| follows(follower.person));
        if list.is_empty() {
            self.lists.remove(leader);
        }
    }

    /// How many follow the player.
    ///
    /// Who does not any more is taken out, and the last one takes their place: to count them changes the order. Unlike in
    /// [`keep_only`](Self::keep_only), an empty list stays.
    pub fn count(&mut self, player: ReferenceKey, mut follows: impl FnMut(ReferenceKey) -> bool) -> usize {
        let Some(list) = self.lists.get_mut(player) else { return 0 };
        let mut place = 0;
        while let Some(follower) = list.get(place) {
            if follows(follower.person) {
                place += 1;
            } else {
                list.swap_remove(place);
            }
        }
        list.len()
    }

    /// Everybody who comes along with somebody through a door: who is in their list or `brings` them somewhere, those who do
    /// the same with these, and so on. Each comes once, before those who come because of them.
    ///
    /// `brings` gives those close to the player whose package is to escort or to accompany somebody. Somebody is among their
    /// own company if they follow one who follows them. Only those who are still `there` come.
    pub fn company(
        &self,
        leader: ReferenceKey,
        mut brings: impl FnMut(ReferenceKey) -> Vec<ReferenceKey>,
        there: impl Fn(ReferenceKey) -> bool,
    ) -> Vec<ReferenceKey> {
        let mut company = Vec::new();
        self.gather(leader, &mut brings, &there, &mut company);
        company
    }

    fn gather(
        &self,
        leader: ReferenceKey,
        brings: &mut impl FnMut(ReferenceKey) -> Vec<ReferenceKey>,
        there: &impl Fn(ReferenceKey) -> bool,
        company: &mut Vec<ReferenceKey>,
    ) {
        let listed = self.of(leader).iter().map(|follower| follower.person).collect();
        for people in [listed, brings(leader)] {
            for person in people {
                if there(person) && !company.contains(&person) {
                    company.push(person);
                    self.gather(person, brings, there, company);
                }
            }
        }
    }

    /// What a save says about the followers of somebody: only that there is a list, and not who is in it.
    pub fn saved(&self, leader: ReferenceKey) -> Option<Extra> {
        self.lists.contains_key(leader).then_some(Extra::Followers(()))
    }

    /// Takes over what a save says about somebody. A list that they have stays as it is if the save knows of one, and
    /// otherwise it is gone. Nobody gets a list from a save: followers enter it again once they follow.
    pub fn load(&mut self, leader: ReferenceKey, saved: &[Extra]) {
        if !saved.iter().any(|extra| matches!(extra, Extra::Followers(()))) {
            self.lists.remove(leader);
        }
    }
}

/// How somebody joins another one before they think about their package.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joining {
    /// The other one [follows their escort](crate::packages::choose::MadePackage::follow_escort).
    Escorts(ReferenceKey),
    /// The other one enters their list, and wants to be as far away as the package says.
    Leads(ReferenceKey),
}

impl Joining {
    /// What the game does about somebody who will soon be looked at in another way, as when their cell was loaded.
    ///
    /// `kind` is that of the package that they do now, and `target` whom it is about, if that is a person. So who follows
    /// somebody else than the player *leads* them: the original has them the wrong way round, until they are taken out
    /// again as people who do not follow.
    pub fn before_change(kind: Kind, target: Option<ReferenceKey>, player: ReferenceKey) -> Option<Self> {
        let target = target?;
        match kind {
            Kind::Escort => Some(Self::Escorts(target)),
            _ => (target != player).then_some(Self::Leads(target)),
        }
    }
}
