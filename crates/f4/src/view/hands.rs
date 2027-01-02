//! The controls that the player has.

use std::{
    fs,
    io::{ErrorKind, Write},
    path::Path,
};

use anyhow::{Context as _, Result};
use f4_core::settings::settings;
use f4_platform::input::{Input, Settings, tables::Tables};

use super::load::Installed;

settings! {
    /// Whether the gamepad shakes.
    struct Shaking {
        /// Whether the player wants that.
        is_on: bool = Preferences("bGamePadRumble:Controls", true),
    }
}

/// The program that has the original's table of controls.
const PROGRAM: &str = "Fallout4.exe";
/// The controls that the player has changed. The game keeps them beside its program.
const OWN_CONTROLS: &str = "ControlMap_Custom.txt";

/// Finds the controls of the game, and the player's own. Says so if the first are not there, or the second cannot be
/// used.
pub fn controls(out: &mut impl Write, installed: &Installed) -> Result<Input> {
    let (game, files) = (installed.folder(), &installed.settings);
    let settings = Settings { gamepad: files.group(), rumble: files.group(), light: files.group() };

    let program = read(&game.join(PROGRAM))?;
    let tables = program.as_deref().map(Tables::find).transpose();
    let tables = tables.with_context(|| format!("{PROGRAM} has no controls"))?;
    if tables.is_none() {
        writeln!(out, "there is no {PROGRAM} beside the Data folder, so only the usual keys work")?;
    }
    let mut input = Input::new(&tables.unwrap_or_default(), None, settings)?;
    if let Some(own) = read(&game.join(OWN_CONTROLS))?
        && let Err(problem) = input.controls.apply_custom(&own)
    {
        writeln!(out, "{OWN_CONTROLS} cannot be used: {problem}")?;
    }
    input.rumble.is_on = files.group::<Shaking>().is_on;
    Ok(input)
}

/// The contents of a file, or nothing if it is not there.
fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Err(problem) if problem.kind() == ErrorKind::NotFound => Ok(None),
        contents => Ok(Some(contents.with_context(|| format!("cannot read {}", path.display()))?)),
    }
}
