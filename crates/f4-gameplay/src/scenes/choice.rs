//! What the player chooses to say in a scene, and how somebody answers that at once.

use f4_core::random::Random;
use f4_forms::{
    Link,
    answer::Answer,
    scene::{Action, ActionKind, Conversation, Line},
};
use f4_world::ReferenceKey;

use super::{
    Cast, Choice, Company, Direction, Doing, MenuCue, PLAYER, People, Performance, Person, Speaks, speech::flags,
};
use crate::dialogue::Talk;

/// The parts of an action in which the player chooses.
fn parts(action: &Action) -> Option<(&Conversation, u32)> {
    match &action.kind {
        ActionKind::PlayerChoice { player, target, .. } => Some((player, *target)),
        _ => None,
    }
}

impl<W: People> Company<'_, W> {
    /// The one that the action says the player talks to.
    fn target(&self, scene: &Performance, place: usize) -> Option<ReferenceKey> {
        let (_, number) = parts(&scene.plan().actions[place])?;
        self.member(scene.plan(), number)
    }

    /// The one that the player talks to, also if the action does not say so.
    fn partner(&self, scene: &Performance, place: usize) -> Option<ReferenceKey> {
        let talks_to = || self.people.player().and_then(|player| self.people.person(player).talks_to);
        self.target(scene, place).or_else(|| self.people.menu().speaker).or_else(talks_to)
    }

    pub(super) fn start_choice(&mut self, scene: &mut Performance, place: usize, dice: &mut Random) -> Doing {
        let deed = scene.deed(place);
        (deed.has_spoken, deed.player_has_spoken, deed.has_listened) = (false, false, false);
        deed.told_challenge = false;
        let Some(who) = self.actor(scene, place) else { return Doing::GoesOn };
        let person = self.people.person(who);
        if person.is_dead || person.is_disabled || person.is_deleted || person.is_actor && person.is_commanded {
            return Doing::IsOver;
        }
        if person.is_actor {
            self.leaves_seat(who);
            let Some(player) = self.people.player() else { return Doing::GoesOn };
            self.people.direct(player, Direction::TakePart(true));
            if !person.has_process {
                return Doing::IsOver;
            }
            if who == player {
                self.turn_to_partner(scene, place, player);
            } else {
                self.people.tell_menu(MenuCue::WaitForPlayer);
                self.people.direct(player, Direction::LookAt(who));
                self.people.direct(who, Direction::LookAt(player));
                let turns = self.turns_body(scene, place);
                self.people.direct(who, Direction::TurnBody(turns));
            }
            let listener = self.target(scene, place).unwrap_or(player);
            self.look_in_talk(scene, place, who, Some(listener), dice);
        }
        if !self.is_player(who) {
            let menu = self.people.menu();
            if !menu.is_open {
                self.open_menu(who, person);
            } else if menu.speaker != Some(who) {
                if person.is_actor {
                    self.people.direct(who, Direction::HeedPlayer);
                }
                if menu.shows_player {
                    self.people.tell_menu(MenuCue::TurnTo(who));
                }
            }
        }
        Doing::GoesOn
    }

    fn open_menu(&mut self, who: ReferenceKey, person: Person) {
        if person.is_actor {
            self.people.direct(who, Direction::MeetPlayer);
        } else {
            self.people.tell_menu(MenuCue::Open(who));
        }
    }

    /// Lets the player, who does the action, turn to whom they talk to.
    fn turn_to_partner(&mut self, scene: &Performance, place: usize, player: ReferenceKey) {
        let Some(partner) = self.partner(scene, place) else { return };
        let person = self.people.person(partner);
        self.people.direct(player, Direction::LookAt(partner));
        let menu = self.people.menu();
        if !menu.is_open {
            self.open_menu(partner, person);
        } else if menu.speaker != Some(partner) {
            if person.is_actor && person.has_process {
                self.people.direct(partner, Direction::HeedPlayer);
            }
            self.people.tell_menu(MenuCue::TalkWith(partner));
            self.people.tell_menu(MenuCue::TurnTo(partner));
            self.people.tell_menu(MenuCue::AllowSkipping(false));
        } else if !person.is_talking {
            self.people.tell_menu(MenuCue::AllowSkipping(true));
        }
    }

    pub(super) fn update_choice(&mut self, scene: &mut Performance, place: usize, dice: &mut Random) -> Doing {
        let Some((who, player)) = self.actor(scene, place).zip(self.people.player()) else { return Doing::GoesOn };
        let own = Some(scene.plan().scene);
        let speaker = self.people.menu().speaker;
        let speaker_scene = speaker.and_then(|speaker| self.people.person(speaker).scene);
        if speaker.is_none() || speaker_scene != own {
            let talks_elsewhere = speaker_scene.is_some() && self.people.person(player).scene == speaker_scene;
            if speaker == Some(who) || talks_elsewhere {
                if !scene.plan().holds_player {
                    self.lose_player(scene);
                    scene.player_walks_away();
                }
            } else {
                self.come_back(scene, who, player);
            }
            return Doing::GoesOn;
        }
        if speaker != Some(who) {
            self.people.tell_menu(MenuCue::TalkWith(who));
        }
        let deed = *scene.deed_at(place);
        if deed.player_has_spoken {
            if deed.has_spoken {
                self.listen(scene, place, who, player)
            } else {
                self.answer_player(scene, place, who, player, dice)
            }
        } else if let Some(choice) = deed.choice {
            self.let_player_speak(scene, place, who, choice, dice)
        } else {
            self.wait_for_choice(scene, place, who, dice);
            Doing::GoesOn
        }
    }

    /// Lets the player go on with the scene after they have talked with somebody else, or go away for good.
    fn come_back(&mut self, scene: &mut Performance, who: ReferenceKey, player: ReferenceKey) {
        let person = self.people.person(who);
        let player_scene = self.people.person(player).scene;
        if person.has_model && self.people.is_aimed_at(who) {
            self.people.tell_menu(MenuCue::TalkWith(who));
            *self.choice = None;
            if let Some(new) = person.scene.filter(|_| player_scene != person.scene) {
                if new == scene.plan().scene {
                    self.enter(scene, player);
                } else if let Some(mut other) = self.scenes.remove(&new) {
                    self.enter(&mut other, player);
                    self.scenes.insert(new, other);
                }
                if self.people.person(player).scene.is_some() {
                    self.people.tell_menu(MenuCue::ShowChallenges);
                }
            }
        } else if player_scene == Some(scene.plan().scene) && scene.plan().holds_player {
            self.people.set_scene(player, None);
        }
    }

    fn wait_for_choice(&mut self, scene: &mut Performance, place: usize, who: ReferenceKey, dice: &mut Random) {
        if !self.people.person(who).is_talking {
            self.people.tell_menu(MenuCue::LosePatience(self.seconds));
            if self.people.menu().can_skip {
                self.people.tell_menu(MenuCue::StartCamera);
            }
        }
        let partner = self.partner(scene, place);
        let Some(partner) = partner.filter(|&partner| self.people.person(partner).has_model) else { return };
        let menu = self.people.menu();
        let can_show = menu.until_shown <= 0.0 || scene.plan().holds_player;
        if !menu.is_shown && can_show && self.people.person(who).is_loaded && self.people.is_aimed_at(who) {
            self.people.tell_menu(if menu.is_open { MenuCue::Show } else { MenuCue::Open(partner) });
        }
        let menu = self.people.menu();
        if menu.can_choose && !scene.deed_at(place).told_challenge {
            scene.deed(place).told_challenge = true;
            let has_challenge = Choice::ALL.into_iter().any(|choice| {
                let answer = self.player_line(scene, place, choice, who, dice);
                let answer = answer.and_then(|answer| self.forms.get(answer));
                answer.is_some_and(|answer| answer.data.challenge != 0)
            });
            if has_challenge {
                self.people.tell_menu(MenuCue::TellChallenge);
            }
        } else if menu.can_skip {
            self.people.tell_menu(MenuCue::ShowHelp);
        }
    }

    /// What the player says to choose something.
    fn player_line(
        &mut self,
        scene: &Performance,
        place: usize,
        choice: Choice,
        who: ReferenceKey,
        dice: &mut Random,
    ) -> Option<Link<Answer>> {
        let talk = Talk { speaker: self.people.player(), listener: Some(who) };
        // Somebody who talks to themselves does not ask, but answers.
        let speaks = if self.is_player(who) { Speaks::reply } else { Speaks::player };
        self.choose(speaks(&scene.plan().actions[place], choice), talk, dice)
    }

    fn let_player_speak(
        &mut self,
        scene: &mut Performance,
        place: usize,
        who: ReferenceKey,
        choice: Choice,
        dice: &mut Random,
    ) -> Doing {
        let Some(player) = self.people.player() else { return Doing::GoesOn };
        let person = self.people.person(player);
        if person.is_talking {
            return Doing::GoesOn;
        }
        let output = parts(&scene.plan().actions[place]).and_then(|(conversation, _)| conversation.output);
        self.sound_like(player, output);
        let answer = self.player_line(scene, place, choice, who, dice);
        if let Some(answer) = answer {
            let (forms, people) = (self.forms, &*self.people);
            self.persuading.attempt(forms, answer, || people.persuasion(who, answer), self.now, dice);
            scene.deed(place).topic = forms.get(answer).and_then(|answer| answer.data.topic);
        }
        if !Self::has_flag(scene, place, flags::LETS_PHASE_END) {
            scene.note_talk(PLAYER, Some(who));
        }
        if person.is_loading || scene.deed_at(place).topic.is_none() {
            return Doing::GoesOn;
        }
        if let Some(target) = self.target(scene, place) {
            if self.people.person(target).is_actor {
                self.people.direct(player, Direction::TalkWith(target));
            }
            self.people.direct(player, Direction::TalkTo(Some(target)));
        }
        let Some(answer) = answer.filter(|&answer| person.has_process && self.people.say(player, answer)) else {
            return Doing::IsOver;
        };
        scene.deed(place).player_has_spoken = true;
        scene.deed(place).said = scene.deed(place).topic;
        self.people.tell_menu(MenuCue::AllowSkipping(false));
        self.begins_anew(scene, place, answer)
    }

    /// Lets the actor answer as soon as the player has said enough.
    fn answer_player(
        &mut self,
        scene: &mut Performance,
        place: usize,
        who: ReferenceKey,
        player: ReferenceKey,
        dice: &mut Random,
    ) -> Doing {
        let person = self.people.person(who);
        if person.is_actor && person.is_talking && self.is_greeting(&person) {
            return Doing::GoesOn;
        }
        let of_player = self.people.person(player);
        if of_player.is_talking && !of_player.counts_as_said {
            return Doing::GoesOn;
        }
        if self.persuading.has_failed() {
            self.people.tell_menu(MenuCue::ShowFailure);
        }
        let talk = Talk { speaker: Some(who), listener: Some(player) };
        let speaks = scene.deed_at(place).choice.and_then(|choice| Speaks::reply(&scene.plan().actions[place], choice));
        let Some(answer) = self.choose(speaks, talk, dice) else { return Doing::IsOver };
        let topic = self.forms.get(answer).and_then(|answer| answer.data.topic);
        (scene.deed(place).topic, scene.deed(place).said) = (topic, topic);
        let output = parts(&scene.plan().actions[place]).and_then(|(conversation, _)| conversation.output);
        let ends_alone = Self::has_flag(scene, place, flags::LETS_PHASE_END);
        let number = scene.plan().actions[place].actor;
        if person.is_actor {
            self.people.stop(who, false);
            if person.is_loading || topic.is_none() || !person.has_process {
                return Doing::GoesOn;
            }
            self.people.direct(who, Direction::TalkWith(player));
            self.people.direct(who, Direction::TalkTo(Some(player)));
            self.sound_like(who, output);
        } else {
            self.people.speak(who, topic, output);
        }
        if !ends_alone {
            scene.note_talk(number, Some(player));
        }
        if person.is_actor {
            if !self.people.say(who, answer) {
                return Doing::IsOver;
            }
            self.people.tell_menu(MenuCue::StopCamera);
            self.people.tell_menu(MenuCue::StartCamera);
            scene.deed(place).has_spoken = true;
            return self.begins_anew(scene, place, answer);
        }
        self.people.tell_menu(MenuCue::AllowSkipping(false));
        if !self.people.person(who).is_given {
            return Doing::IsOver;
        }
        scene.deed(place).has_spoken = true;
        Doing::GoesOn
    }

    /// Lets the actor show that they listen, and waits for the end of their answer.
    fn listen(&mut self, scene: &mut Performance, place: usize, who: ReferenceKey, player: ReferenceKey) -> Doing {
        let person = self.people.person(who);
        if !person.is_actor {
            return Doing::GoesOn;
        }
        if person.is_dead || person.is_disabled || !(person.has_process && person.is_given) {
            return Doing::IsOver;
        }
        let deed = scene.deed(place);
        let choice = deed.choice.filter(|_| deed.topic.is_some() && !deed.has_listened);
        if let Some(choice) = choice
            && self.people.percent_said(player) > self.settings.listens_after
        {
            self.people.direct(who, Direction::Listen(choice));
            deed.has_listened = true;
        }
        Doing::GoesOn
    }

    pub(super) fn end_choice(&mut self, scene: &mut Performance, place: usize) {
        self.note_turning(scene, place, false);
        if let Some(who) = self.actor(scene, place) {
            let person = self.people.person(who);
            if !person.is_actor {
                if scene.is_action_complete(place) && person.is_given {
                    self.people.let_thing_speak(who, true);
                }
            } else if person.has_process && person.stops_with_scene {
                self.people.stop(who, false);
            }
        }
        if let Some(player) = self.people.player() {
            self.people.direct(player, Direction::TakePart(false));
            self.people.direct(player, Direction::ForgetTopic);
            self.people.direct(player, Direction::LookAway);
            self.people.direct(player, Direction::Face(self.people.menu().speaker));
        }
        let deed = scene.deed(place);
        (deed.has_spoken, deed.player_has_spoken, deed.has_listened) = (false, false, false);
        deed.begins_scene_anew = false;
        deed.choice = None;
        self.people.tell_menu(MenuCue::StopCamera);
    }
}

impl Performance {
    /// Gives what the player has chosen to the action that waits for it, or that comes next.
    pub fn choose(&mut self, choice: Option<Choice>) {
        let next = self.phase().unwrap_or(usize::MAX).wrapping_add(1);
        let mut waiting = None;
        let mut coming = None;
        for (place, action) in self.plan().actions.iter().enumerate() {
            if !matches!(action.kind, ActionKind::PlayerChoice { .. }) {
                continue;
            }
            if self.is_action_active(place) && !self.is_action_complete(place) {
                // What is chosen later is for the next action, if the actor answers in this one.
                let replies =
                    matches!(&action.kind, ActionKind::PlayerChoice { replies: [Line { topic: Some(_), .. }, ..], .. });
                let has_chosen = self.deed_at(place).player_has_spoken && replies;
                if !has_chosen {
                    waiting = Some(place);
                    break;
                }
            }
            if super::plan::is_in_phase(action, next) && !self.is_action_active(place) {
                coming = Some(place);
            }
        }
        if let Some(place) = waiting.or(coming) {
            self.deed(place).choice = choice;
        }
    }
}
