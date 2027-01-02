//! What actors and things say in a scene on their own.

use f4_core::random::Random;
use f4_forms::{
    Link,
    answer::Answer,
    dialogue::Topic,
    scene::{ActionKind, Scene},
    sound::SoundOutput,
};
use f4_world::ReferenceKey;

use super::{Company, Direction, Doing, MenuCue, People, Performance, Person, Speaks};
use crate::dialogue::{Chooser, Quests, Talk};

/// Flags of actions.
pub(super) mod flags {
    /// The actor goes on looking at their target when the action is over.
    pub const KEEPS_LOOKING: u32 = 0x1000;
    /// The actor turns their body to whom they look at.
    pub const TURNS: u32 = 0x8000;
    /// The actor looks at the player.
    pub const LOOKS_AT_PLAYER: u32 = 0x2_0000;
    /// The player cannot fight meanwhile.
    pub const FORBIDS_FIGHTING: u32 = 0x10_0000;
    /// The menu for talking and its camera do not turn to the actor.
    pub const IS_ASIDE: u32 = 0x20_0000;
    /// The phase does not wait for the end of the action.
    pub const LETS_PHASE_END: u32 = 0x8_0000;
    /// The actor has to face whom they look at before they speak.
    pub const TURNS_FIRST: u32 = 0x40_0000;
}

/// What an actor does about the one they look at before they speak.
pub(super) enum Readiness {
    /// They can speak.
    IsReady,
    /// They still leave their furniture, or turn.
    Waits,
}

