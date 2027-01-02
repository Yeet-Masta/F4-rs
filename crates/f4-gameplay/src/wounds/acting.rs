//! Holding somebody still, as the console and scripts can do it.

use super::{Deed, Hurt, Others};

/// Whether somebody does anything at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Acting {
    /// Whether they do.
    pub acts: bool,
    /// Whether what they said waits for them to go on.
    pub voice_waits: bool,
}

impl Default for Acting {
    fn default() -> Self {
        Self { acts: true, voice_waits: false }
    }
}

/// What the game does meanwhile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Meanwhile {
    /// Whether the menu that pauses the game or that of a container is open, which hold all voices themselves.
    pub is_menu_open: bool,
    /// Whether a save is loaded.
    pub is_loading: bool,
}

impl<O: Others> Hurt<'_, O> {
    /// Lets them act, or holds them still where they are. `holds_voice` says whether they also stop in the middle of
    /// what they say.
    pub fn set_acting(&mut self, acting: &mut Acting, acts: bool, holds_voice: bool, meanwhile: Meanwhile) {
        acting.acts = acts;
        if acts && acting.voice_waits {
            acting.voice_waits = false;
            if !meanwhile.is_menu_open {
                self.others.act(Deed::ResumeVoice);
            }
        } else if !acts && holds_voice {
            acting.voice_waits = true;
            self.others.act(Deed::HoldVoice);
        }
        if self.body.has_walker {
            self.others.act(Deed::StopWalker { holds: !acts || self.body.is_immobile });
        }
        if self.body.has_model {
            self.others.act(Deed::MoveEyes(!meanwhile.is_loading));
        }
    }
}
