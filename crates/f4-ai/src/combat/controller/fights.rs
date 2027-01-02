//! All groups that fight.
//!
//! Who is in a group helps the others of it, and they have the same targets. A [`Group`] knows its members and targets;
//! here is which groups there are, who joins which, and what is asked of all of them together.

use f4_formats::Result;
use f4_save::{Reader, Writer};
use f4_world::{
    ActorKey,
    time::{Clock, TimeStamp},
};

use super::{Loaded, Music, Saved, Things};
use crate::{
    combat::board::{Board, load_time, load_timer, save_time, save_timer},
    packages::places::saves::{load_count, save_count},
};

/// The number of a group. No other group of the same game ever has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupId(pub u32);

/// What [`Fights`] need of a group of people who fight together.
pub trait Group {
    /// One with nobody in it.
    fn new(id: GroupId) -> Self;
    /// Its members, in an order that stays.
    fn members(&self) -> impl Iterator<Item = ActorKey>;
    /// Its targets, in an order that stays.
    fn targets(&self) -> impl Iterator<Item = ActorKey>;
    /// Takes in a member. Says whether that worked.
    fn add_member(&mut self, actor: ActorKey) -> bool;
    /// Lets a member go.
    fn remove_member(&mut self, actor: ActorKey);
    /// Takes in a target. Says whether that worked.
    fn add_target(&mut self, actor: ActorKey) -> bool;
    /// Forgets a target.
    fn remove_target(&mut self, actor: ActorKey);

    /// Whether somebody is a member.
    fn is_member(&self, actor: ActorKey) -> bool {
        self.members().any(|member| member == actor)
    }

    /// Whether somebody is a target.
    fn is_target(&self, actor: ActorKey) -> bool {
        self.targets().any(|target| target == actor)
    }
}

/// All groups that fight, and what belongs to all of them.
#[derive(Clone, Debug)]
pub struct Fights<G> {
    /// Each group has a place. That of a group that is gone is for the next one.
    places: Vec<Option<(GroupId, G)>>,
    next: GroupId,
    /// What everybody keeps in mind.
    pub board: Board,
    /// The music of fights.
    pub music: Music,
}

impl<G> Default for Fights<G> {
    fn default() -> Self {
        /// Saves have 0 for no group.
        const FIRST: GroupId = GroupId(1);
        Self { places: Vec::new(), next: FIRST, board: Board::default(), music: Music::default() }
    }
}

/// What came of somebody who wanted to fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joining {
    /// They do not fight.
    Refused,
    /// They fight already, and in the group where they belong.
    Fights,
    /// They were in no fight so far. The caller makes their [`Fighter`](super::Fighter), in this group.
    Begins(GroupId),
    /// They are in this group, and the one that they belong to has to [merge](super::super::events::Event::GroupMerged)
    /// with it.
    HasToMerge(GroupId),
}

impl<G> Fights<G> {
    /// All groups, in the order of their places.
    pub fn groups(&self) -> impl Iterator<Item = (GroupId, &G)> {
        self.places.iter().flatten().map(|(id, group)| (*id, group))
    }

    /// The same, to change them.
    pub fn groups_mut(&mut self) -> impl Iterator<Item = (GroupId, &mut G)> {
        self.places.iter_mut().flatten().map(|(id, group)| (*id, group))
    }

    /// The group with a number, if there still is one.
    pub fn group(&self, id: GroupId) -> Option<&G> {
        self.groups().find(|(known, _)| *known == id).map(|(_, group)| group)
    }

    /// The same, to change it.
    pub fn group_mut(&mut self, id: GroupId) -> Option<&mut G> {
        self.groups_mut().find(|(known, _)| *known == id).map(|(_, group)| group)
    }
}

impl<G: Group> Fights<G> {
    /// Makes a group with nobody in it. It gets the first place that is free.
    pub fn create(&mut self) -> GroupId {
        let id = self.next;
        self.next = GroupId(id.0.wrapping_add(1));
        let group = Some((id, G::new(id)));
        match self.places.iter_mut().find(|place| place.is_none()) {
            Some(place) => *place = group,
            None => self.places.push(group),
        }
        id
    }

