//! Keys by their numbers in Flash.

use ruffle_core::events::{KeyDescriptor, KeyLocation, LogicalKey, NamedKey, PhysicalKey};

/// The key with a number, as far as menus use it.
pub fn key(number: u32) -> KeyDescriptor {
    let logical_key = match number {
        8 => LogicalKey::Named(NamedKey::Backspace),
        9 => LogicalKey::Named(NamedKey::Tab),
        13 => LogicalKey::Named(NamedKey::Enter),
        16 => LogicalKey::Named(NamedKey::Shift),
        17 => LogicalKey::Named(NamedKey::Control),
        27 => LogicalKey::Named(NamedKey::Escape),
        33 => LogicalKey::Named(NamedKey::PageUp),
        34 => LogicalKey::Named(NamedKey::PageDown),
        35 => LogicalKey::Named(NamedKey::End),
        36 => LogicalKey::Named(NamedKey::Home),
        37 => LogicalKey::Named(NamedKey::ArrowLeft),
        38 => LogicalKey::Named(NamedKey::ArrowUp),
        39 => LogicalKey::Named(NamedKey::ArrowRight),
        40 => LogicalKey::Named(NamedKey::ArrowDown),
        46 => LogicalKey::Named(NamedKey::Delete),
        32 | 48..=57 | 65..=90 => LogicalKey::Character(char::from(number as u8).to_ascii_lowercase()),
        _ => LogicalKey::Unknown,
    };
    KeyDescriptor { physical_key: PhysicalKey::Unknown, logical_key, key_location: KeyLocation::Standard }
}
