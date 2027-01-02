//! How somebody speaks to the player, or the player to them, and what ends that.

use f4_forms::{Link, answer::Answer};
use f4_world::ReferenceKey;

use super::{Deed, Intent, People, Person, Rest, Stage, Subject, TalkSettings, Talks, answer_flags, occasions};
use crate::{detection::Priority, packages::rules::kind::Kind};

/// What the menu for talking does for people who talk with the player.
pub trait Menu {
    /// Opens it for somebody, and gives whether it could be opened.
    ///
    /// `greeting` is what they say first. `is_greeted` is whether they have said that already.
    fn open(&mut self, who: ReferenceKey, is_forced: bool, greeting: Option<Link<Answer>>, is_greeted: bool) -> bool;

    /// Closes it.
    fn close(&mut self);

    /// With whom the player talks in it.
    fn speaker(&self) -> Option<ReferenceKey>;
}

/// How the player and somebody begin to talk, or stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Approach {
    /// Somebody speaks to the player, unless the player talks with another one. They can have a greeting already.
    Forced(Option<Link<Answer>>),
    /// The player wants to talk with somebody, who has greeted them.
    Chosen(Option<Link<Answer>>),
    /// It is over.
    Ended,
}

impl Person {
    /// Whether they have to get up before they can talk.
    fn has_to_get_up(&self) -> bool {
        let sits = !self.is_mounted && self.rest != Rest::Stands;
        self.seat.is_some_and(|seat| seat.must_be_left && (seat.is_changing || sits))
    }

    fn is_changing_seat(&self) -> bool {
        self.seat.is_some_and(|seat| seat.is_changing)
    }
}

impl<P: People> Stage<'_, P> {
    /// What somebody says if the player speaks to them or comes near. `is_activated` is whether the player has spoken to
    /// them.
    ///
    /// A greeting counts if the player has none for them from a quest that counts more. Otherwise it is a hello.
    pub(super) fn greeting_of(&mut self, who: ReferenceKey, is_activated: bool) -> Option<Link<Answer>> {
        let player = self.player();
        if let Some(topic) = self.people.person(who).and_then(|person| person.opening) {
            return self.people.answer(Subject::Topic(topic), who, Some(player), is_activated);
        }
        let greeting = self.people.answer(Subject::Occasion(occasions::GREETING), who, Some(player), is_activated);
        let of_player = self.people.answer(Subject::Occasion(occasions::GREETING), player, Some(who), is_activated);
        if let Some(greeting) = greeting
            && self.is_at_least_as_important(greeting, of_player)
        {
            return Some(greeting);
        }
        self.people.answer(Subject::Occasion(occasions::HELLO), who, Some(player), is_activated)
    }

    fn is_at_least_as_important(&self, greeting: Link<Answer>, other: Option<Link<Answer>>) -> bool {
        other.is_none_or(|other| self.priority_of(other) <= self.priority_of(greeting))
    }

    /// What somebody says whose menu could not be opened.
    fn greeting_without_menu(&mut self, who: ReferenceKey) -> Option<Link<Answer>> {
        let player = self.player();
        let greeting = self.people.answer(Subject::Occasion(occasions::GREETING), who, Some(player), false);
        let hello = self.people.answer(Subject::Occasion(occasions::HELLO), who, Some(player), false);
        let Some(greeting) = greeting else { return hello };
        let of_player = self.people.answer(Subject::Occasion(occasions::GREETING), player, Some(who), false);
        if self.is_at_least_as_important(greeting, of_player) { Some(greeting) } else { hello }
    }
}

impl Talks {
    /// Whether somebody has just spoken to the player, so that nobody else does.
    pub fn is_greeting_player(&self) -> bool {
        self.greeting.is_some()
    }

    /// Notes that somebody has begun to speak to the player.
    pub fn note_greeting(&mut self) {
        self.greeting.get_or_insert(0.0);
    }

    /// Notes that whoever has spoken to the player is done.
    pub fn forget_greeting(&mut self) {
        self.greeting = None;
    }

    /// Lets time pass for the player, who can be greeted again after a while in any case.
    pub fn pass_greeting_time(&mut self, seconds: f32) {
        /// For how many seconds others keep quiet at most.
        const LONGEST: f32 = 5.0;

        self.greeting = self.greeting.map(|passed| passed + seconds).filter(|&passed| passed <= LONGEST);
    }

