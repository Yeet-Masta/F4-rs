//! Shouts, which the game itself does not use. Plugins can have them.

use f4_forms::FormId;

/// How far somebody is in using their voice, as far as it is known here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Voice {
    /// Not at all.
    #[default]
    Silent,
    /// They shout, or are about to.
    Shouting,
    /// A shout was broken off, and has to come to its end.
    BrokenOff,
}

/// The shout of somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shout {
    /// Which one.
    pub current: Option<FormId>,
    /// How many of its words, counted from 0. Nothing if they do not shout.
    pub words: Option<u32>,
    /// For how many seconds.
    pub seconds: f32,
    /// How far it is.
    pub voice: Voice,
    /// Whether its sound has to be ended, as it does not end by itself.
    pub has_endless_sound: bool,
}

impl Shout {
    /// The shout is over, either as it should be (`is_done`) or because it failed. Returns whether its sound has to stop,
    /// together with everything else that they were about to say.
    pub fn finish(&mut self, is_done: bool) -> bool {
        if !is_done {
            self.voice = if self.current.is_some() { Voice::BrokenOff } else { Voice::Silent };
            return true;
        }
        let stops = self.has_endless_sound;
        *self = Self::default();
        stops
    }
}
