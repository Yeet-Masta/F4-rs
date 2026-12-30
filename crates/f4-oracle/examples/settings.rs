//! Lists the settings of the game after its start: collection, name, value.

use f4_oracle::game::{game, text};

/// The virtual function tables of the kinds of settings.
const COLLECTIONS: [(usize, &str); 4] =
    [(0x142c4a918, "game"), (0x142c4a930, "ini"), (0x142c556f0, "prefs"), (0x142d3d260, "registry")];

fn main() {
    let game = game();
    // SAFETY: a setting is its table, its value and its name. The addresses span the game's `.data`.
    unsafe {
        for address in (0x142e0a000..0x1467a0000).step_by(8) {
            let table = *game.global::<usize>(address);
            let Some((_, collection)) = COLLECTIONS.iter().find(|(known, _)| *known == table) else { continue };
            let name = text(*game.global::<*const u8>(address + 16));
            let value = match name.bytes().next() {
                Some(b'f') => format!("{:?}", *game.global::<f32>(address + 8)),
                Some(b's' | b'S') => format!("{:?}", text(*game.global::<*const u8>(address + 8))),
                Some(b'i') => format!("{}", *game.global::<i32>(address + 8)),
                Some(b'b' | b'c' | b'h') => format!("{}", *game.global::<u8>(address + 8)),
                _ => format!("{:#x}", *game.global::<u32>(address + 8)),
            };
            println!("{collection}\t{address:#x}\t{name}\t{value}");
        }
    }
}