    /// Lets somebody fight a target, in the group where they are or in a new one. `can_attack` says whether they may
    /// begin a fight with them.
    pub fn attack(&mut self, actor: ActorKey, own: Option<GroupId>, target: ActorKey, can_attack: bool) -> Joining {
        if let Some(own) = own {
            let is_added = self.group_mut(own).is_some_and(|group| group.add_target(target));
            return if is_added { Joining::Fights } else { Joining::Refused };
        }
        if !can_attack {
            return Joining::Refused;
        }
        let id = self.create();
        let has_begun = self.group_mut(id).is_some_and(|group| {
            let has_begun = group.add_member(actor) && group.add_target(target);
            if !has_begun {
                group.remove_member(actor);
            }
            has_begun
        });
        if has_begun { Joining::Begins(id) } else { Joining::Refused }
    }

    /// Lets somebody fight with a group. Who is in another group already stays there until the two are merged.
    pub fn join(&mut self, actor: ActorKey, own: Option<GroupId>, id: GroupId) -> Joining {
        match own {
            Some(own) if own == id => Joining::Fights,
            Some(_) => Joining::HasToMerge(id),
            None if self.group_mut(id).is_some_and(|group| group.add_member(actor)) => Joining::Begins(id),
            None => Joining::Refused,
        }
    }

    /// Puts somebody back into their group after a save was loaded. If it is not there any more, they get one of their
    /// own, with their target.
    pub fn rejoin(&mut self, actor: ActorKey, id: GroupId, target: Option<ActorKey>) -> GroupId {
        if self.group_mut(id).is_some_and(|group| group.is_member(actor) || group.add_member(actor)) {
            return id;
        }
        let id = self.create();
        if let Some(group) = self.group_mut(id) {
            group.add_member(actor);
            if let Some(target) = target {
                group.add_target(target);
            }
        }
        id
    }

    /// Lets a member of the player's group fight the player. Gives the new group of the member, and that of the player,
    /// which is another one than before if others were in it.
    ///
    /// The player's companions go with the player, and the others stay where they are. The caller tells each of them
    /// which group is theirs now.
    pub fn split(
        &mut self,
        own: GroupId,
        member: ActorKey,
        player: ActorKey,
        is_companion: impl Fn(ActorKey) -> bool,
    ) -> [GroupId; 2] {
        let mut others = Vec::new();
        let mut targets = Vec::new();
        if let Some(group) = self.group_mut(own) {
            group.remove_member(member);
            if group.members().count() > 1 {
                group.remove_member(player);
                targets.extend(group.targets());
                others.extend(group.members().filter(|&other| is_companion(other)));
                others.iter().for_each(|&other| group.remove_member(other));
                others.insert(0, player);
            }
        }
        let players = if others.is_empty() { own } else { self.create() };
        if let Some(group) = self.group_mut(players) {
            others.into_iter().for_each(|other| {
                group.add_member(other);
            });
            targets.into_iter().for_each(|target| {
                group.add_target(target);
            });
            group.add_target(member);
        }
        let id = self.create();
        if let Some(group) = self.group_mut(id) {
            group.add_member(member);
        }
        [id, players]
    }

    /// Takes away groups without members or without anything to do, as `is_over` says.
    pub fn clean_up(&mut self, is_over: impl Fn(&G) -> bool) {
        for place in &mut self.places {
            place.take_if(|(_, group)| is_over(group));
        }
        if self.places.iter().all(Option::is_none) {
            self.places.clear();
        }
    }

    /// Lets nobody fight somebody any more.
    pub fn make_peace_with(&mut self, actor: ActorKey) {
        self.groups_mut().for_each(|(_, group)| group.remove_target(actor));
    }

    /// Everybody who fights, in the order in which they have their turn.
    pub fn fighters(&self) -> impl Iterator<Item = ActorKey> {
        self.groups().flat_map(|(_, group)| group.members())
    }

    /// How many people fight somebody.
    pub fn count_against(&self, target: ActorKey) -> usize {
        self.groups().filter(|(_, group)| group.is_target(target)).map(|(_, group)| group.members().count()).sum()
    }

