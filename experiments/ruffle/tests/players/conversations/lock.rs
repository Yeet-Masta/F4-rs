//! A lock that somebody picks. The menu shows its level and the picks that are left, and for who tests the game where
//! the pick has to be.

use f4_oracle::player::{Data, Opening};

use super::{Conversation, call, dice::Dice, first, hold_all, whole};

const MENU: &str = "root1.LockpickingMenu_mc";

fn lock() -> Conversation {
    Conversation {
        menu: "LockpickingMenu",
        object: MENU,
        opening: Opening::default(),
        begin: vec![
            first(MENU, "InitLockpickingMenu", vec![]),
            first(MENU, "SetLockInfo", vec!["Advanced".into(), whole(12)]),
            first(MENU, "SetPickMinMax", vec![(-90.0).into(), 90.0.into()]),
        ],
        game: vec![
            |dice| vec![call("SetLockInfo", [dice.pick(&["Novice", "Master", "", "$Lock"]).into(), some_picks(dice)])],
            |_| vec![call("ToggleDebugMode", [])],
            |dice| vec![call("UpdatePickAngle", [dice.between(-100.0..100.0).into()])],
            |dice| vec![call("UpdateLockAngle", [dice.between(0.0..90.0).into()])],
            |dice| vec![call("UpdatePickHealth", [dice.between(-1.0..100.0).into()])],
            |dice| {
                let [middle, width, partial] = [-90.0..90.0, 0.0..40.0, 0.0..40.0].map(|range| dice.between(range));
                vec![call("UpdateSweetSpot", [middle.into(), width.into(), partial.into()])]
            },
            |dice| {
                let angle = dice.between(0.0..90.0);
                vec![call("SetPickMinMax", [(-angle).into(), angle.into()])]
            },
        ],
        actions: &["Accept", "Cancel"],
        keys: &[27, 9],
    }
}

/// From 99 on the menu does not say how many there are.
fn some_picks(dice: &mut Dice) -> Data {
    whole(dice.pick(&[0, 1, 98, 99, 100, 1000]))
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_lock_is_picked_in_the_same_way() {
    hold_all(&[lock()], &[]);
}