impl<W: People> Company<'_, W> {
    /// Whether an action has a flag.
    pub(super) fn has_flag(scene: &Performance, place: usize, flag: u32) -> bool {
        scene.plan().actions[place].flags & flag != 0
    }

    /// Who does an action.
    pub(super) fn actor(&self, scene: &Performance, place: usize) -> Option<ReferenceKey> {
        self.member(scene.plan(), scene.plan().actions[place].actor)
    }

    /// At whom the actor of an action can look, by their numbers.
    fn head_targets(scene: &Performance, place: usize) -> &[u32] {
        match &scene.plan().actions[place].kind {
            ActionKind::Speech(speech) => &speech.head_targets,
            ActionKind::PlayerChoice { player: conversation, .. } | ActionKind::Replies(conversation) => {
                &conversation.head_targets
            }
            ActionKind::Packages(_) | ActionKind::Timer(_) | ActionKind::StartScenes { .. } | ActionKind::Radio(_) => {
                &[]
            }
        }
    }

    /// At whom the actor looks now.
    fn head_target(&self, scene: &Performance, place: usize) -> Option<ReferenceKey> {
        let number = *Self::head_targets(scene, place).get(scene.deed_at(place).head_target)?;
        self.member(scene.plan(), number)
    }

    /// Whether the actor turns their body to whom they look at. Somebody in furniture does not, except that in a talk
    /// with the player they do if they have to leave it anyway.
    pub(super) fn turns_body(&self, scene: &Performance, place: usize) -> bool {
        let person = self.actor(scene, place).map(|who| self.people.person(who));
        let is_speech = matches!(scene.plan().actions[place].kind, ActionKind::Speech(_));
        let person = person.filter(|person| person.is_actor && person.has_process);
        let seat = person.and_then(|person| person.seat);
        let sits = seat.is_some_and(|seat| is_speech || seat.is_taken && !seat.must_be_left);
        Self::has_flag(scene, place, flags::TURNS) && !sits
    }

    /// Notes whether people turn their bodies, if that depends on the action.
    pub(super) fn note_turning(&self, scene: &mut Performance, place: usize, turns: bool) {
        if !self.turns_body(scene, place) {
            scene.turns_to_targets = turns;
        }
    }

    /// Chooses one of the targets for the head.
    fn choose_head_target(&self, scene: &mut Performance, place: usize, dice: &mut Random) -> Option<ReferenceKey> {
        scene.deed(place).head_target = Self::any_target(scene, place, dice);
        self.head_target(scene, place)
    }

    fn any_target(scene: &Performance, place: usize, dice: &mut Random) -> usize {
        let count = i32::try_from(Self::head_targets(scene, place).len()).unwrap_or(i32::MAX);
        usize::try_from(dice.integer_between(0, count)).unwrap_or(0)
    }

    fn time_to_turn(&self, dice: &mut Random) -> f32 {
        dice.between_any_order(self.settings.min_turn, self.settings.max_turn)
    }

    /// Lets an actor look at one of their targets, or at nobody, and tells whether they have somebody to look at.
    pub(super) fn look_at_any(
        &mut self,
        scene: &mut Performance,
        place: usize,
        who: ReferenceKey,
        dice: &mut Random,
    ) -> bool {
        let target = if Self::head_targets(scene, place).is_empty() {
            None
        } else {
            self.choose_head_target(scene, place, dice)
        };
        let Some(target) = target else {
            self.people.direct(who, Direction::LookAway);
            return false;
        };
        self.people.direct(who, Direction::LookAt(target));
        if self.people.person(target).is_actor {
            self.people.direct(who, Direction::TalkTo(Some(target)));
        }
        scene.deed(place).until_turn = self.time_to_turn(dice);
        true
    }

    /// Lets an actor with more than one target look at another one after some time.
    pub(super) fn look_around(&mut self, scene: &mut Performance, place: usize, who: ReferenceKey, dice: &mut Random) {
        let old = scene.deed_at(place).head_target;
        if Self::head_targets(scene, place).len() < 2 {
            return;
        }
        scene.deed(place).until_turn -= self.seconds;
        if scene.deed_at(place).until_turn > 0.0 {
            return;
        }
        let mut new = Self::any_target(scene, place, dice);
        while new == old {
            new = Self::any_target(scene, place, dice);
        }
        scene.deed(place).head_target = new;
        scene.deed(place).until_turn = self.time_to_turn(dice);
        let target = self.head_target(scene, place);
        let is_actor = target.is_some_and(|target| self.people.person(target).is_actor);
        match target {
            Some(target) => {
                self.people.direct(who, Direction::LookAt(target));
                if is_actor {
                    self.people.direct(who, Direction::TalkTo(Some(target)));
                }
            }
            None => scene.deed(place).until_turn = 0.0,
        }
        let is_speech = matches!(scene.plan().actions[place].kind, ActionKind::Speech(_));
        let keeps_listener = if is_speech { flags::LETS_PHASE_END } else { flags::IS_ASIDE };
        if (is_speech || is_actor) && !Self::has_flag(scene, place, keeps_listener) {
            scene.note_listener(target);
        }
    }

    /// What the line is about that somebody has.
    fn topic_of_line(&self, person: &Person) -> Option<Link<Topic>> {
        self.forms.get(person.answer?)?.data.topic
    }

    /// Whether somebody is saying something that scenes wait for, such as a greeting.
    pub(super) fn is_greeting(&self, person: &Person) -> bool {
        let occasion =
            self.topic_of_line(person).and_then(|topic| self.forms.get(topic)).map(|topic| topic.data.occasion.0);
        occasion.is_some_and(|occasion| matches!(&occasion, b"HELO" | b"SCEN" | b"GREE"))
    }

    /// Lets an actor leave furniture in which one cannot talk, and tells whether they have to.
    pub(super) fn leaves_seat(&mut self, who: ReferenceKey) -> bool {
        let seat = self.people.person(who).seat;
        let Some(seat) = seat.filter(|seat| seat.must_be_left && (seat.is_taken || seat.is_being_entered)) else {
            return false;
        };
        if !seat.is_being_entered {
            self.people.direct(who, Direction::StandUp);
        }
        true
    }

    /// Lets an actor turn to a target, if one can see that.
    pub(super) fn turn_to(
        &mut self,
        scene: &Performance,
        place: usize,
        who: ReferenceKey,
        target: Option<ReferenceKey>,
    ) -> Readiness {
        let is_seen = self.people.person(who).is_seen || self.people.menu().has_camera;
        let target = target.filter(|&target| is_seen && self.people.can_look_at(who, target));
        let Some(target) = target.filter(|_| self.turns_body(scene, place)) else { return Readiness::IsReady };
        self.people.direct(who, Direction::TurnAsNeeded);
        if Self::has_flag(scene, place, flags::TURNS_FIRST) && !self.people.is_facing(who, target) {
            Readiness::Waits
        } else {
            Readiness::IsReady
        }
    }

    /// The answer that somebody gives in an action.
    pub(super) fn choose(&mut self, speaks: Option<Speaks>, talk: Talk, dice: &mut Random) -> Option<Link<Answer>> {
        let mut chooser = Chooser {
            forms: self.forms,
            topics: self.topics,
            circumstances: &mut *self.people,
            memory: &mut *self.memory,
            dice,
        };
        speaks?.answer(&mut chooser, self.labels, Quests::Running(self.quests), talk)
    }

    /// Whether an answer begins a scene, here the one that it is said in.
    pub(super) fn begins_anew(&self, scene: &mut Performance, place: usize, answer: Link<Answer>) -> Doing {
        let begun: Option<Link<Scene>> = self.forms.get(answer).and_then(|answer| answer.data.scene);
        if begun != Some(scene.plan().scene) {
            return Doing::GoesOn;
        }
        scene.deed(place).begins_scene_anew = true;
        Doing::BeginsSceneAnew
    }

    pub(super) fn start_speech(&mut self, scene: &mut Performance, place: usize, dice: &mut Random) -> Doing {
        scene.deed(place).has_spoken = false;
        let Some(who) = self.actor(scene, place) else { return Doing::IsImpossible };
        let person = self.people.person(who);
        if !self.is_player(who) && person.is_talking {
            self.people.tell_menu(MenuCue::WaitForPlayer);
        }
        let is_gone = person.is_dead || person.is_disabled || person.is_deleted;
        if is_gone || person.is_actor && person.is_reanimated || person.scene != Some(scene.plan().scene) {
            return Doing::IsImpossible;
        }
        if !person.is_actor {
            self.let_thing_begin(scene, place, who, dice);
            return Doing::GoesOn;
        }
        self.people.direct(who, Direction::Settle);
        if !person.has_process {
            return Doing::IsOver;
        }
        if self.is_player(who) {
            self.turn_player(scene, place, who);
        } else {
            self.show_speaker(scene, place, who);
        }
        self.look_for_speech(scene, place, who, dice);
        Doing::GoesOn
    }

    fn look_for_speech(&mut self, scene: &mut Performance, place: usize, who: ReferenceKey, dice: &mut Random) {
        let player = self.people.player().filter(|_| Self::has_flag(scene, place, flags::LOOKS_AT_PLAYER));
        if let Some(player) = player {
            self.people.direct(who, Direction::LookAt(player));
            self.people.direct(who, Direction::TalkTo(Some(player)));
            self.note_turning(scene, place, true);
            return;
        }
        if self.look_at_any(scene, place, who, dice) {
            let turns = self.turns_body(scene, place);
            self.people.direct(who, Direction::TurnBody(turns));
        }
        let has_targets = !Self::head_targets(scene, place).is_empty();
        self.note_turning(scene, place, has_targets);
    }

    /// Lets something that is no actor say its line, and the camera turn to it.
    fn let_thing_begin(&mut self, scene: &mut Performance, place: usize, who: ReferenceKey, dice: &mut Random) {
        if !Self::has_flag(scene, place, flags::IS_ASIDE) {
            let target = if Self::has_flag(scene, place, flags::LOOKS_AT_PLAYER) {
                self.people.player()
            } else if Self::head_targets(scene, place).is_empty() {
                None
            } else {
                self.choose_head_target(scene, place, dice)
            };
            scene.note_talk(scene.plan().actions[place].actor, target);
        }
        if let ActionKind::Speech(speech) = &scene.plan().actions[place].kind {
            self.people.stop(who, true);
            self.people.speak(who, speech.line.topic, speech.output);
        }
    }

    /// Lets the player turn to whom they talk to, and keeps them from fighting.
    fn turn_player(&mut self, scene: &mut Performance, place: usize, player: ReferenceKey) {
        let Some(target) = self.head_target(scene, place) else { return };
        self.people.tell_menu(MenuCue::TurnTo(target));
        self.people.direct(player, Direction::StopFighting);
        if Self::has_flag(scene, place, flags::FORBIDS_FIGHTING) && !scene.deed_at(place).forbids_fighting {
            scene.deed(place).forbids_fighting = true;
            self.people.direct(player, Direction::ForbidFighting(true));
        }
    }

    /// Lets the player fight again, as far as an action has forbidden it.
    pub(super) fn allow_fighting(&mut self, scene: &mut Performance, place: usize) {
        let forbids = std::mem::take(&mut scene.deed(place).forbids_fighting);
        if let Some(player) = self.people.player().filter(|_| forbids) {
            self.people.direct(player, Direction::ForbidFighting(false));
        }
    }

    /// Lets the menu and the camera turn to an actor who is about to speak.
    fn show_speaker(&mut self, scene: &Performance, place: usize, who: ReferenceKey) {
        let ActionKind::Speech(speech) = &scene.plan().actions[place].kind else { return };
        let is_aside = Self::has_flag(scene, place, flags::IS_ASIDE);
        if !is_aside && !self.people.menu().can_choose {
            self.people.tell_menu(MenuCue::AllowSkipping(false));
        }
        self.sound_like(who, speech.output);
        let topic = speech.line.topic.and_then(|topic| self.forms.get(topic));
        if topic.is_none_or(|topic| topic.data.answers.is_empty())
            || !scene.plan().is_with_player
            || scene.has_lost_player()
        {
            return;
        }
        let player = self.people.player();
        let mut target = None;
        if !speech.head_targets.is_empty() {
            target = self.head_target(scene, place);
            if let Some(target) = target {
                self.people.direct(who, Direction::LookAt(target));
            }
            let turns = self.turns_body(scene, place);
            self.people.direct(who, Direction::TurnBody(turns));
        } else if Self::has_flag(scene, place, flags::LOOKS_AT_PLAYER) {
            target = player;
            if let Some(player) = player {
                self.people.direct(who, Direction::LookAt(player));
            }
        }
        if is_aside {
            return;
        }
        let (menu, person) = (self.people.menu(), self.people.person(who));
        if !menu.is_open {
            self.people.direct(who, Direction::MeetPlayer);
        } else if person.is_near
            && person.has_model
            && menu.speaker != Some(who)
            && target.is_some()
            && target == player
            && self.people.is_aimed_at(who)
        {
            self.people.direct(who, Direction::HeedPlayer);
            self.people.tell_menu(MenuCue::HideChoices);
            self.people.tell_menu(MenuCue::AllowSkipping(false));
            self.people.tell_menu(MenuCue::TalkWith(who));
            self.people.tell_menu(MenuCue::TurnTo(who));
        }
    }

    pub(super) fn sound_like(&mut self, who: ReferenceKey, output: Option<Link<SoundOutput>>) {
        if output.is_some() {
            self.people.direct(who, Direction::SoundLike(output));
        }
    }

    pub(super) fn update_speech(&mut self, scene: &mut Performance, place: usize, dice: &mut Random) -> Doing {
        let Some(who) = self.actor(scene, place) else { return Doing::IsImpossible };
        let person = self.people.person(who);
        if !person.is_actor {
            if !person.is_given {
                return Doing::IsOver;
            }
            // The menu does this for whom the player talks with.
            if self.people.menu().speaker != Some(who) {
                self.people.let_thing_speak(who, false);
            }
            Doing::GoesOn
        } else if !scene.deed_at(place).has_spoken {
            self.try_to_speak(scene, place, who, &person, dice)
        } else if Self::is_silent(&person, person.is_cut_short) {
            Doing::IsOver
        } else {
            if !self.is_player(who) {
                self.look_around(scene, place, who, dice);
            } else if self.head_target(scene, place).is_some() {
                self.people.tell_menu(MenuCue::KeepTurning);
                self.people.turn_camera();
            }
            Doing::GoesOn
        }
    }

    /// Whether somebody is done with their line, or cannot say it any more.
    pub(super) fn is_silent(person: &Person, is_cut_short: bool) -> bool {
        let has_line = person.has_process && person.is_given && !is_cut_short;
        person.is_dead || person.is_disabled || !person.is_talking && !has_line
    }

    fn try_to_speak(
        &mut self,
        scene: &mut Performance,
        place: usize,
        who: ReferenceKey,
        person: &Person,
        dice: &mut Random,
    ) -> Doing {
        if person.is_talking && person.has_process {
            if self.is_greeting(person) {
                return Doing::GoesOn;
            }
            self.people.stop(who, false);
        }
        let target = person.looks_at;
        if self.leaves_seat(who) || matches!(self.turn_to(scene, place, who, target), Readiness::Waits) {
            return Doing::GoesOn;
        }
        let person = self.people.person(who);
        if person.is_talking || person.is_loading {
            return Doing::GoesOn;
        }
        let speaks = Speaks::alone(&scene.plan().actions[place]);
        // What is said on an occasion is always meant for the player.
        let listener = if speaks.is_some_and(|speaks| speaks.asks_quests()) { self.people.player() } else { target };
        let answer = self.choose(speaks, Talk { speaker: Some(who), listener }, dice);
        if let Some(answer) = answer.filter(|&answer| person.has_process && self.people.say(who, answer)) {
            self.people.direct(who, Direction::TurnBody(false));
            self.people.direct(who, Direction::Broadcast);
            scene.deed(place).has_spoken = true;
            if !Self::has_flag(scene, place, flags::IS_ASIDE) {
                scene.note_talk(scene.plan().actions[place].actor, target);
            }
            self.begins_anew(scene, place, answer)
        } else if self.is_player(who) {
            self.wait_in_menu(target)
        } else {
            Doing::IsOver
        }
    }

    /// Lets the player look at somebody without saying anything, until the camera is there.
    fn wait_in_menu(&mut self, target: Option<ReferenceKey>) -> Doing {
        let Some(target) = target else { return Doing::IsOver };
        let person = self.people.person(target);
        if !person.is_actor || person.is_walking {
            return Doing::GoesOn;
        }
        if self.people.menu().is_open {
            if person.has_process {
                self.people.direct(target, Direction::HeedPlayer);
            }
            self.people.tell_menu(MenuCue::TalkWith(target));
            self.people.tell_menu(MenuCue::TurnTo(target));
        }
        if self.people.menu().has_camera || self.people.turn_camera() { Doing::IsComplete } else { Doing::GoesOn }
    }

    /// Ends what somebody says, and tells whether they do. They go on if they still turn to another one.
    pub(super) fn end_speech(&mut self, scene: &mut Performance, place: usize) -> bool {
        if scene.is_action_complete(place) {
            return false;
        }
        if let Some(who) = self.actor(scene, place) {
            let person = self.people.person(who);
            let ActionKind::Speech(speech) = &scene.plan().actions[place].kind else { return true };
            let topic = speech.line.topic;
            if !person.is_actor {
                if person.is_given && person.topic == topic {
                    self.people.let_thing_speak(who, true);
                }
            } else {
                if self.is_player(who) {
                    if Self::has_flag(scene, place, flags::FORBIDS_FIGHTING) {
                        self.allow_fighting(scene, place);
                    }
                    self.people.direct(who, Direction::TakePart(false));
                    self.people.direct(who, Direction::LookAway);
                }
                if person.has_process {
                    if self.still_turns(scene, place, who) {
                        return false;
                    }
                    let is_own = self.topic_of_line(&person) == topic;
                    self.fall_silent(scene, place, who, is_own);
                }
            }
            self.note_turning(scene, place, true);
        }
        scene.deed(place).has_spoken = false;
        true
    }

    fn still_turns(&self, scene: &Performance, place: usize, who: ReferenceKey) -> bool {
        let looks =
            Self::has_flag(scene, place, flags::LOOKS_AT_PLAYER) || !Self::head_targets(scene, place).is_empty();
        looks
            && Self::has_flag(scene, place, flags::TURNS_FIRST)
            && self.turns_body(scene, place)
            && self.people.person(who).looks_at.is_some_and(|target| !self.people.is_facing(who, target))
    }

    /// Lets an actor end a line that must not go on after the scene. `is_own` is whether it is the one of the action.
    pub(super) fn fall_silent(&mut self, scene: &Performance, place: usize, who: ReferenceKey, is_own: bool) {
        let is_speech = matches!(scene.plan().actions[place].kind, ActionKind::Speech(_));
        let forgets_target = Self::has_flag(scene, place, flags::KEEPS_LOOKING) != is_speech;
        if is_speech && forgets_target {
            self.look_away(who);
        }
        let person = self.people.person(who);
        if person.stops_with_scene {
            self.people.stop(who, false);
        } else if person.is_last_response && is_own {
            self.people.skip_response(who);
        }
        if !is_speech && forgets_target {
            self.look_away(who);
        }
        self.people.direct(who, Direction::ForgetTopic);
    }

    fn look_away(&mut self, who: ReferenceKey) {
        self.people.direct(who, Direction::LookAway);
        self.people.direct(who, Direction::TalkTo(None));
    }
}
