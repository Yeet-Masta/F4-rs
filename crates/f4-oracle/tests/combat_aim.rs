use f4_oracle::game::{game, text};
#[test]
#[ignore = "x"]
fn dump() {
    let game = game();
    for address in (0x1_436c_b000usize..0x1_4673_7000).step_by(8) {
        unsafe {
            let table = *game.global::<usize>(address);
            let kind = match table {
                0x1_42c4_a918 => "Game",
                0x1_42c4_a930 => "Ini",
                0x1_42c5_56f0 => "Prefs",
                _ => continue,
            };
            let name = text(*game.global(address + 16));
            let bits = *game.global::<u32>(address + 8);
            println!("SET\t{address:x}\t{kind}\t{name}\t{}\t{}", f32::from_bits(bits), bits);
        }
    }
    println!("GRAV {}", unsafe { *game.global::<f32>(0x1_45ad_87c0) });
}
