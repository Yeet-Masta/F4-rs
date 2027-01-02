//! How somebody fights.

use std::{
    cell::RefCell,
    ffi::{CStr, c_char},
};

use f4_forms::{FormType, combat::CombatStyle};
use f4_oracle::game::game;

use crate::{read, records};

thread_local! {
    /// What the game has written into each of the three columns.
    static COLUMNS: RefCell<[Vec<String>; 3]> = RefCell::default();
}

unsafe extern "win64" fn skip(_: usize, column: u32, lines: u32) {
    COLUMNS.with_borrow_mut(|columns| columns[column as usize].extend((0..lines).map(|_| String::new())));
}

unsafe extern "win64" fn print(
    _: usize,
    column: u32,
    lines: u32,
    format: *const c_char,
    name: *const c_char,
    number: f64,
) {
    assert_eq!(lines, 1);
    // SAFETY: the game gives a format, and behind it a text and a number if the format has them.
    let text = unsafe {
        let format = CStr::from_ptr(format).to_str().unwrap();
        let name = if format.contains("%s") { CStr::from_ptr(name).to_str().unwrap() } else { "" };
        format.replacen("%s", name, 1).replacen("%.2f", &format!("{number:.2}"), 1)
    };
    COLUMNS.with_borrow_mut(|columns| columns[column as usize].push(text));
}

/// A number of a style.
type Number = fn(&CombatStyle) -> f32;

/// The numbers that the game has a function for, with its address.
#[rustfmt::skip]
const NUMBERS: [(usize, Number); 34] = [
    (0x1_4030_e920, |style| style.general.offensive),
    (0x1_4030_e930, |style| style.general.defensive),
    (0x1_4030_e940, |style| style.general.group_offensive),
    (0x1_4030_e950, |style| style.general.avoid_threat_chance),
    (0x1_4030_e960, |style| style.general.dodge_threat_chance),
    (0x1_4030_e970, |style| style.general.evade_threat_chance),
    (0x1_4030_e980, |style| style.general.melee),
    (0x1_4030_e990, |style| style.general.ranged),
    (0x1_4030_e9a0, |style| style.general.magic),
    (0x1_4030_e9b0, |style| style.general.shout),
    (0x1_4030_e9c0, |style| style.general.unarmed),
    (0x1_4030_e9d0, |style| style.general.staff),
    (0x1_4030_e9e0, |style| style.melee.attack_incapacitated),
    (0x1_4030_e9f0, |style| style.melee.attack_when_incapacitated),
    (0x1_4030_ea00, |style| style.melee.power_attack_incapacitated),
    (0x1_4030_ea10, |style| style.melee.power_attack_blocking),
    (0x1_4030_ea20, |style| style.melee.bash),
    (0x1_4030_ea30, |style| style.melee.bash_recoiled),
    (0x1_4030_ea40, |style| style.melee.bash_attack),
    (0x1_4030_ea50, |style| style.melee.bash_power_attack),
    (0x1_4030_ea60, |style| style.melee.block_when_incapacitated),
    (0x1_4030_ea70, |style| style.melee.special_attack),
    (0x1_4030_ea80, |style| style.accuracy),
    (0x1_4030_ea90, |style| style.close.circle),
    (0x1_4030_eaa0, |style| style.close.fallback),
    (0x1_4030_eab0, |style| style.close.flank_distance),
    (0x1_4030_eac0, |style| style.close.flank_variance),
    (0x1_4030_ead0, |style| style.close.stalk_time),
    (0x1_4030_eae0, |style| style.far.strafe),
    (0x1_4030_eaf0, |style| style.far.adjust_range),
    (0x1_4030_eb00, |style| style.far.crouch),
    (0x1_4030_eb10, |style| style.far.wait),
    (0x1_4030_eb20, |style| style.far.range),
    (0x1_4030_eb30, |style| style.cover_distance),
];

#[test]
#[ignore = "needs the game's executable and files"]
fn combat_styles_say_the_same() {
    const DESCRIBE: usize = 0x1_4030_f3e0;
    let game = game();
    let mut functions = [0_usize; 7];
    functions[2] = skip as *const () as usize;
    functions[6] = print as *const () as usize;
    let output = [functions.as_ptr()];
    let records = records(CombatStyle::TAG);
    for (_, version, data) in records {
        // The same with other numbers, so that no two are alike.
        let mut changed = data.clone();
        if let Some(place) = changed.windows(4).position(|tag| tag == b"CSGD") {
            for (number, bytes) in (0_u16..).zip(changed[place + 6..].as_chunks_mut::<4>().0.iter_mut().take(12)) {
                *bytes = (f32::from(number) * 1.25 - 3.0).to_le_bytes();
            }
        }
        for data in [data, &changed] {
            let theirs = game.load_form(CombatStyle::TAG, *version, data);
            let ours = read::<CombatStyle>(*version, data);
            for (address, number) in NUMBERS {
                // SAFETY: the signature of the original's functions.
                let theirs =
                    unsafe { game.function::<unsafe extern "win64" fn(usize) -> f32>(address)(theirs.address) };
                assert_eq!(number(&ours.data).to_bits(), theirs.to_bits(), "{address:#x}");
            }
            COLUMNS.take();
            // SAFETY: the signature of `DisplayDebugText`, which calls the two functions of the output.
            unsafe {
                let describe: unsafe extern "win64" fn(usize, *const *const usize) = game.function(DESCRIBE);
                describe(theirs.address, output.as_ptr());
            }
            // Forms of this type forget their names in the original.
            assert_eq!(ours.data.describe(""), COLUMNS.take());
        }
    }
    println!("{} combat styles", records.len());
}
