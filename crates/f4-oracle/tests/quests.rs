//! Quests here and in the game.
use f4_oracle::{
    game::{game, text},
    records::GameForm,
};
#[test]
#[ignore = "x"]
fn dump() {
    let game = game();
    let manager = unsafe { game.function::<unsafe extern "win64" fn() -> usize>(0x1_4038_ad70)() };
    for event in unsafe { GameForm { address: manager }.array::<[usize; 5]>(0) } {
        let t = |a: usize| unsafe { text(a as *const u8) };
        println!(
            "{:?} {:?} {}",
            String::from_utf8_lossy(&(event[0] as u32).to_le_bytes()),
            t(event[2]),
            event[4] & 255
        );
        for m in unsafe { GameForm { address: event[1] }.array::<[usize; 3]>(0) } {
            println!(
                "    {} {:?} {:?}",
                m[0] as u32,
                String::from_utf8_lossy(&((m[0] >> 32) as u32).to_le_bytes()),
                t(m[1])
            );
        }
    }
}
