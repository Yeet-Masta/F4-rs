//! When the player begins to sprint, and when that ends.

use f4_core::settings::settings;
use glam::Vec2;

use super::{
    ControlSettings, Deed, Play, Press, Scene, Surroundings,
    course::{length, wrap},
};

settings! {
    /// What ends sprinting.
    pub struct SprintSettings {
        /// How far to the side the player can push the stick, in degrees.
        aside: f32 = Ini("fSprintStopDirectionThresholdDegrees:Controls", 33.0),
        /// How close a cell that is not there yet can be, in game units. With 0 or less it does not matter.
        missing_cell: f32 = Ini("fPlayerDisableSprintingLoadingCellDistance:GamePlay", 4096.0),
    }
}

/// The key for sprinting went down. Who wants to sprint already, stops it.
pub(super) fn press(press: Press, scene: &mut Scene<'_, impl Surroundings>) {
    if !press.is_new() {
        return;
    }
    scene.act(Deed::StopSneaking);
    let now = scene.now();
    if now.wants_to_sprint || !now.is_crippled {
        scene.act(Deed::ToggleSprint);
    }
}

/// What decides whether the player can sprint.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sprinter {
    /// Whether nothing keeps them from running.
    pub can_run: bool,
    /// Whether the keys move them over the screen, so that every direction is forward.
    pub moves_by_screen: bool,
    /// Whether they have action points.
    pub has_points: bool,
    /// Whether they carry too much.
    pub is_overloaded: bool,
    /// Whether they sneak.
    pub is_sneaking: bool,
    /// Whether they attack.
    pub is_attacking: bool,
    /// Whether they fall.
    pub is_falling: bool,
    /// Whether their animation is told to sprint already.
    pub is_sprinting: bool,
    /// Whether a cell within [`SprintSettings::missing_cell`] is not there yet, outside.
    pub is_cell_missing: bool,
}

/// Whether the player wants to sprint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sprinting {
    /// The key was pressed, and nothing ended it yet.
    pub is_wanted: bool,
}

impl Sprinting {
    /// [`Deed::ToggleSprint`].
    pub fn toggle(&mut self) {
        self.is_wanted = !self.is_wanted;
    }

    /// Looks in each frame whether the player still can. Gives the action that begins or ends it. In power armor, a
    /// sound goes before it: the one for power that is used, or that comes back.
    ///
    /// `movement` is how the stick is moved, as in [`Steps`](super::Steps).
    pub fn update(
        &mut self,
        controls: &ControlSettings,
        settings: &SprintSettings,
        movement: Vec2,
        sprinter: &Sprinter,
    ) -> Option<Play> {
        let goes_forward =
            sprinter.moves_by_screen || wrap(movement.x.atan2(movement.y)).abs() < settings.aside.to_radians();
        self.is_wanted &= sprinter.can_run
            && length(movement) > controls.sprint_push
            && goes_forward
            && sprinter.has_points
            && !sprinter.is_overloaded
            && !sprinter.is_sneaking
            && !sprinter.is_attacking
            && !(settings.missing_cell > 0.0 && sprinter.is_cell_missing);
        let sprints = self.is_wanted && !sprinter.is_falling;
        (sprints != sprinter.is_sprinting).then_some(if sprints { Play::SprintStart } else { Play::SprintStop })
    }
}
