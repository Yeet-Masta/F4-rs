//! Containers, and people who trade: two lists of things that go from one to the other.

use f4_oracle::player::{Action, Answers, Data, Opening, Step, Target};

use super::{Conversation, Move, call, dice::Dice, first, hold_all, set, whole};

const MENU: &str = "root1.FilterHolder_mc.Menu_mc";
const ENTER: u32 = 13;

/// The kinds of things in lists, as bits.
const KINDS: [u32; 5] = [1 << 1, 1 << 2, 1 << 3, 1 << 10, 1 << 12];

/// A line of the card of a thing. `value` is a number or a text.
fn line(text: &str, value: Data, others: &[(&str, Data)]) -> Data {
    let usual = [("text", text.into()), ("value", value), ("difference", 0.0.into()), ("diffRating", 0.0.into())];
    Data::Object(usual.iter().chain(others).map(|(name, value)| ((*name).to_owned(), value.clone())).collect())
}

/// The card that is shown for a thing, with lines of each kind.
pub fn card(dice: &mut Dice) -> Data {
    let rating = f64::from(dice.below(7)) - 3.0;
    let damage = line("$dmg", 18.5.into(), &[("damageType", 1.0.into()), ("difference", rating.into())]);
    let all = [
        line("$wt", 3.5.into(), &[("precision", 1.0.into())]),
        line("$val", 50.0.into(), &[("diffRating", rating.into())]),
        damage,
        line("10mm", 87.0.into(), &[("damageType", 10.0.into())]),
        line("$health", 20.0.into(), &[("duration", 10.0.into()), ("scaleWithDuration", true.into())]),
        line("$acc", "72".into(), &[("showAsPercent", true.into())]),
        line("$desc", "Ignores a part of what protects the target.".into(), &[("showAsDescription", true.into())]),
        line(
            "$components",
            0.0.into(),
            &[(
                "components",
                Data::List(vec![Data::from([
                    ("text", "Steel".into()),
                    ("count", 2.0.into()),
                    ("taggedForSearch", dice.is_lucky().into()),
                ])]),
            )],
        ),
    ];
    Data::List(all.into_iter().filter(|_| dice.is_lucky()).collect())
}

fn thing(dice: &mut Dice, is_inside: bool) -> Data {
    let name =
        dice.pick(&["Wrench", "10mm Pistol", "Stimpak", "Combat Armor Left Leg of the Sentinel", "Gold & Silver"]);
    let count = dice.pick(&[1, 1, 3, 87]);
    Data::from([
        ("text", name.into()),
        ("count", whole(count)),
        ("equipState", whole(if is_inside { 0 } else { dice.below(4) })),
        ("filterFlag", whole(dice.pick(&KINDS))),
        ("favorite", (dice.below(4) == 0).into()),
        ("isLegendary", (dice.below(4) == 0).into()),
        ("taggedForSearch", (dice.below(4) == 0).into()),
        ("isBetterThanEquippedItem", (dice.below(4) == 0).into()),
        ("ItemCardInfoList", card(dice)),
        ("enabled", true.into()),
        ("inContainer", is_inside.into()),
        ("isStealing", (dice.below(4) == 0).into()),
        ("suppressQuantityMenu", (dice.below(4) == 0).into()),
        ("barterCount", whole(dice.pick(&[0, 0, 1]))),
    ])
}

/// The game fills both lists, and shows them.
fn lists(dice: &mut Dice) -> Vec<Action> {
    let menu = || Target::movie(MENU);
    let mut fill = |name: &str, is_inside| {
        let count = dice.pick(&[0, 1, 4, 16]);
        let items = (0..count).map(|_| thing(dice, is_inside)).collect();
        Action::Fill { list: menu().at(name), items }
    };
    vec![
        fill("containerListArray", true),
        fill("playerListArray", false),
        Action::call(menu(), "InvalidateLists", vec![]),
    ]
}

fn weight_and_caps(dice: &mut Dice) -> Vec<Move> {
    let arguments = [
        dice.is_lucky().into(),
        whole(dice.pick(&[0, 45, 210, 1234])),
        whole(210),
        whole(dice.pick(&[0, 321, 123_456])),
        (f64::from(dice.below(3)) - 1.0).into(),
    ];
    vec![call("UpdateEncumbranceAndCaps", arguments)]
}

