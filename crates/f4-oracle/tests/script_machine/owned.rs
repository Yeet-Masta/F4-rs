//! The scripts of the owner's game: all are linked, and many of their functions run.

use std::collections::{HashMap, HashSet};

use f4_core::name::Name;
use f4_formats::script::{Access, Function, FunctionKind, Object, Operation, Script, Value};
use f4_oracle::{
    data,
    game::{Game, game},
};

use super::both::{Argument, Both};

/// All compiled scripts in the archives, by class. What is in several archives is taken from the first one.
fn scripts() -> Vec<(String, Vec<u8>)> {
    let mut found = HashMap::new();
    for (_, archive) in data::archives() {
        for entry in archive.entries() {
            let path = data::path_of(entry).to_lowercase().replace('\\', "/");
            if path.ends_with(".pex") {
                let data = archive.read(entry).unwrap();
                let class = Script::read(&data).unwrap().objects[0].name.to_lowercase();
                found.entry(class).or_insert(data);
            }
        }
    }
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort();
    assert!(found.len() > 3000, "only {} scripts", found.len());
    found
}

#[test]
#[ignore = "needs the game's executable and files"]
fn every_script_links() {
    let scripts = scripts();
    let mut game = game();
    let mut both = Both::new(&mut game, scripts.clone(), &[]);
    let (mut differences, mut unusable) = (Vec::new(), Vec::new());
    for (class, _) in &scripts {
        match both.link(class) {
            Ok(true) => {}
            Ok(false) => unusable.push(class),
            Err(difference) => differences.push(difference),
        }
    }
    println!("{} scripts; not usable: {unusable:#?}", scripts.len());
    assert!(differences.is_empty(), "{} differ:\n{}", differences.len(), differences.join("\n"));
}
