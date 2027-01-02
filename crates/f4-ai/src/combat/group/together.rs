//! What concerns several groups: who joins which, how one falls apart, how two become one, and the music.

use f4_world::{ActorKey, time::Clock};

use super::{ClueState, Hunt, Member, Moment, Scene, Squad, SquadTimes, Target, age, hunt::NewClue};
use crate::combat::{
    controller::{Battle, Duel, Fights, Group, GroupId, Joining},
    events::Event,
};

impl Fights<Squad> {
    /// Makes a group with nobody in it, which exists from now on.
    pub fn begin_squad(&mut self, times: &SquadTimes, clock: Clock) -> GroupId {
        let id = self.create();
        if let Some(squad) = self.group_mut(id) {
            squad.begin(times, clock);
        }
        id
    }

    /// Lets somebody fight a target, in the group where they are or in a new one.
    ///
    /// This is [`attack`](Self::attack) with all that a [`Squad`] asks before it takes somebody in.
    pub fn fight(
        &mut self,
        actor: ActorKey,
        own: Option<GroupId>,
        target: ActorKey,
        moment: &mut Moment<'_, impl Scene>,
    ) -> Joining {
        if let Some(own) = own {
            return if self.target(own, target, moment) { Joining::Fights } else { Joining::Refused };
        }
        if !moment.scene.can_attack(actor, target) {
            return Joining::Refused;
        }
        let id = self.begin_squad(&moment.settings.times, moment.clock);
        if self.enlist(id, actor, moment.scene) && self.target(id, target, moment) {
            return Joining::Begins(id);
        }
        if let Some(squad) = self.group_mut(id) {
            squad.remove_member(actor);
        }
        Joining::Refused
    }

    /// Lets a fighter of a group fight one more target. Gives the group that they are in then. If the target is the
    /// player, who was in the same group, the two part.
    pub fn turn_against(
        &mut self,
        member: ActorKey,
        own: GroupId,
        target: ActorKey,
        moment: &mut Moment<'_, impl Scene>,
    ) -> GroupId {
        let is_with_player = target == moment.scene.player() && self.group(own).is_some_and(|it| it.is_member(target));
        let own = if is_with_player { self.part_from_player(own, member, moment) } else { own };
        self.target(own, target, moment);
        // Those who may not attack the new target have got another group by that.
        let mut others = self.groups().filter(|(_, squad)| squad.is_member(member)).map(|(id, _)| id);
        others.next().unwrap_or(own)
    }

    /// Lets a member of the player's group leave it, to fight the player. Gives their new group.
    ///
    /// If others were in the group, they keep it, and the player gets another one that knows the same of all targets.
    /// The player's companions go with the player. [`split`](Self::split) does the same for groups that only know
    /// names.
    fn part_from_player(&mut self, own: GroupId, member: ActorKey, moment: &mut Moment<'_, impl Scene>) -> GroupId {
        let (times, clock) = (&moment.settings.times, moment.clock);
        let player = moment.scene.player();
        let mut players = own;
        if let Some(squad) = self.group_mut(own) {
            squad.remove_member(member);
            if squad.members.len() > 1 {
                squad.remove_member(player);
                let targets = squad.targets.clone();
                players = self.begin_squad(times, clock);
                self.enlist(players, player, moment.scene);
                moment.scene.change_group(player, players);
                if let Some(squad) = self.group_mut(players) {
                    squad.targets = targets;
                }
                self.move_companions(own, players, moment.scene);
            }
        }
        self.target(players, member, moment);
        let new = self.begin_squad(times, clock);
        self.enlist(new, member, moment.scene);
        new
    }

    /// Lets the player's companions change from one group to another, if they may attack its targets.
    fn move_companions(&mut self, from: GroupId, to: GroupId, scene: &mut impl Scene) {
        let mut index = 0;
        while let Some(member) = self.group(from).and_then(|squad| squad.members.get(index)).map(|it| it.actor) {
            if scene.is_there(member) && scene.is_companion(member) && self.enlist(to, member, scene) {
                if let Some(squad) = self.group_mut(from) {
                    squad.remove_member_at(index);
                }
                scene.change_group(member, to);
            } else {
                index += 1;
            }
        }
    }

