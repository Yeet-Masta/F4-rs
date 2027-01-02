//! Commands that switch a part of the game on or off, and those that change a setting of the player.

use f4_forms::FormId;
use f4_script::console::Call;

use super::{Parts, need, number, whole};
use crate::commands::Running;

/// A command that switches a part to the other state.
#[derive(Clone, Copy, Debug)]
pub struct Switch {
    /// Its name.
    pub command: &'static str,
    /// What it switches.
    pub part: Parts,
    /// What the console says then, if it says anything.
    sentence: Option<Sentence>,
}

/// What the console says about a part, in the words of the original.
#[derive(Clone, Copy, Debug)]
struct Sentence {
    /// With `{}` for the state.
    text: &'static str,
    /// The states off and on.
    states: [&'static str; 2],
}

impl Sentence {
    fn say(self, is_on: bool) -> String {
        self.text.replace("{}", self.states[usize::from(is_on)])
    }
}

/// A switch whose state the console says.
const fn said(command: &'static str, part: Parts, text: &'static str, states: [&'static str; 2]) -> Switch {
    Switch { command, part, sentence: Some(Sentence { text, states }) }
}

/// A switch that says nothing.
const fn silent(command: &'static str, part: Parts) -> Switch {
    Switch { command, part, sentence: None }
}

const WORDS: [&str; 2] = ["Off", "On"];
const LOUD: [&str; 2] = ["OFF", "ON"];

/// All commands that do nothing else.
pub const SWITCHES: [Switch; 20] = [
    said("ToggleMenus", Parts::MENUS, "Menus -> {}", WORDS),
    said("ToggleSky", Parts::SKY, "Sky -> {}", WORDS),
    said("ToggleGrass", Parts::GRASS, "Grass Display {}", ["Disabled.", "Enabled."]),
    said("ToggleTrees", Parts::TREES, "All trees are now {}.", ["CULLED", "NOT CULLED"]),
    said("ToggleDecalRendering", Parts::MARKS, "Decal Rendering {}", WORDS),
    silent("ToggleEOFImageSpace", Parts::FINISH),
    said("ToggleScripts", Parts::SCRIPTS, "Script processing {}", ["disabled.", "enabled."]),
    silent("ToggleAnimatorCam", Parts::ANIMATOR_CAMERA),
    said("ToggleBorders", Parts::BORDERS, "Borders -> {}", WORDS),
    said("ToggleWireframe", Parts::WIREFRAME, "Wireframe -> {}", WORDS),
    silent("ToggleLiteBrite", Parts::LITE_BRITE),
    said("ToggleScreenSpaceSubsurfaceScattering", Parts::SKIN_LIGHT, "Screen Space Subsurface Scattering is {}", LOUD),
    silent("Sunbeams", Parts::SUNBEAMS),
    said("ToggleMovement", Parts::MOVEMENT, "All Movement Processing is  {}", WORDS),
    said("ToggleAnimations", Parts::ANIMATIONS, "All Animation Processing is  {}", WORDS),
    said("ToggleOcclusion", Parts::OCCLUSION_QUERIES, "Occlusion Query : {}", ["off", "on"]),
    said("ToggleDepthBias", Parts::MARKS_IN_FRONT, "Depth Bias is now {}!", LOUD),
    said("ToggleFogOfWar", Parts::UNSEEN_ON_MAP, "Fog of war - {}.", ["DISABLED", "ENABLED"]),
    said("ToggleMagicStats", Parts::MAGIC_NUMBERS, "Magic stats {}", ["hidden.", "shown."]),
    said("ToggleCollision", Parts::COLLISION, "Collision -> {}", WORDS),
];

impl Switch {
    /// The switch that a command is, if it does nothing else.
    pub fn of(command: &str) -> Option<Self> {
        SWITCHES.into_iter().find(|switch| switch.command == command)
    }

    /// Switches, and says so.
    pub(super) fn flip(self, game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
        need(game, call, self.part)?;
        let on = &mut game.engine.display.on;
        on.toggle(self.part);
        let is_on = on.contains(self.part);
        game.lines.extend(self.sentence.map(|sentence| sentence.say(is_on)));
        Some(())
    }
}

/// `ToggleCollision` about something: one goes through it, or is stopped by it again. It says nothing.
pub(super) fn toggle_passable(game: &mut Running<'_>, call: &Call<'_>, thing: FormId) -> Option<()> {
    need(game, call, Parts::PASSABLE)?;
    let passable = &mut game.engine.display.passable;
    if !passable.remove(&thing) {
        passable.insert(thing);
    }
    Some(())
}

/// `ToggleWaterSystem`. As in the original, the command counts as failed when it has switched the water off, so that
/// lines behind it do not run.
pub(super) fn toggle_water(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let switch = said("ToggleWaterSystem", Parts::WATER, "Water System {}", WORDS);
    switch.flip(game, call)?;
    game.engine.display.on.contains(Parts::WATER).then_some(())
}

/// `TogglePreCulling`.
pub(super) fn toggle_prepared_sight(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let display = &game.engine.display;
    if display.is_sight_outdated && !display.on.contains(Parts::PREPARED_SIGHT) {
        silent("TogglePreCulling", Parts::PREPARED_SIGHT).flip(game, call)?;
        game.lines.push("Pre-culling now enabled. But disabled for this area.".to_owned());
        return Some(());
    }
    said("TogglePreCulling", Parts::PREPARED_SIGHT, "Pre-culling now {}.", ["disabled", "enabled"]).flip(game, call)
}

/// Switches a part on or off, if the number says so.
fn set(game: &mut Running<'_>, call: &Call<'_>, part: Parts, is_on: Option<bool>) -> Option<()> {
    need(game, call, part)?;
    if let Some(is_on) = is_on {
        game.engine.display.on.set(part, is_on);
    }
    Some(())
}

/// `SetImageSpaceModifiersEnable`, which only knows 0 and 1.
pub(super) fn switch_picture_effects(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let is_on = match whole(call, 0) {
        Some(0) => Some(false),
        Some(1) => Some(true),
        _ => None,
    };
    set(game, call, Parts::PICTURE_EFFECTS, is_on)
}

/// `EnableRumble`.
pub(super) fn switch_shaking(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    set(game, call, Parts::SHAKING, Some(whole(call, 0) != Some(0)))
}

/// `SetAmbientParticlesEnabled`.
pub(super) fn switch_floating_particles(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let is_on = whole(call, 0) != Some(0);
    set(game, call, Parts::FLOATING_PARTICLES, Some(is_on))?;
    game.lines.push(format!("Ambient Particles {}", if is_on { "Enabled" } else { "Disabled" }));
    Some(())
}

/// The value of a setting, if somebody has asked for it. Otherwise, the command says that it is not there yet.
fn setting(game: &mut Running<'_>, call: &Call<'_>, name: &str) -> Option<f32> {
    /// What stands at the end of the line about a setting that nobody knows.
    const UNKNOWN: &str = "NOT FOUND";

    let answer = game.files.ini_setting(name);
    if answer.line.is_some_and(|line| line.ends_with(UNKNOWN)) {
        game.not_there_yet(call);
        return None;
    }
    Some(answer.value)
}

/// Changes settings, if somebody has asked for the first of them.
fn change_settings(game: &mut Running<'_>, call: &Call<'_>, settings: &[(&str, f32)]) -> Option<()> {
    let (first, _) = settings.first()?;
    setting(game, call, first)?;
    for (name, value) in settings {
        // What the files answer is the line of another command.
        _ = game.files.set_ini_setting(name, &value.to_string());
    }
    Some(())
}

/// `ToggleLensFlare` and `ToggleBokehDof`.
pub(super) fn toggle_setting(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let (name, text) = match &*call.command.name {
        "ToggleLensFlare" => ("bLensFlare:ImageSpace", "Lens Flare is {}"),
        _ => ("bScreenSpaceBokeh:ImageSpace", "Bokeh Depth Of Field is {}"),
    };
    let is_on = setting(game, call, name)? == 0.0;
    change_settings(game, call, &[(name, f32::from(u8::from(is_on)))])?;
    game.lines.push(Sentence { text, states: LOUD }.say(is_on));
    Some(())
}

/// The four commands about reflections of what is in the picture.
pub(super) fn set_reflections(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let (name, what) = match &*call.command.name {
        "SetSSRIntensity" => ("fSSLRIntensity:SSLR", "SSR Intensity"),
        "SetSSRAngleThreshold" => ("fSSLRAngleThreshold:SSLR", "SSR Angle Threshold"),
        "SetSSREdgeFadeFactor" => ("fSSLREdgeFadeFactor:SSLR", "SSR Edge Fade Factor"),
        _ => ("fSSLRRayStepScale:SSLR", "SSR ray step scale"),
    };
    let value = number(call, 0);
    change_settings(game, call, &[(name, value)])?;
    game.lines.push(format!("Setting {what} to {value:.4}"));
    Some(())
}

/// `SetUFOCamSpeedMult`: how fast the flying camera moves, and how fast it turns if somebody says so.
pub(super) fn set_flying_speed(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    const MOVES: &str = "fFreeCameraTranslationSpeed:Camera";
    const TURNS: &str = "fFreeCameraRotationSpeed:Camera";

    let mut settings = vec![(MOVES, number(call, 0))];
    if call.arguments.len() > 1 {
        settings.push((TURNS, number(call, 1)));
    }
    change_settings(game, call, &settings)
}

/// `SetCameraFOV`: how wide one sees, and how wide one's own arms are seen, in degrees.
pub(super) fn set_field_of_view(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    /// What nobody may exceed.
    const WIDEST: f32 = 160.0;

    let width = |place, usual| match number(call, place) {
        0.0 => usual,
        // A width below 0 is turned around and divides 1. What that is for is not known.
        width if width < 0.0 => -1.0 / width,
        width => width.min(WIDEST),
    };
    let settings = [("fDefaultWorldFOV:Display", width(0, 70.0)), ("fDefault1stPersonFOV:Display", width(1, 80.0))];
    change_settings(game, call, &settings)
}

/// `SetLODObjectDistance`: up to where things that are far away are drawn in three sizes of blocks. The command takes
/// four distances, but the third one never does anything. In a room, nothing happens.
pub(super) fn set_far_distances(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    if game.engine.cells.nearby().world().is_none() {
        return Some(());
    }
    let settings = [
        ("fBlockLevel0Distance:TerrainManager", number(call, 0)),
        ("fBlockLevel1Distance:TerrainManager", number(call, 1)),
        ("fBlockMaximumDistance:TerrainManager", number(call, 3)),
    ];
    change_settings(game, call, &settings)?;
    game.lines.push("Changed LOD object distance.".to_owned());
    Some(())
}
