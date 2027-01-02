//! Shows where the two players differ in the menus of FallUI's HUD:
//! `fallui <menu> [extender] [framework] [layout=<name>] [trace] [?<path>]`.
//! With `?`, a variable of both players is shown.

use f4_oracle::{
    player::{Action, Answers, Data, Message, Opening, Step, Target},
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
        for path in arguments.iter().filter_map(|argument| argument.strip_prefix("watch=")) {
            for _ in 0..90 {
                both.run_frames_of(1.0 / 60.0, 2);
                let [game, ruffle] = both.variable(path);
                print!("{} ", if game == ruffle { format!("{game:?}") } else { format!("{game:?}/{ruffle:?}") });
            }
            println!();
        }
        both.run_frames_of(1.0 / 60.0, 180);
        for path in arguments.iter().filter_map(|argument| argument.strip_prefix('?')) {
            let [game, ruffle] =
                both.variable(path).map(|data| format!("{data:?}").chars().take(300).collect::<String>());
            println!("{path}\n  {game}\n  {ruffle}");
        }
        if has("message") {
            let messages = Target::movie("root1.HUDNotificationsGroup_mc.Messages_mc");
            let message = Data::New {
                class: "HUDMessageItemData".to_owned(),
                arguments: vec!["Stimpak added.".into(), false.into(), false.into()],
            };
            both.step(&Step::Game(Action::set(messages.clone(), [("visible", true.into())])));
            both.step(&Step::Game(Action::call(messages.clone().at("MessageArray"), "push", vec![message])));
            for frame in 0..50 {
                both.step(&Step::Game(Action::call(messages.clone(), "Update", Vec::new())));
                both.run_frames_of(1.0 / 60.0, 1);
                let shown = [both.game.shown().unwrap(), both.ruffle.shown()].map(|shown| {
                    let shown = shown.find("root1.HUDNotificationsGroup_mc.Messages_mc").unwrap();
                    shown
                        .children
                        .iter()
                        .map(|child| format!("{} {:?} {}", child.class, child.frame, child.place.alpha))
                        .collect::<Vec<_>>()
                });
                println!("{frame} {shown:?}");
            }
        }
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
