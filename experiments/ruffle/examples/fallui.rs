//! Shows where the two players differ in the menus of FallUI's HUD:
//! `fallui <menu> [extender] [framework] [layout=<name>] [trace]`.

use f4_oracle::{
    player::{Answers, Data, Message, Opening},
    scaleform::{MENUS, scripts},
};
use ruffle_experiment::{
    both::{Both, with_scaleform},
    compare,
    mods::{FallUi, Mods},
};

fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let has = |name: &str| arguments.iter().any(|argument| argument == name);
    let layout = arguments.iter().find_map(|argument| argument.strip_prefix("layout="));
    let mods = Mods::fallui(&FallUi { layout, has_framework: has("framework") });
    let listing = Answers::always("f4se.GetDirectoryListing", Data::List(Vec::new()));
    let opening = Opening {
        extender: has("extender").then(|| scripts::f4se(Data::from([]))),
        answers: vec![listing],
        ..Opening::default()
    };
    with_scaleform(&mods.files, |scaleform| {
        let menu = MENUS.iter().find(|menu| menu.name == arguments[0]).expect("there is such a menu");
        let mut both = match Both::open_menu_with(scaleform, &mods.files, menu, &opening) {
            Ok(both) => both,
            Err(error) => return println!("{error}"),
        };
        both.run(90);
        let (count, differences) = both.shown();
        println!("{count} things, {} differences", differences.len());
        for difference in differences.iter().filter(|difference| difference.reason().is_none()).take(40) {
            println!("  {difference}");
        }
        println!("files {:#?}", both.take_files());
        let [game, ruffle] = both.take_calls();
        println!("{} and {} calls, alone {:?}", game.len(), ruffle.len(), compare::calls(&game, &ruffle));
        for (name, messages) in ["the game", "Ruffle"].iter().zip(both.take_messages()) {
            for message in messages.iter().filter(|message| has("trace") || !matches!(message, Message::Trace(_))) {
                println!("{name}: {}", format!("{message:?}").chars().take(300).collect::<String>());
            }
        }
    });
}