fn trade(menu: &'static str, mut game: Vec<fn(&mut Dice) -> Vec<Move>>) -> Conversation {
    let sort_label = vec![Action::set(Target::movie(MENU), [("sortButtonLabel", "$SORT_WT".into())])];
    let mut dice = Dice::new(3);
    let mut begin = vec![first(MENU, "SetContainerInfo", vec!["Toolbox".into(), whole(0)])];
    begin.extend(lists(&mut dice).into_iter().map(Step::Game));
    begin.push(Step::Frames(30));
    let both: [fn(&mut Dice) -> Vec<Move>; 7] = [
        |dice| lists(dice).into_iter().map(Move::Act).collect(),
        weight_and_caps,
        |dice| {
            let name = dice.pick(&["Toolbox", "Trader Carla and her Brahmin", "$STEAL", ""]);
            vec![call("SetContainerInfo", [name.into(), whole(dice.below(5))])]
        },
        |dice| vec![set("messageBoxIsActive", dice.below(3) == 0)],
        |dice| vec![call("SwitchToContainerList", [dice.is_lucky().into()])],
        |dice| vec![set("sortButtonLabel", dice.pick(&["$SORT", "$SORT_VAL", "$SORT_NAME"]))],
        |dice| vec![Move::Answer(Answers::always("getSelectedItemEquipped", Data::Bool(dice.is_lucky())))],
    ];
    game.extend(both);
    Conversation {
        menu,
        object: MENU,
        opening: Opening {
            answers: vec![
                Answers::always("updateSortButtonLabel", sort_label),
                Answers::always("getItemValue", whole(25)),
                Answers::always("getSelectedItemEquippable", Data::Bool(true)),
                Answers::always("getSelectedItemEquipped", Data::Bool(false)),
                Answers::always("toggleSelectedItemEquipped", Data::Bool(true)),
            ],
            ..Opening::default()
        },
        begin,
        game,
        actions: &[
            "Accept",
            "Cancel",
            "XButton",
            "YButton",
            "LShoulder",
            "RShoulder",
            "LTrigger",
            "RTrigger",
            "L3",
            "R3",
            "Left",
            "Right",
        ],
        keys: &[ENTER, 37, 38, 39, 40, 9, 33, 34],
    }
}

fn container() -> Conversation {
    trade(
        "ContainerMenu",
        vec![
            |dice| {
                let chance = whole(dice.pick(&[0, 30, 95, 100]));
                vec![call("UpdatePickpocketInfo", [dice.is_lucky().into(), dice.is_lucky().into(), chance])]
            },
            |dice| vec![set("playerHasJunk", dice.is_lucky())],
            |dice| vec![set("inspectingFeaturedItem", dice.is_lucky())],
        ],
    )
}

fn barter() -> Conversation {
    trade(
        "BarterMenu",
        vec![|dice| vec![set("canInvest", dice.is_lucky())], |dice| {
            let caps = f64::from(dice.pick(&[0_i32, -25, 25, 12_345, -400]));
            let arguments = [caps.into(), whole(dice.below(900)), whole(dice.below(900)), (dice.below(4) > 0).into()];
            vec![call("UpdateTransferCaps", arguments)]
        }],
    )
}

#[test]
#[ignore = "needs the game's executable and files"]
fn containers_are_emptied_in_the_same_way() {
    hold_all(
        &[container()],
        &[
            "confirmInvest",
            "exitMenu",
            "getSelectedItemEquippable",
            "getSelectedItemEquipped",
            "inspectItem",
            "sendXButton",
            "sendYButton",
            "toggleSelectedItemEquipped",
        ],
    );
}

#[test]
#[ignore = "needs the game's executable and files"]
fn traders_sell_in_the_same_way() {
    hold_all(
        &[barter()],
        &[
            "confirmInvest",
            "getSelectedItemEquippable",
            "getSelectedItemEquipped",
            "sendXButton",
            "sendYButton",
            "takeAllItems",
            "toggleSelectedItemEquipped",
        ],
    );
}
