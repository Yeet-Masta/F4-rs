//! Sequences that are changed while they have places without a change. The game's own tools did that, and plugins may.

use f4_core::name::Name;

use super::{Controller, Sequence, SequenceItem};
use crate::nif::Link;

impl Sequence {
    /// Puts a change into the first place that has none, and gives its number. If all have one, [`Self::grow_by`] says how
    /// many more there are now. Nothing if that is 0.
    pub fn add(&mut self, item: SequenceItem) -> Option<usize> {
        let free = self.items.iter().position(SequenceItem::is_empty);
        let index = match free {
            Some(free) => free,
            None if self.grow_by == 0 => return None,
            None => {
                let size = self.items.len() + self.grow_by as usize;
                self.items.resize(size, SequenceItem::empty());
                size - self.grow_by as usize
            }
        };
        self.items[index] = item;
        Some(index)
    }

    /// Takes a change out, and gives it. Its place stays, so the others keep their numbers.
    pub fn take(&mut self, index: usize) -> Option<SequenceItem> {
        let item = std::mem::replace(self.items.get_mut(index)?, SequenceItem::empty());
        (!item.is_empty()).then_some(item)
    }
}

impl Controller {
    /// Gives it the end and the speed of a sequence, and lets it run forwards.
    pub fn set_pace(&mut self, cycle: u32, frequency: f32) {
        const CYCLE: u16 = 0b110;
        const BACKWARDS: u16 = 1 << 4;
        self.flags = self.flags & !(CYCLE | BACKWARDS) | (cycle as u16) << 1;
        self.frequency = frequency;
    }
}

impl SequenceItem {
    /// A place without a change.
    pub fn empty() -> Self {
        let none = Name::new("");
        Self {
            interpolator: Link(None),
            controller: Link(None),
            priority: u8::MAX,
            object: none,
            property: none,
            controller_kind: none,
            controller_id: none,
            interpolator_id: none,
        }
    }

    /// Whether it changes nothing.
    pub fn is_empty(&self) -> bool {
        self.interpolator.0.is_none()
    }

    /// What it changes in the form that old files have: the object, or the object and its property. Empty if nothing.
    pub fn path(&self) -> String {
        match self {
            _ if self.is_empty() => String::new(),
            _ if self.property.is_empty() => self.object.to_string(),
            _ => format!("{}\nPROP\n{}", self.object, self.property),
        }
    }

    /// Lets it change what a [path](Self::path) says.
    pub fn set_path(&mut self, path: &str) {
        let mut parts = path.splitn(3, '\n');
        self.object = Name::new(parts.next().unwrap_or_default());
        let property = if parts.next() == Some("PROP") { parts.next() } else { None };
        self.property = Name::new(property.unwrap_or_default());
    }

    /// Whether it moves the belt of a tank or the like.
    pub fn is_tread(&self) -> bool {
        self.controller_kind.eq_ignore_ascii_case("BSTreadTransfController")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(object: &str) -> SequenceItem {
        SequenceItem { interpolator: Link(Some(7)), object: Name::new(object), ..SequenceItem::empty() }
    }

    fn sequence(grow_by: u32) -> Sequence {
        let none = Name::new("");
        Sequence {
            name: none,
            grow_by,
            items: vec![item("First")],
            weight: 1.0,
            text_keys: Link(None),
            cycle: 0,
            frequency: 1.0,
            start: 0.0,
            end: 1.0,
            manager: Link(None),
            root: none,
            notes: Vec::new(),
        }
    }

    #[test]
    fn places_are_used_again() {
        let mut sequence = sequence(2);
        assert_eq!([sequence.add(item("Second")), sequence.add(item("Third"))], [Some(1), Some(2)]);
        assert_eq!(sequence.take(0).map(|item| item.path()), Some("First".to_owned()));
        assert!(sequence.take(0).is_none() && sequence.take(9).is_none());
        assert_eq!(sequence.items[0].path(), "");
        assert_eq!(sequence.add(item("Fourth")), Some(0));
        assert_eq!(sequence.add(item("Fifth")), Some(3));
        assert_eq!(sequence.items.len(), 5);
    }

    #[test]
    fn without_room_nothing_is_added() {
        let mut sequence = sequence(0);
        assert_eq!(sequence.add(item("Second")), None);
        assert_eq!(sequence.items.len(), 1);
    }

    #[test]
    fn paths_say_what_changes() {
        let mut item = item("");
        item.set_path("Lamp\nPROP\nNiAlphaProperty");
        assert_eq!((&*item.object, &*item.property), ("Lamp", "NiAlphaProperty"));
        assert_eq!(item.path(), "Lamp\nPROP\nNiAlphaProperty");
        item.set_path("Lamp\nOTHER\nThing");
        assert_eq!((&*item.object, &*item.property, item.path()), ("Lamp", "", "Lamp".to_owned()));
    }
}
