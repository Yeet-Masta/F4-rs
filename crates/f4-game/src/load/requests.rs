//! What was asked for and is not done yet.
//!
//! Keys, menus and scripts only ask for a save or for loading. It is done at one place of a frame, where nothing else
//! is going on, and a picture of the scene without menus has to be drawn first.

use bitflags::bitflags;
use f4_save::files::Kind;

use super::Obstacles;

/// For how many frames an automatic save waits after it was asked for, so that what asked for it can end.
const FRAMES_BEFORE_AUTOSAVE: u32 = 3;

/// For how many frames a save waits after its message, so that this can be seen.
const FRAMES_BEFORE_SAVE: u32 = 2;

bitflags! {
    /// Something to do about saves. Several can wait at once.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Request: u32 {
        /// Save automatically, as after waiting or traveling.
        const AUTOSAVE = 1 << 0;
        /// Save as the player would in the menu. Scripts do so with `Game.RequestSave`.
        const SAVE = 1 << 1;
        /// Load the save that was written or loaded last. This follows the death of the player.
        const LOAD_LAST = 1 << 2;
        /// Save quickly.
        const QUICKSAVE = 1 << 3;
        /// Load the last quicksave.
        const QUICKLOAD = 1 << 4;
        /// Load what the player chose in a menu.
        const LOAD_CHOSEN = 1 << 5;
        /// Take a new picture for the quicksave. In the menu, there is one from before it opened.
        const NEW_PICTURE = 1 << 6;
        /// Load a save although plugins are missing that it needs. The player has agreed.
        const LOAD_WITHOUT_PLUGINS = 1 << 7;
        /// Load a save without mods although there are some now. The player has agreed.
        const LOAD_WITH_MODS = 1 << 8;
        /// Save, and go to the main menu.
        const LEAVE_TO_MENU = 1 << 9;
        /// Save, and end the program.
        const LEAVE_TO_DESKTOP = 1 << 10;
    }
}

/// What to do now.
///
/// Whether a [`Save`](Self::Save) is allowed is asked when it is its turn, as it may have changed since.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    /// Keep the picture of the scene for the next save.
    TakePicture,
    /// Tell the player something.
    Tell(Notice),
    /// Write a save of this kind.
    Save(Kind),
    /// Load the save that was written or loaded last, or go to the main menu if there is none.
    LoadLast,
    /// Load the last quicksave, or [say](Notice::NoQuicksave) that there is none.
    LoadQuicksave,
    /// Load what the player chose.
    LoadChosen,
    /// Load the save that raised a [question](super::Question). Missing plugins raise no other one if the player has
    /// agreed to that.
    LoadAfterQuestion {
        /// Whether missing plugins do not matter.
        ignores_plugins: bool,
    },
    /// Go to the main menu.
    LeaveToMenu,
    /// End the program.
    LeaveToDesktop,
}

/// What the player is told about saves while playing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Notice {
    /// The game saves by itself. `sAutoSaving`.
    Autosaving,
    /// The game saves quickly. `sQuickSaving`.
    Quicksaving,
    /// The last quicksave is loaded.
    Quickloading,
    /// A save was written.
    Saved,
    /// A save was loaded.
    Loaded,
    /// There is no quicksave.
    NoQuicksave,
    /// The game cannot be saved now.
    CannotSave,
    /// The game cannot be saved quickly now.
    CannotQuicksave,
    /// The game cannot save by itself now, or the setting `bDisableAutoSave` is on.
    CannotAutosave,
}

impl Notice {
    /// What the player is told if a save is not allowed. Leaving the game goes on all the same, and says nothing of
    /// its own.
    pub fn cannot(kind: Kind) -> Self {
        match kind {
            Kind::Manual | Kind::Exitsave => Self::CannotSave,
            Kind::Autosave => Self::CannotAutosave,
            Kind::Quicksave => Self::CannotQuicksave,
        }
    }
}

/// What was asked for and is not done yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Requests {
    waiting: Request,
    /// The save whose message was shown, and which comes next.
    announced: Option<Kind>,
    /// For how many frames everything waits.
    frames: u32,
}

impl Requests {
    /// Asks for something. The player may have to be told about it.
    pub fn add(&mut self, request: Request, obstacles: Obstacles) -> Option<Notice> {
        self.waiting |= request;
        if request == Request::AUTOSAVE && obstacles.allow_saving() {
            self.frames = FRAMES_BEFORE_AUTOSAVE;
        }
        (request == Request::QUICKLOAD && obstacles.allow_loading()).then_some(Notice::Quickloading)
    }

