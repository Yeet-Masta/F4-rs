//! What the crosshair says about a thing, and whether using it is a crime.

use f4_forms::{
    FormType,
    activator::{Activator, Flora, Furniture, TalkingActivator, Terminal},
    furnishing::{Container, Door},
    item::Book,
    landscape::Tree,
};
use f4_world::{ReferenceKey, lock::{Difficulty, Lock}};

use super::{
    Activation, Surroundings, Word, items,
    seats::{CAN_SIT, CAN_SLEEP, has_label},
    words::name_of_key,
};
use crate::furnishings::opening::Opening;

impl<S: Surroundings> Activation<'_, S> {
    /// What the crosshair says about a thing: its name, and on the next line what using it does. Nothing for what cannot
    /// be used. People and mines have their own rules.
    ///
    /// A script can give a thing a message whose title takes the place of the second line.
    pub fn text(&self, thing: ReferenceKey, by_script: Option<&str>) -> Option<String> {
        if let Some(text) = by_script {
            return Some(self.named(thing, text));
        }
        let forms = self.forms;
        let base = self.base(thing)?;
        let id = base.id;
        let kind = forms.type_of(id)?;
        match kind {
            Activator::TAG => Some(self.text_of_activator(&forms.activators.get(id)?.data, thing)),
            TalkingActivator::TAG => {
                Some(self.text_of_activator(&forms.talking_activators.get(id)?.data.activator, thing))
            }
            Flora::TAG => {
                let flora = &forms.flora.get(id)?.data;
                flora.product.filter(|_| !self.is_harvested(thing))?;
                // Only plants have a word of their own for being stolen from, and that wins over what their record says.
                if self.is_crime(thing) {
                    return Some(self.named(thing, self.word(Word::STEAL)));
                }
                Some(self.text_of_activator(&flora.activator, thing))
            }
            Tree::TAG => {
                forms.trees.get(id)?.data.product.filter(|_| !self.is_harvested(thing))?;
                Some(self.named(thing, self.word(if self.is_crime(thing) { Word::STEAL } else { Word::HARVEST })))
            }
            Container::TAG => Some(self.text_of_container(&forms.containers.get(id)?.data, thing)),
            Door::TAG => self.text_of_door(&forms.doors.get(id)?.data, thing),
            Furniture::TAG => Some(self.text_of_furniture(&forms.furniture.get(id)?.data, false, thing)),
            Terminal::TAG => Some(self.text_of_furniture(&forms.terminals.get(id)?.data.furniture, true, thing)),
            Book::TAG if forms.books.get(id).is_some_and(|book| !teaches_spell(&book.data)) => {
                Some(self.named(thing, self.word(Word::READ)))
            }
            Book::TAG => Some(self.named(thing, self.word(self.take_or_steal(thing)))),
            _ if items::CAN_BE_TAKEN.contains(&kind) => Some(self.text_of_item(thing)),
            _ => None,
        }
    }

    fn word(&self, word: Word) -> &str {
        word.text(self.forms)
    }

    /// The name of a thing, and a line below it.
    fn named(&self, thing: ReferenceKey, line: &str) -> String {
        format!("{}\n{line}", self.surroundings.name(thing))
    }

    fn take_or_steal(&self, thing: ReferenceKey) -> Word {
        if self.is_crime(thing) { Word::STEAL } else { Word::TAKE }
    }

    fn text_of_item(&self, thing: ReferenceKey) -> String {
        let count = self.references.extra.items.get(thing).map_or(1, f4_world::item::Item::count);
        let text = self.named(thing, self.word(self.take_or_steal(thing)));
        if count > 1 { format!("{text} ({count})") } else { text }
    }

    fn text_of_activator(&self, activator: &Activator, thing: ReferenceKey) -> String {
        let Some(body) = self.surroundings.body_of(thing) else {
            return self.named(thing, activator.use_text.as_deref().unwrap_or(self.word(Word::ACTIVATE)));
        };
        let text = self.named(thing, self.word(Word::SEARCH));
        let is_empty = self.surroundings.is_empty(body)
            && !(self.references.actor(body).is_some() && self.surroundings.has_dropped_something(body));
        if is_empty { format!("{text}\n{}", self.word(Word::EMPTY)) } else { text }
    }

    fn text_of_container(&self, container: &Container, thing: ReferenceKey) -> String {
        let lock = self.locked(thing);
        let is_crime = self.is_crime(thing);
        let is_for_companion = self.player.commanded.is_some()
            && !self.surroundings.can_be_taken_from_here(thing)
            && lock.is_none()
            && !is_crime;
        let word = if is_for_companion {
            Word::TAKE_ALL
        } else if is_crime {
            Word::STEAL_FROM
        } else if lock.is_some() {
            Word::UNLOCK
        } else {
            Word::SEARCH
        };
        let name = self.surroundings.name(thing);
        let shows_owner = container.flags & Container::SHOWS_OWNER != 0;
        let owner = self.surroundings.owner_name(thing).filter(|_| shows_owner);
        let title = owner.map_or(name.clone(), |owner| {
            self.word(Word::OWNED_CONTAINER).replacen("[$OWNER]", &owner, 1).replacen("[$CONTAINER]", &name, 1)
        });
        let text = format!("{title}\n{}", self.word(word));
        if self.surroundings.is_empty(thing) {
            format!("{text}\n{}", self.word(Word::EMPTY))
        } else if let Some(lock) = lock {
            format!("{text}\n[{}]", self.text_of_lock(&lock, thing))
        } else {
            text
        }
    }

    /// The name of the key, if the player has it, or else how hard the lock is.
    fn text_of_lock(&self, lock: &Lock, thing: ReferenceKey) -> &str {
        match lock.key.filter(|_| self.has_key(self.player.key, lock.key)) {
            Some(key) => name_of_key(key, self.forms),
            None => self.word(Word::for_lock(self.difficulty(lock, Some(thing)))),
        }
    }

    fn text_of_door(&self, door: &Door, thing: ReferenceKey) -> Option<String> {
        /// The flag of a door that says nothing although it leads somewhere.
        const IS_SILENT: u8 = 1 << 6;

        if self.references.get(thing)?.flags & super::IS_INACCESSIBLE != 0 {
            return None;
        }
        let leads_somewhere = self.references.extra.doors.contains_key(thing);
        if leads_somewhere && door.flags & IS_SILENT != 0 {
            // The original leaves the text empty and still shows it.
            return Some(String::new());
        }
        let name =
            if leads_somewhere { self.surroundings.place_behind(thing) } else { self.surroundings.name(thing) };
        let locked = self.locked(thing).filter(|_| {
            !self.surroundings.can_pass_lock(self.player.key, thing, true, true)
        });
        if let Some(lock) = locked {
            let difficulty = self.difficulty(&lock, Some(thing));
            if difficulty.is_closed_for_good() {
                return Some(format!("{name}\n[{}]", self.word(Word::for_lock(difficulty))));
            }
            return Some(format!("{name}\n{}\n[{}]", self.word(Word::UNLOCK), self.text_of_lock(&lock, thing)));
        }
        let or_else = |own: &Option<String>, word| {
            own.clone().filter(|text| !text.is_empty()).unwrap_or_else(|| self.word(word).to_owned())
        };
        let is_open = !leads_somewhere && matches!(self.opening(thing), Some(Opening::Open | Opening::Opening));
        let word = if is_open { or_else(&door.close_text, Word::CLOSE) } else { or_else(&door.open_text, Word::OPEN) };
        Some(format!("{name}\n{word}"))
    }

    fn text_of_furniture(&self, furniture: &Furniture, is_terminal: bool, thing: ReferenceKey) -> String {
        if let Some(text) = furniture.activator.use_text.as_deref().filter(|text| !text.is_empty()) {
            return self.named(thing, text);
        }
        if let Some(lock) = self.locked(thing) {
            let difficulty = self.difficulty(&lock, Some(thing));
            // Barred and chained ones cannot be opened either, but that is not looked for.
            if difficulty == Difficulty::Inaccessible {
                return self.named(thing, &format!("[{}]", self.word(Word::INACCESSIBLE)));
            }
            let lock = self.text_of_lock(&lock, thing);
            return self.named(thing, &format!("{}\n[{lock}]", self.word(Word::UNLOCK)));
        }
        if !is_terminal && !self.is_workbench(furniture, thing) {
            if furniture.flags & CAN_SLEEP != 0 {
                let is_owned = self.has_owner(thing)
                    && !self.surroundings.may_use(self.player.key, thing, false)
                    && self.is_crime(thing);
                let sleep = self.word(Word::SLEEP);
                return if is_owned {
                    self.named(thing, &format!("{sleep} ({})", self.word(Word::OWNED)))
                } else {
                    self.named(thing, sleep)
                };
            }
            if furniture.flags & CAN_SIT != 0 && !has_label(furniture, self.labels.is_no_seat) {
                return self.named(thing, self.word(Word::SIT));
            }
        }
        self.named(thing, self.word(Word::USE))
    }

    /// Whether a thing itself says that it belongs to somebody. What its place says does not count.
    pub(super) fn has_owner(&self, thing: ReferenceKey) -> bool {
        self.references.extra.ownerships.get(thing).is_some_and(|ownership| ownership.owner.is_some())
    }

    /// Whether the player commits a crime by using a thing.
    ///
    /// Locked doors, rooms behind doors, beds, and everything else that belongs to others. What one does to people is
    /// decided elsewhere.
    pub fn is_crime(&self, thing: ReferenceKey) -> bool {
        if self.is_allowed(thing) || self.references.actor(thing).is_some() {
            return false;
        }
        let player = self.player.key;
        let may_use = |who| self.surroundings.may_use(who, thing, false);
        let is_for_others = || !may_use(player) && !self.player.commanded.is_some_and(may_use);
        match self.base(thing).and_then(|base| self.forms.type_of(base.id)) {
            Some(Door::TAG) => self.is_crime_to_open(thing, !is_for_others()),
            Some(Furniture::TAG) => {
                let is_bed = self.base(thing).and_then(|base| self.furniture(base.id));
                is_bed.is_some_and(|bed| bed.flags & CAN_SLEEP != 0) && !may_use(player)
            }
            Some(Terminal::TAG) => self.has_owner(thing) && !may_use(player),
            _ => is_for_others(),
        }
    }

    fn is_crime_to_open(&self, door: ReferenceKey, may_use: bool) -> bool {
        let player = self.player.key;
        let key = self.references.lock(door).and_then(|lock| lock.key);
        let behind = || {
            self.references.extra.doors.get(door)?;
            self.surroundings.cell_behind(door).filter(|cell| cell.has_owner && cell.is_interior && !cell.is_public)
        };
        if may_use {
            return behind().is_some_and(|cell| !cell.is_for_player) && !self.has_key(player, key);
        }
        if self.surroundings.can_pass_lock(player, door, false, false) {
            return false;
        }
        if self.locked(door).is_some() { !self.has_key(player, key) } else { behind().is_some() }
    }
}

fn teaches_spell(book: &Book) -> bool {
    book.flags & Book::TEACHES_SPELL != 0 && book.teaches != f4_forms::item::Teaches::Spell(None)
}
