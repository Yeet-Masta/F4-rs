//! The cast that the running game has: who leaves one scene for another, and who can take part at all.

use std::collections::HashMap;

use f4_core::{random::Random, settings::settings};
use f4_forms::{
    Forms, Link,
    condition::Condition,
    quest::Quest,
    scene::{ActionKind, Scene},
};
use f4_world::ReferenceKey;

use super::{
    Cast, Choice, Direction, Disturbance, Doing, MenuCue, People, Performance, Person, Persuading, Plan, Presence,
    SmallTalk, on_air::Turn,
};
use crate::dialogue::{Circumstances, Date, Labels, Memory, Talk, Topics};

settings! {
    /// How actors behave in scenes.
    pub struct CompanySettings {
        /// The shortest time until an actor looks at another of their targets, in seconds.
        min_turn: f32 = Game("fAISwitchHeadtrackTargetTimerMin", 2.0),
        /// The longest time for that.
        max_turn: f32 = Game("fAISwitchHeadtrackTargetTimerMax", 10.0),
        /// How long the two people of a small talk stay together at its end, in seconds.
        walk_away: f32 = Game("fAIWalkAwayTimerForConversation", 2.0),
        /// How much of what the player says is over when the other one shows that they listen, in percent.
        listens_after: f32 = Game("fAIPercentVoicePlayListenIdle", 70.0),
    }
}

/// All scenes that were begun. The one that is asked for right now is not among them, as it is being played.
pub type Scenes = HashMap<Link<Scene>, Performance>;

/// The [`Cast`] of the running game, as long as one scene is asked for.
#[derive(Debug)]
pub struct Company<'a, W> {
    /// What the plugins say.
    pub forms: &'a Forms,
    /// All topics.
    pub topics: &'a Topics,
    /// Labels that stand for occasions.
    pub labels: &'a Labels,
    /// The quests that run.
    pub quests: &'a [Link<Quest>],
    /// What was said so far.
    pub memory: &'a mut Memory,
    /// How actors behave.
    pub settings: &'a CompanySettings,
    /// The other scenes.
    pub scenes: &'a mut Scenes,
    /// Talks that begin on their own.
    pub small_talk: &'a mut SmallTalk,
    /// The scene of the holotape that the player listens to, if any.
    pub tape: Option<Link<Scene>>,
    /// Whether the game shows a menu that stops it.
    pub is_in_menu: bool,
    /// What the player chose to say last.
    pub choice: &'a mut Option<Choice>,
    /// What the player tried to persuade people of.
    pub persuading: &'a mut Persuading,
    /// The date.
    pub now: Date,
    /// The seconds of this frame.
    pub seconds: f32,
    /// The people.
    pub people: &'a mut W,
}

impl<W: People> Circumstances for Company<'_, W> {
    fn is_true(&mut self, condition: &Condition, talk: Talk, quest: Option<Link<Quest>>) -> bool {
        self.people.is_true(condition, talk, quest)
    }

    fn is_running(&self, quest: Link<Quest>) -> bool {
        self.people.is_running(quest)
    }

    fn player(&self) -> Option<ReferenceKey> {
        self.people.player()
    }

    fn is_activated(&self, somebody: ReferenceKey) -> bool {
        self.people.is_activated(somebody)
    }
}

