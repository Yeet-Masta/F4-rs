//! Prints values of the game's memory after its start: `peek <address> <f32|u32|i32|u8|ptr|text|setting> [count]`.
//! `setting` follows a pointer to a setting and gives its name and value.

use f4_oracle::game::{game, text};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [address, kind, count @ ..] = &args[..] else { panic!("usage: peek <address> <kind> [count]") };
    let address = usize::from_str_radix(address.trim_start_matches("0x"), 16).expect("an address in hexadecimal");
    let count = count.first().map_or(1, |count| count.parse().expect("a number"));
    let game = game();
    for index in 0..count {
        // SAFETY: a tool for looking around: a bad address ends it with a message.
        let value = unsafe {
            match kind.as_str() {
                "f32" => format!("{:?}", *game.global::<f32>(address).add(index)),
                "u32" => format!("{:#x}", *game.global::<u32>(address).add(index)),
                "i32" => format!("{}", *game.global::<i32>(address).add(index)),
                "u8" => format!("{:02x}", *game.global::<u8>(address).add(index)),
                "ptr" => format!("{:#x}", *game.global::<usize>(address).add(index)),
                "text" => text(*game.global::<*const u8>(address).add(index)),
                "setting" => match *game.global::<usize>(address).add(index) {
                    0 => "nothing".to_owned(),
                    setting => {
                        let (value, name) = (*game.global::<u32>(setting + 8), text(*game.global(setting + 16)));
                        format!("{name}={}", if name.starts_with('f') { f32::from_bits(value) } else { value as f32 })
                    }
                },
                other => panic!("no kind {other}"),
            }
        };
        print!("{value} ");
    }
    println!();
}
