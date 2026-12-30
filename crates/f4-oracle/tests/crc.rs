//! `f4_core::crc` against the game.

use std::ffi::CString;

use f4_core::crc::crc32;
use f4_oracle::game::game;
use proptest::prelude::*;

/// Whether the game changes the case of letters first.
const KEEP: i32 = 0;
const LOWER: i32 = 1;
const UPPER: i32 = 2;

fn change_case(case: i32, letter: u8) -> u8 {
    match case {
        LOWER => letter.to_ascii_lowercase(),
        UPPER => letter.to_ascii_uppercase(),
        _ => letter,
    }
}

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn text(text in "[^\0]{0,40}", case in KEEP..=UPPER, limit in 0usize..50, initial: u32) {
        let game = game();
        let c_text = CString::new(text.clone()).unwrap();
        let (mut whole, mut limited) = (0, 0);
        // SAFETY: the signatures of `BSCRC32::GenerateCRC` for text, and for text of limited length.
        unsafe {
            let function: unsafe extern "win64" fn(&mut u32, *const i8, i32, u32) -> u32 = game.function(0x141b10470);
            function(&mut whole, c_text.as_ptr(), case, initial);
            let function: unsafe extern "win64" fn(&mut u32, *const i8, usize, i32, u32) -> u32 =
                game.function(0x141b10580);
            function(&mut limited, c_text.as_ptr(), limit, case, initial);
        }
        prop_assert_eq!(crc32(initial, text.bytes().map(|letter| change_case(case, letter))), whole);
        prop_assert_eq!(crc32(initial, text.bytes().map(|letter| change_case(case, letter)).take(limit)), limited);
    }

    /// The table has no letters above 127, where the game would read in front of it.
    #[test]
    #[ignore = "needs the game's executable"]
    fn text_with_a_table(text in "[\x01-\x7f]{0,40}", table: [u8; 32], limit in 0usize..50, initial: u32) {
        let game = game();
        let mut table: Vec<u8> = table.iter().cycle().take(128).copied().collect();
        table[0] = 0; // the end of the text stays the end
        let c_text = CString::new(text.clone()).unwrap();
        let mut crc = 0;
        // SAFETY: the signature of `BSCRC32::GenerateCRC` with a table.
        unsafe {
            let function: unsafe extern "win64" fn(&mut u32, *const i8, usize, *const u8, u32) -> u32 =
                game.function(0x141b106b0);
            function(&mut crc, c_text.as_ptr(), limit, table.as_ptr(), initial);
        }
        let replaced = text.bytes().take(limit).map(|letter| table[usize::from(letter)]).take_while(|&letter| letter != 0);
        prop_assert_eq!(crc32(initial, replaced), crc);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn data(data: Vec<u8>, number: u32, long_number: u64, initial: u32) {
        let game = game();
        let (mut of_data, mut of_number, mut of_long_number) = (0, 0, 0);
        // SAFETY: the signatures of `BSCRC32::GenerateCRC` for bytes and for numbers of 4 and 8 bytes.
        unsafe {
            let function: unsafe extern "win64" fn(&mut u32, *const u8, u32, u32) = game.function(0x141b10740);
            function(&mut of_data, data.as_ptr(), data.len() as u32, initial);
            let function: unsafe extern "win64" fn(&mut u32, u32, u32) = game.function(0x141b107a0);
            function(&mut of_number, number, initial);
            let function: unsafe extern "win64" fn(&mut u32, u64, u32) = game.function(0x141b10830);
            function(&mut of_long_number, long_number, initial);
        }
        prop_assert_eq!(crc32(initial, data), of_data);
        prop_assert_eq!(crc32(initial, number.to_le_bytes()), of_number);
        prop_assert_eq!(crc32(initial, long_number.to_le_bytes()), of_long_number);
    }
}
