use f4_oracle::game::{game, text};
#[test]
#[ignore]
fn dump() {
    let game = game();
    let show = |address: usize| unsafe {
        let value: *const u8 = *game.global(address + 8);
        let name: *const u8 = *game.global(address + 16);
        println!("{address:#x} {} {:?}", text(name), text(value));
    };
    for a in [0x14372f5c0, 0x143730148, 0x14372fbf0, 0x14372f650, 0x14372fce0, 0x14372fb90, 0x143730cd0, 0x14372fc38, 0x14372fcb0, 0x14372fc50, 0x14372fc20, 0x14372fba8, 0x14372fbc0, 0x14372f590, 0x14372fb78, 0x14372fc08, 0x14372fbd8, 0x14372e810, 0x143731d68, 0x143732c68, 0x143732c38, 0x143732c50, 0x1437317e0, 0x1436e4a70, 0x14372ef48, 0x143731a98, 0x143731a80, 0x143730b20, 0x143731a68, 0x1437319d8, 0x1437319f0, 0x143731a38, 0x143731a50, 0x143731990, 0x1437319a8, 0x143731a08, 0x143731a20, 0x1437319c0usize] { show(a - 8); }
    for i in 0..9 { show(unsafe { *game.global::<usize>(0x1436d2880 + i * 8) }); }
}
