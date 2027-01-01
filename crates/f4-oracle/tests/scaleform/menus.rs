//! What the menus do when the game opens them.

use f4_oracle::{
    game::game,
    player::{Call, Data, Message},
    scaleform::{MENUS, Menu},
};

use super::{FRAMES, files, menu, run};

/// Menus that call the game within their first second, and which functions they call, in this order. The others wait
/// until the game tells them something, or until somebody does something.
const CALLS: [(&str, &[&str]); 21] = [
    ("BarterMenu", &["onIntroAnimComplete"]),
    ("ContainerMenu", &["onIntroAnimComplete"]),
    ("CreationClubMenu", &["InitCreationClub"]),
    ("CreditsMenu", &["requestCredits", "getScrollSpeed", "closeMenu"]),
    ("DialogueMenu", &["registerObjects"]),
    ("HolotapeMenu (Automatron)", &["registerSound", "playRegisteredSound"]),
    ("HolotapeMenu (AtomicCommand)", &["registerSound", "playRegisteredSound"]),
    ("HolotapeMenu (Grognak)", &["registerSound", "playRegisteredSound"]),
    ("HolotapeMenu (PipFall)", &["registerSound", "playRegisteredSound"]),
    ("HolotapeMenu (RedMenace)", &["registerSound", "stopRegisteredSound", "playRegisteredSound"]),
    ("HolotapeMenu (ZetaInvaders)", &["registerSound", "playRegisteredSound"]),
    ("LevelUpMenu", &["RegisterPerkGridComponents", "GetXPInfo"]),
    ("MainMenu", &["InitLoginObject"]),
    ("MultiActivateMenu", &["registerObjects"]),
    ("PipboyMenu", &["PopulatePipboyInfoObj"]),
    ("PipboyOpeningSequenceMenu", &["PlaySound"]),
    ("SPECIALMenu", &["initMenu"]),
    ("StreamingInstallMenu", &["RequestRefreshInstallProgress"]),
    ("TerminalMenu", &["GetDisplayRate"]),
    // Their movies are for the older kind of scripts, which the game does not run.
    ("SafeZoneMenu", &[]),
    ("TutorialMenu", &[]),
];

/// The names of called functions, each once, in the order of their first calls.
fn names(calls: &[Call]) -> Vec<&str> {
    let mut names = Vec::new();
    for call in calls {
        if !names.contains(&&*call.name) {
            names.push(&*call.name);
        }
    }
    names
}

#[test]
#[ignore = "needs the game's executable and archives"]
fn menus_call_the_game_when_they_are_opened() {
    game().with_scaleform(files(), |scaleform| {
        for menu in &MENUS {
            let expected = CALLS.iter().find(|(name, _)| *name == menu.name).map_or(&[][..], |(_, calls)| calls);
            let offered = scaleform.functions(menu);
            let Ok(mut movie) = scaleform.open_menu(menu) else {
                assert!(menu.movie.ends_with(".gfx"), "{} cannot be opened", menu.name);
                continue;
            };
            run(&mut movie, FRAMES);
            let calls = movie.take_calls();
            assert_eq!(names(&calls), expected, "{}", menu.name);
            assert!(calls.iter().all(|call| offered.contains(&call.name)), "{}", menu.name);
            if let Some(object) = menu.object {
                let shown = object.rsplit('.').next().unwrap();
                assert_eq!(movie.variable(object), Some(Data::Shown(shown.to_owned())), "{}", menu.name);
            }
        }
    });
}

