//! Containers, switches, radios, and things that talk.

use f4_forms::activator::Activator;
use f4_world::ReferenceKey;

use super::{Activation, Remark, Request, Surroundings, Task};

impl<S: Surroundings> Activation<'_, S> {
    pub(super) fn use_activator(&mut self, activator: &Activator, task: &Task) -> bool {
        let &Task { thing, by, actor, is_player, .. } = task;
        if is_player {
            self.say(Remark::Activator, thing);
        }
        if let Some(who) = actor
            && self.is_crime(thing)
            && self.surroundings.is_seen(who)
        {
            self.requests.push(Request::Trespass { who, thing });
        }
        if let Some(sound) = activator.use_sound {
            self.requests.push(Request::Sound { sound, at: thing });
        }
        if let Some(water) = activator.water {
            self.requests.push(Request::CastWater { water, thing, by });
        }
        self.requests.push(Request::Swing { thing, by });
        if activator.flags & Activator::IS_RADIO != 0 {
            let is_on = !self.surroundings.is_radio_on(thing);
            self.requests.push(Request::SetRadio { radio: thing, is_on });
        }
        true
    }

    pub(super) fn use_container(&mut self, task: &Task, link: u32) -> bool {
        let &Task { thing, actor: Some(who), is_player, item, count, .. } = task else { return false };
        let may_use = |this: &Self| this.surroundings.may_use(who, thing, false);
        let is_owner = !is_player && may_use(self);
        if is_player {
            self.say(Remark::DoorOrContainer, thing);
        }
        if let Some(lock) = self.locked(thing).filter(|_| !is_owner) {
            match lock.key.filter(|_| self.has_key(who, lock.key)) {
                Some(key) if is_player => {
                    self.open_with_key(thing, who, key, link);
                    return true;
                }
                // Others leave it locked.
                Some(_) => {}
                None if is_player => {
                    self.try_lock(thing, &lock);
                    return false;
                }
                None => self.unlock(thing),
            }
        }
        if is_player {
            let waits = !self.is_open(thing);
            self.requests.push(Request::OpenContainer { thing, waits });
            if waits {
                self.requests.push(Request::Swing { thing, by: task.by });
            }
            return true;
        }
        self.requests.push(Request::SetOpen { thing, is_open: true, at_once: false });
        self.uses.openers.insert(thing, thing);
        if let Some(item) = item {
            self.requests.push(Request::TakeOut { who, from: thing, item, count });
        }
        if !may_use(self) && !self.is_allowed(thing) {
            self.requests.push(Request::Steal { who, from: thing, item, count });
        }
        true
    }

    pub(super) fn use_talking(&mut self, task: &Task) -> bool {
        let thing = task.thing;
        if self.player.greeting_pause > 0.0 {
            return false;
        }
        self.requests.push(Request::Hush { thing });
        self.requests.push(Request::FaceTalker { thing });
        if !task.is_player {
            self.requests.push(Request::Address { thing });
            return false;
        }
        let player_begins = self.surroundings.can_address(thing);
        self.requests.push(if player_begins { Request::Address { thing } } else { Request::Talk { thing } });
        !player_begins
    }

    pub(super) fn say(&mut self, remark: Remark, about: ReferenceKey) {
        self.requests.push(Request::Say { remark, about });
    }

    /// Whether the owner of something does not mind that others use it.
    pub(super) fn is_allowed(&self, thing: ReferenceKey) -> bool {
        let owner = self.references.extra.ownerships.get(thing).and_then(|ownership| ownership.owner);
        owner.is_some_and(|owner| owner.is_no_crime)
    }
}
