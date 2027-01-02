//! Shows what the functions of `Trials.as` give in the game's player and in Ruffle.

use f4_oracle::{player::Data, scaleform::MENUS};
use ruffle_experiment::{
    both::{Both, with_scaleform},
    mods::Mods,
};

fn main() {
    let mods = Mods::trials();
    with_scaleform(&mods.files, |scaleform| {
        let menu = MENUS.iter().find(|menu| menu.name == "CursorMenu").expect("the game has a cursor");
        let mut both = Both::open_menu(scaleform, &mods.files, menu).expect("the cursor can be opened");
        both.run(3);
        let source = include_str!("../actionscript/Trials.as");
        let names = source.split("public function ").skip(1).filter_map(|rest| rest.split('(').next());
        for name in names.filter(|name| std::env::args().nth(1).is_none_or(|only| only == *name)) {
            let [game, ruffle] = both.call(&format!("root1.Trials.{name}"), &[]);
            // A list of lists is shown line by line where it differs.
            if let (Some(Data::List(game)), Some(Data::List(ruffle))) = (&game, &ruffle)
                && game.len() > 20
            {
                for (game, ruffle) in game.iter().zip(ruffle).filter(|(game, ruffle)| game != ruffle) {
                    println!("{name}:\n  {}\n  {}", short(game), short(ruffle));
                }
                continue;
            }
            println!("{name}: {game:?} {ruffle:?}");
        }
    });
}

fn short(data: &Data) -> String {
    match data {
        Data::List(items) => items.iter().map(short).collect::<Vec<_>>().join(" "),
        Data::Number(number) => format!("{number:.2}"),
        Data::Text(text) => text.clone(),
        other => format!("{other:?}"),
    }
}