    /// Whether somebody wants to help another one in a fight: not against people whom they would help too, and not
    /// beside people whom they would attack.
    ///
    /// `group` is that of the one who needs help, if they fight.
    pub fn wants_to_help(
        &self,
        helped: ActorKey,
        group: Option<GroupId>,
        would_help: impl Fn(ActorKey) -> bool,
        would_attack: impl Fn(ActorKey) -> bool,
    ) -> bool {
        would_help(helped)
            && group
                .and_then(|group| self.group(group))
                .is_none_or(|group| !group.targets().any(would_help) && !group.members().any(would_attack))
    }

    /// Whether anybody whom a group fights is somebody that `is_so` names, such as an enemy.
    pub fn has_target(&self, group: GroupId, is_so: impl FnMut(ActorKey) -> bool) -> bool {
        self.group(group).is_some_and(|group| group.targets().any(is_so))
    }

    /// Writes all groups, what stands between them and the rest, and what belongs to all of them.
    ///
    /// `between` writes the dangers and the places that are taken, which belong to others.
    pub fn save(
        &self,
        things: &dyn Things,
        saved: &mut Saved,
        clock: Clock,
        writer: &mut Writer<'_>,
        mut save_group: impl FnMut(&G, &mut Saved, &mut Writer<'_>),
        between: impl FnOnce(&mut Writer<'_>),
    ) {
        writer.bytes(self.next.0.to_le_bytes());
        save_count(self.groups().count(), writer);
        for (place, (id, group)) in (0_u32..).zip(&self.places).filter_map(|(place, it)| Some((place, it.as_ref()?))) {
            writer.bytes(place.to_le_bytes());
            writer.bytes(id.0.to_le_bytes());
            save_group(group, saved, writer);
        }
        between(writer);
        // Something of older versions, which has no length, and who is near a fight. The game never asks for that.
        save_count(0, writer);
        save_count(0, writer);
        self.board.save(things, saved, clock, writer);
        let Music { started_at, stop, next } = self.music;
        save_time(started_at, clock, writer);
        save_timer(stop, clock, writer);
        save_timer(next, clock, writer);
    }

    /// Reads what [`save`](Self::save) wrote.
    ///
    /// If [`Music::is_playing`] then, somebody has to start it again.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(
        things: &mut dyn Things,
        loaded: &mut Loaded,
        clock: Clock,
        reader: &mut Reader<'_>,
        mut load_group: impl FnMut(&mut G, &mut dyn Things, &mut Loaded, &mut Reader<'_>) -> Result<()>,
        between: impl FnOnce(&mut Reader<'_>) -> Result<()>,
    ) -> Result<Self> {
        /// The first version whose saves have what everybody keeps in mind.
        const WITH_BOARD: u8 = 24;

        let mut fights = Self { next: GroupId(reader.read()?), ..Self::default() };
        for _ in 0..load_count(reader)? {
            let place: u32 = reader.read()?;
            let id = GroupId(reader.read()?);
            let mut group = G::new(id);
            load_group(&mut group, things, loaded, reader)?;
            fights.put(place, id, group)?;
        }
        between(reader)?;
        let length = load_count(reader)? as usize;
        reader.bytes(length)?;
        for _ in 0..load_count(reader)? {
            reader.form()?;
        }
        if reader.version() >= WITH_BOARD {
            fights.board = Board::load(things, loaded, clock, reader)?;
        }
        fights.music = Music {
            started_at: load_time(clock, reader)?,
            stop: load_timer(clock, reader)?,
            next: load_timer(clock, reader)?,
        };
        Ok(fights)
    }

    /// Puts a group where a save had it.
    fn put(&mut self, place: u32, id: GroupId, group: G) -> Result<()> {
        /// The original counts places with 16 bits.
        const MOST: u32 = u16::MAX as u32;
        if place >= MOST {
            return Err(f4_formats::Error::Invalid {
                // The reader of saves does not say where it is.
                position: 0,
                problem: format!("a group of fighters has the place {place}"),
            });
        }
        let place = place as usize;
        if self.places.len() <= place {
            self.places.resize_with(place + 1, || None);
        }
        self.places[place] = Some((id, group));
        Ok(())
    }
}

/// How well somebody has hidden from everybody who looks for them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Search {
    /// Whether the group lost them for good.
    pub is_lost: bool,
    /// When the group knew last where they are.
    pub known_at: TimeStamp,
}

f4_core::settings::settings! {
    /// How long groups search.
    pub struct SearchSettings {
        /// After so many seconds without a trace a group gives up.
        time_limit: f32 = Game("fCombatDetectionLostTimeLimit", 10.0),
        /// How many points somebody has who is not hunted at all.
        most_points: f32 = Game("fCombatStealthPointMax", 100.0),
    }
}

impl SearchSettings {
    /// How near somebody is to being lost by everybody, from 0 to 1. `searches` are those of all groups that hunt them.
    pub fn lost_part(&self, searches: impl IntoIterator<Item = Search>, clock: Clock) -> f32 {
        let elapsed = searches
            .into_iter()
            .filter(|search| !search.is_lost)
            .fold(f32::MAX, |least, search| least.min(search.known_at.elapsed(clock)));
        (elapsed / self.time_limit).min(1.0)
    }

    /// How many points somebody has left who hides: the least that they have with any group.
    pub fn points(&self, points: impl IntoIterator<Item = f32>) -> f32 {
        points.into_iter().fold(self.most_points, f32::min)
    }
}

#[cfg(test)]
mod tests {
    use f4_world::ActorKey;
    use slotmap::KeyData;

    use super::{Fights, Group, GroupId, Joining};

    /// Members and targets, and nothing else.
    #[derive(Default)]
    struct People([Vec<ActorKey>; 2]);

    impl Group for People {
        fn new(_: GroupId) -> Self {
            Self::default()
        }
        fn members(&self) -> impl Iterator<Item = ActorKey> {
            self.0[0].iter().copied()
        }
        fn targets(&self) -> impl Iterator<Item = ActorKey> {
            self.0[1].iter().copied()
        }
        fn add_member(&mut self, actor: ActorKey) -> bool {
            self.0[0].push(actor);
            true
        }
        fn remove_member(&mut self, actor: ActorKey) {
            self.0[0].retain(|&other| other != actor);
        }
        fn add_target(&mut self, actor: ActorKey) -> bool {
            self.0[1].push(actor);
            true
        }
        fn remove_target(&mut self, actor: ActorKey) {
            self.0[1].retain(|&other| other != actor);
        }
    }

    fn actor(number: u64) -> ActorKey {
        KeyData::from_ffi((1 << 32) | number).into()
    }

    #[test]
    fn who_comes_out_of_a_save_finds_their_group() {
        let mut fights = Fights::<People>::default();
        let [member, other, target] = [1, 2, 3].map(actor);
        let id = GroupId(1);
        assert_eq!(fights.attack(member, None, target, true), Joining::Begins(id));
        assert_eq!(fights.rejoin(member, id, Some(target)), id);
        assert_eq!(fights.rejoin(other, id, None), id);
        assert_eq!(fights.group(id).unwrap().0[0], [member, other]);

        let own = fights.rejoin(other, GroupId(9), Some(target));
        assert_eq!(own, GroupId(2));
        assert_eq!(fights.group(own).unwrap().0, [[other], [target]]);
        assert!(fights.has_target(own, |it| it == target));
        assert!(!fights.has_target(own, |it| it == member));
        assert!(!fights.has_target(GroupId(9), |_| true));
    }

    #[test]
    fn empty_places_stay_until_all_fights_are_over() {
        let mut fights = Fights::<People>::default();
        let [first, second] = [fights.create(), fights.create()];
        fights.group_mut(second).unwrap().add_member(actor(1));
        fights.clean_up(|group| group.members().next().is_none());
        assert!(fights.group(first).is_none());
        assert_eq!(fights.places.len(), 2);
        fights.clean_up(|_| true);
        assert!(fights.places.is_empty());
    }
}