impl<W: People> Company<'_, W> {
    /// Who has a number in the quest of a scene.
    pub(super) fn member(&self, plan: &Plan, number: u32) -> Option<ReferenceKey> {
        self.people.member(plan.quest?, number)
    }

    /// The numbers of all who take part in a scene.
    pub(super) fn numbers(&self, scene: &Performance) -> Vec<u32> {
        /// The number for nobody, which some scenes have among their actors.
        const NOBODY: u32 = u32::MAX;

        scene.plan().actors.iter().map(|actor| actor.alias).filter(|&number| number != NOBODY).collect()
    }

    /// The number of somebody who takes part in a scene.
    pub(super) fn number_of(&self, plan: &Plan, who: ReferenceKey) -> Option<u32> {
        let mut numbers = plan.actors.iter().map(|actor| actor.alias);
        numbers.find(|&number| self.member(plan, number) == Some(who))
    }

    /// Whether a scene can go on without somebody, by what the scene or its quest says of them.
    fn is_optional_in(&self, plan: &Plan, number: u32) -> bool {
        plan.is_optional(number) || plan.quest.is_some_and(|quest| self.people.is_optional(quest, number))
    }

    /// Whether a scene can go on without somebody.
    pub(super) fn can_miss(&self, plan: &Plan, who: ReferenceKey) -> bool {
        self.number_of(plan, who).is_some_and(|number| self.is_optional_in(plan, number))
    }

    /// Tells a scene that something keeps somebody from it.
    pub fn disturb(&mut self, scene: &mut Performance, who: ReferenceKey, by: Disturbance) {
        let number = self.number_of(scene.plan(), who);
        let pauses = number.is_some_and(|number| scene.disturb(number, by));
        if pauses && scene.plan().is_with_player && self.people.menu().is_open {
            self.people.tell_menu(MenuCue::Close);
        }
    }

    /// Tells another scene that the player talks to somebody in it.
    pub(super) fn disturb_other(&mut self, scene: Link<Scene>, who: ReferenceKey) {
        if let Some(mut other) = self.scenes.remove(&scene) {
            self.disturb(&mut other, who, Disturbance::Dialogue);
            self.scenes.insert(scene, other);
        }
    }

    pub(super) fn is_player(&self, who: ReferenceKey) -> bool {
        self.people.player() == Some(who)
    }

    /// Takes somebody into a scene, or asks it to wait because of what they do.
    ///
    /// They are in it also while it waits, but not if that ended it.
    pub(super) fn enter(&mut self, scene: &mut Performance, who: ReferenceKey) {
        let is_actor = self.people.person(who).is_actor;
        if is_actor {
            self.people.direct(who, Direction::KeepPackage(false));
        }
        if is_actor && scene.plan().is_with_player {
            self.people.direct(who, Direction::JoinPlayer);
        }
        let person = self.people.person(who);
        if person.is_actor && !self.can_miss(scene.plan(), who) {
            if person.is_in_combat && !person.ignores_combat && person.is_near {
                self.disturb(scene, who, Disturbance::Combat);
            } else if person.is_with_player && !scene.plan().is_with_player {
                self.disturb(scene, who, Disturbance::Dialogue);
            } else if person.watches_combat {
                self.disturb(scene, who, Disturbance::WatchedCombat);
            }
        }
        if scene.is_active() {
            if is_actor && !scene.plan().is_interruptible {
                self.people.direct(who, Direction::EndSmallTalk);
            }
            self.people.set_scene(who, Some(scene.plan().scene));
        }
    }

    fn is_with_player(&self, scene: Link<Scene>) -> bool {
        self.scenes.get(&scene).is_some_and(|scene| scene.plan().is_with_player)
    }

    /// Lets somebody leave another scene for this one, and tells whether the two can begin. `can_begin` is what it was
    /// for those before.
    fn can_join(&mut self, scene: &mut Performance, number: u32) -> bool {
        let Some(who) = self.member(scene.plan(), number) else { return true };
        let person = self.people.person(who);
        let plan = scene.plan();
        if person.scene == Some(plan.scene) {
            return true;
        }
        let is_with_player = plan.is_with_player;
        let mut other = person.scene;
        if let Some(link) = other {
            if !self.scenes.get(&link).is_some_and(Performance::is_active) {
                self.people.set_scene(who, None);
                other = None;
            } else if is_with_player {
                self.disturb_other(link, who);
            }
        }
        if person.is_actor && (person.is_dead || person.is_reanimated) {
            self.disturb(scene, who, Disturbance::Death);
        }

        let can_leave = other.is_none_or(|link| self.can_leave(link, who));
        if scene.is_active() && can_leave {
            if let Some(link) = other {
                if person.is_actor {
                    self.people.direct(who, Direction::EndTalk);
                    self.people.direct(who, Direction::EndSmallTalk);
                }
                self.scenes.entry(link).and_modify(Performance::request_end);
                self.people.set_scene(who, None);
            }
            // The player can only talk with somebody near.
            let is_too_far = person.is_actor && is_with_player && !person.is_near;
            return !is_too_far || self.is_optional_in(scene.plan(), number);
        }
        if self.comes_anyway(scene.plan(), number, who, person, other) {
            if person.is_actor
                && self.is_player(who)
                && let Some(link) = other
            {
                self.take_player_from(link, scene.plan().scene, who);
            }
            return true;
        }
        false
    }

    /// Whether somebody is free to leave a scene, which then ends.
    fn can_leave(&self, scene: Link<Scene>, who: ReferenceKey) -> bool {
        self.scenes.get(&scene).is_some_and(|scene| {
            let plan = scene.plan();
            // For a thing, the original asks whether the scene can go on without somebody who is not there.
            let can_miss = if self.people.person(who).is_actor {
                self.can_miss(plan, who)
            } else {
                let mut numbers = plan.actors.iter().map(|actor| actor.alias);
                let missing = numbers.find(|&number| self.member(plan, number).is_none());
                missing.is_some_and(|number| self.is_optional_in(plan, number))
            };
            !can_miss && !plan.is_with_player && plan.is_interruptible
        })
    }

    /// Whether a scene begins even if somebody has not left another one.
    fn comes_anyway(
        &self,
        plan: &Plan,
        number: u32,
        who: ReferenceKey,
        person: Person,
        other: Option<Link<Scene>>,
    ) -> bool {
        let other = other.and_then(|link| self.scenes.get(&link));
        person.is_actor && self.is_player(who)
            || other.is_some_and(|other| other.is_paused() || self.can_miss(other.plan(), who))
            || self.is_optional_in(plan, number)
    }

    /// Takes the player out of a scene. One that holds the player waits for them, and others end.
    fn take_player_from(&mut self, from: Link<Scene>, to: Link<Scene>, player: ReferenceKey) {
        if let Some(other) = self.scenes.get_mut(&from) {
            if other.plan().is_with_player && other.plan().holds_player {
                other.wait_for_player();
            } else if self.tape != Some(to) && self.tape != Some(from) {
                other.request_end();
            }
        }
        self.people.set_scene(player, None);
    }
}

