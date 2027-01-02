//! What plugins do to the player's keys.

use super::remap::Remapping;

impl Remapping {
    /// Does not wait for a key any more, because the menu that asked for one is gone. All actions keep their keys.
    pub fn stop(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::*;

    #[test]
    fn nobody_waits_after_the_end() {
        let mut remapping = Remapping::default();
        remapping.start(Name::new("Forward"));
        assert!(remapping.is_waiting());
        remapping.stop();
        assert!(!remapping.is_waiting());
    }
}