    /// Puts a fighter back into their group after a save was loaded. If it is not there any more, or they may not fight
    /// with it, they get one of their own with their target. Gives the one where they are.
    ///
    /// This is [`rejoin`](Self::rejoin) with all that a [`Squad`] asks.
    pub fn return_to(
        &mut self,
        id: GroupId,
        actor: ActorKey,
        target: Option<ActorKey>,
        moment: &mut Moment<'_, impl Scene>,
    ) -> GroupId {
        if self.enlist(id, actor, moment.scene) {
            return id;
        }
        let id = self.begin_squad(&moment.settings.times, moment.clock);
        self.enlist(id, actor, moment.scene);
        if let Some(target) = target {
            self.target(id, target, moment);
            if let Some(squad) = self.group_mut(id) {
                squad.add_attacker(target);
            }
        }
        id
    }

    /// Takes somebody into a group, unless they are one of its targets or may not attack all of them. Says whether
    /// they are in it then.
    pub fn enlist(&mut self, id: GroupId, actor: ActorKey, scene: &mut impl Scene) -> bool {
        let Some(squad) = self.group_mut(id) else { return false };
        if squad.is_member(actor) {
            return true;
        }
        let may_attack_all =
            squad.targets().filter(|&target| scene.is_there(target)).all(|target| scene.can_attack(actor, target));
        let is_added = may_attack_all && squad.add_member(actor);
        if is_added {
            squad.watch_targets(actor, scene);
        }
        is_added
    }

    /// Gives a group a target. Says whether it has it then.
    ///
    /// If some members may not attack the new one, they get a group of their own, but only if others fight the new one
    /// already.
    pub fn target(&mut self, id: GroupId, target: ActorKey, moment: &mut Moment<'_, impl Scene>) -> bool {
        let Some(squad) = self.group(id) else { return false };
        if squad.is_target(target) {
            return true;
        }
        let scene = &*moment.scene;
        let members = || squad.members().filter(|&member| scene.is_there(member));
        let unwilling: Vec<_> = members().filter(|&member| !scene.can_attack(member, target)).collect();
        if !unwilling.is_empty() {
            let is_fought = squad.members.len() > 1 && members().any(|member| scene.are_fighting(target, member));
            if !is_fought || unwilling.len() == squad.members.len() {
                return false;
            }
            self.split_off(id, &unwilling, moment);
        }
        let Some(squad) = self.group_mut(id) else { return false };
        let is_added = squad.add_target(target);
        if let Some(target) = squad.target_mut(target).filter(|_| is_added) {
            *target = Target::new(target.actor, moment.settings.stealth.most_points);
        }
        if is_added {
            squad.watch_target(target, moment.scene);
        }
        is_added
    }

    /// Gives some members a group of their own, which knows all that the old one does.
    fn split_off(&mut self, id: GroupId, leaving: &[ActorKey], moment: &mut Moment<'_, impl Scene>) {
        let Some(old) = self.group(id).cloned() else { return };
        let new = self.begin_squad(&moment.settings.times, moment.clock);
        for member in old.members.iter().filter(|member| leaving.contains(&member.actor)) {
            self.copy_member(new, member, moment.scene);
        }
        if let Some(squad) = self.group_mut(new) {
            squad.deserves_music = old.deserves_music;
            squad.hunt = old.hunt.as_ref().map(|hunt| Hunt {
                // The original forgets it, until the area is worked out the next time.
                radius: 0.0,
                seen: hunt.seen.map(|seen| moment.scene.copy_seen(seen)),
                ..hunt.clone()
            });
            squad.copy_clusters(&old.clusters, moment.clusters);
            squad.board.merge(&old.board);
        }
        for target in &old.targets {
            self.copy_target(new, target, moment);
        }
        if let Some(squad) = self.group_mut(id) {
            leaving.iter().for_each(|&member| squad.remove_member(member));
        }
    }

    /// Takes somebody over from another group.
    fn copy_member(&mut self, id: GroupId, member: &Member, scene: &mut impl Scene) {
        if !scene.is_there(member.actor) || !self.enlist(id, member.actor, scene) {
            return;
        }
        scene.change_group(member.actor, id);
        let squad = self.group_mut(id);
        if let Some(own) = squad.and_then(|squad| squad.members.iter_mut().find(|own| own.actor == member.actor)) {
            own.strength.merge(&member.strength);
            (own.cluster, own.is_in_cluster) = (member.cluster, member.is_in_cluster);
        }
    }