impl<W: People> Cast for Company<'_, W> {
    fn presence(&self, plan: &Plan, actor: u32) -> Presence {
        let Some(who) = self.member(plan, actor) else { return Presence::Nobody };
        let person = self.people.person(who);
        let is_elsewhere = person.scene.is_some_and(|scene| scene != plan.scene);
        if !person.is_actor {
            Presence::Thing { is_elsewhere }
        } else if self.is_player(who) {
            Presence::Player
        } else {
            let is_unavailable = person.is_disabled || person.is_being_disabled;
            Presence::Actor { is_unavailable, is_elsewhere }
        }
    }

    fn reference(&self, quest: Link<Quest>, actor: u32) -> Option<ReferenceKey> {
        self.people.member(quest, actor)
    }

    fn is_out_of_reach(&self, quest: Link<Quest>, actor: u32) -> bool {
        self.people.member(quest, actor).is_some_and(|who| self.people.is_out_of_reach(who))
    }

    fn is_optional(&self, plan: &Plan, actor: u32) -> bool {
        self.is_optional_in(plan, actor)
    }

    fn can_begin(&mut self, scene: &mut Performance, dice: &mut Random) -> bool {
        if scene.plan().is_small_talk {
            self.prepare_small_talk(scene);
        }
        let mut can_begin = true;
        for number in self.numbers(scene) {
            can_begin = self.can_join(scene, number);
            if !can_begin {
                break;
            }
        }
        // This throws dice also if somebody cannot come.
        let is_time = self.is_time_for(scene, dice);
        can_begin && is_time
    }

    fn gather(&mut self, scene: &mut Performance) {
        for number in self.numbers(scene) {
            let menu = self.people.menu();
            let Some(who) = self.member(scene.plan(), number) else { continue };
            let player_scene = self.people.player().and_then(|player| self.people.person(player).scene);
            let player_talks = player_scene.is_some_and(|other| {
                other == scene.plan().scene && scene.plan().is_with_player || self.is_with_player(other)
            });
            let can_miss = self.can_miss(scene.plan(), who);
            if player_talks && (menu.is_open || menu.has_camera) && !can_miss {
                self.disturb(scene, who, Disturbance::Dialogue);
            }
            let person = self.people.person(who);
            if person.is_actor && person.is_near && person.is_in_combat && !can_miss {
                self.disturb(scene, who, Disturbance::Combat);
            }
            if !scene.is_active() || scene.is_paused() {
                continue;
            }
            let is_free = person.scene.is_none_or(|link| {
                let own = Some(&*scene).filter(|scene| scene.plan().scene == link);
                own.or_else(|| self.scenes.get(&link)).is_none_or(|other| {
                    other.is_paused()
                        || !other.is_active()
                        || other.is_ending()
                        || self.can_miss(other.plan(), who) && !can_miss
                })
            });
            if is_free {
                self.enter(scene, who);
                if person.is_actor && person.has_process {
                    self.people.direct(who, Direction::KeepFacing(0.0));
                }
            }
            if person.is_actor && scene.plan().is_with_player {
                self.people.direct(who, Direction::StopWalking);
            }
        }
        let Some(player) = self.people.player() else { return };
        let player_scene = self.people.person(player).scene;
        if scene.plan().is_with_player && scene.is_active() && player_scene != Some(scene.plan().scene) {
            self.enter(scene, player);
        }
    }

    fn note_begin(&mut self, scene: &Performance) {
        if scene.plan().is_with_player {
            self.people.tell_menu(MenuCue::StayOpen(false));
        }
    }

    fn dismiss(&mut self, scene: &mut Performance) {
        /// How long people go on facing each other after they talked with the player, in seconds.
        const KEEP_FACING: f32 = 20.0;

        let (own, menu) = (Some(scene.plan().scene), self.people.menu());
        if scene.plan().is_with_player && menu.is_open && !menu.stays_open {
            self.people.tell_menu(MenuCue::Close);
        }
        for number in self.numbers(scene) {
            let Some(who) = self.member(scene.plan(), number) else { continue };
            let person = self.people.person(who);
            if person.scene != own {
                continue;
            }
            if !person.is_actor {
                self.people.stop(who, false);
            } else if scene.plan().is_with_player && person.has_process {
                self.people.direct(who, Direction::KeepFacing(KEEP_FACING));
                self.people.direct(who, Direction::Relax);
                self.people.direct(who, Direction::SoundLike(None));
            }
            self.people.set_scene(who, None);
        }
        if let Some(player) = self.people.player().filter(|&player| self.people.person(player).scene == own) {
            self.people.set_scene(player, None);
        }
        if scene.plan().is_small_talk {
            *self.small_talk = SmallTalk::default();
        }
    }

    fn start(&mut self, scene: &mut Performance, place: usize, dice: &mut Random) -> Doing {
        match &scene.plan().actions[place].kind {
            ActionKind::Packages(_) => self.start_packages(scene, place),
            ActionKind::PlayerChoice { .. } => self.start_choice(scene, place, dice),
            ActionKind::Replies(_) => self.start_reply(scene, place, dice),
            ActionKind::Radio(_) => self.send(scene, place, Turn::Start),
            ActionKind::Timer(_) | ActionKind::StartScenes { .. } => Doing::IsOver,
            ActionKind::Speech(_) => self.start_speech(scene, place, dice),
        }
    }

    fn update(&mut self, scene: &mut Performance, place: usize, dice: &mut Random) -> Doing {
        match &scene.plan().actions[place].kind {
            ActionKind::Packages(_) => self.update_packages(scene, place),
            ActionKind::PlayerChoice { .. } => self.update_choice(scene, place, dice),
            ActionKind::Replies(_) => self.update_reply(scene, place, dice),
            ActionKind::Radio(_) => self.send(scene, place, Turn::GoOn(self.seconds)),
            ActionKind::Timer(_) | ActionKind::StartScenes { .. } => Doing::IsOver,
            ActionKind::Speech(_) => self.update_speech(scene, place, dice),
        }
    }

    fn end(&mut self, scene: &mut Performance, place: usize, dice: &mut Random) -> bool {
        match &scene.plan().actions[place].kind {
            ActionKind::Packages(_) | ActionKind::Timer(_) | ActionKind::StartScenes { .. } => {}
            ActionKind::PlayerChoice { .. } => self.end_choice(scene, place),
            ActionKind::Replies(_) => self.end_reply(scene, place, dice),
            ActionKind::Radio(_) => {
                self.send(scene, place, Turn::End);
            }
            ActionKind::Speech(_) => return self.end_speech(scene, place),
        }
        true
    }

    fn forget(&mut self, scene: &mut Performance, place: usize) {
        self.allow_fighting(scene, place);
    }

    fn is_talking(&self, scene: &Performance, place: usize) -> bool {
        let who = self.member(scene.plan(), scene.plan().actions[place].actor);
        who.map(|who| self.people.person(who)).is_some_and(|person| person.is_actor && person.is_talking)
    }

    fn leave(&mut self, scene: &mut Performance, place: usize) {
        self.leave_packages(scene, place);
    }

    fn heed_player(&mut self, scene: &Performance) {
        for number in self.numbers(scene) {
            if let Some(who) = self.member(scene.plan(), number).filter(|&who| self.people.person(who).is_actor) {
                self.people.direct(who, Direction::BeWithPlayer(!scene.is_paused()));
            }
        }
    }

    fn lose_player(&mut self, scene: &Performance) {
        let speaker = self.people.menu().speaker.map(|speaker| self.people.person(speaker));
        if speaker.is_some_and(|speaker| speaker.scene == Some(scene.plan().scene)) {
            self.people.tell_menu(MenuCue::WalkAway);
        }
    }

    fn is_disturbed(&self, plan: &Plan, by: Disturbance) -> bool {
        let people = plan.actors.iter().filter_map(|actor| self.member(plan, actor.alias));
        let mut people = people.map(|who| self.people.person(who));
        match by {
            Disturbance::Death => false,
            Disturbance::Combat => people.any(|person| person.is_actor && person.is_in_combat),
            Disturbance::Dialogue => self.people.menu().is_open,
            Disturbance::WatchedCombat => people.any(|person| person.is_actor && person.watches_combat),
        }
    }

    fn player_is_elsewhere(&self, plan: &Plan) -> bool {
        let scene = self.people.player().and_then(|player| self.people.person(player).scene);
        scene.is_some_and(|scene| scene != plan.scene) || self.tape == Some(plan.scene)
    }

    fn distance(&self, scene: Link<Scene>) -> f32 {
        let members = Plan::new(self.forms, scene).map_or_else(Vec::new, |plan| {
            plan.actors.iter().filter_map(|actor| self.member(&plan, actor.alias)).collect()
        });
        self.people.distance_to_middle(&members)
    }

    fn greet(&mut self, quest: Link<Quest>, actor: u32) {
        if let Some(who) = self.people.member(quest, actor) {
            self.people.stop(who, true);
            self.people.direct(who, Direction::GreetPlayer);
        }
    }

    fn ends_at_once(&self, quest: Option<Link<Quest>>) -> bool {
        self.is_in_menu || !quest.is_some_and(|quest| self.people.is_running(quest))
    }
}
