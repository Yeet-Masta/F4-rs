//! What the page with mods asks and tells the player.

use f4_core::name::Name;
use f4_world::{Message, MessageKind, Payload};

use crate::names::{GameMenu, Named};

/// Something for a message box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// What the answer is for.
    pub about: About,
    /// The text, which still has to be translated, as [`translate`] does it.
    ///
    /// [`translate`]: crate::translate::Translations::translate
    pub text: String,
}

/// What a [`Question`] is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum About {
    /// The player only has to read it.
    Notice,
    /// The list of files that are to be deleted goes on.
    MoreFiles,
    /// Delete these files?
    Delete,
    /// The game starts again, as it reads plugins only then.
    Changed,
}

impl About {
    const ALL: [Self; 4] = [Self::Notice, Self::MoreFiles, Self::Delete, Self::Changed];

    fn name(self) -> Name {
        Name::new(match self {
            Self::Notice => "ModNotice",
            Self::MoreFiles => "ModMoreFiles",
            Self::Delete => "ModDelete",
            Self::Changed => "ModsChanged",
        })
    }

    /// What the buttons say, from the first one. The translations have the texts.
    pub fn buttons(self) -> &'static [&'static str] {
        match self {
            Self::Notice | Self::Changed => &["$OK"],
            Self::MoreFiles => &["$CANCEL", "$NEXT"],
            Self::Delete => &["$No", "$Yes"],
        }
    }

    /// Whether the player wants to go on, if they chose the button with this number.
    pub(super) fn is_agreed(self, button: u32) -> bool {
        button as usize + 1 == self.buttons().len()
    }

    /// The message that brings the answer back to the menu: the number of the button that the player chose.
    pub fn answered(self, button: u32) -> Message {
        let payload = Payload::Named(self.name(), Box::new(Payload::Unsigned(button)));
        Message { menu: GameMenu::Main.name(), kind: MessageKind::Custom, payload }
    }

    /// Reads such a message.
    pub(super) fn answer(payload: &Payload) -> Option<(Self, u32)> {
        let Payload::Named(name, button) = payload else { return None };
        let Payload::Unsigned(button) = **button else { return None };
        Some((Self::ALL.into_iter().find(|about| about.name() == *name)?, button))
    }
}

/// How many files a question names at a time, as a box has room for only so many lines.
const FILES_AT_ONCE: usize = 12;

/// The question before files are deleted. It names each of them, on several pages if there are many.
pub(super) fn before_deleting(text: &str, files: &[String], page: usize) -> Question {
    let pages = files.len().div_ceil(FILES_AT_ONCE).max(1);
    // A text with two signs in front is only translated up to its first white space.
    let mut text = format!("${text}\n\n");
    let first = page * FILES_AT_ONCE;
    for file in files.iter().skip(first).take(FILES_AT_ONCE) {
        text += file;
        text.push('\n');
    }
    if pages > 1 {
        text += &format!("({} / {pages})\n", page + 1);
    }
    let about = if page + 1 < pages { About::MoreFiles } else { About::Delete };
    Question { about, text }
}

#[cfg(test)]
mod tests {
    use super::{About, before_deleting};

    #[test]
    fn answers_come_back() {
        for about in About::ALL {
            for button in 0..about.buttons().len() as u32 {
                assert_eq!(About::answer(&about.answered(button).payload), Some((about, button)));
            }
        }
        // The button that comes first deletes nothing.
        assert!(!About::Delete.is_agreed(0) && About::Delete.is_agreed(1) && About::Changed.is_agreed(0));
    }

    #[test]
    fn each_file_is_named_before_it_is_deleted() {
        let files: Vec<_> = (0..25).map(|number| format!("Data/{number}.dds")).collect();
        let pages: Vec<_> = (0..3).map(|page| before_deleting("$Sure", &files, page)).collect();
        assert_eq!(
            pages.iter().map(|page| page.about).collect::<Vec<_>>(),
            [About::MoreFiles, About::MoreFiles, About::Delete]
        );
        let named: Vec<_> =
            pages.iter().flat_map(|page| page.text.lines()).filter(|line| line.starts_with("Data")).collect();
        assert_eq!(named, files);
        assert_eq!(pages[2].text, "$$Sure\n\nData/24.dds\n(3 / 3)\n");

        let few = before_deleting("$Sure", &files[..12], 0);
        assert!(few.about == About::Delete && !few.text.contains('('));
    }
}
