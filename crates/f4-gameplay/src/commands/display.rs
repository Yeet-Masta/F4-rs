//! Commands that change what one sees and hears.
//!
//! Nothing here draws, plays or moves anything. A command changes [`Display`], which is a field of
//! [`Engine`](crate::Engine), a setting of the player, or sends a menu a message. Whoever draws, plays and moves things
//! looks there.
//!
//! | Module | What one types there |
//! |---|---|
//! | [`parts`] | The parts of the game that one can switch on and off |
//! | [`switches`] | Commands that switch a part, or change a setting |
//! | [`sight`] | Fog, how far one sees, what is far away, and how bright and colorful the picture is |
//! | [`inner`] | The images that a picture is made from |
//! | [`time`] | Time that stands still, and cameras that fly |
//! | [`told`] | Menus, sounds, a gamepad that shakes, pictures, and the end of the game |
//! | [`fixed`] | Commands that only say a sentence, do nothing, or have no meaning here |
//!
//! # A part that is not there yet
//!
//! A command never pretends. Whoever looks at a part of [`Display`] says so in [`Display::followed`], and until then
//! the commands about it say that they are not there yet. It is the same with a setting that nobody has asked for.

pub mod fixed;
pub mod inner;
pub mod parts;
pub mod sight;
pub mod switches;
pub mod time;
pub mod told;

use std::collections::BTreeSet;

use f4_forms::{FormId, image::ImageSpace};
use f4_script::console::{Argument, Call};

pub use self::{inner::InnerImage, parts::Parts, sight::FarParts, told::Wish};
use super::Running;

/// What somebody has changed in the console about what one sees and hears.
#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    /// The parts of this that somebody looks at. Commands about the others say that they are not there yet.
    pub followed: Parts,
    /// The parts that are on.
    pub on: Parts,
    /// What is not drawn of everything that is far away, if somebody has hidden some of it.
    pub hidden_far: Option<FarParts>,
    /// Where the fog begins and where it hides everything, in game units, in place of what the weather or the room says.
    pub fog: Option<[f32; 2]>,
    /// How far one sees, in game units, if that is not as far as usual.
    pub farthest: Option<f32>,
    /// How bright and colorful the picture is where the player is. Whoever draws it puts that here.
    pub usual_look: Option<ImageSpace>,
    /// How it is to be instead.
    pub look: Option<ImageSpace>,
    /// The image that is shown in place of the picture, out of which that is made.
    pub inner_image: Option<InnerImage>,
    /// Things that one goes through.
    pub passable: BTreeSet<FormId>,
    /// Whether something has changed around the player, so that what was worked out before about hidden things is not
    /// used there. Whoever draws puts that here.
    pub is_sight_outdated: bool,
    /// Whether time stands still in the world, without a menu.
    pub is_frozen: bool,
    /// Whether time is to stand still after the next frame. Whoever lets frames pass then changes both.
    pub freezes_after_frame: bool,
    /// Whether the camera flies wherever one wants.
    pub flies: bool,
    /// Whether it flies to look at effects, for which time goes on without any seconds.
    pub flies_for_effects: bool,
    /// What is to be done once, in this order. Whoever does it takes it out.
    pub wishes: Vec<Wish>,
}

impl Default for Display {
    /// As it is when the game starts, and nobody looks at it yet.
    fn default() -> Self {
        Self {
            followed: Parts::empty(),
            on: Parts::AT_START,
            hidden_far: None,
            fog: None,
            farthest: None,
            usual_look: None,
            look: None,
            inner_image: None,
            passable: BTreeSet::new(),
            is_sight_outdated: false,
            is_frozen: false,
            freezes_after_frame: false,
            flies: false,
            flies_for_effects: false,
            wishes: Vec::new(),
        }
    }
}

