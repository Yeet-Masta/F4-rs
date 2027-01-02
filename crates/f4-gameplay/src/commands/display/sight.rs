//! Commands about fog, how far one sees, what is far away, and how bright and colorful the picture is.

use bitflags::bitflags;
use f4_forms::image::ImageSpace;
use f4_script::console::Call;

use super::{Parts, need, number, text, whole};
use crate::commands::Running;

bitflags! {
    /// Kinds of what is far away.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct FarParts: u8 {
        /// All of it but water.
        const ALL = 1;
        /// Land.
        const LAND = 1 << 1;
        /// Trees.
        const TREES = 1 << 2;
        /// Buildings and other things.
        const OBJECTS = 1 << 3;
        /// Things of which there are many, such as rocks.
        const REPEATED = 1 << 4;
    }
}

/// `ToggleLODLand`: hides a kind of what is far away, or shows everything again.
///
/// Water is switched for itself, and showing everything again leaves it as it is. So without a word behind the command,
/// every second time only brings back the rest, which is what the original does too.
pub(super) fn toggle_far(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    need(game, call, Parts::FAR)?;
    let display = &mut game.engine.display;
    if display.hidden_far.take().is_some() {
        game.lines.push("Re-enabling LOD.".to_owned());
        return Some(());
    }
    let (hidden, has_water, line) = match text(call, 0) {
        "" | "all" => (FarParts::ALL, true, "Toggling all LOD."),
        "water" => (FarParts::empty(), true, "Toggling water."),
        "land" => (FarParts::LAND, false, "Toggling land."),
        "trees" => (FarParts::TREES, false, "Toggling trees."),
        "objects" | "buildings" => (FarParts::OBJECTS, false, "Toggling objects."),
        "inst" => (FarParts::REPEATED, false, "Toggling instanced LOD."),
        _ => {
            const HELP: &str = "Invalid parameter.  Please specify land, objects, trees, water, inst[anced], or all.";
            game.lines.push(HELP.to_owned());
            return Some(());
        }
    };
    display.hidden_far = Some(hidden);
    if has_water {
        display.on.toggle(Parts::FAR_WATER);
    }
    game.lines.push(line.to_owned());
    Some(())
}

/// `SetFog`: where the fog begins and where it hides everything. With 0 for both, it is as the weather has it again.
pub(super) fn set_fog(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    need(game, call, Parts::FOG)?;
    let range = [0, 1].map(|place| whole(call, place).unwrap_or_default());
    game.engine.display.fog = (range != [0, 0]).then_some(range.map(|distance| distance as f32));
    Some(())
}

/// `SetClipDist`: how far one sees. With 0 or less, it is as far as usual.
pub(super) fn set_farthest(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    /// The farthest that one can choose, in game units: 40 cells.
    const MOST: f32 = 163_840.0;

    need(game, call, Parts::FARTHEST)?;
    let distance = number(call, 0);
    game.engine.display.farthest = (distance > 0.0).then_some(distance.min(MOST));
    Some(())
}

/// The look that the console has chosen, which begins as that of the place where the player is.
fn own_look<'a>(game: &'a mut Running<'_>, call: &Call<'_>) -> Option<&'a mut ImageSpace> {
    need(game, call, Parts::LOOK)?;
    if game.engine.display.look.is_none() && game.engine.display.usual_look.is_none() {
        game.not_there_yet(call);
        return None;
    }
    let display = &mut game.engine.display;
    if display.look.is_none() {
        display.look.clone_from(&display.usual_look);
    }
    display.look.as_mut()
}

/// `SetCinematicParam`.
pub(super) fn set_colors(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let look = own_look(game, call)?;
    [look.saturation, look.brightness, look.contrast] = [0, 1, 2].map(|place| number(call, place));
    Some(())
}

/// `SetTintParam`: red, green and blue, and how much of it there is.
pub(super) fn set_tint(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    own_look(game, call)?.tint = [3, 0, 1, 2].map(|place| number(call, place));
    Some(())
}

/// `SetHDRParam`: how the eye gets used to light, and how bright light spreads.
pub(super) fn set_light(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let light = &mut own_look(game, call)?.light;
    let mut numbers = (0..).map(|place| number(call, place));
    let values = [
        &mut light.adapt_speed,
        &mut light.average,
        &mut light.toe,
        &mut light.bloom_threshold,
        &mut light.bloom_scale,
    ];
    let values = values.into_iter().chain(&mut light.exposure);
    let values = values.chain([&mut light.sunlight_scale, &mut light.sky_scale]);
    values.zip(&mut numbers).for_each(|(value, number)| *value = number);
    Some(())
}

/// `PrintHDRParam`: how the picture looks now.
pub(super) fn print_look(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    need(game, call, Parts::LOOK)?;
    let display = &game.engine.display;
    let Some(ImageSpace { light, saturation, brightness, contrast, tint, .. }) =
        display.look.as_ref().or(display.usual_look.as_ref())
    else {
        game.not_there_yet(call);
        return None;
    };
    let [amount, red, green, blue] = tint;
    let [first, second] = light.exposure;
    let lines = [
        format!("*HDR*  Eye Adapt Speed: {:.6}    Eye Adapt Strength: {:.6}", light.adapt_speed, light.average),
        format!(
            "     Bloom Radius: {:.6}    Bloom Threshold: {:.6}   Bloom Scale: {:.6}",
            light.toe, light.bloom_threshold, light.bloom_scale
        ),
        format!("     Target Luminance: {first:.6} {second:.6}"),
        format!("     Sunlight Scale: {:.6}    Sky Scale: {:.6}", light.sunlight_scale, light.sky_scale),
        format!("*Cinematic*  Saturation: {saturation:.6}   Brightness: {brightness:.6}   Contrast: {contrast:.6}"),
        format!("*Tint*  R: {red:.6}   G: {green:.6}   B: {blue:.6}   Amount: {amount:.6}"),
    ];
    game.lines.extend(lines);
    Some(())
}
