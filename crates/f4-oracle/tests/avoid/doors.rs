//! Doors for both programs.

use super::original::Address;

/// The game's `BSPathingDoor` with a number, which is always the same one.
pub fn object_of(_: u32) -> Address {
    std::ptr::null_mut()
}
