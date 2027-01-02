//! Deaths that wait, because a script or an animation wants to have the last word.

use f4_core::settings::settings;

settings! {
    /// How long a death can wait.
    pub struct Patience {
        /// Seconds until a death that an animation holds back happens in any case.
        longest: f32 = Ini("fBetaDeferredKillTimer:General", 15.0),
    }
}

/// Whether a deadly blow kills at once.
///
/// While it is [held back](Self::hold), whoever should die is only told so, and plays an animation. They die when it
/// is [released](Self::release).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Deferral {
    /// Nothing while deaths happen at once. Otherwise one more than the number of deadly blows since.
    pub blows: u32,
    /// Whether a script holds it back.
    pub by_script: bool,
    /// Seconds that are left until it happens in any case.
    pub seconds: f32,
}

/// What a deadly blow does while death is held back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blow {
    /// Nothing holds it back.
    Kills,
    /// It is the first one, for which there is an animation.
    First,
    /// It is a later one.
    Another,
}

impl Deferral {
    /// Holds deaths back from now on.
    pub fn hold(&mut self, by_script: bool, patience: &Patience) {
        self.blows = self.blows.max(1);
        self.by_script |= by_script;
        self.seconds = patience.longest;
    }

    /// Whether deaths are held back.
    pub fn is_held(&self) -> bool {
        self.blows > 0
    }

    /// Starts to count the seconds anew, if deaths are held back.
    pub fn wait_again(&mut self, patience: &Patience) {
        if self.is_held() {
            self.seconds = patience.longest;
        }
    }

    /// Lets time pass. True if nothing but time holds deaths back, and it is over.
    #[must_use]
    pub(super) fn wait(&mut self, seconds: f32) -> bool {
        if !self.is_held() || self.by_script {
            return false;
        }
        self.seconds = (self.seconds - seconds).max(0.0);
        self.seconds <= 0.0
    }

    /// A deadly blow.
    pub fn strike(&mut self) -> Blow {
        let blow = match self.blows {
            0 => return Blow::Kills,
            1 => Blow::First,
            _ => Blow::Another,
        };
        self.blows = self.blows.saturating_add(1);
        blow
    }

    /// Lets deaths happen again. True if there was a deadly blow meanwhile, for which the player has to
    /// [kill](super::ActorLife::ask_to_kill) them now.
    ///
    /// Nothing happens if a script holds it back and something else releases it, or the other way around.
    #[must_use]
    pub fn release(&mut self, by_script: bool) -> bool {
        if by_script != self.by_script {
            return false;
        }
        let was_struck = self.blows > 1;
        self.blows = 0;
        self.by_script = false;
        was_struck
    }

    /// Forgets deadly blows, and lets deaths happen again. A script that held them back still has to release them.
    pub fn forget(&mut self) {
        self.blows = 0;
    }
}