    /// Takes over what another group knows of a target.
    fn copy_target(&mut self, id: GroupId, target: &Target, moment: &mut Moment<'_, impl Scene>) {
        if moment.scene.is_there(target.actor)
            && self.target(id, target.actor, moment)
            && let Some(own) = self.group_mut(id).and_then(|squad| squad.target_mut(target.actor))
        {
            own.merge(target);
        }
    }

    /// Whether two groups can fight as one: everybody may attack all targets of the other one.
    fn can_merge(&self, one: &Squad, other: &Squad, scene: &impl Scene) -> bool {
        let may_all_attack = |squad: &Squad, of: &Squad| {
            of.targets().filter(|&target| scene.is_there(target)).all(|target| {
                let mut members = squad.members().filter(|&member| scene.is_there(member));
                members.all(|member| scene.can_attack(member, target))
            })
        };
        may_all_attack(one, other) && may_all_attack(other, one)
    }

    /// Makes one group of two, if they can fight together. Gives the one that is left: the larger one, or the older one
    /// of two that are equally large. Nobody is in the other one any more.
    pub fn merge(&mut self, one: GroupId, other: GroupId, moment: &mut Moment<'_, impl Scene>) -> Option<GroupId> {
        let (first, second) = (self.group(one)?, self.group(other)?);
        if one == other || !self.can_merge(first, second, moment.scene) {
            return None;
        }
        let rank = |squad: &Squad| (squad.members.len(), age(squad.update_timer, moment.clock));
        let [kept, gone] = if rank(first) > rank(second) { [one, other] } else { [other, one] };
        let old = self.group(gone)?.clone();
        old.members.iter().for_each(|member| self.copy_member(kept, member, moment.scene));
        old.targets.iter().for_each(|target| self.copy_target(kept, target, moment));
        let squad = self.group_mut(kept)?;
        squad.deserves_music = old.deserves_music.or(squad.deserves_music);
        if let (Some(hunt), Some(old)) = (&mut squad.hunt, &old.hunt) {
            hunt.take_over(old, moment);
        }
        squad.clusters.extend(old.clusters);
        squad.board.merge(&old.board);
        squad.tell(&Event::GroupMerged { new: kept, merged: gone }, None, moment.scene);
        let old = self.group_mut(gone)?;
        old.members.clear();
        old.clusters.clear();
        Some(kept)
    }

    /// Lets time pass for all groups. `milliseconds` is a clock that runs while this does, from any beginning.
    pub fn update_squads(&mut self, moment: &mut Moment<'_, impl Scene>, mut milliseconds: impl FnMut() -> f32) {
        for (_, squad) in self.groups_mut().filter(|(_, squad)| !squad.is_empty()) {
            squad.update(moment, &mut milliseconds);
        }
    }

    /// Takes groups away that nobody is in any more, with all that belongs to them.
    pub fn remove_empty(&mut self, moment: &mut Moment<'_, impl Scene>) {
        for (_, squad) in self.groups_mut().filter(|(_, squad)| squad.is_empty()) {
            squad.end_hunt(moment.scene);
            squad.clusters.drain(..).for_each(|cluster| {
                moment.clusters.remove(cluster);
            });
        }
        self.clean_up(Squad::is_empty);
    }

    /// Who of those far from the player has to walk now, and for how many seconds, in their order. `walk_seconds` gives
    /// [that of a fighter](crate::combat::controller::Fighter::walk_seconds), which is 0 then. Who is on no way stays
    /// where they are.
    pub fn take_walks<'a>(
        &self,
        scene: &impl Scene,
        mut walk_seconds: impl FnMut(ActorKey) -> Option<&'a mut f32>,
    ) -> Vec<(ActorKey, f32)> {
        self.fighters()
            .filter(|&member| scene.is_there(member))
            .filter_map(|member| Some((member, walk_seconds(member).filter(|seconds| **seconds > 0.0)?)))
            .map(|(member, seconds)| (member, std::mem::take(seconds)))
            .collect()
    }

    /// The groups that fight somebody.
    pub fn against(&self, target: ActorKey) -> impl Iterator<Item = (GroupId, &Squad)> {
        self.groups().filter(move |(_, squad)| squad.is_target(target))
    }

    /// Everybody whose group fights somebody and is not searching for lost targets.
    /// [`count_against`](Self::count_against) counts those who search as well.
    pub fn attackers_of(&self, target: ActorKey, scene: &impl Scene) -> Vec<ActorKey> {
        let groups = self.against(target).filter(|(_, squad)| squad.hunt.is_none());
        groups.flat_map(|(_, squad)| squad.members()).filter(|&member| scene.is_there(member)).collect()
    }

    /// Puts all groups in order after a save was loaded. Gives how many people fight.
    ///
    /// Who is not there any more is taken out, and so is who came into another group meanwhile.
    pub fn finish_load(&mut self, scene: &mut impl Scene) -> usize {
        self.groups_mut().map(|(_, squad)| squad.finish_load(scene)).sum()
    }
}

