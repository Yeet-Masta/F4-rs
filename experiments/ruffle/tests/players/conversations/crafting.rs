//! Workbenches: things that are changed, their parts, what these need, and the question whether to build. Cooking opens
//! the same movie with another list first.

use f4_oracle::player::{Action, Answer, Answers, Controls, Data, Opening, Step, Target};

use super::{Conversation, Move, call, dice::Dice, first, hold_all, set, trade, whole};

const MENU: &str = "root1.BaseInstance";
const QUESTION: &str = "root1.Menu_mc";

/// The lists that the movie hands over, by the place of each in the call.
const LISTS: [(usize, &str); 7] =
    [(1, "things"), (5, "components"), (6, "places"), (7, "parts"), (8, "choices"), (9, "needs"), (11, "current")];

fn kept(name: &str) -> Target {
    Target::kept(name)
}

/// The game fills a list and tells it.
fn fill(list: &str, items: Vec<Data>) -> [Action; 2] {
    [Action::Fill { list: kept(list).at("entryList"), items }, Action::call(kept(list), "RefreshList", vec![])]
}

fn some<T>(dice: &mut Dice, most: u32, item: impl Fn(&mut Dice) -> T) -> Vec<T> {
    (0..dice.below(most + 1)).map(|_| item(dice)).collect()
}

fn thing(dice: &mut Dice) -> Data {
    let name = dice.pick(&["10mm Pistol", "Laser Musket", "Armored Vault Suit with a longer name", "Pipe"]);
    Data::from([
        ("text", name.into()),
        ("count", whole(dice.pick(&[1, 1, 4]))),
        ("equipState", whole(dice.below(2))),
        ("favorite", dice.is_lucky().into()),
        ("isLegendary", dice.is_lucky().into()),
        ("enabled", true.into()),
        ("description", "What one sees of it.".into()),
    ])
}

/// A part of a thing, or the place that it has there.
fn part(dice: &mut Dice) -> Data {
    let perk = Data::from([
        ("perkName", "Gun Nut".into()),
        ("perkID", whole(0x4_a0da)),
        ("perkRank", whole(1 + dice.below(4))),
        ("perkLocked", dice.is_lucky().into()),
    ]);
    let perks = (0..dice.below(3)).map(|_| perk.clone()).collect();
    let description =
        dice.pick(&["", "Superior range.", "Better damage, and a recoil that needs more words than others."]);
    Data::from([
        ("text", dice.pick(&["Short Barrel", "Reflex Sight", "Standard Receiver", "No Muzzle"]).into()),
        ("equipState", whole(dice.below(2))),
        ("hasRequired", dice.is_lucky().into()),
        ("hasLooseMod", (dice.below(3) == 0).into()),
        ("modTaggedForSearch", dice.is_lucky().into()),
        ("currentMod", dice.is_lucky().into()),
        ("description", description.into()),
        ("enabled", true.into()),
        ("perkData", Data::List(perks)),
    ])
}

fn need(dice: &mut Dice) -> Data {
    Data::from([
        ("text", dice.pick(&["Steel", "Adhesive", "Gun Nut", "Military Grade Circuitry"]).into()),
        ("requiredCount", whole(1 + dice.below(9))),
        ("accountedFor", whole(dice.below(12))),
        ("hasRequired", dice.is_lucky().into()),
        ("isPerk", (dice.below(4) == 0).into()),
        ("hasPerk", dice.is_lucky().into()),
        ("taggedForSearch", dice.is_lucky().into()),
        ("enabled", true.into()),
        ("rank", whole(1)),
    ])
}

/// The places of the chosen thing, what is on it now, and its card.
fn about_thing(dice: &mut Dice) -> Vec<Action> {
    let mut actions: Vec<_> = fill("places", some(dice, 7, part)).into();
    actions.extend(fill("current", some(dice, 4, |dice| part(dice))));
    let Data::List(lines) = trade::card(dice) else { unreachable!("a card is a list") };
    actions.extend([
        Action::Fill { list: kept("card").at("InfoObj"), items: lines },
        Action::call(kept("card"), "onDataChange", vec![]),
    ]);
    actions
}

