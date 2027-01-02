//! What the player is asked before a save is loaded.

use f4_formats::reader;
use f4_save::files::name;

/// Why the player has to agree before a save is loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Question {
    /// The save was made without mods, and now there are some. `$LoadVanillaSaveWithMods` in the translations.
    WithMods,
    /// Plugins are not there that the save needs, by their file names. What belongs to them will be gone.
    WithoutPlugins(Vec<String>),
}

/// What the player has agreed to already, or does not need to be asked about.
///
/// The key for quick loading never asks. Loading after death and from a menu begin with the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Agreed {
    /// Mods do not matter.
    pub to_mods: bool,
    /// Missing plugins do not matter. So it is if the setting `bDisplayMissingContentDialogue` is off.
    pub to_missing_plugins: bool,
}

impl Question {
    /// What has to be asked before a save with a name is loaded.
    ///
    /// `plugins` are those of the save: first the ordinary ones, then the small ones. `is_loaded` says whether one is
    /// there now.
    pub fn before_loading<'a>(
        save: &str,
        has_mods: bool,
        plugins: impl IntoIterator<Item = &'a [u8]>,
        is_loaded: impl Fn(&str) -> bool,
        agreed: Agreed,
    ) -> Option<Self> {
        let is_modded = name::character(save).is_some_and(|character| character.is_modded);
        if has_mods && !is_modded && !agreed.to_mods {
            return Some(Self::WithMods);
        }
        if agreed.to_missing_plugins {
            return None;
        }
        let missing: Vec<_> = plugins
            .into_iter()
            .map(reader::text)
            .filter(|plugin| !is_loaded(plugin))
            .map(std::borrow::Cow::into_owned)
            .collect();
        (!missing.is_empty()).then_some(Self::WithoutPlugins(missing))
    }
}

/// The text of the question about missing plugins, with the first ten of them.
///
/// `words` is the setting `sSaveGameContentIsMissing`. `title` gives the name of an official add-on by its file.
pub fn missing_plugins_text(words: &str, missing: &[String], title: impl Fn(&str) -> Option<String>) -> String {
    const MOST: usize = 10;

    let mut text = words.to_owned();
    if !missing.is_empty() {
        text.push('\n');
    }
    for plugin in missing.iter().take(MOST) {
        text.push('\n');
        text.push_str(&title(plugin).unwrap_or_else(|| plugin.clone()));
    }
    if missing.len() >= MOST {
        text.push_str("\n...");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{Agreed, Question, missing_plugins_text};

    const PLUGINS: [&[u8]; 3] = [b"Fallout4.esm", b"DLCCoast.esm", b"Mine.esp"];

    fn ask(save: &str, has_mods: bool, agreed: Agreed) -> Option<Question> {
        Question::before_loading(save, has_mods, PLUGINS, |plugin| plugin == "Fallout4.esm", agreed)
    }

    #[test]
    fn mods_come_before_missing_plugins() {
        let (plain, modded) = ("Save1_0000000A_4E", "Save1_0000000AM4E");
        let missing = Some(Question::WithoutPlugins(vec!["DLCCoast.esm".into(), "Mine.esp".into()]));
        let nothing = Agreed::default();
        assert_eq!(ask(plain, true, nothing), Some(Question::WithMods));
        assert_eq!(ask("mine", true, nothing), Some(Question::WithMods));
        assert_eq!(ask(plain, false, nothing), missing);
        assert_eq!(ask(modded, true, nothing), missing);
        assert_eq!(ask(plain, true, Agreed { to_mods: true, ..nothing }), missing);
        assert_eq!(ask(plain, true, Agreed { to_mods: true, to_missing_plugins: true }), None);
    }

    #[test]
    fn only_ten_missing_plugins_are_named() {
        let title = |plugin: &str| (plugin == "DLCCoast.esm").then(|| "Far Harbor".to_owned());
        let missing = |count: usize| vec!["DLCCoast.esm".to_owned(); count];
        assert_eq!(missing_plugins_text("Gone.", &[], title), "Gone.");
        assert_eq!(missing_plugins_text("Gone.", &["a.esp".into()], title), "Gone.\n\na.esp");
        let nine = format!("Gone.\n{}", "\nFar Harbor".repeat(9));
        assert_eq!(missing_plugins_text("Gone.", &missing(9), title), nine);
        // As in the original, ten are followed by dots too, although there is nothing else.
        assert_eq!(missing_plugins_text("Gone.", &missing(10), title), format!("{nine}\nFar Harbor\n..."));
        assert_eq!(missing_plugins_text("Gone.", &missing(11), title), format!("{nine}\nFar Harbor\n..."));
    }
}
