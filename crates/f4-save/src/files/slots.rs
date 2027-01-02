//! Which number the next save of a character has, and which older one it replaces.

use std::{collections::BTreeMap, num::NonZero};

use super::{CharacterId, Kind, NewName, SaveFile, Scene, name};

/// What the saves of a character say about the next one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slots {
    autosave_count: NonZero<u32>,
    next: u32,
    next_autosave: u32,
    autosaves: BTreeMap<u32, String>,
    quicksave: Option<String>,
    exitsave: Option<String>,
}

impl Slots {
    /// Looks through the saves of one character, the newest first. `number` reads the number in the header of one.
    pub fn new(
        saves: &[SaveFile],
        autosave_count: NonZero<u32>,
        mut number: impl FnMut(&SaveFile) -> Option<u32>,
    ) -> Self {
        let names_of = |kind| saves.iter().map(|save| &save.name).filter(move |name| Kind::of(name) == Some(kind));
        let mut autosaves = BTreeMap::new();
        for name in names_of(Kind::Autosave) {
            if autosaves.len() >= autosave_count.get() as usize {
                break;
            }
            // The newest stays if two have the same number.
            autosaves.entry(name::number(name)).or_insert_with(|| name.clone());
        }
        let last_autosave = names_of(Kind::Autosave).map(|name| name::number(name)).find(|&number| number != 0);

        // Names that the player made up count too, so the number comes from the header.
        let is_numbered = |save: &&SaveFile| matches!(Kind::of(&save.name), None | Some(Kind::Manual));
        let last = saves.iter().filter(is_numbered).filter_map(&mut number).find(|&number| number != 0);

        Self {
            autosave_count,
            next: last.unwrap_or(0).saturating_add(1),
            next_autosave: last_autosave.unwrap_or(0) % autosave_count + 1,
            autosaves,
            quicksave: names_of(Kind::Quicksave).next().cloned(),
            exitsave: names_of(Kind::Exitsave).next().cloned(),
        }
    }

    /// The number for the header of the next save, of whatever kind it is.
    pub fn next_number(&self) -> u32 {
        self.next
    }

    /// The name for the next save of a kind.
    pub fn next_name(&self, kind: Kind, character: CharacterId, scene: &Scene<'_>) -> String {
        let number = match kind {
            Kind::Manual => self.next,
            Kind::Autosave => self.next_autosave,
            Kind::Quicksave | Kind::Exitsave => 0,
        };
        let &Scene { player, place, level, play_time, moment, .. } = scene;
        NewName { kind, number, character, player, place, play_time, moment, level }.file_name()
    }

    /// The save that the next one of a kind replaces.
    pub fn replaced(&self, kind: Kind) -> Option<&str> {
        match kind {
            Kind::Manual => None,
            Kind::Autosave => self.autosaves.get(&self.next_autosave),
            Kind::Quicksave => self.quicksave.as_ref(),
            Kind::Exitsave => self.exitsave.as_ref(),
        }
        .map(String::as_str)
    }

    /// A save was written. It has no kind if the player made up its name.
    pub fn saved(&mut self, kind: Option<Kind>, name: &str) {
        match kind {
            None | Some(Kind::Manual) => self.next = self.next.saturating_add(1),
            Some(Kind::Autosave) => {
                self.autosaves.insert(self.next_autosave, name.to_owned());
                self.next_autosave = self.next_autosave % self.autosave_count + 1;
            }
            Some(Kind::Quicksave) => self.quicksave = Some(name.to_owned()),
            Some(Kind::Exitsave) => self.exitsave = Some(name.to_owned()),
        }
    }
}