/// The names as the C++ has them, in `VATSMenuPrivate::ASFunctionHandler::MapCodeObjectFunctions`.
#[test]
#[ignore = "needs the game's executable and archives"]
fn the_game_says_which_functions_a_menu_can_call() {
    const VATS: [&str; 8] = [
        "SelectPart",
        "QueueAction",
        "StartPlayback",
        "CycleTarget",
        "ExecuteCritical",
        "CancelPlayback",
        "onCancel",
        "CycleBodyPart",
    ];
    game().with_scaleform(files(), |scaleform| {
        assert_eq!(scaleform.functions(menu("VATSMenu")), VATS);
        assert!(scaleform.functions(menu("LockpickingMenu")).is_empty());
        // The menu of a paused game offers what both menus share, and more.
        let [main, pause] = ["MainMenu", "PauseMenu"].map(|name| scaleform.functions(menu(name)));
        let shared = |function: &&String| pause.contains(*function);
        assert!(main.iter().filter(shared).count() > 50);
        assert!(pause[..5].iter().all(|function| !main.contains(function)), "{:?}", &pause[..5]);
    });
}

#[test]
#[ignore = "needs the game's executable and archives"]
fn calls_have_the_arguments_of_the_movie() {
    game().with_scaleform(files(), |scaleform| {
        let mut movie = scaleform.open_menu(menu("DialogueMenu")).unwrap();
        let objects = ["Positive", "Negative", "Neutral", "Question", "SpeechChallengeAnim_mc"];
        let arguments = objects.map(|name| Data::Shown(name.to_owned())).to_vec();
        assert_eq!(movie.take_calls(), [Call { name: "registerObjects".to_owned(), arguments }]);
        drop(movie);

        // It numbers its sounds in this order, and plays the last one.
        let mut movie = scaleform.open_menu(menu("HolotapeMenu (ZetaInvaders)")).unwrap();
        run(&mut movie, FRAMES);
        let calls = movie.take_calls();
        let sounds = calls.iter().filter(|call| call.name == "registerSound").count();
        let music = Call { name: "playRegisteredSound".to_owned(), arguments: vec![Data::Number(3.0)] };
        assert_eq!((sounds, calls.last()), (5, Some(&music)));
        assert_eq!(calls[3].arguments, ["UIGamePipboyZetaMainMenuLPM".into()]);
    });
}

#[test]
#[ignore = "needs the game's executable and archives"]
fn movies_load_other_files_by_themselves() {
    /// The files that a menu asks for in its first second, without its own movie.
    fn loaded(menu: &Menu) -> Vec<String> {
        game().with_scaleform(files(), |scaleform| {
            let mut movie = scaleform.open_menu(menu).unwrap();
            run(&mut movie, FRAMES);
            let requests = movie.take_requests();
            assert!(requests.iter().all(|request| request.is_found), "{requests:?}");
            assert_eq!(requests[0].path, menu.movie);
            requests[1..].iter().map(|request| request.path.clone()).collect()
        })
    }

    assert_eq!(loaded(menu("HUDMenu")), [r"Interface\Components/ConditionClips/Condition_Head.swf"]);
    assert_eq!(loaded(menu("MainMenu")), [r"Interface\Main_LoginHelper.swf"]);
    assert_eq!(
        loaded(menu("HolotapeMenu (PipFall)")),
        [r"Programs\PipFallAssets.swf", r"Programs\xml/PipFallConfig.xml"]
    );
    assert!(loaded(menu("ScopeMenu")).is_empty());
}

#[test]
#[ignore = "needs the game's executable and archives"]
fn errors_of_scripts_and_what_they_trace_are_told_apart() {
    game().with_scaleform(files(), |scaleform| {
        // Without the game, the list of credits is missing in every frame. The game's Scaleform has no texts for errors.
        let mut movie = scaleform.open_menu(menu("CreditsMenu")).unwrap();
        movie.take_messages();
        run(&mut movie, 3);
        assert_eq!(movie.take_messages(), vec![Message::Error("null".to_owned()); 3]);
        drop(movie);

        // These messages are left behind, and nobody asks for them.
        let mut movie = scaleform.open_menu(menu("CreditsMenu")).unwrap();
        run(&mut movie, 3);
        drop(movie);

        let mut movie = scaleform.open_menu(menu("HolotapeMenu (PipFall)")).unwrap();
        run(&mut movie, FRAMES);
        let first = "[PipFall][Flash trace][Info]: StateController: state 0 is ready.";
        assert_eq!(movie.take_messages().first(), Some(&Message::Trace(first.to_owned())));
    });
}
