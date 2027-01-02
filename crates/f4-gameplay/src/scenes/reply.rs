//! How actors answer what the player chose in an earlier action of a scene.

use f4_core::random::Random;
use f4_forms::{Link, answer::Answer, dialogue::Topic, scene::ActionKind, sound::SoundOutput};
use f4_world::ReferenceKey;

use super::{
    Company, Direction, Doing, MenuCue, People, Performance, Person, Speaks,
    speech::{Readiness, flags},
};
use crate::dialogue::Talk;

impl<W: People> Company<'_, W> {
    fn reply_output(scene: &Performance, place: usize) -> Option<Link<SoundOutput>> {
        match &scene.plan().actions[place].kind {
            ActionKind::Replies(conversation) => conversation.output,
            _ => None,
        }
    }

    /// The answer to what the player chose.
    fn reply(
        &mut self,
        scene: &Performance,
        place: usize,
        who: ReferenceKey,
        dice: &mut Random,
    ) -> Option<Link<Answer>> {
        let choice = (*self.choice)?;
        let talk = Talk { speaker: Some(who), listener: self.people.player() };
        self.choose(Speaks::reply(&scene.plan().actions[place], choice), talk, dice)
    }

    /// The topic for it. Something that is no actor chooses the answer itself.
    fn reply_topic(
        &mut self,
        scene: &Performance,
        place: usize,
        who: ReferenceKey,
        dice: &mut Random,
    ) -> Option<Link<Topic>> {
        let speaks = Speaks::reply(&scene.plan().actions[place], (*self.choice)?)?;
        speaks.topic().or_else(|| {
            let answer = self.reply(scene, place, who, dice)?;
            self.forms.get(answer)?.data.topic
        })
    }

    pub(super) fn start_reply(&mut self, scene: &mut Performance, place: usize, dice: &mut Random) -> Doing {
        if scene.deed_at(place).has_spoken {
            return Doing::GoesOn;
        }
        self.people.tell_menu(MenuCue::StopCamera);
        self.people.tell_menu(MenuCue::StartCamera);
        let Some(who) = self.actor(scene, place) else { return Doing::IsOver };
        let person = self.people.person(who);
        if person.is_dead || person.is_disabled || person.is_deleted {
            return Doing::IsOver;
        }
        if !person.is_actor {
            self.let_thing_reply(scene, place, who, dice);
            return Doing::GoesOn;
        }
        if person.is_commanded || !person.has_process {
            return Doing::IsOver;
        }
        if self.is_player(who) {
            // The player cannot reply, but looks at somebody all the same.
            scene.end_talk(self, place, dice);
        } else {
            self.meet_player(scene, place, who);
        }
        self.sound_like(who, Self::reply_output(scene, place));
        let player = self.people.player();
        self.look_in_talk(scene, place, who, player, dice);
        Doing::GoesOn
    }

    /// Lets the menu for talking open for somebody, or turn to them.
    fn meet_player(&mut self, scene: &Performance, place: usize, who: ReferenceKey) {
        let speaker = self.people.menu().speaker;
        if scene.plan().is_with_player && !scene.has_lost_player() && !self.people.menu().is_open {
            self.people.direct(who, Direction::MeetPlayer);
        }
        if !Self::has_flag(scene, place, flags::IS_ASIDE) && speaker != Some(who) {
            self.people.direct(who, Direction::HeedPlayer);
            self.people.tell_menu(MenuCue::TalkWith(who));
        }
    }

    /// Lets an actor look at the player, if the action wants that, or at one of their targets. `listener` is for whom
    /// it is meant what they say to the player.
    pub(super) fn look_in_talk(
        &mut self,
        scene: &mut Performance,
        place: usize,
        who: ReferenceKey,
        listener: Option<ReferenceKey>,
        dice: &mut Random,
    ) {
        let player = self.people.player().filter(|_| Self::has_flag(scene, place, flags::LOOKS_AT_PLAYER));
        let has_target = if let Some(player) = player {
            self.people.direct(who, Direction::LookAt(player));
            self.people.direct(who, Direction::TalkTo(listener));
            if !self.people.menu().is_open && scene.plan().is_with_player {
                self.people.direct(who, Direction::MeetPlayer);
            }
            true
        } else {
            self.look_at_any(scene, place, who, dice)
        };
        self.note_turning(scene, place, has_target);
    }

    fn let_thing_reply(&mut self, scene: &mut Performance, place: usize, who: ReferenceKey, dice: &mut Random) {
        if !self.people.menu().is_open && scene.plan().is_with_player {
            self.people.tell_menu(MenuCue::Open(who));
        }
        let topic = self.reply_topic(scene, place, who, dice);
        scene.deed(place).said = topic;
        if topic.is_some() {
            self.people.speak(who, topic, Self::reply_output(scene, place));
        }
        if !self.people.person(who).is_given {
            scene.end_talk(self, place, dice);
        }
        if !Self::has_flag(scene, place, flags::IS_ASIDE) {
            self.people.tell_menu(MenuCue::TalkWith(who));
        }
    }

    pub(super) fn update_reply(&mut self, scene: &mut Performance, place: usize, dice: &mut Random) -> Doing {
        let Some(who) = self.actor(scene, place) else { return Doing::IsOver };
        let person = self.people.person(who);
        if !person.is_actor {
            if person.is_given {
                self.people.let_thing_speak(who, false);
            }
            if person.is_given { Doing::GoesOn } else { Doing::IsOver }
        } else if !scene.deed_at(place).has_spoken {
            self.try_to_reply(scene, place, who, &person, dice)
        } else if Self::is_silent(&person, false) {
            Doing::IsOver
        } else {
            self.look_around(scene, place, who, dice);
            Doing::GoesOn
        }
    }

    fn try_to_reply(
        &mut self,
        scene: &mut Performance,
        place: usize,
        who: ReferenceKey,
        person: &Person,
        dice: &mut Random,
    ) -> Doing {
        let is_talking = person.is_talking;
        if is_talking && person.has_process && self.is_greeting(person) {
            return Doing::GoesOn;
        }
        if self.leaves_seat(who) || matches!(self.turn_to(scene, place, who, person.faces), Readiness::Waits) {
            return Doing::GoesOn;
        }
        if is_talking {
            self.people.stop(who, false);
            return Doing::GoesOn;
        }
        if person.is_loading {
            return Doing::GoesOn;
        }
        if self.persuading.has_failed() {
            self.people.tell_menu(MenuCue::ShowFailure);
        }
        let Some(answer) = self.reply(scene, place, who, dice) else { return Doing::IsOver };
        scene.deed(place).has_spoken = true;
        scene.deed(place).said = self.forms.get(answer).and_then(|answer| answer.data.topic);
        if !person.has_process || !self.people.say(who, answer) {
            return Doing::IsOver;
        }
        self.people.tell_menu(MenuCue::AllowSkipping(false));
        self.people.tell_menu(MenuCue::StartCamera);
        if !Self::has_flag(scene, place, flags::IS_ASIDE) {
            scene.note_talk(scene.plan().actions[place].actor, self.people.player());
        }
        Doing::GoesOn
    }

    pub(super) fn end_reply(&mut self, scene: &mut Performance, place: usize, dice: &mut Random) {
        self.note_turning(scene, place, false);
        if let Some(who) = self.actor(scene, place) {
            let person = self.people.person(who);
            if !person.is_actor {
                if scene.is_action_complete(place) && person.is_given {
                    self.people.let_thing_speak(who, true);
                }
            } else if person.has_process {
                let is_own = !person.stops_with_scene
                    && person.is_last_response
                    && self.reply(scene, place, who, dice) == person.answer;
                self.fall_silent(scene, place, who, is_own);
            }
        }
        scene.deed(place).has_spoken = false;
        scene.deed(place).begins_scene_anew = false;
        self.people.tell_menu(MenuCue::StopCamera);
    }
}