/// Carries out a command, and gives back the value that it has in an expression, or nothing if it fails.
pub fn carry_out(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    const DONE: Option<f32> = Some(0.0);

    let name = &*call.command.name;
    if let Some(line) = fixed::line(name) {
        game.lines.push(line);
        return DONE;
    }
    if fixed::does_nothing(name) {
        return DONE;
    }
    if let ("ToggleCollision", Some(thing)) = (name, call.about) {
        switches::toggle_passable(game, call, thing)?;
        return DONE;
    }
    if let Some(switch) = switches::Switch::of(name) {
        switch.flip(game, call)?;
        return DONE;
    }
    match name {
        "ToggleWaterSystem" => switches::toggle_water(game, call)?,
        "TogglePreCulling" => switches::toggle_prepared_sight(game, call)?,
        "SetImageSpaceModifiersEnable" => switches::switch_picture_effects(game, call)?,
        "EnableRumble" => switches::switch_shaking(game, call)?,
        "SetAmbientParticlesEnabled" => switches::switch_floating_particles(game, call)?,
        "ToggleLensFlare" | "ToggleBokehDof" => switches::toggle_setting(game, call)?,
        "SetSSRIntensity" | "SetSSRAngleThreshold" | "SetSSREdgeFadeFactor" | "SetSSRRayStepScale" => {
            switches::set_reflections(game, call)?;
        }
        "SetUFOCamSpeedMult" => switches::set_flying_speed(game, call)?,
        "SetCameraFOV" => switches::set_field_of_view(game, call)?,
        "SetLODObjectDistance" => switches::set_far_distances(game, call)?,
        "ToggleLODLand" => sight::toggle_far(game, call)?,
        "SetFog" => sight::set_fog(game, call)?,
        "SetClipDist" => sight::set_farthest(game, call)?,
        "SetCinematicParam" => sight::set_colors(game, call)?,
        "SetTintParam" => sight::set_tint(game, call)?,
        "SetHDRParam" => sight::set_light(game, call)?,
        "PrintHDRParam" => sight::print_look(game, call)?,
        "ViewGBuffer" => inner::view(game, call)?,
        "ToggleGamePause" => time::toggle_pause(game, call)?,
        "StepOneFrame" => time::pass_one_frame(game, call)?,
        "ToggleFlyCam" => time::toggle_flying(game, call)?,
        "ToggleFXCam" => time::toggle_flying_for_effects(game, call)?,
        "ShowMenu" => told::show_menu(game, call),
        "HideMenu" => told::hide_menu(game, call),
        "ShowSPECIALMenu" => told::show_special(game),
        "PlayEventCamera" => told::play_shot(game, call)?,
        "QuitGame" => told::leave(game, call)?,
        "Screenshot" => told::take_picture(game, call)?,
        "ClearAdaptedLight" => told::forget_light(game, call)?,
        "RumbleManager" => told::shake(game, call)?,
        "PushSoundCategorySnapshot" => told::push_sounds(game, call)?,
        "RemoveSoundCategorySnapshot" => told::remove_sounds(game, call)?,
        _ => return game.not_there_yet(call),
    }
    DONE
}

/// Goes on only if somebody looks at this part. Otherwise, the command says that it is not there yet.
fn need(game: &mut Running<'_>, call: &Call<'_>, part: Parts) -> Option<()> {
    if game.engine.display.followed.contains(part) {
        return Some(());
    }
    game.not_there_yet(call);
    None
}

/// The whole number in a place, if there is one.
fn whole(call: &Call<'_>, place: usize) -> Option<i32> {
    match call.arguments.get(place)? {
        Argument::Whole(number) => Some(*number),
        _ => None,
    }
}

/// The number in a place, or 0 if nobody has typed one.
fn number(call: &Call<'_>, place: usize) -> f32 {
    match call.arguments.get(place) {
        Some(Argument::Number(number)) => *number,
        _ => 0.0,
    }
}

/// The text in a place, which is empty if nobody has typed one.
fn text<'a>(call: &Call<'a>, place: usize) -> &'a str {
    match call.arguments.get(place) {
        Some(Argument::Text(text)) => text,
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::{Display, Parts, fixed, switches::SWITCHES};

    #[test]
    fn each_switch_has_its_own_part() {
        let all = SWITCHES.iter().fold(Parts::empty(), |all, switch| {
            assert_eq!((switch.part.bits().count_ones(), all & switch.part), (1, Parts::empty()), "{}", switch.command);
            assert!(fixed::line(switch.command).is_none() && !fixed::does_nothing(switch.command));
            all | switch.part
        });
        assert!(!all.intersects(Parts::FOG | Parts::FLYING));
    }

    #[test]
    fn nobody_looks_at_it_at_first() {
        let Display { followed, on, .. } = Display::default();
        assert_eq!(followed, Parts::empty());
        assert!(on.contains(Parts::SKY | Parts::COLLISION) && !on.intersects(Parts::WIREFRAME | Parts::SUNBEAMS));
    }
}
