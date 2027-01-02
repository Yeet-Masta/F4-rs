//! Questions about the camera.

use super::{Function, Player};

/// What these questions have to know.
pub trait Camera: Player {
    /// For how many seconds the camera has shown a conversation, if it shows one.
    fn dialogue_seconds(&self) -> Option<f32>;

    /// For how many seconds the camera of V.A.T.S. has shown a shot, if it shows one.
    fn vats_seconds(&self) -> Option<f32>;

    /// Whether the camera of a conversation stands on the left side now.
    fn is_on_left_side(&self) -> bool;

    /// Whether it always does, as `bTestLeftSideCameras` says.
    fn tests_left_side(&self) -> bool;

    /// Whether a camera is looked for that shows an event in a conversation.
    fn tries_event_camera(&self) -> bool;

    /// Whether the camera is under water.
    fn is_camera_under_water(&self) -> bool;
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Camera>(id: u16) -> Option<Function<W>> {
    Some(
        match id {
            751 => Function::<W>::whether_asked("IsCameraUnderWater", |world, _| world.is_camera_under_water()),
            779 => Function::<W>::whether_asked("IsInDialogueCamera", |world, _| world.dialogue_seconds().is_some()),
            785 => Function::<W>::whether_asked("IsTryingEventCamera", |world, _| world.tries_event_camera()),
            786 => Function::<W>::whether_asked("UseLeftSideCamera", |world, _| {
                world.tests_left_side() || world.is_on_left_side()
            }),
            800 => Function::<W>::asked("GetCameraPlaybackTime", |world, _| {
                world.vats_seconds().or_else(|| world.dialogue_seconds()).unwrap_or(0.0)
            }),
            _ => return None,
        }
        .without_subject(),
    )
}
