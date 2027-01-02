//! The files of saves: what they are called, which there are, and what becomes of old ones.
//!
//! All characters share one [folder](Folder). Whose save a file is stands in [its name](name), and nothing else ties
//! saves together. [`Saves`] is what the running game has: it knows who is played, and so how the next save is called
//! and which one it replaces.

pub mod character;
pub mod folder;
pub mod history;
pub mod name;
pub mod slots;
pub mod time;

use std::{io, num::NonZero};

pub use self::{
    character::{Character, CharacterId, NameWords},
    folder::{Folder, Problem, SaveFile, Summary},
    name::{Kind, NewName},
    slots::Slots,
    time::{Moment, PlayTime, PlayTimeWords},
};

/// The settings about files of saves, in the section `SaveGame` of `Fallout4.ini`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// `iAutoSaveCount`: how many autosaves a character has. The next one replaces the oldest.
    pub autosaves: NonZero<u32>,
    /// `iSaveGameBackupCount`: how many older versions of a file stay, if a save takes its place.
    pub backups: u32,
}

impl Default for Settings {
    fn default() -> Self {
        const AUTOSAVES: NonZero<u32> = NonZero::new(3).unwrap();
        Self { autosaves: AUTOSAVES, backups: 1 }
    }
}

/// What a new save is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target<'a> {
    /// The next save of this kind.
    Next(Kind),
    /// In place of an older one, which the player chose. Only a name that the player made up stays as it is.
    Over(&'a str),
    /// With a name that the player made up, in the console.
    Named(&'a str),
}

/// What the name of a save says about the moment when it was made.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a> {
    /// The name of the character, in the bytes that the game has for it.
    pub player: &'a [u8],
    /// What the editor calls the world, or indoors the cell.
    pub place: &'a [u8],
    /// The level of the character.
    pub level: u16,
    /// How long this character was played.
    pub play_time: PlayTime,
    /// Whether the difficulty is survival.
    pub is_survival: bool,
    /// Whether the game runs with mods, or ever did with this character.
    pub is_modded: bool,
    /// Now.
    pub moment: Moment,
}

/// The saves, as the running game uses them.
#[derive(Clone, Debug)]
pub struct Saves {
    folder: Folder,
    settings: Settings,
    character: CharacterId,
    /// What the files say about the next save of this character. Nothing if that has to be looked up again.
    slots: Option<Slots>,
    last: Option<String>,
}

impl Saves {
    /// The saves in a folder, for a new character.
    pub fn new(folder: Folder, settings: Settings, character: CharacterId) -> Self {
        Self { folder, settings, character, slots: None, last: None }
    }

    /// The folder with all saves.
    pub fn folder(&self) -> &Folder {
        &self.folder
    }

    /// Who is played.
    pub fn character(&self) -> CharacterId {
        self.character
    }

    /// The save that was written or loaded last, which is loaded again after the player has died.
    pub fn last(&self) -> Option<&str> {
        self.last.as_deref()
    }

    /// Another character is played from now on. A new game and a new name ask for one,
    /// see [`Character::stays_with`].
    pub fn play(&mut self, character: CharacterId) {
        if self.character != character {
            self.character = character;
            self.slots = None;
        }
    }

    /// The newest quicksave of who is played.
    ///
    /// # Errors
    ///
    /// If the folder cannot be read.
    pub fn quicksave(&self) -> io::Result<Option<SaveFile>> {
        let saves = self.folder.saves_of(self.character)?;
        Ok(saves.into_iter().find(|save| Kind::of(&save.name) == Some(Kind::Quicksave)))
    }

    /// Writes a save, and then deletes the one that it replaces. Gives its name.
    ///
    /// `contents` makes the whole file. It gets the number that belongs into [its header].
    ///
    /// [its header]: f4_formats::save::Header::number
    ///
    /// # Errors
    ///
    /// If the folder cannot be read, or the file not be written. Then no older save is gone.
    pub fn save(
        &mut self,
        target: Target<'_>,
        scene: &Scene<'_>,
        contents: impl FnOnce(u32) -> Vec<u8>,
    ) -> io::Result<String> {
        self.play(CharacterId { is_survival: scene.is_survival, is_modded: scene.is_modded, ..self.character });
        let mut slots = self.take_slots()?;
        let (kind, name) = match target {
            Target::Named(name) => (Kind::of(name), name.to_owned()),
            Target::Over(old) if Kind::of(old).is_none() => (None, old.to_owned()),
            Target::Over(_) => (Some(Kind::Manual), slots.next_name(Kind::Manual, self.character, scene)),
            Target::Next(kind) => (Some(kind), slots.next_name(kind, self.character, scene)),
        };
        let replaced = match target {
            Target::Named(_) => None,
            Target::Over(old) => Some(old.to_owned()),
            Target::Next(kind) => slots.replaced(kind).map(str::to_owned),
        };

        self.folder.write(&name, &contents(slots.next_number()), self.settings.backups)?;
        slots.saved(kind, &name);
        self.slots = Some(slots);
        // Two saves in the same second can have the same name.
        if let Some(old) = replaced.filter(|old| !old.eq_ignore_ascii_case(&name)) {
            // The new save is there, which is what counts. The old one may be gone already, or be locked.
            self.folder.delete(&old).ok();
        }
        self.last = Some(name.clone());
        Ok(name)
    }

    /// A save was loaded. Who plays in it is played from now on.
    ///
    /// In survival, a save from leaving the game is deleted, as it is only there to go on once. Then the newest save
    /// that the character still has is the [last](Self::last), or the one from before if there is none.
    ///
    /// # Errors
    ///
    /// If such a save cannot be deleted, or the folder not be read afterwards.
    pub fn loaded(&mut self, name: &str, is_survival: bool) -> io::Result<()> {
        let character = name::character(name).unwrap_or_default();
        self.play(character);
        if !is_survival || Kind::of(name) != Some(Kind::Exitsave) {
            self.last = Some(name.to_owned());
            return Ok(());
        }
        self.delete(name)?;
        if let Some(newest) = self.folder.saves_of(character)?.into_iter().next() {
            self.last = Some(newest.name);
        }
        Ok(())
    }

    /// Deletes a save.
    ///
    /// # Errors
    ///
    /// If it is not there, or the system refuses.
    pub fn delete(&mut self, name: &str) -> io::Result<()> {
        self.folder.delete(name)?;
        self.slots = None;
        self.last.take_if(|last| last == name);
        Ok(())
    }

    /// What is known about the next save. If writing it fails, that is looked up again for the one after it.
    fn take_slots(&mut self) -> io::Result<Slots> {
        if let Some(slots) = self.slots.take() {
            return Ok(slots);
        }
        let saves = self.folder.saves_of(self.character)?;
        let number = |save: &SaveFile| self.folder.summary(save).ok().map(|summary| summary.number);
        Ok(Slots::new(&saves, self.settings.autosaves, number))
    }
}

#[cfg(test)]
mod tests;
