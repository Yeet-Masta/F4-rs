//! The main menu and the one of a game that is stopped: saves, settings, keys, help and add-ons.

use f4_oracle::{
    player::{Action, Answer, Answers, Data, Opening, Picture, Step, Target},
    scaleform::scripts,
};

use super::{Conversation, Move, call, dice::Dice, first, hold_all, set, whole};

const MENU: &str = "root1.Menu_mc";

/// Settings that are switched on and off, chosen from a list, or moved. The kind is the movie's own.
fn settings(function: &str, count: u32, options: &[u32], colors: &[u32]) -> Answers {
    let mut dice = Dice::new(u64::from(count));
    let items = (0..count).map(|index| {
        let value = if options.contains(&index) { whole(dice.below(3)) } else { dice.between(0.0..1.0).into() };
        let value = if dice.below(3) == 0 { 1.0.into() } else { value };
        let mut variables = vec![
            ("ID".to_owned(), whole(100 + index)),
            ("value".to_owned(), value),
            ("defaultVal".to_owned(), whole(index % 2)),
        ];
        if colors.contains(&index) {
            let name = if index < 14 { "hudColorUpdate" } else { "pipboyColorUpdate" };
            variables.push((name.to_owned(), true.into()));
        }
        if index == 0 {
            variables.push(("guideText".to_owned(), "How hard it is, with some more words about it.".into()));
        }
        Action::Set { object: Target::argument(0).at(&index.to_string()), variables }
    });
    // What gets no number here is taken out of the list by the movie.
    Answers::always(function, items.collect::<Vec<_>>())
}

/// The keys that stand for actions.
fn keys() -> Answer {
    let actions = ["Forward", "Back", "Activate", "Sneak", "Favorites", "Melee", "Jump", "Sprint", "Pipboy", "VATS"];
    let keys = ["W", "S", "E", "Ctrl", "Q", "Alt", "Space", "Shift", "Tab", "V"];
    let items = actions.iter().zip(keys).zip(0..).map(|((action, key), index)| {
        let key = if index % 4 == 3 { ("buttonID", whole(0x100 + index)) } else { ("PCKeyName", key.into()) };
        Data::from([("text", (*action).into()), key, ("sortIndex", whole(20 - index))])
    });
    vec![Action::Fill { list: Target::argument(0), items: items.collect() }].into()
}

fn list(texts: &[&str]) -> Answer {
    let items =
        texts.iter().zip(0..).map(|(text, index)| Data::from([("text", (*text).into()), ("index", whole(index))]));
    vec![Action::Fill { list: Target::argument(0), items: items.collect() }].into()
}

fn opening() -> Opening {
    let saves = scripts::saves().opening;
    let help = "Hold the button to sneak. Enemies see you less easily then.\n\n".repeat(20);
    let mut answers = saves.answers;
    // The saves are filled in the same way for both lists.
    let filled =
        answers.iter().find(|answers| answers.function == "PopulateLoadList").map(|known| known.in_turn.clone());
    answers.extend([
        Answers { function: "PopulateSaveList".to_owned(), in_turn: filled.expect("the script fills it") },
        settings("RequestGameplayOptions", 9, &[0, 8], &[]),
        settings("RequestDisplayOptions", 17, &[9], &[11, 12, 13, 14, 15, 16]),
        Answers::always(
            "RequestAudioOptions",
            vec![Action::Fill {
                list: Target::argument(0),
                items: (0..5)
                    .map(|index| {
                        let name = ["$Master", "Voice", "Effects", "Music", "Radio"][index as usize];
                        let value = f64::from(index) / 4.0;
                        Data::from([("text", name.into()), ("ID", whole(200 + index)), ("value", value.into())])
                    })
                    .collect(),
            }],
        ),
        Answers::always("RequestInputMappings", keys()),
        Answers::always(
            "PopulateHelpTopics",
            list(&["Combat", "Companions", "Crafting", "Dialogue", "Hacking", "Lockpicking", "Perks", "Workshop"]),
        ),
        Answers::always("RequestHelpText", Data::from(help.as_str())),
        Answers::in_turn("RequestHelpTitle", [Data::from("Combat").into(), Data::from("$HELP").into()]),
        Answers::always("PopulateDLCList", list(&["Automatron", "Far Harbor"])),
        Answers::always("IsDLCReady", Data::Bool(true)),
        Answers::always("ShowContinueSecondPanel", Data::Bool(true)),
        Answers::always("AreModsLoaded", Data::Bool(true)),
        Answers::always("requestLoadGame", Data::Nothing),
    ]);
    Opening { answers, pictures: pictures(), ..Opening::default() }
}

