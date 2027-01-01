//! Where the plugins of a save are in today's load order.

use f4_formats::reader::text;
use f4_forms::{
    FormId,
    load_order::{LoadOrder, Slot},
};

use crate::FormNumbers;

/// The highest byte of the forms of small plugins.
const SMALL: u32 = 0xfe;
/// The highest byte of forms that the game itself made, which belong to no plugin.
const CREATED: u32 = 0xff;

/// The plugins of a save, each with its place in the load order of today.
///
/// Between saving and loading, plugins can be added, removed and moved, and made small or ordinary. The numbers in a
/// save are those of the time when it was written, so they have to be [converted](Self::convert) first.
#[derive(Clone, Debug, Default)]
pub struct SavedPlugins {
    /// By the highest byte of the numbers in the save. A plugin that is not loaded any more has no slot.
    plugins: Vec<Option<Slot>>,
    /// The same for small plugins, by the 12 bits below that byte.
    small_plugins: Vec<Option<Slot>>,
}

impl SavedPlugins {
    /// Looks up the plugins that a save names. Whether letters are large or small does not matter.
    pub fn new(plugins: &[&[u8]], small_plugins: &[&[u8]], today: &LoadOrder) -> Self {
        let slot = |name: &&[u8]| {
            let name = text(name);
            today.plugins().iter().find(|plugin| plugin.name.eq_ignore_ascii_case(&name)).map(|plugin| plugin.slot)
        };
        Self { plugins: plugins.iter().map(slot).collect(), small_plugins: small_plugins.iter().map(slot).collect() }
    }

    /// The number that a form of the save has today, or nothing if its plugin is gone.
    ///
    /// Forms that the game made keep their numbers.
    ///
    /// If a small plugin became an ordinary one, the original leaves its old place among the small ones in the number
    /// and finds no form, unless it was the first of them. Here the form is found.
    pub fn convert(&self, saved: FormId) -> Option<FormId> {
        let (slot, number) = match saved.0 >> 24 {
            CREATED => return Some(saved),
            SMALL => (self.small_plugins.get((saved.0 >> 12 & 0xfff) as usize), saved.0 & 0xfff),
            plugin => (self.plugins.get(plugin as usize), saved.0 & 0xff_ffff),
        };
        Some((*slot?)?.form_id(number))
    }

    /// Converts the list of forms of a save, or its list of worlds.
    ///
    /// A form whose plugin is gone becomes no form, but keeps its place: the save names all others by theirs. As the
    /// next save has this list too, such a form stays gone even if its plugin comes back.
    pub fn convert_all(&self, numbers: &[u32]) -> FormNumbers {
        FormNumbers::new(numbers.iter().map(|&number| self.convert(FormId(number)).unwrap_or_default()).collect())
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use f4_formats::plugin::Header;
    use f4_forms::{
        FormId,
        load_order::{Found, LoadOrder},
    };

    use super::SavedPlugins;
    use crate::Reader;

    /// A load order of these plugins, where `.esl` are small.
    fn load_order(names: &[&str]) -> LoadOrder {
        let found = names.iter().map(|&name| Found {
            name: name.to_owned(),
            written: SystemTime::UNIX_EPOCH,
            header: Header { version: 1.0, ..Header::default() },
        });
        let chosen: String = names.iter().map(|name| format!("*{name}\n")).collect();
        LoadOrder::new(found.collect(), &[], &chosen).unwrap()
    }

    #[test]
    fn forms_move_with_their_plugins() {
        let today = load_order(&["Fallout4.esm", "New.esm", "B.esm", "A.esm", "New.esl", "D.esl"]);
        let saved =
            SavedPlugins::new(&[b"Fallout4.esm", b"a.ESM", b"Gone.esm", b"B.esm"], &[b"Gone.esl", b"D.esl"], &today);
        let convert = |number| saved.convert(FormId(number)).map(|form| form.0);

        assert_eq!(convert(0x0000_0014), Some(0x0000_0014));
        assert_eq!(convert(0x01ab_cdef), Some(0x03ab_cdef));
        assert_eq!(convert(0x0200_0800), None);
        assert_eq!(convert(0x0300_0800), Some(0x0200_0800));
        assert_eq!(convert(0x0400_0800), None, "a plugin that the save does not have");
        assert_eq!(convert(0xfe00_0800), None);
        assert_eq!(convert(0xfe00_1fff), Some(0xfe00_1fff));
        assert_eq!(convert(0xfe00_2800), None, "a small plugin that the save does not have");
        assert_eq!(convert(0xff00_0801), Some(0xff00_0801));
    }

    #[test]
    fn forms_are_found_if_their_plugin_became_small_or_ordinary() {
        let today = load_order(&["Fallout4.esm", "Ordinary.esm", "New.esl", "Small.esl"]);
        let saved = SavedPlugins::new(&[b"Fallout4.esm", b"Small.esl"], &[b"A.esl", b"B.esl", b"Ordinary.esm"], &today);
        assert_eq!(saved.convert(FormId(0xfe00_2801)), Some(FormId(0x0100_0801)));
        assert_eq!(saved.convert(FormId(0x0100_0801)), Some(FormId(0xfe00_1801)));
    }

    #[test]
    fn there_can_be_more_small_plugins_than_a_byte_counts() {
        let mut small_plugins = vec![&b"Gone.esl"[..]; 0xfff];
        small_plugins.push(b"Last.esl");
        let saved = SavedPlugins::new(&[], &small_plugins, &load_order(&["Fallout4.esm", "Last.esl"]));
        assert_eq!(saved.convert(FormId(0xfeff_f801)), Some(FormId(0xfe00_0801)));
        assert_eq!(saved.convert(FormId(0xfe0f_f801)), None);
    }

    #[test]
    fn forms_that_are_gone_keep_their_places() {
        let today = load_order(&["Fallout4.esm", "B.esm"]);
        let saved = SavedPlugins::new(&[b"Fallout4.esm", b"Gone.esm", b"B.esm"], &[], &today);
        let numbers = saved.convert_all(&[0x0100_0800, 0x0200_0800, 0xff40_0000]);
        assert_eq!(numbers.numbers(), [0, 0x0100_0800, 0xff40_0000].map(FormId));
        // What the save calls the second form is the same one under its new number.
        assert_eq!(Reader::new(&[0, 0, 2], &numbers, 68).form().unwrap(), FormId(0x0100_0800));
    }
}
