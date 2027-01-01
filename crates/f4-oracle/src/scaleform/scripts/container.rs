//! A toolbox with three kinds of things in it.

use super::{ENTER, insert, press_key};
use crate::player::{Action, Answer, Answers, Data, Opening, Script, Step, Target};

const MENU: &str = "root1.FilterHolder_mc.Menu_mc";

/// The kinds of items in lists, as bits.
const WEAPON: u32 = 1 << 1;
const AID: u32 = 1 << 3;
const JUNK: u32 = 1 << 10;

/// The toolbox is opened and looked at. Then somebody takes one of its two wrenches, and looks again.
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
                    Action::set(inside().at("0"), [("count", 1.0.into())]),
                    insert(carried(), 1, Thing { count: 1, ..WRENCH }.at(Place::Carried)),
                    show(),
                    weight_and_caps(&menu, 46),
                ]),
            ),
            Answers::always(
                "updateSortButtonLabel",
                Answer::from(vec![Action::set(menu.clone(), [("sortButtonLabel", "$SORT_WT".into())])]),
            ),
        ],
        ..Opening::default()
    };

    let mut steps: Vec<_> = [
        insert(carried(), 0, PISTOL.at(Place::Carried)),
        insert(inside(), 0, WRENCH.at(Place::Inside)),
        insert(inside(), 1, TAPE.at(Place::Inside)),
        insert(inside(), 2, STIMPAK.at(Place::Inside)),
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

/// Where a thing is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// In the container.
    Inside,
    /// With the player.
    Carried,
}

#[derive(Clone, Copy, Debug)]
struct Thing {
    name: &'static str,
    count: u32,
    /// One of the kinds above.
    kind: u32,
    weight: f64,
    value: f64,
}

const PISTOL: Thing = Thing { name: "10mm Pistol", count: 1, kind: WEAPON, weight: 3.5, value: 50.0 };
const WRENCH: Thing = Thing { name: "Wrench", count: 2, kind: JUNK, weight: 0.5, value: 8.0 };
const TAPE: Thing = Thing { name: "Duct Tape", count: 3, kind: JUNK, weight: 0.1, value: 6.0 };
const STIMPAK: Thing = Thing { name: "Stimpak", count: 1, kind: AID, weight: 0.0, value: 48.0 };

impl Thing {
    fn at(&self, place: Place) -> Data {
        let line = |text: &str, value: f64, digits: f64| {
            Data::from([
                ("text", text.into()),
                ("value", value.into()),
                ("precision", digits.into()),
                ("difference", 0.0.into()),
                ("diffRating", 0.0.into()),
            ])
        };
        let card = vec![line("$wt", self.weight, 1.0), line("$val", self.value, 0.0)];
        let is_inside = place == Place::Inside;
        let mut variables = vec![
            ("text", self.name.into()),
            ("count", f64::from(self.count).into()),
            ("equipState", 0.0.into()),
            ("filterFlag", f64::from(self.kind).into()),
            ("favorite", false.into()),
            ("isLegendary", false.into()),
            ("taggedForSearch", false.into()),
            ("isBetterThanEquippedItem", false.into()),
            ("ItemCardInfoList", Data::List(card)),
            ("enabled", true.into()),
            ("inContainer", is_inside.into()),
        ];
        if is_inside {
            variables.push(("isStealing", false.into()));
            // The menu does not ask how many of what weighs nothing.
            variables.push(("suppressQuantityMenu", (self.weight <= 0.0).into()));
        }
        Data::Object(variables.into_iter().map(|(name, value)| (name.to_owned(), value)).collect())
    }
}

/// What the player carries, can carry, and has in caps.
fn weight_and_caps(menu: &Target, weight: u32) -> Action {
    let arguments = vec![false.into(), f64::from(weight).into(), 210.0.into(), 321.0.into(), 0.0.into()];
    Action::call(menu.clone(), "UpdateEncumbranceAndCaps", arguments)
}
