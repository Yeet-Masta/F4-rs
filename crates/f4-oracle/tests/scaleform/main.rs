//! The game's own player of Flash movies.

use f4_oracle::{
    game::game,
    scaleform::{Files, MENUS},
};

#[test]
#[ignore = "needs the game's executable and archives"]
fn look() {
    let only = std::env::var("ONLY").unwrap_or_default();
    let files = Files::open(&["Fallout4 - Interface.ba2", "DLCRobot - Main.ba2"]);
    game().with_scaleform(files, |scaleform| {
        for menu in MENUS.iter().filter(|menu| menu.name.contains(&only)) {
            eprintln!("== {} {:?}", menu.name, scaleform.functions(menu));
            match scaleform.open_menu(menu) {
                Err(error) => eprintln!("   {error:?}"),
                Ok(mut movie) => {
                    for _ in 0..30 {
                        movie.advance(1.0 / 30.0);
                    }
                    eprintln!(
                        "   object {:?} shown {:?}",
                        menu.object.map(|path| movie.variable(path)),
                        movie.shown().map(|s| s.count())
                    );
                    for call in movie.take_calls() {
                        eprintln!("   call {call:?}");
                    }
                    for m in movie.take_messages() {
                        eprintln!("   says {m}");
                    }
                    for m in movie.take_requests() {
                        eprintln!("   file {m:?}");
                    }
                    if !only.is_empty() {
                        eprintln!("{:#?}", movie.shown());
                    }
                }
            }
        }
    });
}
