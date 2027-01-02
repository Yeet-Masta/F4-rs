//! Chairs, beds, workbenches, power armor and terminals.

use f4_forms::{
    Link,
    activator::{Furniture, Terminal},
    keyword::Keyword,
};
use f4_world::{ReferenceKey, lock::Difficulty};

use super::{Activation, Notice, Remark, Request, Surroundings, Task};

/// The flag of furniture on which one can sit.
pub(super) const CAN_SIT: u32 = 1 << 30;
/// The flag of furniture on which one can sleep.
pub(super) const CAN_SLEEP: u32 = 1 << 31;

/// Kinds of workbenches that change what one has.
const POWER_ARMOR_BENCH: u8 = 8;
const ARMOR_BENCH: u8 = 7;
const WEAPON_BENCH: u8 = 2;

impl<S: Surroundings> Activation<'_, S> {
    /// Lets somebody begin to use furniture, or stop if they do already.
    ///
    /// A terminal `is_terminal` besides being furniture.
    pub(super) fn use_furniture(&mut self, furniture: &Furniture, is_terminal: bool, task: &Task) -> bool {
        let &Task { thing, actor: Some(who), is_player, .. } = task else { return false };
        let user = self.surroundings.user(who);
        let begins = is_player && !user.is_seated;
        if begins && !self.is_free_for_player(furniture, task, user.is_in_combat) {
            return false;
        }
        if is_player {
            self.say(Remark::Furniture, thing);
        }
        if begins {
            return self.begin(furniture, is_terminal, thing, user.is_in_combat);
        }
        if user.is_interacting {
            if is_player {
                self.requests.push(Request::StopWaiting);
            }
            self.requests.push(Request::GetUp { who });
            if is_player {
                let furniture_of_player = user.furniture.unwrap_or(thing);
                let is_workbench = self.is_workbench(furniture, furniture_of_player);
                self.requests.push(Request::ShowAtFurniture { furniture: furniture_of_player, is_workbench });
            }
        }
        true
    }

    /// Whether the player can use furniture now. If not, they read why.
    fn is_free_for_player(&mut self, furniture: &Furniture, task: &Task, is_in_combat: bool) -> bool {
        let thing = task.thing;
        if !self.is_workbench(furniture, thing) {
            let is_taken = || task.actor.is_some_and(|who| self.surroundings.is_used_by_others(thing, who));
            return !(has_label(furniture, self.labels.power_armor) && is_taken());
        }
        if is_in_combat && !self.is_allowed_in_combat(thing) {
            self.show(Notice::NotInCombat);
            return false;
        }
        if self.surroundings.has_something_to_modify(thing) || !self.surroundings.is_furniture(thing) {
            return true;
        }
        // The kind is that of what stands there, which can be something else if an animation uses furniture for it.
        let bench = self.base(thing).and_then(|base| self.furniture(base.id)).map(|furniture| furniture.workbench);
        match bench {
            Some(POWER_ARMOR_BENCH) => self.show(Notice::NoPowerArmorToModify),
            Some(ARMOR_BENCH) => self.show(Notice::NoArmorToModify),
            Some(WEAPON_BENCH) => self.show(Notice::NoWeaponsToModify),
            _ => {}
        }
        false
    }

    /// Lets the player begin to use furniture.
    fn begin(&mut self, furniture: &Furniture, is_terminal: bool, thing: ReferenceKey, is_in_combat: bool) -> bool {
        if furniture.flags & CAN_SLEEP != 0 {
            if self.player.is_sentenced && !self.player.is_escaping {
                self.requests.push(Request::AskToServeTime);
            } else if self.player.can_pass_time {
                self.requests.push(Request::Sleep { bed: thing });
            }
        } else if has_label(furniture, self.labels.not_for_player) {
            self.requests.push(Request::Animate { thing });
        } else if is_in_combat
            && !has_label(furniture, self.labels.power_armor)
            && !self.is_allowed_in_combat(thing)
            && !is_terminal
        {
            self.show(Notice::NotInCombat);
            return false;
        } else {
            let is_workbench = self.is_workbench(furniture, thing);
            self.requests.push(Request::SitDown { furniture: thing, is_workbench });
        }
        true
    }

    fn is_allowed_in_combat(&self, thing: ReferenceKey) -> bool {
        self.labels.allowed_in_combat.is_some_and(|label| self.surroundings.has_keyword(thing, label))
    }

    /// Whether a thing is used like a workbench. Either label is not enough: it takes that of the thing and that of its
    /// kind to make other furniture of it.
    pub(super) fn is_workbench(&self, furniture: &Furniture, thing: ReferenceKey) -> bool {
        let label = self.labels.is_no_workbench;
        let is_other = || {
            label.is_some_and(|label| self.surroundings.has_keyword(thing, label)) && has_label(furniture, label)
        };
        furniture.workbench != 0 && !is_other()
    }

    pub(super) fn use_terminal(&mut self, terminal: &Terminal, task: &Task) -> bool {
        let &Task { thing, by, actor, is_player, .. } = task;
        // For a switch, it counts as used, although nothing happens.
        let Some(who) = actor else { return by.is_some() };
        let user = self.surroundings.user(who);
        if user.is_interacting {
            if is_player {
                self.requests.push(Request::StopWaiting);
                if let Some(furniture) = user.furniture {
                    self.requests.push(Request::ShowAtFurniture { furniture, is_workbench: false });
                }
            }
            self.requests.push(Request::GetUp { who });
            return true;
        }
        if self.is_in_use(thing) {
            if is_player {
                self.show(Notice::IsInUse);
            }
            return false;
        }
        if is_player {
            self.say(Remark::Terminal, thing);
        }
        let may_use = self.surroundings.may_use(who, thing, false);
        let is_let_in = if is_player || !may_use { self.pass_terminal_lock(task) } else { true };
        if is_player && self.has_owner(thing) && !may_use && self.surroundings.is_seen(who) {
            self.requests.push(Request::Trespass { who, thing });
        }
        if is_let_in {
            self.use_furniture(&terminal.furniture, true, task);
        }
        is_let_in
    }

    /// Whether the seat in front of a terminal is taken.
    fn is_in_use(&self, terminal: ReferenceKey) -> bool {
        let seat = self.references.linked(terminal, None).and_then(|seat| self.references.key(seat.id));
        seat.is_some_and(|seat| self.surroundings.is_furniture(seat) && !self.surroundings.has_free_place(seat))
    }

    /// Opens the lock of a terminal with its key, and says whether somebody can use it. If the player cannot, they read
    /// why. One that is still locked has to be hacked then.
    fn pass_terminal_lock(&mut self, task: &Task) -> bool {
        let &Task { thing, actor: Some(who), is_player, .. } = task else { return false };
        let Some(lock) = self.locked(thing) else { return true };
        let level = self.surroundings.level(Some(thing));
        let difficulty = self.terminals.difficulty(&lock, level, &self.lock_levels);
        let is_locked_out = is_player && self.surroundings.is_locked_out(thing);
        let notice = if difficulty != Difficulty::Inaccessible && self.has_key(who, lock.key) {
            self.unlock(thing);
            return true;
        } else if !is_player {
            return true;
        } else if difficulty == Difficulty::Inaccessible {
            return false;
        } else if is_locked_out {
            Notice::IsLockedOut
        } else if difficulty == Difficulty::NeedsKey {
            lock.key.map_or(Notice::NeedsPassword, Notice::TerminalNeedsThisKey)
        } else if !self.surroundings.can_hack(difficulty) {
            Notice::TerminalIsTooHard
        } else {
            return true;
        };
        self.show(notice);
        false
    }
}

/// Whether furniture of a kind has a label.
pub(super) fn has_label(furniture: &Furniture, label: Option<Link<Keyword>>) -> bool {
    label.is_some_and(|label| furniture.activator.keywords.0.contains(&label))
}