fn answers(dice: &mut Dice) -> Vec<Answers> {
    let several = |dice: &mut Dice, answer: fn(&mut Dice) -> Vec<Action>| {
        (0..8).map(|_| Answer::from(answer(dice))).collect::<Vec<_>>()
    };
    vec![
        Answers::in_turn("SwitchBaseItem", several(dice, about_thing)),
        Answers::in_turn(
            "FillModPartArray",
            several(dice, |dice| {
                let items = some(dice, 9, part);
                vec![
                    Action::Fill { list: Target::argument(0), items },
                    Action::call(Target::argument(1), "RefreshList", vec![]),
                ]
            }),
        ),
        Answers::in_turn("UpdateRequirements", several(dice, |dice| fill("needs", some(dice, 6, need)).into())),
        Answers::in_turn("CheckRequirements", [Data::Bool(true).into(), Data::Bool(false).into(), true_answer()]),
        Answers::always("IsSelectedItemEquipped", Data::Bool(true)),
        Answers::always("CanRepairSelectedItem", Data::Bool(true)),
        Answers::always("ShouldShowTagForSearchButton", Data::Bool(true)),
        Answers::always("ToggleFavoriteMod", Data::Bool(true)),
        // The game lets the movie go back when what was changed is as before.
        Answers::always("RevertChanges", vec![]),
    ]
}

fn true_answer() -> Answer {
    Data::Bool(true).into()
}

fn workbench(controls: Controls, is_kitchen: bool) -> Conversation {
    let mut dice = Dice::new(u64::from(is_kitchen));
    let mut keep: Vec<_> = LISTS
        .iter()
        .map(|(index, name)| Action::Keep { object: Target::argument(*index), name: (*name).to_owned() })
        .collect();
    keep.push(Action::Keep { object: Target::argument(4), name: "card".to_owned() });
    let mut answers = answers(&mut dice);
    answers.push(Answers::always("RegisterComponents", keep));
    let mut begin = vec![];
    if is_kitchen {
        begin.push(first(MENU, "CookingMode", vec![]));
    }
    begin.push(first(MENU, "RegisterComponents", vec![]));
    let fill_first = if is_kitchen {
        fill("places", (0..4).map(|_| part(&mut dice)).collect())
    } else {
        fill("things", (0..6).map(|_| thing(&mut dice)).collect())
    };
    begin.extend(fill_first.map(Step::Game));
    if !is_kitchen {
        begin.extend(about_thing(&mut dice).into_iter().map(Step::Game));
    }
    begin.push(Step::Frames(5));
    Conversation {
        menu: "ExamineMenu",
        object: MENU,
        opening: Opening { controls, answers, ..Opening::default() },
        begin,
        game: vec![
            |_| vec![call("ExecuteQueuedActions", [])],
            |_| vec![call("ExecuteQueuedActions", [])],
            |dice| about_thing(dice).into_iter().map(Move::Act).collect(),
            |dice| fill("things", (0..1 + dice.below(12)).map(|_| thing(dice)).collect()).map(Move::Act).into(),
            |dice| fill("needs", some(dice, 6, need)).map(Move::Act).into(),
            |dice| vec![set("itemName", dice.pick(&["10mm Pistol", "Righteous Authority", ""]))],
            |dice| vec![set("legendaryItemDescription", dice.pick(&["", " ", "Does 50%% more damage.\r\nAnd more."]))],
            |dice| vec![set("alternateButtonText", dice.pick(&["", "$SCRAP"]))],
            |dice| {
                let name = dice.pick(&["allowRename", "allowRepair", "allowEquip", "showScrapButton"]);
                vec![set(name, dice.is_lucky())]
            },
            |_| vec![call("RepositionCurrentModsList", [])],
            |_| vec![call("UpdateButtons", [])],
            |dice| vec![set("language", dice.pick(&["en", "ru"]))],
        ],
        actions: &[
            "Accept",
            "Accept",
            "Accept",
            "Cancel",
            "XButton",
            "YButton",
            "LShoulder",
            "RShoulder",
            "LTrigger",
            "RTrigger",
        ],
        keys: &[13, 37, 38, 39, 40, 9],
    }
}

/// Somebody looks at a thing from all sides.
fn inspecting() -> Conversation {
    let mut conversation = workbench(Controls::MouseAndKeyboard, false);
    conversation.begin.push(first(MENU, "StartInspectMode", vec![]));
    conversation.game = vec![
        |dice| vec![set("singleItemInspectMode", dice.is_lucky())],
        |dice| vec![set("featuredItemMode", dice.is_lucky())],
        |dice| vec![set("itemName", dice.pick(&["Bobblehead", "Holotape"]))],
    ];
    conversation
}

