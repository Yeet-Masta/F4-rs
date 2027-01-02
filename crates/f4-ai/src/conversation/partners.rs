//! Who chats with whom, without the player.
//!
//! Somebody who has nothing to do looks for a partner now and then. If there is one, a [`Chat`] is asked for, which
//! quests can answer with a scene between the two. Until that is decided, neither of them looks for anybody else.

use f4_core::random::Random;
use f4_world::ReferenceKey;

use super::{Chat, People, Person, Rest, Stage, TalkSettings, Talks};
use crate::{
    detection::Priority,
    packages::rules::{flags::Behavior, kind::Kind},
};

/// What decides which chats there are.
pub trait Chats {
    /// Whether somebody is in the area where another one spends their time. Nothing if that one has no such area.
    fn is_in_area_of(&self, who: ReferenceKey, other: ReferenceKey) -> Option<bool>;

    /// Asks quests for a scene between the one who begins and their partner. The answer comes with
    /// [`Talks::finish_request`].
    fn request(&mut self, first: ReferenceKey, second: ReferenceKey) -> Chat;
}

impl Person {
    /// Whether they are free to be spoken to by another one, who stands at `height`.
    fn has_time_for(&self, height: f32, minds_player: bool) -> bool {
        /// How far above or below one can be indoors, in game units, as there are other floors.
        const FLOOR_HEIGHT: f32 = 90.0;

        let is_on_other_floor = self.is_indoors == Some(true) && (self.position.z - height).abs() >= FLOOR_HEIGHT;
        let Some(package) = self.package else { return false };
        self.can_speak
            && !self.has_line
            && self.is_indoors.is_some()
            && !is_on_other_floor
            && !self.leaves_out.contains(Behavior::CHATS)
            && matches!(self.rest, Rest::Stands | Rest::Sits)
            && (package == Kind::InGameDialogue || !package.is_interruption())
            && !minds_player
    }
}

/// Seconds until somebody looks for a partner again.
pub(super) fn search_time(dice: &mut Random, settings: &TalkSettings) -> f32 {
    dice.between_any_order(settings.least_search_time, settings.most_search_time)
}

impl Talks {
    /// Whether somebody can begin a chat with another one.
    ///
    /// Both have to be free, and the player must be near enough to hear them. If `must_notice` is set, the first one
    /// also has to have noticed the other.
    pub fn can_chat<P: People>(
        &self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        other: ReferenceKey,
        must_notice: bool,
    ) -> bool {
        if self.near(who).is_none() || who == other || other == stage.player() {
            return false;
        }
        let (Some(first), Some(second)) = (stage.people.person(who), stage.people.person(other)) else { return false };
        let is_first_free = first.can_speak
            && !first.is_fighting
            && !first.leaves_out.contains(Behavior::CHATS)
            && first.rest != Rest::Sleeps;
        let minds_player = self.near(other).is_some_and(|near| near.minds_player > 0.0);
        is_first_free
            && !second.is_fighting
            && second.has_model
            && !self.has_important_talk()
            && second.has_time_for(first.position.z, minds_player)
            && stage.is_near(stage.player(), other, stage.settings.chat_distance)
            && self.near(other).is_some()
            && !second.has_commander
            && !second.has_interrupting_package()
            && (!must_notice || stage.around.ignores_detection || stage.people.has_noticed(who, other, Priority::High))
    }

    /// Lets time pass until somebody looks for a partner. It stands still while they are in a scene or have a chat.
    pub fn pass_search_time<P: People>(&mut self, stage: &Stage<'_, P>, who: ReferenceKey) {
        let is_in_scene = stage.people.person(who).is_some_and(|person| person.scene.is_some());
        if let Some(near) = self.near_mut(who).filter(|near| !is_in_scene && near.chat.is_none()) {
            near.until_search -= stage.around.seconds;
        }
    }

    /// Lets somebody near wait for their turn to look for a partner, if it is time.
    pub fn want_partner<P: People>(&mut self, stage: &mut Stage<'_, P>, who: ReferenceKey) {
        let Some(person) = stage.people.person(who) else { return };
        let Some(near) = self.near(who) else { return };
        let is_free = person.running().is_some_and(|package| !package.is_interruption())
            && !person.leaves_out.contains(Behavior::CHATS)
            && !person.is_in_combat
            && person.scene.is_none();
        if !is_free || self.seekers.contains(&who) || near.until_search > 0.0 || near.chat.is_some() {
            return;
        }
        self.seekers.push(who);
        let seconds = search_time(stage.people.random(), stage.settings);
        if let Some(near) = self.near_mut(who) {
            near.until_search = seconds;
        }
    }

