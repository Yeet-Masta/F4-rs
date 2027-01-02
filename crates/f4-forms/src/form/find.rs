//! What the number of a form says, and finding forms by text.

use f4_core::name::Name;

use crate::{
    FormId, Forms,
    load_order::{Plugin, Slot},
};

impl FormId {
    /// The bits that are the same in every game, whatever plugins there are, unless the plugin is small.
    pub(super) const IN_PLUGIN: u32 = 0x00FF_FFFF;
    /// The first number of a plugin's own forms.
    pub(super) const FIRST_OF_PLUGIN: u32 = 0x800;

    /// Whether the game made the form while it ran.
    pub fn is_made(self) -> bool {
        self.0 >= 0xFF00_0000
    }

    /// Whether the game itself has the form, such as the player, and plugins only change it.
    pub fn is_built_in(self) -> bool {
        (1..Self::FIRST_OF_PLUGIN).contains(&self.0)
    }

    /// The number without the byte that says which plugin has the form.
    pub fn in_plugin(self) -> u32 {
        self.0 & Self::IN_PLUGIN
    }

    /// The plugin whose numbers this one is among. Forms of the game itself belong to the first plugin.
    pub fn plugin(self, plugins: &[Plugin]) -> Option<&Plugin> {
        let [highest, second, third, _] = self.0.to_be_bytes();
        let slot = match highest {
            0xFE => Slot::Small(u16::from_be_bytes([second, third]) >> 4),
            _ => Slot::Normal(highest),
        };
        plugins.iter().find(|plugin| plugin.slot == slot)
    }
}

impl Forms {
    /// Finds a form by its name, or by its number in hexadecimal digits. Spaces around it do not matter.
    ///
    /// The name of a plugin and `separator` can stand in front, as in `DLCCoast.esm|4F21`. The number is then the one
    /// that the form has in this plugin. What has a name that is also a number is found by the name.
    pub fn find(&self, text: &str, separator: char, plugins: &[Plugin]) -> Option<FormId> {
        let (plugin, form) = match text.split_once(separator) {
            Some((plugin, form)) => (Some(trim(plugin)), trim(form)),
            None => (None, trim(text)),
        };
        if let Some(named) = (!form.is_empty()).then(|| self.named(Name::new(form))).flatten() {
            return Some(named);
        }
        let number = hexadecimal(form).filter(|&number| number != 0)?;
        let id = match plugin {
            Some(name) => plugins.iter().find(|plugin| plugin.name.eq_ignore_ascii_case(name))?.slot.form_id(number),
            None => FormId(number),
        };
        self.type_of(id).map(|_| id)
    }
}

/// The text without what the game cuts off at both ends. Other characters that count as spaces in C stay.
fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r'])
}

/// Reads a number as `strtoul` does: with a sign or `0x` in front if there is one. What is too large becomes the
/// largest.
fn hexadecimal(text: &str) -> Option<u32> {
    let text = text.trim_start_matches([' ', '\t', '\n', '\x0B', '\x0C', '\r']);
    let (is_negative, digits) = match text.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let digits = digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X")).unwrap_or(digits);
    if digits.is_empty() || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    // Only the digits after the zeros count.
    let digits = digits.trim_start_matches('0');
    match u32::from_str_radix(digits, 16) {
        Ok(number) if is_negative => Some(number.wrapping_neg()),
        Ok(number) => Some(number),
        Err(_) => Some(if digits.is_empty() { 0 } else { u32::MAX }),
    }
}

#[cfg(test)]
mod tests {
    use f4_formats::plugin::Header;

    use super::{FormId, Plugin, Slot, hexadecimal};
    use crate::{
        FormType,
        keyword::Keyword,
        made_up::{forms, record},
    };

    fn plugin(name: &str, slot: Slot) -> Plugin {
        Plugin { name: name.to_owned(), header: Header::default(), slot, masters: Vec::new() }
    }

    #[test]
    fn numbers_say_who_has_the_form() {
        let plugins = [plugin("a", Slot::Normal(0)), plugin("b", Slot::Normal(1)), plugin("c", Slot::Small(0x123))];
        let name = |id| FormId(id).plugin(&plugins).map(|plugin| &*plugin.name);
        let ids = [0x14, 0x0100_0800, 0xFE12_3800, 0xFE12_4800, 0xFF00_0800];
        assert_eq!(ids.map(name), [Some("a"), Some("b"), Some("c"), None, None]);
        assert_eq!(
            [0, 1, 0x7FF, 0x800, 0x0100_0001].map(|id| FormId(id).is_built_in()),
            [false, true, true, false, false]
        );
        assert_eq!([0xFEFF_FFFF, 0xFF00_0000].map(|id| FormId(id).is_made()), [false, true]);
    }

    #[test]
    fn forms_are_found_by_text() {
        let named = |id, name: &str| record(Keyword::TAG, id, &[(b"EDID", format!("{name}\0").into_bytes())]);
        let forms = forms(&[named(0x801, "First"), named(0x802, "801"), named(0xABC, "Third")]);
        let plugins = [plugin("Main.esm", Slot::Normal(0)), plugin("Other.esp", Slot::Normal(1))];
        let find = |text| forms.find(text, '|', &plugins).map(|id| id.0);
        assert_eq!(find(" first\t"), Some(0x801));
        // A name counts more than a number, and than the plugin.
        assert_eq!(find("801"), Some(0x802));
        assert_eq!(find("Nobody|First"), Some(0x801));
        assert_eq!(find("main.esm | 0x0Abc "), Some(0xABC));
        assert_eq!(find("Main.esm|07000ABC"), Some(0xABC));
        for text in ["", "|", "Other.esp|ABC", "Nobody|ABC", "ABC x", "ABD", "0"] {
            assert_eq!(find(text), None, "{text}");
        }
    }

    #[test]
    fn numbers_are_read_as_in_c() {
        let texts = ["0", "+1f", "-1", "0XfFfFfFfF", "123456789", "-123456789", "0000000012", "0x", "g", "+-1"];
        let numbers = [0, 0x1F, u32::MAX, u32::MAX, u32::MAX, u32::MAX, 0x12].map(Some);
        assert_eq!(texts.map(hexadecimal)[..7], numbers);
        assert_eq!(texts.map(hexadecimal)[7..], [None; 3]);
    }
}
