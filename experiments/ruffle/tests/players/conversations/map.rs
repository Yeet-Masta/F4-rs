//! Both maps of the Pip-Boy, with many markers.

use f4_oracle::{
    player::{Action, Answer, Answers, Controls, Data, Opening, Step, Target},
    scaleform::scripts,
};

use super::{Conversation, Move, call, dice::Dice, hold_all, whole};

const MENU: &str = "root1.Menu_mc";
/// The page with the maps, from the menu.
const PAGE: &str = "CurrentPage";

fn info() -> Target {
    Target::kept("info")
}

fn marker(dice: &mut Dice, index: u32) -> Data {
    let [x, y] = [(); 2].map(|()| dice.between(-4200.0..4200.0).into());
    let links = (0..dice.below(3)).map(|_| whole(dice.below(20))).collect();
    Data::from([
        ("arrayIndex", whole(index)),
        ("name", dice.pick(&["Sanctuary Hills", "Red Rocket Truck Stop", "Vault 111", "The Glowing Sea"]).into()),
        ("type", whole(dice.below(76))),
        ("x", x),
        ("y", y),
        ("rotation", dice.between(0.0..360.0).into()),
        ("heightState", whole(dice.below(3))),
        ("undiscovered", (dice.below(4) == 0).into()),
        ("dungeonCleared", (dice.below(4) == 0).into()),
        ("workshopOwned", (dice.below(4) == 0).into()),
        ("workshopPopulation", whole(dice.below(30))),
        ("workshopHappyPct", dice.between(0.0..1.0).into()),
        ("workshopLinkedLocs", Data::List(links)),
    ])
}

/// The game puts other markers on a map, and tells the menu.
fn markers(dice: &mut Dice) -> Vec<Action> {
    let list = dice.pick(&["WorldMapMarkers", "LocalMapMarkers"]);
    let items = (0..dice.pick(&[0, 1, 5, 20])).map(|index| marker(dice, index)).collect();
    vec![Action::Fill { list: info().at(list), items }, invalidate()]
}

fn invalidate() -> Action {
    Action::call(Target::movie(MENU), "InvalidateData", vec![])
}

fn map(controls: Controls) -> Conversation {
    // The pages before the map have been looked at on the way.
    let script = scripts::pipboy(controls);
    let maps = script.steps.iter().rposition(|step| matches!(step, Step::Input(_))).expect("somebody points at a map");
    let mut opening: Opening = script.opening;
    // Somebody can go from one map to the other more than once.
    let show = |tab: u32| {
        Answer::from(vec![Action::set(info(), [("CurrentPage", whole(3)), ("CurrentTab", whole(tab))]), invalidate()])
    };
    opening.answers.retain(|answers| answers.function != "onSwitchBetweenWorldLocalMap");
    opening.answers.push(Answers::in_turn(
        "onSwitchBetweenWorldLocalMap",
        (0..1000).map(|turn| show(if turn % 2 == 0 { 1 } else { 0 })),
    ));
    let mut begin: Vec<_> = script.steps.into_iter().take(maps).filter(|step| *step != Step::Look).collect();
    begin.extend(markers(&mut Dice::new(5)).into_iter().map(Step::Game));
    begin.push(Step::Frames(5));
    Conversation {
        menu: "PipboyMenu",
        object: MENU,
        opening,
        begin,
        game: vec![
            |dice| markers(dice).into_iter().map(Move::Act).collect(),
            |dice| {
                let [x, y] = [(); 2].map(|()| dice.pick(&[-1.0, 0.0, 0.3, 1.0]).into());
                let function = dice.pick(&["OnLeftStickInput", "OnRightStickInput"]);
                let stick = |x, y| Move::CallIfThere(format!("{PAGE}.{function}"), vec![x, y]);
                vec![stick(x, y), Move::Wait(1 + dice.below(10)), stick(0.0.into(), 0.0.into())]
            },
            |dice| {
                let index = whole(dice.below(20));
                vec![Move::CallIfThere(format!("{PAGE}.SetCenterMarker"), vec![index])]
            },
            |dice| {
                let can_travel = dice.is_lucky().into();
                vec![Move::Answer(Answers::always("CheckHardcoreModeFastTravel", Data::Bool(can_travel)))]
            },
            |_| vec![call("InvalidateData", [])],
        ],
        actions: &["XButton", "LShoulder", "Cancel", "Accept"],
        keys: &[13, 38, 40],
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn maps_are_used_in_the_same_way() {
    hold_all(
        &[map(Controls::MouseAndKeyboard), map(Controls::Gamepad)],
        &[
            "CheckHardcoreModeFastTravel",
            "ClearPlayerMarker",
            "ExamineItem",
            "FastTravel",
            "HasSetPlayerMarkerRequest",
            "ItemDrop",
            "PlaySmallTransition",
            "RefreshMapMarkers",
            "SelectItem",
            "SetQuestActive",
            "SetQuickkey",
            "ShowPerksMenu",
            "ShowQuestOnMap",
            "ShowWorkshopOnMap",
            "SortItemList",
            "ToggleComponentFavorite",
            "UseRadaway",
            "UseStimpak",
            "onComponentViewToggle",
            "onModalOpen",
            "onPerksTabClose",
            "onShowHotKeys",
            "onSwitchBetweenWorldLocalMap",
            "toggleMovementToDirectional",
        ],
    );
}