/// What is used up if somebody builds something.
fn sources(dice: &mut Dice) -> Vec<Move> {
    let mut moves = vec![
        call("Clear", []),
        set("confirmQuestion", dice.pick(&["$ConfirmScrap", "Do you want to build this?\nIt takes some things."])),
        set("acceptButtonText", dice.pick(&["$BUILD", "$SCRAP"])),
        set("hasCancelButton", dice.is_lucky()),
    ];
    for _ in 0..dice.pick(&[0, 1, 3, 14]) {
        let source = dice.pick(&["Wrench", "Desk Fan", "Military Grade Duct Tape", "Hot Plate"]);
        let component = dice.pick(&["Steel", "Adhesive", "Circuitry", "Screw"]);
        let counts = [whole(1 + dice.below(3)), component.into(), whole(1 + dice.below(5))];
        let [count, component, amount] = counts;
        moves.push(call("AddComponentSource", [source.into(), count, component, amount, whole(dice.below(9))]));
    }
    moves.push(call("Build", []));
    moves
}

fn question() -> Conversation {
    Conversation {
        menu: "ExamineConfirmMenu",
        object: QUESTION,
        opening: Opening::default(),
        begin: vec![],
        game: vec![|dice| sources(dice).into_iter().map(in_panel).collect(), |dice| {
            vec![in_panel(call("onLeftThumbstickInput", [whole(dice.below(5))]))]
        }],
        actions: &["Accept", "Cancel"],
        keys: &[13, 38, 40, 9],
    }
}

/// The same with the panel in the menu.
fn in_panel(next: Move) -> Move {
    let inside = |name: String| format!("Confirm_mc.{name}");
    match next {
        Move::Call(function, arguments) => Move::Call(inside(function), arguments),
        Move::Set(variable, value) => Move::Set(inside(variable), value),
        other => other,
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn things_are_changed_in_the_same_way() {
    let kinds = [Controls::MouseAndKeyboard, Controls::Gamepad].map(|controls| workbench(controls, false));
    hold_all(
        &kinds,
        &[
            "CanRepairSelectedItem",
            "CancelConfirm",
            "HasNullMod",
            "IsSelectedItemEquipped",
            "ItemSelect",
            "OnAlternateButton",
            "OnBuildFailed",
            "RegisterRequirementList",
            "RemoveHighlight",
            "RepairSelectedItem",
            "RequestItemSelectListData",
            "SetItemSelectValuesForComponents",
            "SetName",
            "StartAnimation",
            "StartBuildConfirm",
            "StartItemSelection",
            "ToggleItemEquipped",
            "UpdateItemSelectList",
            "ZoomIn",
            "ZoomOut",
        ],
    );
}

#[test]
#[ignore = "needs the game's executable and files"]
fn food_is_cooked_in_the_same_way() {
    hold_all(
        &[workbench(Controls::MouseAndKeyboard, true)],
        &[
            "CanRepairSelectedItem",
            "CancelConfirm",
            "CheckRequirements",
            "ConfirmBuild",
            "FillModPartArray",
            "HasNullMod",
            "IsSelectedItemEquipped",
            "ItemSelect",
            "OnAlternateButton",
            "OnBuildFailed",
            "PlaySound",
            "RegisterRequirementList",
            "RemoveHighlight",
            "RepairSelectedItem",
            "RequestItemSelectListData",
            "RevertChanges",
            "SendTutorialEvent",
            "SetItemSelectValuesForComponents",
            "ShouldShowTagForSearchButton",
            "StartAnimation",
            "StartBuildConfirm",
            "StartItemSelection",
            "SwitchBaseItem",
            "SwitchMod",
            "ToggleFavoriteMod",
            "ToggleItemEquipped",
            "UpdateItemSelectList",
            "UpdateRequirements",
            "ZoomIn",
            "ZoomOut",
        ],
    );
}

#[test]
#[ignore = "needs the game's executable and files"]
fn things_are_looked_at_in_the_same_way() {
    hold_all(
        &[inspecting()],
        &[
            "CanRepairSelectedItem",
            "CancelConfirm",
            "CheckRequirements",
            "ConfirmBuild",
            "HasNullMod",
            "IsSelectedItemEquipped",
            "ItemSelect",
            "OnAlternateButton",
            "OnBuildFailed",
            "RegisterRequirementList",
            "RemoveHighlight",
            "RepairSelectedItem",
            "RequestItemSelectListData",
            "RevertChanges",
            "ScrapItem",
            "SendTutorialEvent",
            "SetItemSelectValuesForComponents",
            "SetName",
            "ShouldShowTagForSearchButton",
            "StartAnimation",
            "StartBuildConfirm",
            "StartItemSelection",
            "SwitchMod",
            "ToggleFavoriteMod",
            "ToggleItemEquipped",
            "UpdateItemSelectList",
            "UpdateRequirements",
        ],
    );
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_question_before_building_is_the_same() {
    hold_all(&[question()], &[]);
}
