//! Commands for time that stands still, and for cameras that fly.

use f4_script::console::Call;

use super::{Parts, need, whole};
use crate::commands::Running;

/// `ToggleGamePause`.
pub(super) fn toggle_pause(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    need(game, call, Parts::TIME)?;
    let display = &mut game.engine.display;
    display.is_frozen = !display.is_frozen;
    Some(())
}

/// `StepOneFrame`: lets time go on for one frame.
pub(super) fn pass_one_frame(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    need(game, call, Parts::TIME)?;
    let display = &mut game.engine.display;
    (display.is_frozen, display.freezes_after_frame) = (false, true);
    Some(())
}

/// `ToggleFlyCam`, or `tfc`: lets the camera fly, or come back to the player. With 1, 2 or 5, time stands still
/// meanwhile. 99 only lets it go on.
pub(super) fn toggle_flying(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    const TIME_GOES_ON: i32 = 99;

    need(game, call, Parts::FLYING)?;
    let display = &mut game.engine.display;
    if display.flies_for_effects {
        game.lines.push("Exit FX cam (tfxc) before using fly cam.".to_owned());
        return None;
    }
    match whole(call, 0).unwrap_or_default() {
        TIME_GOES_ON => display.is_frozen = false,
        // Other kinds of freezing the picture, which are gone from the released game.
        4 | 6 | 41 => {}
        way => {
            display.flies = !display.flies;
            display.is_frozen = display.flies && matches!(way, 1 | 2 | 5);
        }
    }
    Some(())
}

/// `ToggleFXCam`, or `tfxc`: the same to look at effects, while no second goes by in the world.
///
/// If the camera flies already, this brings it back, and only the time stops.
pub(super) fn toggle_flying_for_effects(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    need(game, call, Parts::FLYING)?;
    let display = &mut game.engine.display;
    display.flies_for_effects = !display.flies_for_effects;
    display.flies = !display.flies;
    display.is_frozen = false;
    Some(())
}
