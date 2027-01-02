//! Our menus work with movies in our player as they do in the game's own.

#[path = "../../../../experiments/ruffle/src/compare.rs"]
mod compare;
mod talk;

use std::{collections::BTreeSet, sync::Arc};

use f4_flash::{Flash, Message, Wanted};
use f4_oracle::{
    game::game,
    player::{self, Call, Data, Opening, Shown, Step},
    scaleform::{self, FRAME, Files, MENUS, Menu, Scaleform},
};
use f4_ui::movie::Nobody;

use self::talk::Talk;

const ARCHIVES: [&str; 2] = ["Fallout4 - Interface.ba2", "DLCRobot - Main.ba2"];

/// Opens a movie in our player and waits for its first frame.
fn open(files: &Files, path: &str) -> Flash {
    const MOST_ATTEMPTS: u32 = 10;

    let mut movie = Flash::open(path, &files.read(path).unwrap()).unwrap();
    for _ in 0..MOST_ATTEMPTS {
        f4_ui::Movie::advance(&mut movie, 0.0, &mut Nobody);
        if movie.frame().is_some() {
            return movie;
        }
        answer(files, &mut movie);
    }
    panic!("{path} does not begin")
}

/// Gives a movie the files that it asks for.
fn answer(files: &Files, movie: &mut Flash) {
    for request in movie.take_requests() {
        let contents = match request.wanted() {
            Wanted::File(path) => files.read(path),
            Wanted::Picture(_) => None,
        };
        request.answer(contents);
    }
}

fn names_in(data: &Data, names: &mut BTreeSet<String>) {
    match data {
        Data::List(items) => items.iter().for_each(|item| names_in(item, names)),
        Data::Object(variables) => {
            for (name, value) in variables {
                names.insert(name.clone());
                names_in(value, names);
            }
        }
        _ => {}
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn explore() {
    let files = Files::open(&ARCHIVES);
    game().with_scaleform(files.clone(), |scaleform| {
        for menu in &MENUS {
            let functions = scaleform.functions(menu).to_vec();
            let Ok(mut theirs) = scaleform.open_menu(menu) else {
                println!("no {}", menu.name);
                continue;
            };
            for _ in 0..30 {
                theirs.advance(FRAME);
            }
            let calls = theirs.take_calls();
            let mut names = BTreeSet::new();
            calls.iter().flat_map(|c| &c.arguments).for_each(|d| names_in(d, &mut names));
            let messages = theirs.take_messages();
            let shown = theirs.shown().unwrap();
            drop(theirs);
            let movie = open(&files, menu.movie);
            let mut ours = Talk::open(movie, menu, &functions, &Opening::default(), names);
            for _ in 0..30 {
                answer(&files, &mut ours.movie);
                ours.advance(FRAME);
            }
            let our = ours.shown();
            let d = compare::shown(&shown, &our);
            println!("== {} {} things, {} differences", menu.name, shown.count(), d.len());
            for d in d.iter().filter(|d| d.reason().is_none()).take(6) {
                println!("   {d}");
            }
            let oc = ours.take_calls();
            let [a, b] = compare::calls(&calls, &oc);
            println!("   calls {} {} lone {:?} {:?}", calls.len(), oc.len(), a, b);
            println!("   theirs {:?}\n   ours {:?}", messages, ours.movie.take_messages());
        }
    });
}