    /// Who waits for their turn to look for a partner. The last one is next.
    pub fn seekers(&self) -> &[ReferenceKey] {
        &self.seekers
    }

    /// Lets the one who waits since the shortest time look for a partner, once in each frame. `others` are all whom the
    /// game looks at most closely.
    pub fn let_one_search<P: People + Chats>(&mut self, stage: &mut Stage<'_, P>, others: &[ReferenceKey]) {
        let Some(who) = self.seekers.pop() else { return };
        if stage.people.person(who).is_none() {
            return;
        }
        for &other in others {
            if self.begin_chat(stage, who, other) {
                break;
            }
        }
    }

    /// Lets somebody ask for a chat with another one, if both have time and are near each other.
    fn begin_chat<P: People + Chats>(
        &mut self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        other: ReferenceKey,
    ) -> bool {
        let Some(person) = stage.people.person(other) else { return false };
        if person.scene.is_some()
            || self.near(other).is_some_and(|near| near.chat.is_some())
            || person.is_gone
            || who == other
            || other == stage.player()
            || !self.can_chat(stage, other, who, false)
            || !self.can_chat(stage, who, other, false)
            || !is_within_reach(stage, who, other)
        {
            return false;
        }
        let settings = *stage.settings;
        let Some(near) = self.near_mut(who) else { return false };
        if near.until_forgotten > 0.0 {
            // This counts looks at others and not time, as in the original.
            near.until_forgotten -= stage.around.seconds;
        } else {
            near.spoken_to.clear();
            near.until_forgotten = settings.same_partner_time;
        }
        if near.spoken_to.contains(&other) {
            return false;
        }
        let chat = stage.people.request(who, other);
        for (one, partner, has_begun) in [(who, other, true), (other, who, false)] {
            let Some(talk) = self.talks.get_mut(one) else { continue };
            talk.chats = true;
            if let Some(near) = &mut talk.near {
                near.chat = Some(chat);
                near.partner = Some(partner);
                near.has_begun = has_begun;
            }
        }
        true
    }

    /// Takes the answer of quests to a chat that was asked for, and looks for who it was among all whom the game looks at
    /// most closely. If there is no scene for the two, they are free again. They all wait a while for the next one.
    pub fn finish_request(
        &mut self,
        chat: Chat,
        has_scene: bool,
        everybody: &[ReferenceKey],
        dice: &mut Random,
        settings: &TalkSettings,
    ) {
        let takes_part = |talks: &Self, who| talks.near(who).is_some_and(|near| near.chat == Some(chat));
        let Some(&who) = everybody.iter().find(|&&who| takes_part(self, who)) else { return };
        let partner = self.near(who).and_then(|near| near.partner);
        if let Some(partner) = partner.filter(|&partner| self.talks.contains_key(partner)) {
            if takes_part(self, partner) {
                if has_scene {
                    let seconds = search_time(dice, settings);
                    self.set_chatting(partner, true);
                    if let Some(near) = self.near_mut(partner) {
                        near.until_search = seconds;
                    }
                } else {
                    let first = self.near(partner).and_then(|near| near.partner);
                    for one in [Some(partner), first].into_iter().flatten() {
                        self.set_chatting(one, false);
                        if let Some(near) = self.near_mut(one) {
                            near.has_begun = false;
                        }
                    }
                }
            }
            if let Some(near) = self.near_mut(partner) {
                near.chat = None;
            }
        }
        let seconds = search_time(dice, settings);
        if let Some(near) = self.near_mut(who) {
            near.chat = None;
            near.until_search = seconds;
        }
    }

    fn set_chatting(&mut self, who: ReferenceKey, chats: bool) {
        if let Some(talk) = self.talks.get_mut(who) {
            talk.chats = chats;
        }
    }
}

/// Whether two are near enough to each other for a chat: in the area of the first one, or within some distance if they
/// have none.
fn is_within_reach<P: People + Chats>(stage: &Stage<'_, P>, who: ReferenceKey, other: ReferenceKey) -> bool {
    stage.people.is_in_area_of(other, who).unwrap_or_else(|| {
        let is_indoors = stage.people.person(who).is_some_and(|person| person.is_indoors == Some(true));
        let settings = stage.settings;
        let distance = if is_indoors { settings.partner_distance_indoors } else { settings.partner_distance };
        stage.is_near(other, who, distance)
    })
}
