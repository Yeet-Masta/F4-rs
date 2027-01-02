//! Using an object where nobody sees it.

use f4_forms::{Any, Link};

use super::{Activation, Deed, Habits, Handler, available, ends_in_armor, is_actor, is_furniture};
use crate::packages::tree::Outcome;

/// What comes after somebody did something with an object.
enum Next {
    /// They go on with this one.
    Stay,
    /// They need another one.
    Another,
    /// They are done.
    Done,
}

impl<W: Clone + PartialEq> Activation<W> {
    /// Goes on for a frame for somebody who is far away from the player.
    pub(super) fn go_on_far(
        &mut self,
        object: Link<Any>,
        habits: &Habits,
        person: &mut impl Handler<Way = W>,
    ) -> Outcome {
        if self.remaining <= 0 {
            return Outcome::Succeeded;
        }
        let Some((target, presence, thing)) = self.target(person) else { return Outcome::Failed };
        if ends_in_armor(Some((target, thing)), person) {
            person.act(Deed::LeaveArmor);
            self.remaining = 0;
            return Outcome::Continues;
        }
        let is_there = self.area.is_some_and(|area| area.contains(person.me(), person));
        let next = if is_there {
            let count = available(target, &presence, object, person).min(self.remaining);
            if is_actor(&presence) {
                self.use_actor_far(object, count, person)
            } else {
                if is_furniture(&presence) {
                    // The original has a way for those who are near here too, but they never get here.
                    if !person.wears_power_armor() && !thing.is_disabled && thing.is_power_armor {
                        person.act(Deed::EnterArmor(target));
                    }
                } else {
                    person.activate(target, Some(object), count);
                }
                self.remaining -= count;
                person.act(Deed::FinishAction);
                self.next()
            }
        } else if person.has_arrived() {
            let has_way = person.go_far(target);
            self.way = person.way();
            if has_way { Next::Stay } else { Next::Another }
        } else {
            Next::Stay
        };
        match next {
            Next::Done => Outcome::Succeeded,
            Next::Stay => Outcome::Continues,
            Next::Another if self.goal.has_next(person) => {
                self.choose_next_far(habits, person);
                Outcome::Continues
            }
            Next::Another => Outcome::Failed,
        }
    }

    /// Takes something from somebody, or wakes the player.
    fn use_actor_far(&mut self, object: Link<Any>, count: i32, person: &mut impl Handler<Way = W>) -> Next {
        let Some((target, presence, thing)) = self.target(person) else { return Next::Stay };
        let is_player = target == person.player();
        if target == person.me() && self.goal.is_own(person) {
            self.remaining = (self.remaining - count).max(0);
            person.act(Deed::FinishAction);
            return self.next();
        }
        if is_player && person.can_wake_player() {
            person.act(Deed::WakePlayer);
        } else if presence.base != Some(object) {
            if thing.is_dead {
                person.activate(target, Some(object), count);
                self.remaining -= count;
            }
        } else if !is_player {
            return Next::Another;
        }
        Next::Stay
    }

    fn next(&self) -> Next {
        if self.remaining > 0 { Next::Another } else { Next::Done }
    }

    /// Goes on with the next object. Others do not see that their mind turns to it.
    fn choose_next_far(&mut self, habits: &Habits, person: &mut impl Handler<Way = W>) {
        self.goal.go_on(person);
        self.object = self.goal.object(person);
        self.choose_area(habits, person);
    }
}
