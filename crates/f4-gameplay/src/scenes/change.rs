//! What happens to scenes from outside: a line begins another one, or is over.

use f4_core::random::Random;
use f4_forms::{
    Link,
    answer::Answer,
    scene::{ActionKind, Scene},
};
use f4_world::ReferenceKey;

use super::{Cast, Company, Event, MenuCue, People, Performance, Plan};

impl<W: People> Company<'_, W> {
    /// Begins the scene that an answer has, for somebody who says it. They leave the scene that they are in, if that
    /// lets them. What scripts are told of that one is given back.
    pub fn begin_scene(&mut self, answer: Link<Answer>, who: ReferenceKey) -> Option<(Link<Scene>, Event)> {
        let said = &self.forms.get(answer)?.data;
        let scene = said.scene?;
        let phase = usize::try_from(said.scene_phase).ok()?;
        let mut new = match self.scenes.remove(&scene) {
            Some(new) => new,
            None => Performance::new(Plan::new(self.forms, scene)?),
        };
        let person = self.people.person(who);
        let old = person.scene.filter(|&old| old != scene);
        let event = old.and_then(|old| Some((old, self.leave_scene(old, new.plan(), answer, who)?)));

        if let Some((quest, number)) = new.plan().quest.zip(said.forced_alias) {
            self.people.set_member(quest, number, who);
        }
        for place in 0..new.plan().actions.len() {
            self.forget(&mut new, place);
        }
        new.forget();
        new.go_to(phase);
        let number = self.number_of(new.plan(), who);
        let listener = if person.is_actor { person.talks_to } else { self.people.player() };
        new.note_first_talk(number, listener);
        self.scenes.insert(scene, new);
        event
    }

    /// Lets somebody leave a scene for another one.
    fn leave_scene(&mut self, old: Link<Scene>, new: &Plan, answer: Link<Answer>, who: ReferenceKey) -> Option<Event> {
        let topic = self.forms.get(answer)?.data.topic.and_then(|topic| self.forms.get(topic));
        let belongs_to_scene = topic.is_some_and(|topic| topic.data.occasion.0 == *b"SCEN");
        let other = self.scenes.get(&old)?;
        let (is_with_player, holds_player) = (other.plan().is_with_player, other.plan().holds_player);
        if !belongs_to_scene && (holds_player || !is_with_player) && self.can_miss(other.plan(), who) {
            return None;
        }
        if new.is_with_player && is_with_player {
            self.people.tell_menu(MenuCue::StayOpen(true));
        }
        if new.is_with_player && !is_with_player {
            self.disturb_other(old, who);
            self.people.set_scene(who, None);
        } else {
            self.scenes.entry(old).and_modify(Performance::request_end);
        }
        let other = self.scenes.get_mut(&old)?;
        if other.is_about_to_end() { other.end_phase_early() } else { None }
    }

    /// Lets an action end, as somebody is done with what they say in it.
    pub fn finish_speech(&mut self, scene: &mut Performance, who: ReferenceKey, dice: &mut Random) {
        const KINDS: [fn(&ActionKind) -> bool; 4] = [
            |kind| matches!(kind, ActionKind::Speech(_)),
            |kind| matches!(kind, ActionKind::Replies(_)),
            |kind| matches!(kind, ActionKind::Radio(_)),
            |kind| matches!(kind, ActionKind::PlayerChoice { .. }),
        ];
        for is_right in KINDS {
            let places = 0..scene.plan().actions.len();
            let place = places.into_iter().find(|&place| {
                is_right(&scene.plan().actions[place].kind)
                    && scene.is_action_active(place)
                    && self.actor(scene, place) == Some(who)
            });
            if let Some(place) = place.filter(|&place| self.is_done_with(scene, place, who)) {
                scene.end_talk(self, place, dice);
            }
        }
    }

    /// Whether what somebody said last belongs to an action.
    fn is_done_with(&self, scene: &Performance, place: usize, who: ReferenceKey) -> bool {
        let person = self.people.person(who);
        let topic = match &scene.plan().actions[place].kind {
            ActionKind::Speech(speech) if !scene.repeats(place) => {
                if person.topic.is_some() && person.is_actor && person.has_process && person.is_cut_short {
                    return true;
                }
                speech.line.topic
            }
            ActionKind::PlayerChoice { .. } | ActionKind::Replies(_) => scene.deed_at(place).said,
            ActionKind::Radio(_) => return true,
            ActionKind::Speech(_) | ActionKind::Packages(_) | ActionKind::Timer(_) | ActionKind::StartScenes { .. } => {
                None
            }
        };
        topic.is_some() && person.topic == topic && (person.is_actor || person.is_given)
    }
}
