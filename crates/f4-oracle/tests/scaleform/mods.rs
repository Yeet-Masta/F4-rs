//! What mods change: loose files, and what the script extender F4SE adds. And gamepads.

use std::{env, fs, process};

use f4_oracle::{
    game::game,
    player::{Answers, Call, Controls, Data, Input, Opening, Stick},
    scaleform::{Files, Movie},
};

use super::{ARCHIVES, files, menu, run};

/// A folder that is deleted again.
struct Folder(std::path::PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        // If this fails, a small folder stays among the temporary ones.
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn loose_files_count_before_those_of_archives() {
    let folder = Folder(env::temp_dir().join(format!("f4-loose-menus-{}", process::id())));
    // Mods do not care for large and small letters.
    let interface = folder.0.join("interface");
    fs::create_dir_all(&interface).unwrap();
    let cursor = files().read(r"Interface\CursorMenu.swf").unwrap();
    fs::write(interface.join("hudmenu.SWF"), &cursor).unwrap();

    let class = |files| {
        game().with_scaleform(files, |scaleform| {
            let movie = scaleform.open(r"Interface\HUDMenu.swf").unwrap();
            let stage = movie.shown().unwrap();
            stage.find("root1").unwrap().class.clone()
        })
    };
    assert_eq!(class(files()), "HUDMenu");
    let loose = Files::with_loose(&folder.0, &ARCHIVES);
    assert!(loose.read(r"Interface\HUDMenu.swf") == Some(cursor));
    assert!(loose.read(r"Interface/Console.swf") == files().read(r"Interface\Console.swf"));
    assert_ne!(class(loose), "HUDMenu");
}

/// What F4SE 0.6.23 puts at the root of each movie, with a plugin that has one function.
fn extender() -> Data {
    let function = |name: &str| Data::GameFunction(format!("f4se.{name}"));
    let functions = [
        "GetMembers",
        "AllowTextInput",
        "SendExternalEvent",
        "CallFunctionNoWait",
        "CallGlobalFunctionNoWait",
        "GetDirectoryListing",
        "MountImage",
        "UnmountImage",
    ];
    let mut members: Vec<_> = functions.iter().map(|name| ((*name).to_owned(), function(name))).collect();
    let version = [("major", 0.0), ("minor", 6.0), ("beta", 23.0), ("releaseIdx", 25.0)];
    members.push(("version".to_owned(), Data::from(version.map(|(name, number)| (name, number.into())))));
    let plugin = Data::from([("Greet", function("plugins.Example.Greet"))]);
    members.push(("plugins".to_owned(), Data::from([("Example", plugin)])));
    Data::Object(members)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn menus_can_use_what_the_script_extender_adds() {
    let opening = Opening {
        extender: Some(extender()),
        answers: vec![Answers::always("f4se.plugins.Example.Greet", Data::from("hello"))],
        ..Opening::default()
    };
    game().with_scaleform(files(), |scaleform| {
        for name in ["PipboyMenu", "HUDMenu", "MainMenu", "ContainerMenu"] {
            let mut movie = scaleform.open_menu_with(menu(name), &opening).unwrap();
            movie.take_calls();
            assert_eq!(movie.variable("root1.f4se.version.beta"), Some(Data::Number(23.0)), "{name}");
            let arguments = ["Opened".into(), Data::Number(1.0)];
            assert_eq!(movie.call("root1.f4se.SendExternalEvent", &arguments), Some(Data::Nothing));
            assert_eq!(movie.call("root1.f4se.plugins.Example.Greet", &[]), Some("hello".into()));
            let calls = [
                Call { name: "f4se.SendExternalEvent".to_owned(), arguments: arguments.to_vec() },
                Call { name: "f4se.plugins.Example.Greet".to_owned(), arguments: vec![] },
            ];
            assert_eq!(movie.take_calls(), calls, "{name}");
        }
        // Without it, there is nothing.
        let movie = scaleform.open_menu(menu("HUDMenu")).unwrap();
        assert_eq!(movie.variable("root1.f4se"), None);
    });
}

/// Lets the movie call the game when something happens to the object at `path`.
fn listen(movie: &mut Movie, path: &str, event: &str) {
    let listener = Data::GameFunction(event.to_owned());
    assert_eq!(movie.call(&format!("{path}.addEventListener"), &[event.into(), listener]), Some(Data::Nothing));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn movies_are_told_when_the_script_extender_is_there() {
    const CREATED: &str = "onF4SEObjCreated";

    /// Only pictures: it has no scripts of its own, so that everything in it can be given functions.
    const PLAIN: &str = r"Interface\Components\ConditionClips\Condition_Body_0.swf";

    game().with_scaleform(files(), |scaleform| {
        let mut movie = scaleform.open(PLAIN).unwrap();
        listen(&mut movie, "root1", "F4SE::Initialized");
        for (path, name) in [("root1", "root"), ("root1.Head_mc", "child")] {
            assert!(movie.set_variable(&format!("{path}.{CREATED}"), &Data::GameFunction(name.to_owned())), "{path}");
        }
        movie.extend(&extender());

        let calls = movie.take_calls();
        let names: Vec<_> = calls.iter().map(|call| &*call.name).collect();
        assert_eq!(names, ["root", "child", "F4SE::Initialized"]);
        let given = movie.variable("root1.f4se");
        assert!(given.is_some());
        for call in &calls[..2] {
            assert_eq!(call.arguments.first(), given.as_ref());
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn menus_show_the_buttons_of_what_somebody_plays_with() {
    let accept = |controls| {
        let opening = Opening { controls, ..Opening::default() };
        game().with_scaleform(files(), |scaleform| {
            let mut movie = scaleform.open_menu_with(menu("SleepWaitMenu"), &opening).unwrap();
            run(&mut movie, 30);
            (movie.variable("root1.Menu_mc.uiPlatform"), movie.shown())
        })
    };
    let [(mouse, with_mouse), (gamepad, with_gamepad)] = [Controls::MouseAndKeyboard, Controls::Gamepad].map(accept);
    assert_eq!([mouse, gamepad], [0.0, 1.0].map(|number| Some(Data::Number(number))));
    assert!(with_mouse != with_gamepad, "the same buttons for both");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn sticks_of_a_gamepad_reach_the_movie() {
    /// `scaleform.gfx.GamePadAnalogEvent.CHANGE`
    const CHANGE: &str = "gamePadAnalogChange";

    game().with_scaleform(files(), |scaleform| {
        let mut movie = scaleform.open_menu(menu("HUDMenu")).unwrap();
        listen(&mut movie, "root1.stage", CHANGE);
        movie.take_calls();
        // The numbers of both sticks are those of the game's `GFxConvertHandler`.
        for (stick, x, y, number) in [(Stick::Left, 0.5, -0.25, 65307.0), (Stick::Right, -1.0, 0.75, 65306.0)] {
            movie.handle(Input::Stick { stick, x, y });
            run(&mut movie, 1);
            let calls = movie.take_calls();
            let [Call { arguments, .. }] = &calls[..] else { panic!("{calls:?}") };
            let [Data::Object(event)] = &arguments[..] else { panic!("{arguments:?}") };
            for (name, value) in [("code", number), ("xvalue", x.into()), ("yvalue", y.into())] {
                assert!(event.contains(&(name.to_owned(), Data::Number(value))), "{stick:?}, {name}: {event:?}");
            }
        }
    });
}
