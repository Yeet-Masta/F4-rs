//! Compiled scripts of the owner's `Data` folder, and the operations against the game.

use std::fs;

use f4_formats::script::{Operation, Script};
use f4_oracle::{
    data::{check_archived, folder},
    game::{game, text},
};
use walkdir::WalkDir;

#[test]
#[ignore = "needs the game's files"]
fn every_script_can_be_read() {
    let check = |contents: &[u8]| {
        let script = Script::read(contents).map_err(|error| error.to_string())?;
        if script.objects.len() == 1 { Ok(()) } else { Err(format!("{} classes", script.objects.len())) }
    };
    let count = check_archived(".pex", |_, contents| check(&contents));
    assert!(count >= 10_271, "only {count} scripts");

    // Some also lie in the folder itself.
    let loose = WalkDir::new(folder().join("Scripts")).follow_links(true).into_iter().filter_map(Result::ok);
    for script in loose.filter(|file| file.path().extension().is_some_and(|found| found == "pex")) {
        check(&fs::read(script.path()).unwrap()).unwrap_or_else(|error| panic!("{}: {error}", script.path().display()));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn operations_take_what_the_game_expects() {
    /// Number, name, arguments and first version of each operation.
    const TABLE: usize = 0x1_4308_1740;

    let game = game();
    // SAFETY: the table has 47 rows of these four parts, and one more for a wrong operation.
    let table = unsafe { *game.global::<[(u64, *const u8, *const u8, u64); 48]>(TABLE) };
    assert_eq!(Operation::ALL.len(), 47);
    for (operation, (number, _, arguments, _)) in Operation::ALL.iter().zip(table) {
        assert_eq!(*operation as u64, number);
        // SAFETY: the game's table points to texts with a zero at the end.
        assert_eq!(operation.arguments(), unsafe { text(arguments) }, "{operation:?}");
    }
}
