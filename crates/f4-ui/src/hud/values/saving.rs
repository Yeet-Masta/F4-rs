//! What the game says while it saves and loads.

use std::sync::Arc;

use f4_core::{name::Name, settings::settings};

use super::Fact;
use crate::buttons::SaveMessage;

settings! {
    /// For how long one sees what the game says about saving.
    pub struct Display {
        /// At least so many milliseconds, also if saving is quicker.
        shortest: u32 = Ini("uSaveLoadMessageMinDuration:Interface", 1500),
    }
}

/// What the game says, in the words of its settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texts {
    /// `sAutoSaving`
    pub autosaving: Arc<str>,
    /// `sQuickSaving`
    pub quicksaving: Arc<str>,
    /// `sCantFindQuickLoad`
    pub no_quicksave: Arc<str>,
    /// `sCantSaveNow`
    pub cannot_save: Arc<str>,
}

/// Something that happens to saves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    /// An autosave begins.
    Autosaving,
    /// A quicksave begins.
    Quicksaving,
    /// A quicksave is about to be loaded.
    Quickloading,
    /// The game is saved.
    Saved,
    /// A save is loaded.
    Loaded,
    /// There is no quicksave to load.
    NoQuicksave,
    /// The player cannot save now.
    CannotSave,
    /// A quicksave was not allowed.
    QuicksaveRefused,
    /// An autosave was not allowed.
    AutosaveRefused,
}

/// Decides what is said about saves, and for how long.
#[derive(Clone, Debug, Default)]
pub struct SaveNews {
    message: Fact<SaveMessage>,
    /// Whether the game is still at what the message is about.
    is_busy: bool,
    /// When the message can go, in milliseconds.
    stays_until: Option<u64>,
}

impl SaveNews {
    /// The message that is shown, if there is one.
    pub fn message(&self) -> &Fact<SaveMessage> {
        &self.message
    }

    /// Takes something that happened at `now`, in milliseconds.
    pub fn take(&mut self, event: Event, texts: &Texts, display: &Display, now: u64) {
        let (text, sound) = match event {
            Event::Autosaving => (Some(&texts.autosaving), None),
            Event::Quicksaving => (Some(&texts.quicksaving), None),
            Event::NoQuicksave => (Some(&texts.no_quicksave), Some(Name::new("UIMenuCancel"))),
            Event::CannotSave => (Some(&texts.cannot_save), None),
            Event::Quickloading | Event::Saved | Event::Loaded | Event::QuicksaveRefused | Event::AutosaveRefused => {
                (None, None)
            }
        };
        self.is_busy = matches!(event, Event::Autosaving | Event::Quicksaving);
        if let Some(text) = text {
            self.message.tell(SaveMessage { text: Arc::clone(text), sound });
            self.stays_until = Some(now + u64::from(display.shortest));
        }
    }

    /// Takes the message away once it was there for long enough and the game is done.
    pub fn update(&mut self, now: u64) {
        if !self.is_busy && self.stays_until.is_some_and(|end| now >= end) {
            self.stays_until = None;
            self.message.clear();
        }
    }
}