    /// Lets time pass until somebody can greet the player again. It stands still while they have a line, and while they
    /// have not noticed the player.
    pub fn pass_time_to_greeting<P: People>(&mut self, stage: &mut Stage<'_, P>, who: ReferenceKey) {
        let has_line = stage.people.person(who).is_none_or(|person| person.has_line);
        if !has_line && stage.people.has_noticed(who, stage.player(), Priority::High) {
            let seconds = stage.around.seconds;
            if let Some(near) = self.near_mut(who) {
                near.until_greeting -= seconds;
            }
        }
    }

    /// Lets somebody wait until they greet the player again.
    pub fn rest_from_greeting(&mut self, who: ReferenceKey, settings: &TalkSettings) {
        if let Some(near) = self.near_mut(who) {
            near.until_greeting = settings.between_greetings;
        }
    }

    /// Lets somebody say something to the player, without the menu. Gives whether they did what they could: only who has
    /// to get up first will do it [later](Near::intent).
    ///
    /// `is_activated` is whether the player has spoken to them. Without a `greeting` they look for one themselves. Who
    /// greets the player already says the same again.
    ///
    /// [`Near::intent`]: super::Near::intent
    pub fn speak_to_player<P: People>(
        &mut self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        greeting: Option<Link<Answer>>,
        is_activated: bool,
    ) -> bool {
        let Some(person) = stage.people.person(who) else { return false };
        if person.has_to_get_up() {
            if !person.is_changing_seat() {
                stage.act(who, Deed::GetUp);
            }
            if self.near(who).is_some_and(|near| near.intent.is_none()) {
                self.intend(who, !is_activated, greeting);
            }
            return false;
        }

        let greets_already = self.get(who).is_some_and(|talk| talk.greets_player);
        if person.is_talking && (is_activated || !greets_already) {
            stage.act(who, Deed::StopTalking);
        }
        let known = if greets_already { self.near(who).and_then(|near| near.last_greeting) } else { greeting };
        let Some(greeting) = known.or_else(|| stage.greeting_of(who, is_activated)) else { return true };
        let flags = stage.flags_of(greeting);
        let may_interrupt = flags & answer_flags::INTERRUPTS != 0;
        if !is_activated && person.scene.is_some_and(|scene| !scene.is_paused) && !may_interrupt {
            return true;
        }
        self.say_to_player(stage, who, greeting, &person);
        true
    }

    fn say_to_player<P: People>(
        &mut self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        greeting: Link<Answer>,
        person: &Person,
    ) {
        let player = stage.player();
        if let Some(near) = self.near_mut(who) {
            near.last_greeting = Some(greeting);
        }
        stage.act(who, Deed::Face(player));
        for (one, other) in [(player, who), (who, player)] {
            if let Some(talk) = self.get_mut(one) {
                talk.with = Some(other);
            }
        }
        let scene = stage.scene_of(greeting);
        let leads_to_talk = scene.is_some_and(|scene| stage.is_with_player(scene));
        let leads_to_scene = stage.forms.get(greeting).is_some_and(|greeting| greeting.data.scene.is_some());
        if person.scene.is_some() && leads_to_talk {
            stage.act(who, Deed::DisturbScene { is_over: false });
        }
        stage.people.say(who, greeting);
        if let Some(talk) = self.get_mut(who) {
            talk.greets_player = true;
        }

        let Some(person) = stage.people.person(who).filter(|person| person.has_line) else { return };
        if !leads_to_scene {
            stage.act(who, Deed::HaveSpoken);
        }
        self.rest_from_greeting(who, stage.settings);
        if person.rest != Rest::Stands || !person.can_move {
            return;
        }
        if stage.flags_of(greeting) & answer_flags::MAY_WALK == 0 {
            stage.act(who, Deed::StandStill);
        } else if person.is_moving {
            return;
        }
        stage.act(who, Deed::TurnAfterPlayer);
    }

    /// Notes that somebody will talk with the player as soon as they can. A greeting that was known before is kept if
    /// there is no new one.
    fn intend(&mut self, who: ReferenceKey, is_forced: bool, greeting: Option<Link<Answer>>) {
        if let Some(near) = self.near_mut(who) {
            let known = near.intent.and_then(|intent| intent.greeting);
            near.intent = Some(Intent { is_forced, greeting: greeting.or(known) });
        }
    }

