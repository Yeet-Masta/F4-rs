//! A toolbox with three kinds of things in it.

use super::{ENTER, insert, press_key, remove};
use crate::player::{Action, Answer, Answers, Data, Opening, Script, Step, Target};

const MENU: &str = "root1.FilterHolder_mc.Menu_mc";

/// The kinds of items in lists, as bits.
const WEAPON: u32 = 1 << 1;
const AID: u32 = 1 << 3;
const JUNK: u32 = 1 << 10;

/// The toolbox is opened and looked at. Then somebody takes the first thing out of it, and looks again.
pub fn container() -> Script {
    let menu = Target::movie(MENU);
    let inside = || menu.clone().at("containerListArray");
    let carried = || menu.clone().at("playerListArray");
    let show = || Action::call(menu.clone(), "InvalidateLists", vec![]);

    let opening = Opening {
        answers: vec![
            Answers::always(
                "transferItem",
                Answer::from(vec![
                    remove(inside(), 0),
                    insert(carried(), 1, item("Wrench", 2, JUNK, false)),
                    show(),
                    weight_and_caps(&menu, 46),
                ]),
            ),
            Answers::always("getItemValue", Data::Number(5.0)),
            Answers::always("getSelectedItemEquippable", Data::Bool(false)),
            Answers::always("getSelectedItemEquipped", Data::Bool(false)),
            Answers::always(
                "updateSortButtonLabel",
                Answer::from(vec![Action::set(menu.clone(), [("sortButtonLabel", "$SORT".into())])]),
            ),
        ],
        ..Opening::default()
    };

    let mut steps: Vec<_> = [
        insert(carried(), 0, item("10mm Pistol", 1, WEAPON, true)),
        insert(inside(), 0, item("Wrench", 2, JUNK, false)),
        insert(inside(), 1, item("Duct Tape", 3, JUNK, false)),
        insert(inside(), 2, item("Stimpak", 1, AID, false)),
        // Its name, and that it is free to take from.
        Action::call(menu.clone(), "SetContainerInfo", vec!["Toolbox".into(), 0.0.into()]),
        show(),
        weight_and_caps(&menu, 45),
    ]
    .map(Step::Game)
    .into();
    steps.extend([Step::Frames(30), Step::Look]);
    steps.extend(press_key(ENTER));
    steps.extend([Step::Frames(5), Step::Look]);
    Script { menu: "ContainerMenu", opening, steps }
}

fn item(name: &str, count: u32, kind: u32, is_equipped: bool) -> Data {
    Data::from([
        ("text", name.into()),
        ("count", f64::from(count).into()),
        ("equipState", f64::from(u8::from(is_equipped)).into()),
        ("filterFlag", f64::from(kind).into()),
        ("favorite", false.into()),
        ("isLegendary", false.into()),
        ("taggedForSearch", false.into()),
        ("isBetterThanEquippedItem", false.into()),
        ("inContainer", (!is_equipped).into()),
        ("isStealing", false.into()),
        ("suppressQuantityMenu", true.into()),
        ("enabled", true.into()),
    ])
}

/// What the player carries, can carry, and has in caps.
fn weight_and_caps(menu: &Target, weight: u32) -> Action {
    let arguments = vec![false.into(), f64::from(weight).into(), 210.0.into(), 321.0.into(), 0.0.into()];
    Action::call(menu.clone(), "UpdateEncumbranceAndCaps", arguments)
}