    /// Whether a save is about to be made. Then [loading quickly](Obstacles::ABOUT_TO_SAVE) has to wait.
    pub fn waits(&self) -> bool {
        self.frames > 0
    }

    /// What to do in this frame, in this order. Frames in which the loading screen is shown do not count.
    ///
    /// A save that is announced takes the place of everything else that was asked for and would come after it.
    pub fn update(&mut self) -> Vec<Action> {
        if self.waiting.is_empty() && self.announced.is_none() {
            return Vec::new();
        }
        if let Some(frames) = self.frames.checked_sub(1) {
            self.frames = frames;
            return Vec::new();
        }

        let waiting = std::mem::take(&mut self.waiting);
        let mut actions: Vec<_> = self.announced.take().map(Action::Save).into_iter().collect();
        for (request, leave) in
            [(Request::LEAVE_TO_MENU, Action::LeaveToMenu), (Request::LEAVE_TO_DESKTOP, Action::LeaveToDesktop)]
        {
            if waiting.contains(request) {
                actions.extend([Action::Save(Kind::Exitsave), leave]);
            }
        }
        if waiting.contains(Request::AUTOSAVE) {
            actions.extend([Action::TakePicture, self.announce(Kind::Autosave, Notice::Autosaving)]);
            return actions;
        }
        for (request, action) in [(Request::SAVE, Action::Save(Kind::Manual)), (Request::LOAD_LAST, Action::LoadLast)] {
            actions.extend(waiting.contains(request).then_some(action));
        }
        if waiting.contains(Request::QUICKSAVE) {
            actions.extend(waiting.contains(Request::NEW_PICTURE).then_some(Action::TakePicture));
            actions.push(self.announce(Kind::Quicksave, Notice::Quicksaving));
            return actions;
        }
        for (request, action) in [
            (Request::QUICKLOAD, Action::LoadQuicksave),
            (Request::LOAD_CHOSEN, Action::LoadChosen),
            (Request::LOAD_WITH_MODS, Action::LoadAfterQuestion { ignores_plugins: false }),
            (Request::LOAD_WITHOUT_PLUGINS, Action::LoadAfterQuestion { ignores_plugins: true }),
        ] {
            actions.extend(waiting.contains(request).then_some(action));
        }
        actions
    }

    fn announce(&mut self, kind: Kind, notice: Notice) -> Action {
        self.announced = Some(kind);
        self.frames = FRAMES_BEFORE_SAVE;
        Action::Tell(notice)
    }
}

#[cfg(test)]
mod tests {
    use f4_save::files::Kind;

    use super::{Action, Notice, Request, Requests};
    use crate::load::Obstacles;

    /// What happens in each frame from now on.
    fn frames(requests: &mut Requests, count: usize) -> Vec<Vec<Action>> {
        (0..count).map(|_| requests.update()).collect()
    }

    #[test]
    fn an_autosave_waits_and_is_announced() {
        let mut requests = Requests::default();
        assert_eq!(requests.add(Request::AUTOSAVE, Obstacles::empty()), None);
        assert!(requests.waits());
        let announced = vec![Action::TakePicture, Action::Tell(Notice::Autosaving)];
        let saved = vec![Action::Save(Kind::Autosave)];
        let none = Vec::new;
        assert_eq!(frames(&mut requests, 8), [none(), none(), none(), announced, none(), none(), saved, none()]);
        assert_eq!(requests, Requests::default());
    }

    #[test]
    fn the_key_for_loading_says_so_only_if_it_works() {
        let mut requests = Requests::default();
        assert_eq!(requests.add(Request::QUICKLOAD, Obstacles::empty()), Some(Notice::Quickloading));
        assert_eq!(requests.add(Request::QUICKLOAD, Obstacles::ABOUT_TO_SAVE), None);
        assert_eq!(requests.update(), [Action::LoadQuicksave]);
    }

    #[test]
    fn leaving_saves_first() {
        let mut requests = Requests::default();
        requests.add(Request::LEAVE_TO_DESKTOP, Obstacles::empty());
        assert_eq!(requests.update(), [Action::Save(Kind::Exitsave), Action::LeaveToDesktop]);
        assert_eq!(requests.update(), []);
    }
}
