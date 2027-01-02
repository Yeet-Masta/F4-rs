//! The steps of packages in which people talk: `DialogueActivate` and `ForceGreet` are [`SeekTalk`], `Dialogue` is
//! [`TalkStep`], and `Say` is [`SayStep`].
//!
//! What a step is told comes as plain data, which [`orders`] take from the inputs of the package. Each step has a function
//! `go_on` for a frame.

pub mod orders;
mod saves;

use f4_forms::package::TopicChoice;
use f4_save::actor::Attention;
use f4_world::ReferenceKey;

use self::orders::SayOrders;
use super::{
    Deed, InScene, People, Rest, Stage, Subject, Talks,
    greeting::is_player_free,
    meeting::{Meetings, Walkers},
    occasions,
    partners::Chats,
};
use crate::{
    life::LifeState,
    packages::{places::Area, tree::Outcome},
};

/// What the steps have to know of places and ways besides.
pub trait Places: Walkers {
    /// Whether somebody is in an area.
    fn is_in(&self, who: ReferenceKey, area: &Area) -> bool;

    /// Lets somebody go to an area. Nobody but `other` has to step aside for them.
    fn go_into(&mut self, who: ReferenceKey, area: &Area, other: ReferenceKey);

    /// Whether another way can be searched in this frame.
    fn can_search_way(&mut self) -> bool;
}

/// Somebody goes to another one and talks with them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeekTalk {
    /// To whom.
    pub with: Option<ReferenceKey>,
    /// Where they go.
    pub place: Option<Area>,
    /// Where the other one has to be before they say anything, if that matters.
    pub trigger: Option<Area>,
    /// What they say. Without it, they find something.
    pub wanted: TopicChoice,
    /// Whether the two turn to each other.
    pub looks: bool,
    /// Seconds until they give up, as no scene begins. Nothing if they have not asked for one.
    pub until_scene: Option<f32>,
    /// Whether their scene has begun.
    pub has_scene: bool,
    /// Whether they are near each other, so that the scene goes on by itself.
    pub is_together: bool,
    /// Their talk, once they are with the player.
    pub talk: Option<TalkStep>,
}

/// Two people talk, or one of them and the player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TalkStep {
    /// Who has begun.
    pub first: Option<ReferenceKey>,
    /// The other one.
    pub second: Option<ReferenceKey>,
    /// What the first one says to the player.
    pub wanted: TopicChoice,
    /// Seconds for which they wait for a scene, if neither is the player. It is below zero at the end.
    pub until_scene: f32,
    /// Whether it is over.
    pub is_done: bool,
}

/// Somebody says something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SayStep {
    /// Whether they have begun.
    pub has_begun: bool,
}

/// Whether the game shows somebody as they are, or nearly so.
fn is_close(attention: Attention) -> bool {
    matches!(attention, Attention::High | Attention::MiddleHigh)
}

impl SeekTalk {
    /// Goes on for a frame.
    pub fn go_on<P: People + Meetings + Places + Chats>(
        &mut self,
        talks: &mut Talks,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
    ) -> Outcome {
        let Some(person) = stage.people.person(who) else { return Outcome::Continues };
        if !is_close(person.attention) {
            return self.go_on_unseen(talks, stage, who);
        }
        if let Some(talk) = &mut self.talk {
            return talk.go_on(talks, stage, who);
        }
        let Some((with, other)) = self.with.and_then(|with| Some((with, stage.people.person(with)?))) else {
            return Outcome::Failed;
        };
        if other.life.is_dead() {
            talks.end_meeting(stage, who);
            return Outcome::Failed;
        }
        if with == stage.player() {
            self.go_to_player(stage, who, with);
            return Outcome::Continues;
        }
        match person.scene {
            Some(_) if self.is_together => Outcome::Continues,
            Some(scene) if scene.is_chat => {
                self.has_scene = true;
                self.come_together(stage, who, with);
                Outcome::Continues
            }
            Some(InScene { .. }) => Outcome::Failed,
            None if self.has_scene => {
                if other.waits_to_talk {
                    stage.act(with, Deed::EndInterruption);
                }
                Outcome::Succeeded
            }
            None => self.wait_for_scene(stage, who, with),
        }
    }

    /// Gives it up, or ends it. Who waits for the talk no longer does.
    pub fn end<P: People>(&self, stage: &mut Stage<'_, P>) {
        if let Some(with) = self.with.filter(|&with| stage.people.person(with).is_some_and(|other| other.waits_to_talk))
        {
            stage.act(with, Deed::EndInterruption);
        }
    }