    /// Lets somebody and the player begin to talk with the menu, or stop. Gives whether they did what they could.
    /// Otherwise they try it [later](super::Near::intent), or the player talks with somebody else.
    ///
    /// If the menu cannot be opened, they say something without it.
    pub fn talk_with_player<P: People + Menu>(
        &mut self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        approach: Approach,
    ) -> bool {
        let Some(person) = stage.people.person(who) else { return false };
        let is_arrest = person.is_guard && person.is_alarmed();
        let (is_forced, given) = match approach {
            Approach::Forced(greeting) => (true, greeting),
            Approach::Chosen(greeting) => (false, greeting),
            Approach::Ended => (false, None),
        };
        if is_forced {
            stage.act(who, Deed::StopTalking);
        }
        if approach != Approach::Ended {
            stage.act(who, Deed::ForgetWaitingLines);
        }
        if is_forced && stage.people.speaker().is_some() && !is_arrest {
            return false;
        }
        if !person.has_model || person.has_to_get_up() {
            if person.has_model && !person.is_changing_seat() {
                stage.act(who, Deed::GetUp);
            }
            self.intend(who, is_forced, given);
            return false;
        }

        if approach == Approach::Ended {
            self.stop_minding_player(who);
            stage.act(who, Deed::LookAway { slowly: true });
            stage.act(who, Deed::RestFace);
            stage.act(who, Deed::LookForPackage);
            Self::let_scene_go_on(stage, who);
        } else {
            let (greeting, is_open) = self.open_menu(stage, who, is_forced, given);
            if is_open {
                self.begin_talk(stage, who, greeting, &person, is_forced, is_arrest);
            } else {
                self.talk_without_menu(stage, who, greeting);
            }
        }
        stage.act(who, Deed::HaveSpoken);
        true
    }

    /// Opens the menu, and gives what somebody says first and whether it is open.
    fn open_menu<P: People + Menu>(
        &mut self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        is_forced: bool,
        given: Option<Link<Answer>>,
    ) -> (Option<Link<Answer>>, bool) {
        if let Some(near) = self.near_mut(who) {
            near.is_with_player = true;
        }
        stage.act(who, Deed::LeaveCombat);
        if is_forced {
            let greeting = given.or_else(|| stage.greeting_of(who, false));
            let is_open = stage.people.open(who, true, greeting, false);
            stage.act(who, Deed::EndAlteredStates);
            return (greeting, is_open);
        }
        let last = self.near(who).and_then(|near| near.last_greeting);
        let greeting = stage.greeting_of(who, false);
        if let Some(near) = self.near_mut(stage.player()) {
            near.minds_player = stage.settings.patience;
        }
        (greeting, stage.people.open(who, false, last, true))
    }

    fn begin_talk<P: People>(
        &mut self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        greeting: Option<Link<Answer>>,
        person: &Person,
        is_forced: bool,
        is_arrest: bool,
    ) {
        if let Some(near) = self.near_mut(who) {
            near.last_greeting = greeting.or(near.last_greeting);
            near.minds_player += stage.settings.minds_player;
        }
        if person.is_mounted {
            stage.act(who, Deed::HaltMount);
        }
        let player = stage.player();
        if is_forced {
            stage.act(player, Deed::InterruptCasting);
            if is_arrest {
                stage.act(player, Deed::Yield);
            }
        }
        stage.act(who, Deed::StopSprinting);
    }

    fn talk_without_menu<P: People + Menu>(
        &mut self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        greeting: Option<Link<Answer>>,
    ) {
        self.stop_minding_player(who);
        stage.act(who, Deed::Face(stage.player()));
        stage.act(who, Deed::RestFace);
        if stage.people.person(who).is_some_and(|person| person.is_talking) {
            stage.act(who, Deed::LookForPackage);
        } else {
            stage.people.close();
            let greeting = greeting.or_else(|| stage.greeting_without_menu(who));
            self.speak_to_player(stage, who, greeting, false);
        }
        Self::let_scene_go_on(stage, who);
    }

    fn stop_minding_player(&mut self, who: ReferenceKey) {
        if let Some(near) = self.near_mut(who) {
            near.is_with_player = false;
        }
    }

    /// Tells the scene of somebody that the player does not talk with them any more, if it waits for that.
    fn let_scene_go_on<P: People>(stage: &mut Stage<'_, P>, who: ReferenceKey) {
        let Some(person) = stage.people.person(who) else { return };
        if !person.is_talking && person.scene.is_some_and(|scene| scene.is_paused) {
            stage.act(who, Deed::DisturbScene { is_over: true });
        }
    }

