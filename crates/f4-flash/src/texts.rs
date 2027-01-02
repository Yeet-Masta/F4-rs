//! What movies show for texts that begin with `$`, in the language of the player.

use f4_platform::files::Files;
use f4_ui::translate::{Translations, path, path_for_plugin};

/// Knows what to show in place of a text that begins with `$`.
pub trait Words {
    /// What to show for it, or nothing if it stays as it is.
    fn shown_for(&self, text: &str) -> Option<String>;
}

impl Words for Translations {
    fn shown_for(&self, text: &str) -> Option<String> {
        let shown = self.translate(text);
        (shown != text).then(|| shown.into_owned())
    }
}

/// Reads the texts of the game in this language, as `sLanguage:General` names it, and then those of plugins. These are
/// the ones that are switched on, in the order of `Plugins.txt`.
///
/// Gives the paths of files that are missing or broken, too. Few plugins have such a file, so theirs may be missing.
pub(crate) fn read(files: &Files, language: &str, plugins: &[&str]) -> (Translations, Vec<String>) {
    let (mut texts, mut problems) = (Translations::default(), Vec::new());
    let game = path(language);
    match files.read(&game) {
        Ok(file) => texts.add(&file),
        Err(_) => problems.push(game),
    }
    for path in plugins.iter().filter_map(|plugin| path_for_plugin(plugin, language)) {
        if let Ok(file) = files.read(&path)
            && texts.add_for_plugin(&file).is_err()
        {
            problems.push(path);
        }
    }
    (texts, problems)
}