    /// Lets somebody come to the player. Their talk begins as soon as both are in the right place.
    fn go_to_player<P: People + Places>(&mut self, stage: &mut Stage<'_, P>, who: ReferenceKey, player: ReferenceKey) {
        if let Some(place) = self.place.as_ref().filter(|place| !stage.people.is_in(who, place)) {
            if stage.people.person(who).is_some_and(|person| person.is_resting()) {
                stage.act(who, Deed::GetUp);
            } else {
                stage.people.go_into(who, place, player);
            }
            return;
        }
        if self.trigger.as_ref().is_some_and(|trigger| !stage.people.is_in(player, trigger)) {
            return;
        }
        if self.looks {
            for (one, other) in [(player, who), (who, player)] {
                let turns = |person: super::Person| person.turns_to_target && person.rest == Rest::Stands;
                if stage.people.person(one).is_some_and(turns) {
                    stage.act(one, Deed::TurnTo(other));
                }
            }
        }
        self.talk = Some(TalkStep { first: Some(who), second: self.with, wanted: self.wanted, ..TalkStep::default() });
    }

    /// Lets two people who have a scene come near each other. The scene waits until then.
    fn come_together<P: People + Places>(&mut self, stage: &mut Stage<'_, P>, who: ReferenceKey, with: ReferenceKey) {
        stage.act(who, Deed::HoldScene { waits: true });
        let (Some(person), Some(other)) = (stage.people.person(who), stage.people.person(with)) else { return };
        let distance = stage.settings.talk_distance;
        let way = stage.people.way(who);
        let is_far = if !way.has_arrived && !way.has_failed {
            way.misses(other.position)
        } else {
            stage.people.distance_squared(who, with) > distance * distance
        };
        if is_far {
            if person.is_resting() {
                stage.act(who, Deed::GetUp);
            } else if stage.people.can_search_way() {
                stage.people.go_to(who, with, distance);
            }
        } else if !way.is_walking {
            if who != with {
                stage.act(with, Deed::TurnTo(who));
                stage.act(who, Deed::TurnTo(with));
            }
            stage.act(who, Deed::HoldScene { waits: false });
            self.is_together = true;
            keep_waiting(stage, with);
        }
    }

    /// Asks for a scene, and waits for it.
    fn wait_for_scene<P: People + Chats>(
        &mut self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        with: ReferenceKey,
    ) -> Outcome {
        let Some(seconds) = &mut self.until_scene else {
            stage.people.request(who, with);
            self.until_scene = Some(stage.settings.scene_wait).filter(|&seconds| seconds >= 0.0);
            keep_waiting(stage, with);
            return Outcome::Continues;
        };
        *seconds -= stage.around.seconds;
        if *seconds > 0.0 {
            return Outcome::Continues;
        }
        // If they try it again, they ask again. Only if the time was up to the instant, they fail once more before.
        self.until_scene = self.until_scene.filter(|&seconds| seconds >= 0.0);
        Outcome::Failed
    }

    /// Goes on for somebody whom nobody sees. They are done at once.
    fn go_on_unseen<P: People + Meetings + Places + Chats>(
        &self,
        talks: &mut Talks,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
    ) -> Outcome {
        /// The distance that lets the one who walks decide.
        const ANY: f32 = -1.0;

        let Some((with, other)) = self.with.and_then(|with| Some((with, stage.people.person(with)?))) else {
            return Outcome::Succeeded;
        };
        if !other.is_gone {
            if self.place.as_ref().is_some_and(|place| stage.people.is_in(who, place)) {
                if with != stage.player() {
                    stage.people.request(who, with);
                }
            } else if stage.people.way(who).has_arrived {
                stage.people.go_to(who, with, ANY);
            }
        }
        talks.end_meeting(stage, with);
        Outcome::Succeeded
    }
}

/// Lets somebody wait for who comes to them.
fn keep_waiting<P: People>(stage: &mut Stage<'_, P>, who: ReferenceKey) {
    if stage.people.person(who).is_some_and(|person| is_close(person.attention)) {
        stage.act(who, Deed::WaitToTalk);
    }
}

