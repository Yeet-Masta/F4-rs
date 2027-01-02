//! Talks between two people that begin on their own.

use f4_core::random::Random;
use f4_world::ReferenceKey;

use super::{Company, Direction, People, Performance};

/// Talks between two people that begin on their own, of which there is only one at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SmallTalk {
    /// Whether one goes on.
    pub is_running: bool,
    /// Seconds until the next one can begin.
    pub until_next: f32,
}

impl SmallTalk {
    /// Notes that one begins, unless it has to wait, and tells whether it does begin.
    fn begin(&mut self, dice: &mut Random) -> bool {
        const PAUSE: [f32; 2] = [5.0, 10.0];

        if self.is_running || self.until_next > 0.0 {
            return false;
        }
        let [min, max] = PAUSE;
        *self = Self { is_running: true, until_next: dice.between_any_order(min, max) };
        true
    }
}

impl<W: People> Company<'_, W> {
    /// Lets a small talk begin if it is its time. Other scenes do not wait.
    pub(super) fn is_time_for(&mut self, scene: &Performance, dice: &mut Random) -> bool {
        !scene.plan().is_small_talk || self.small_talk.begin(dice)
    }

    /// Lets the two people of a small talk turn to each other, or gives it up if they cannot talk.
    pub(super) fn prepare_small_talk(&mut self, scene: &mut Performance) {
        /// Seconds until people are asked again who were in another scene.
        const TRY_AGAIN: f32 = 1.0;

        if !self.small_talk.is_running {
            self.small_talk.until_next -= self.seconds;
        }
        let Some([first, second]) = self.both(scene) else { return scene.request_end() };
        let [one, other] = [first, second].map(|who| self.people.person(who));
        if !one.has_process || !other.has_process || one.is_in_talk || !one.has_model {
            return scene.request_end();
        }
        if self.small_talk.until_next > 0.0 {
            return;
        }
        if one.scene.is_some() || other.scene.is_some() {
            self.small_talk.until_next = TRY_AGAIN;
            return;
        }
        if !self.people.can_chat(first, second) {
            return scene.request_end();
        }
        let (goes, waits) = if one.began_talk { (first, second) } else { (second, first) };
        self.people.direct(goes, Direction::GoTalkTo(waits));
        scene.linger(self.settings.walk_away);
        for who in [first, second] {
            self.people.direct(who, Direction::KeepPackage(true));
        }
    }

    /// The first two actors of a scene. Those behind something that is no actor are not looked at.
    fn both(&self, scene: &Performance) -> Option<[ReferenceKey; 2]> {
        let members = self.numbers(scene).into_iter().filter_map(|number| self.member(scene.plan(), number));
        let mut actors = members.take_while(|&who| self.people.person(who).is_actor);
        Some([actors.next()?, actors.next()?])
    }
}
