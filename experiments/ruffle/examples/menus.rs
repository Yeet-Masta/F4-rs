//! Shows where the two players differ: `menus [<part of a name> [<most lines> [input]]]`. With `input`,
//! somebody clicks everywhere and uses all keys.

use f4_oracle::{
    player::{Call, Data, Input, Message},
    scaleform::{Files, MENUS},
};
use ruffle_experiment::{
    both::{Both, with_scaleform},
    compare,
    mods::GAME,
};

fn main() {
    let mut arguments = std::env::args().skip(1);
    let name = arguments.next().unwrap_or_default();
    let most = arguments.next().map_or(8, |most| most.parse().expect("a number of lines"));
    let has_input = arguments.next().is_some();
    let files = Files::open(&GAME);
    with_scaleform(&files, |scaleform| {
        for menu in MENUS.iter().filter(|menu| menu.name.contains(&name)) {
            let mut both = match Both::open_menu(scaleform, &files, menu) {
                Ok(both) => both,
                Err(error) => {
                    println!("{}: {error}", menu.name);
                    continue;
                }
            };
            both.run(30);
            report(&mut both, &format!("{} after a second", menu.name), most);
            if has_input {
                poke(&mut both, menu.object);
                report(&mut both, &format!("{} after input", menu.name), most);
            }
        }
    });
}

fn poke(both: &mut Both, object: Option<&str>) {
    const KEYS: [u32; 10] = [40, 38, 39, 37, 13, 9, 32, 65, 68, 27];
    const ACTIONS: [&str; 14] = [
        "Down",
        "Up",
        "Right",
        "Left",
        "Accept",
        "LShoulder",
        "RShoulder",
        "LTrigger",
        "RTrigger",
        "XButton",
        "YButton",
        "L3",
        "R3",
        "Cancel",
    ];
    for row in 0..9_u8 {
        for column in 0..16_u8 {
            let (x, y) = (f32::from(column) * 80.0 + 40.0, f32::from(row) * 80.0 + 40.0);
            for input in [Input::MouseMove { x, y }, Input::MouseDown { x, y }, Input::MouseUp { x, y }] {
                both.act(input);
            }
        }
    }
    for key in KEYS {
        both.act(Input::KeyDown(key));
        both.act(Input::KeyUp(key));
    }
    if let Some(object) = object {
        for action in ACTIONS {
            for is_pressed in [true, false] {
                both.call(&format!("{object}.ProcessUserEvent"), &[action.into(), Data::Bool(is_pressed)]);
                both.run(1);
            }
        }
    }
}

fn report(both: &mut Both, title: &str, most: usize) {
    let (count, differences) = both.shown();
    let [game, ruffle] = both.take_calls();
    let [only_game, only_ruffle] = compare::calls(&game, &ruffle);
    let errors = both.take_messages().map(|mut messages| {
        messages.retain(|message| matches!(message, Message::Error(_)));
        messages
    });
    println!(
        "== {title}: {count} things, {} differences, {} of them unknown, {} calls, only the game {}, only Ruffle {}, {} and {} errors",
        differences.len(),
        differences.iter().filter(|difference| difference.reason().is_none()).count(),
        game.len(),
        only_game.len(),
        only_ruffle.len(),
        errors[0].len(),
        errors[1].len(),
    );
    let short = |line: String| line.chars().take(500).collect::<String>();
    for difference in differences.into_iter().take(most) {
        println!("  {:?} {}", difference.reason(), short(difference.to_string()));
    }
    let list = |who: &str, calls: &[&Call]| {
        for call in calls.iter().take(most) {
            println!("  {who} {}", short(format!("{}{:?}", call.name, call.arguments)));
        }
    };
    list("game", &only_game);
    list("Ruffle", &only_ruffle);
    // The game's player has no texts for errors.
    let [_, mut errors] = errors;
    errors.dedup();
    for error in errors.iter().take(most) {
        println!("  {}", short(format!("{error:?}")));
    }
}