    /// Lets somebody do what they [intend](super::Near::intent), once in each frame. Gives whether they can do nothing
    /// else in this frame.
    ///
    /// `was_speaker` is whether the player has talked with them last, and `reach` how near the player has to be to speak
    /// to somebody, in game units.
    pub fn follow_intent<P: People + Menu>(
        &mut self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        was_speaker: bool,
        reach: f32,
    ) -> bool {
        let Some(intent) = self.near(who).and_then(|near| near.intent) else { return false };
        let Some(person) = stage.people.person(who) else { return false };
        let is_menu_open = stage.around.is_menu_open;
        let (is_over, is_busy) = if !was_speaker {
            let is_near = stage.people.distance_squared(who, stage.player()) < reach * reach;
            if !is_menu_open && !is_near {
                stage.people.close();
                (true, false)
            } else if person.scene.is_some() {
                (true, false)
            } else {
                (self.speak_to_player(stage, who, intent.greeting, !intent.is_forced), false)
            }
        } else if person.is_talking {
            (false, is_menu_open)
        } else {
            let seconds = stage.around.seconds;
            let Some(near) = self.near_mut(who) else { return false };
            near.minds_player -= seconds;
            let approach =
                if intent.is_forced { Approach::Forced(intent.greeting) } else { Approach::Chosen(intent.greeting) };
            (near.minds_player < 0.0 && self.talk_with_player(stage, who, approach), true)
        };
        if is_over && let Some(near) = self.near_mut(who) {
            near.intent = None;
        }
        is_busy
    }

    /// Lets somebody whose package sends them to the player say what it wants them to say. `wanted` is what the package
    /// has for that: first what its steps say, then its own topic.
    ///
    /// They try it again after a while, also if there was nothing to say.
    pub fn speak_as_sent<P: People>(&mut self, stage: &mut Stage<'_, P>, who: ReferenceKey, wanted: Wanted) {
        let player = stage.player();
        let of_steps = wanted.by_steps.and_then(|subject| stage.people.answer(subject, who, Some(player), false));
        let greeting = of_steps.or_else(|| {
            let own = wanted.by_package.map_or(Subject::Occasion(occasions::SENT_TO_PLAYER), Subject::Topic);
            stage.people.answer(own, who, Some(player), false)
        });
        if let Some(greeting) = greeting {
            stage.act(who, Deed::StopTalking);
            stage.people.say(who, greeting);
        }
        if let Some(near) = self.near_mut(who) {
            near.until_greeting = stage.settings.between_forced_greetings;
        }
        if let Some(talk) = self.get_mut(who) {
            talk.is_sent_to_player = true;
        }
    }
}

/// What a package wants somebody to say to the player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wanted {
    /// What the steps of the package name.
    pub by_steps: Option<Subject>,
    /// The topic of the package for every day, if it is one to talk.
    pub by_package: Option<Link<f4_forms::dialogue::Topic>>,
}

/// Whether somebody can go and speak to the player, as a package for that wants it.
///
/// `player_depth` is how deep the player is under water, as a part of their height.
pub fn can_approach_player<P: People>(stage: &mut Stage<'_, P>, who: ReferenceKey, player_depth: f32) -> bool {
    const TOO_DEEP: f32 = 0.875;

    let player = stage.player();
    if stage.around.is_targeting || !stage.people.sees(who, player, true, Priority::High) {
        return false;
    }
    let (Some(person), Some(other)) = (stage.people.person(who), stage.people.person(player)) else { return false };
    other.running() != Some(Kind::Travel)
        && matches!(other.rest, Rest::Stands | Rest::Sits)
        && player_depth < TOO_DEEP
        && person.rest != Rest::Changes
        && !other.seat.is_some_and(|seat| seat.is_workbench)
}

/// Whether others can speak to the player now. Guards can do so to somebody who is alarmed.
pub fn is_player_free<P: People>(stage: &Stage<'_, P>) -> bool {
    let around = &stage.around;
    let is_busy = around.is_targeting || around.is_crafting || around.is_feeding || around.is_menu_open;
    !is_busy || stage.people.person(stage.player()).is_some_and(|player| player.is_guard && player.is_alarmed())
}