fn pictures() -> Vec<Picture> {
    let picture = |name: &str, size| Picture { name: name.to_owned(), size };
    vec![picture("BGSSaveLoadHeader_Screenshot", [640, 384]), picture("BGSUserIcon", [64, 64])]
}

/// Whether one can quit, buy add-ons, has nothing selected at first, and can change who plays; and whether saving,
/// loading and quick saves are possible.
fn entries(dice: &mut Dice) -> Vec<Data> {
    (0..7).map(|_| Data::Bool(dice.below(3) > 0)).collect()
}

fn start(menu: &'static str) -> Conversation {
    let is_paused = menu == "PauseMenu";
    let mut begin = vec![];
    if is_paused {
        let menu =
            [("pauseMode", true.into()), ("allowQuitToDesktop", true.into()), ("isSurvivalAvailable", true.into())];
        begin.push(Step::Game(Action::set(Target::movie(MENU), menu)));
    }
    begin.extend([
        first(MENU, "InitMenu", vec![]),
        first(
            MENU,
            "InitList",
            vec![true.into(), true.into(), true.into(), false.into(), true.into(), true.into(), true.into()],
        ),
        Step::Frames(30),
        first(MENU, "SetToMenu", vec![]),
        Step::Frames(5),
    ]);
    Conversation {
        menu,
        object: MENU,
        opening: opening(),
        begin,
        game: vec![
            |dice| vec![Move::Call("InitList".to_owned(), entries(dice))],
            |_| vec![call("SetAudioAvailable", [])],
            |dice| vec![call("onFinishRemapMode", [dice.is_lucky().into()])],
            |_| vec![call("onSettingsSaved", [])],
            |_| vec![call("ConfirmContinue", [])],
            |_| vec![call("ConfirmNewGame", ["$ConfirmNew".into()])],
            |dice| vec![call("OnRightStickInput", [0.0.into(), dice.between(-1.0..1.0).into()])],
            |dice| vec![call("SetVersionText", [dice.pick(&["1.10.163.0", ""]).into(), whole(dice.below(2))])],
            |dice| vec![call("SetMotd", [dice.pick(&["", "News of the day.\n\nThey are long."]).into()])],
            |dice| vec![call("ShowGamerTagAndIcon", [dice.pick(&["", "Nora"]).into()])],
            |dice| vec![set("isSurvivalAvailable", dice.is_lucky())],
            |_| vec![call("SetToMenu", [])],
        ],
        actions: &["Accept", "Cancel", "XButton", "YButton", "LShoulder", "RShoulder"],
        keys: &[13, 13, 13, 37, 38, 39, 40, 40, 40, 27, 9],
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn games_begin_in_the_same_way() {
    hold_all(
        &[start("MainMenu")],
        &[
            "AcceptLegalDoc",
            "CClubBlockedByBnet",
            "CClubBlockedByPermissions",
            "DeleteAllMods",
            "DeleteDLC",
            "DeleteMod",
            "DeleteModFromLibrary",
            "DeleteSave",
            "DisableAllMods",
            "DownloadMod",
            "EnterCreationClub",
            "FinishLoadGame",
            "FinishSaveGame",
            "FollowMod",
            "GetCurrentCharacter",
            "HasMoreThanOneCharacter",
            "InitModManager",
            "InstallMod",
            "InstallMod_NonBnet",
            "LoadThumbnail",
            "ModsBlockedByBnet",
            "PopulateCharacterList",
            "PopulateEULA",
            "PopulateLoadList",
            "PopulateSaveList",
            "PurchaseDLC",
            "RateMod",
            "ReportMod",
            "RequestAudioOptions",
            "RequestDisplayOptions",
            "ResetControlsToDefaults",
            "SaveSettings",
            "SetCurrentCharacter",
            "SetToMenu",
            "ShowChangeUser",
            "ShowPlatformHelp",
            "StartCategoryRefresh",
            "StartRemapMode",
            "UnfollowMod",
            "UninstallMod",
            "UninstallMod_NonBnet",
            "UnlinkFromThirdParty",
            "UnregisterImage",
            "UpdateMod",
            "UseMinimalModMenu",
            "attemptCloseManager",
            "attemptLogin",
            "confirmCloseManager",
            "createQuickAccount",
            "endEditText",
            "endModMusic",
            "onBlacklistLibraryPress",
            "onDisabledLibraryPress",
            "onDisabledLoadPress",
            "onDisplayImage",
            "onFinishInit",
            "onHUDColorUpdate",
            "onInitEULAAccepted",
            "onLibraryReorderComplete",
            "onLoginScreenClose",
            "onLoginScreenOpen",
            "onNewPress",
            "onPipboyColorUpdate",
            "onQuitPress",
            "populateDetails",
            "requestLoadGame",
            "searchForMods",
            "startEditText",
        ],
    );
}

#[test]
#[ignore = "needs the game's executable and files"]
fn stopped_games_go_on_in_the_same_way() {
    hold_all(
        &[start("PauseMenu")],
        &[
            "AcceptLegalDoc",
            "DeleteAllMods",
            "DeleteMod",
            "DeleteModFromLibrary",
            "DeleteSave",
            "DisableAllMods",
            "DownloadMod",
            "EnterCreationClub",
            "FinishLoadGame",
            "FinishSaveGame",
            "FollowMod",
            "GetCurrentCharacter",
            "HasMoreThanOneCharacter",
            "InitModManager",
            "InstallMod",
            "InstallMod_NonBnet",
            "LoadThumbnail",
            "PopulateCharacterList",
            "PopulateEULA",
            "PopulateHelpTopics",
            "RateMod",
            "ReportMod",
            "RequestAudioOptions",
            "RequestDisplayOptions",
            "RequestGameplayOptions",
            "RequestHelpText",
            "RequestHelpTitle",
            "RequestInputMappings",
            "ResetControlsToDefaults",
            "SaveSettings",
            "SetCurrentCharacter",
            "SetToMenu",
            "StartCategoryRefresh",
            "StartRemapMode",
            "UnfollowMod",
            "UninstallMod",
            "UninstallMod_NonBnet",
            "UnlinkFromThirdParty",
            "UnregisterImage",
            "UpdateMod",
            "UseMinimalModMenu",
            "attemptCloseManager",
            "attemptLogin",
            "confirmCloseManager",
            "createQuickAccount",
            "endEditText",
            "endModMusic",
            "onBlacklistLibraryPress",
            "onDisabledLibraryPress",
            "onDisabledLoadPress",
            "onDisplayImage",
            "onFinishInit",
            "onHUDColorUpdate",
            "onInitEULAAccepted",
            "onLibraryReorderComplete",
            "onLoginScreenClose",
            "onLoginScreenOpen",
            "onNewPress",
            "onPipboyColorUpdate",
            "onQuitPress",
            "onQuitToDesktopPress",
            "onSettingsValueChange",
            "populateDetails",
            "searchForMods",
            "startEditText",
        ],
    );
}
