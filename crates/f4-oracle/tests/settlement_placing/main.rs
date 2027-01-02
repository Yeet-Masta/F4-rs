//! Building: things of the owner stand, snap and fall at the same places as in the game.
#[test]
#[ignore = "probe"]
fn probe() {
    let game = f4_oracle::game::game();
    for address in (0x1_436c_b000_usize..0x1_4673_7000).step_by(8) {
        unsafe {
            let table = *game.global::<usize>(address);
            if ![0x1_42c4_a918, 0x1_42c4_a930, 0x1_42c5_56f0].contains(&table) { continue }
            let name = f4_oracle::game::text(*game.global(address + 16));
            if name.contains("orkshop") || name.contains("PushAway") || name.contains("BuildArea") {
                let bits = *game.global::<u32>(address + 8);
                println!("{address:#x} {table:#x} {name} {} {}", f32::from_bits(bits), bits);
            }
        }
    }
}