impl TalkStep {
    /// Goes on for a frame.
    pub fn go_on<P: People + Meetings>(
        &mut self,
        talks: &mut Talks,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
    ) -> Outcome {
        let Some(person) = stage.people.person(who) else { return Outcome::Continues };
        let both = [self.first, self.second];
        if !is_close(person.attention) {
            for one in both.into_iter().flatten() {
                stage.act(one, Deed::EndInterruption);
            }
            self.is_done = true;
            return Outcome::Succeeded;
        }
        if self.is_done {
            return Outcome::Succeeded;
        }
        if both.contains(&Some(stage.player())) {
            return self.talk_to_player(talks, stage, who);
        }
        let is_over = self.until_scene < 0.0 || both.into_iter().any(|one| one.is_none());
        if is_over {
            self.is_done = true;
            talks.end_meeting(stage, who);
            return Outcome::Succeeded;
        }
        if person.scene.is_none() {
            self.until_scene -= stage.around.seconds;
        }
        Outcome::Continues
    }

    /// Lets somebody speak to the player as soon as nobody else does.
    fn talk_to_player<P: People + Meetings>(
        &mut self,
        talks: &mut Talks,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
    ) -> Outcome {
        let player = stage.player();
        // A hello is found later, when they say it.
        let wanted = Subject::new(self.wanted).filter(|wanted| *wanted != Subject::Occasion(occasions::HELLO));
        let greeting = wanted.and_then(|wanted| stage.people.answer(wanted, who, Some(player), false));
        if let Some(near) = talks.near_mut(who) {
            near.is_with_player = false;
        }
        let around = &stage.around;
        if around.is_menu_open || around.has_player_begun || talks.has_important_talk() || talks.is_greeting_player() {
            return Outcome::Continues;
        }
        talks.end_meeting(stage, who);
        let Some(person) = stage.people.person(who) else { return Outcome::Continues };
        let is_heard = !person.is_knocked_out && is_player_free(stage) && person.has_model && person.is_visible;
        if !is_heard && !person.is_ghost {
            return Outcome::Continues;
        }
        self.is_done = true;
        stage.act(who, Deed::StopTalking);
        talks.speak_to_player(stage, who, greeting, false);
        Outcome::Succeeded
    }
}

impl SayStep {
    /// Goes on for a frame.
    ///
    /// People whom nobody hears say nothing, but what their line brings about happens.
    pub fn go_on<P: People>(
        &mut self,
        talks: &mut Talks,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        orders: &SayOrders,
    ) -> Outcome {
        let Some(person) = stage.people.person(who) else { return Outcome::Continues };
        if self.has_begun {
            return if person.has_order_to_speak { Outcome::Continues } else { Outcome::Succeeded };
        }
        let Some(wanted) = orders.wanted.and_then(Subject::new) else { return Outcome::Continues };
        let Some(answer) = stage.people.answer(wanted, who, orders.listener, false) else { return Outcome::Continues };
        self.has_begun = true;
        stage.act(who, Deed::StopTalking);
        if !person.life.is_dead_for_good() {
            stage.act(who, Deed::RestLips);
            stage.act(who, Deed::ForgetLine);
            let is_near = person.attention == Attention::High;
            let listener = orders.listener.filter(|&listener| stage.people.person(listener).is_some());
            if is_near {
                turn_heads(talks, stage, who, orders, listener);
            }
            let is_heard = is_near
                && !stage.around.is_resting
                && !(person.is_essential && person.life == LifeState::EssentialDown);
            if is_heard {
                if let Some(talk) = talks.get_mut(who).filter(|_| listener.is_some()) {
                    talk.with = listener;
                }
                stage.act(who, Deed::SayByOrder { answer, shows_subtitle: orders.shows_subtitle });
            } else {
                stage.act(who, Deed::SaySilently(answer));
            }
        }
        if orders.waits { Outcome::Continues } else { Outcome::Succeeded }
    }
}

/// Lets somebody and who listens to them look at each other.
fn turn_heads<P: People>(
    talks: &mut Talks,
    stage: &mut Stage<'_, P>,
    who: ReferenceKey,
    orders: &SayOrders,
    listener: Option<ReferenceKey>,
) {
    if let Some(listener) = listener.filter(|_| orders.looks) {
        stage.act(listener, Deed::ForgetScriptedTarget);
        stage.act(listener, Deed::LookAt(who));
        if let Some(talk) = talks.get_mut(listener) {
            talk.with = Some(who);
        }
    }
    stage.act(who, Deed::ForgetScriptedTarget);
    if let Some(listener) = orders.listener {
        stage.act(who, Deed::LookAt(listener));
    }
}
