//! What a terminal shows, and what can be chosen at it.

use f4_forms::{
    Forms, Link,
    activator::{MenuEntry, Terminal},
    condition::Conditions,
};

/// Something that can be chosen now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry<'a> {
    /// The terminal that has it, which scripts hear of. It is another one for what is [attached](entries).
    pub terminal: Link<Terminal>,
    /// The entry.
    pub entry: &'a MenuEntry,
}

/// The text of a terminal: the first whose conditions are true. An empty one hides those after it.
pub fn body(terminal: &Terminal, mut holds: impl FnMut(&Conditions) -> bool) -> Option<&str> {
    let text = terminal.texts.iter().find(|text| holds(&text.conditions))?;
    Some(&*text.text).filter(|text| !text.is_empty())
}

/// What can be chosen at a terminal.
///
/// `attached` are the terminals that belong to what is linked with this one in the world, such as turrets and doors, in
/// the order of the links. The first page shows their entries too, each terminal once. Other pages have none.
pub fn entries(
    forms: &Forms,
    terminal: Link<Terminal>,
    attached: impl IntoIterator<Item = Link<Terminal>>,
    mut holds: impl FnMut(&Conditions) -> bool,
) -> Vec<Entry<'_>> {
    let mut shown: Vec<Entry<'_>> = Vec::new();
    for (index, link) in std::iter::once(terminal).chain(attached).enumerate() {
        let is_there = index > 0 && shown.iter().any(|entry| entry.terminal == link);
        let Some(form) = forms.terminals.get(link.id).filter(|_| !is_there) else { continue };
        let entries = form.data.entries.iter().filter(|entry| holds(&entry.conditions));
        shown.extend(entries.map(|entry| Entry { terminal: link, entry }));
    }
    shown
}