impl Hunt {
    /// Takes over the clues of another group that are still of use, and the doors that nobody looked behind.
    fn take_over(&mut self, other: &Self, moment: &Moment<'_, impl Scene>) {
        for clue in &other.clues {
            if let (Some(actor), ClueState::Open(at)) = (clue.actor, clue.state)
                && moment.scene.is_there(actor)
            {
                let new = NewClue { place: clue.place, kind: clue.kind, radius: clue.radius };
                self.add_clue(actor, new, Some(at), &moment.settings.hunt, moment.clock);
            }
        }
        for door in other.doors.iter().filter(|door| !door.is_investigated && !door.is_reserved) {
            if let Some(door) = door.door.filter(|&door| moment.scene.door_place(door).is_some()) {
                self.add_door(door, moment.scene);
            }
        }
    }
}

impl Squad {
    fn finish_load(&mut self, scene: &mut impl Scene) -> usize {
        // The last one takes the place of who is gone, as when somebody leaves.
        swap_retain(&mut self.targets, |target| scene.is_there(target.actor));
        swap_retain(&mut self.members, |member| scene.is_there(member.actor));
        self.update_counts(scene);
        self.update_attackers(scene);
        let mut index = 0;
        while let Some(member) = self.members.get(index) {
            let is_elsewhere = member.actor != scene.player()
                && scene.condition(member.actor).is_none_or(|condition| condition.group != self.id);
            if is_elsewhere {
                self.remove_member_at(index);
            } else {
                index += 1;
            }
        }
        for member in self.members() {
            if scene.is_there(member) {
                self.watch_targets(member, scene);
            }
        }
        self.members.len()
    }
}

/// Like [`Vec::retain`], but the last one takes the place of each that goes.
pub(super) fn swap_retain<T>(list: &mut Vec<T>, is_kept: impl Fn(&T) -> bool) {
    let mut index = 0;
    while let Some(item) = list.get(index) {
        if is_kept(item) {
            index += 1;
        } else {
            list.swap_remove(index);
        }
    }
}

/// A group as far as the music is concerned.
#[derive(Debug)]
pub struct Engaged<'a, S> {
    /// The group.
    pub squad: &'a Squad,
    /// Everybody in the world.
    pub scene: &'a S,
}

impl<S: Scene> Battle for Engaged<'_, S> {
    fn is_open(&self) -> bool {
        self.squad.hunt.is_none() && !self.squad.targets.is_empty() && !self.squad.is_fleeing()
    }

    fn hunts_player(&self) -> bool {
        self.squad.is_target(self.scene.player())
    }

    fn has_lost_player(&self) -> bool {
        self.squad.target(self.scene.player()).is_none_or(Target::is_lost)
    }

    fn is_worth_music(&self) -> bool {
        self.squad.deserves_music()
    }

    fn is_near_player(&self, radius: f32) -> bool {
        let player = self.scene.player();
        self.squad.member_near(&self.scene.place(player), radius, Some(player), self.scene).is_some()
    }

    fn is_noticed_by_player(&self) -> bool {
        let mut members = self.squad.members().filter(|&member| self.scene.is_there(member));
        members.any(|member| self.scene.is_noticed_by_player(member))
    }

    fn duel(&self, only_noticed: bool) -> Duel {
        let player = self.scene.player();
        let members = self.squad.members().filter(|&member| {
            self.scene.is_there(member)
                && !self.scene.is_fleeing(member)
                && (!only_noticed || self.scene.is_noticed_by_player(member))
        });
        members.fold(Duel::default(), |mut duel, member| {
            let strength = |one, other| self.scene.combat_strength(one, other);
            duel.add(self.scene.health(member), strength(member, player), strength(player, member));
            duel
        })
    }
}
