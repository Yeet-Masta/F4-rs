//! The classes that saves have the numbers of.

use crate::{
    made_up::{checksum, front, is_known},
    original::{Classes, Original},
};

#[test]
#[ignore = "needs the game's executable"]
fn all_classes_of_the_game_are_known() {
    /// The places of lists of things in a fight that only have one kind of them, and of those that last as long as it.
    const KEPT: usize = 4;
    /// How many classes of things there are. The others only come up in what behaviors remember.
    const KNOWN_THINGS: usize = 98;

    let original = Original::new();
    let unknown = |classes, front: fn(u32) -> Vec<u8>| -> Vec<u32> {
        original.classes(classes).into_iter().filter(|&class| !is_known(&front(class))).collect()
    };
    assert_eq!(unknown(Classes::Messages, front::message), [0; 0]);
    assert_eq!(unknown(Classes::Requests, front::request), [0; 0]);
    let things = original.classes(Classes::Things);
    let known = things.iter().filter(|&&class| is_known(&front::thing(KEPT, class))).count();
    assert_eq!(known, KNOWN_THINGS, "of {}", things.len());

    for (classes, names) in [
        (Classes::Cells, &["PathingCell"][..]),
        (Classes::Doors, &["PathingDoor"]),
        (Classes::Locks, &["PathingLockData", "CombatSearchLockData"]),
        (Classes::Speeds, &["MovementParameters", "MovementParametersFixed"]),
        (Classes::Paths, &["BSPathingSolution"]),
    ] {
        let mut known: Vec<_> = names.iter().map(|name| checksum(name)).collect();
        known.sort_unstable();
        assert_eq!(original.classes(classes), known, "{classes:?}");
    }
    // Nothing else has such a number.
    assert!(!is_known(&front::message(checksum("MadeUp"))));
}
