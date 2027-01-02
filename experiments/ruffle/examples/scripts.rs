//! Shows where the two players differ while a made-up game fills the menus.

use f4_oracle::{
    player::{Controls, Message, Step},
    scaleform::{Files, MENUS, scripts},
};
use ruffle_experiment::{
    both::{Both, with_scaleform},
    compare,
    mods::GAME,
};

fn main() {
    let files = Files::open(&GAME);
    let scripts = [
        scripts::pipboy(Controls::MouseAndKeyboard),
        scripts::pipboy(Controls::Gamepad),
        scripts::container(),
        scripts::saves(),
        scripts::hud(),
    ];
    with_scaleform(&files, |scaleform| {
        for script in &scripts {
            let menu = MENUS.iter().find(|menu| menu.name == script.menu).expect("the menu is in the list");
            let mut both = Both::open_menu_with(scaleform, &files, menu, &script.opening).expect("it can be opened");
            let mut looks = 0;
            for step in &script.steps {
                both.step(step);
                if *step != Step::Look {
                    continue;
                }
                looks += 1;
                let (count, differences) = both.shown();
                let [game, ruffle] = both.take_calls();
                let lone = compare::calls(&game, &ruffle).map(|calls| calls.len());
                println!("== {} {looks}: {count} things, {} calls, alone {lone:?}", script.menu, game.len());
                for difference in differences.iter().filter(|difference| difference.reason().is_none()) {
                    println!("  {}", difference.to_string().chars().take(300).collect::<String>());
                }
                let [_, messages] = both.take_messages();
                for message in messages.iter().filter(|message| matches!(message, Message::Error(_))) {
                    println!("  {message:?}");
                }
            }
        }
    });
}
