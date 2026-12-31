//! Forms: everything that plugins define, such as weapons, people and places.

#![forbid(unsafe_code)]

pub mod load_order;

/// The number of a form in the running game.
///
/// Its highest byte says which plugin defined it, by the plugin's place in the
/// [load order](load_order::LoadOrder). For small plugins that byte is `FE`, and the next 12 bits say which.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct FormId(pub u32);

impl std::fmt::Debug for FormId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}

impl std::fmt::Display for FormId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:08X}", self.0)
    }
}
