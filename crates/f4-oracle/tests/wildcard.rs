//! `f4_core::wildcard` against the game.

use std::ffi::{CString, c_char};

use f4_core::wildcard::matches;
use f4_oracle::game::game;
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn matches_the_same(text in "[abC\\\\-]{0,5}", pattern in r"([ABc?*\\]|\[\^?[abC\\-]{0,4}\]|[\[\]^-]){0,5}") {
        let ours = matches(&text, &pattern);
        let [text, pattern] = [text, pattern].map(|text| CString::new(text).unwrap());
        let game = game();
        // SAFETY: the signature is that of the original.
        let theirs = unsafe {
            game.function::<unsafe extern "win64" fn(*const c_char, *const c_char, u32) -> bool>(0x1_41b4_6ab0)(
                text.as_ptr(), pattern.as_ptr(), 0,
            )
        };
        prop_assert_eq!(ours, theirs);
    }
}
