//! Variables, calls into movies, mouse and keyboard.

use std::slice;

use f4_oracle::{
    game::{Game, game},
    player::{Answers, Call, Data, Input, Shown},
    scaleform::Movie,
};

use super::{FRAMES, files, menu, run};

const CONSOLE: &str = "root1.AnimHolder_mc.Menu_mc";

/// What somebody does, one frame after the other.
fn act(movie: &mut Movie, inputs: impl IntoIterator<Item = Input>) {
    for input in inputs {
        movie.handle(input);
        run(movie, 1);
    }
}

/// Opens the console as the game does, and waits until it is there.
fn show_console(movie: &mut Movie) {
    assert_eq!(movie.call(&format!("{CONSOLE}.Show"), &[]), Some(Data::Nothing));
    run(movie, FRAMES);
}

/// Where something with this text begins, in pixels of the movie. Nothing on the way may be turned.
fn place_of(shown: &Shown, text: &str) -> Option<[f64; 2]> {
    let [x, y] = if shown.text.as_deref() == Some(text) {
        [0.0, 0.0]
    } else {
        shown.children.iter().filter(|child| child.is_visible).find_map(|child| place_of(child, text))?
    };
    let place = shown.place;
    Some([place.x + place.scale_x * x, place.y + place.scale_y * y])
}

/// Somebody points at a place and clicks.
fn click([x, y]: [f64; 2]) -> [Input; 3] {
    let (x, y) = (x as f32, y as f32);
    [Input::MouseMove { x, y }, Input::MouseDown { x, y }, Input::MouseUp { x, y }]
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_typed_command_reaches_the_game() {
    const ENTER: u32 = 13;

    game().with_scaleform(files(), |scaleform| {
        let mut movie = scaleform.open_menu(menu("Console")).unwrap();
        act(&mut movie, "ignored".chars().map(Input::Letter));
        show_console(&mut movie);
        assert_eq!(movie.variable("root1.stage.focus"), Some(Data::Shown("CommandEntry".to_owned())));
        act(&mut movie, "player.additem é".chars().map(Input::Letter));
        let typed = "player.additem é";
        assert_eq!(movie.variable(&format!("{CONSOLE}.CommandEntry.text")), Some(typed.into()));
        assert_eq!(movie.take_calls(), []);

        act(&mut movie, [Input::KeyDown(ENTER), Input::KeyUp(ENTER)]);
        let call = Call { name: "executeCommand".to_owned(), arguments: vec![typed.into()] };
        assert_eq!(movie.take_calls(), [call]);
        assert_eq!(movie.variable(&format!("{CONSOLE}.CommandEntry.text")), Some("".into()));
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_click_hits_the_button_that_is_shown_there() {
    game().with_scaleform(files(), |scaleform| {
        let mut movie = scaleform.open_menu(menu("SleepWaitMenu")).unwrap();
        run(&mut movie, FRAMES);
        let shown = movie.shown().unwrap();
        let [cancel, ok] = ["CANCEL", "OK"].map(|text| place_of(&shown, text).unwrap().map(|edge| edge + 5.0));
        for (place, function) in [(cancel, Some("Cancel")), (ok, Some("Accept")), ([5.0, 5.0], None)] {
            act(&mut movie, click(place));
            let calls = movie.take_calls();
            assert_eq!(calls.iter().map(|call| &*call.name).collect::<Vec<_>>(), Vec::from_iter(function), "{place:?}");
        }
        // Without letting go of the button, nothing has been clicked.
        act(&mut movie, click(cancel).into_iter().take(2));
        assert_eq!(movie.take_calls(), []);
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_wheel_scrolls_what_is_under_the_mouse() {
    game().with_scaleform(files(), |scaleform| {
        let mut movie = scaleform.open_menu(menu("Console")).unwrap();
        show_console(&mut movie);
        let history = format!("{CONSOLE}.CommandHistory");
        let lines: Vec<_> = (0..60).map(|line| line.to_string()).collect();
        assert!(movie.set_variable(&format!("{history}.text"), &lines.join("\n").as_str().into()));
        run(&mut movie, 1);

        let first_line = |movie: &Movie| movie.variable(&format!("{history}.scrollV"));
        let [x, y] = [300.0, 550.0];
        act(&mut movie, [Input::MouseMove { x, y }]);
        assert_eq!(first_line(&movie), Some(Data::Number(1.0)));
        act(&mut movie, [-1, -1, -1].map(|lines| Input::MouseWheel { x, y, lines }));
        assert_eq!(first_line(&movie), Some(Data::Number(4.0)));
        act(&mut movie, [Input::MouseWheel { x, y, lines: 1 }]);
        assert_eq!(first_line(&movie), Some(Data::Number(3.0)));
        // Above the console.
        act(&mut movie, [Input::MouseMove { x, y: 20.0 }, Input::MouseWheel { x, y: 20.0, lines: 1 }]);
        assert_eq!(first_line(&movie), Some(Data::Number(3.0)));
    });
}

/// The expected values are what functions of `Array` give by the rules of ActionScript.
#[test]
#[ignore = "needs the game's executable and files"]
fn values_mean_the_same_in_the_movie() {
    game().with_scaleform(files(), |scaleform| {
        let mut movie = scaleform.open_menu(menu("Console")).unwrap();
        let object = Data::Object(vec![("a".to_owned(), Data::List(vec![])), ("b".to_owned(), Data::Number(-2.5))]);
        let items =
            [Data::Number(1.0), "zwei".into(), Data::Bool(true), Data::Null, Data::Nothing, Data::NotANumber, object];
        let list = Data::List(items.to_vec());
        assert!(movie.set_variable("root1.list", &list));
        assert_eq!(movie.variable("root1.list"), Some(list));

        assert_eq!(movie.variable("root1.list.length"), Some(Data::Number(7.0)));
        let joined = movie.call("root1.list.join", &["-".into()]);
        assert_eq!(joined, Some("1-zwei-true---NaN-[object Object]".into()));
        for (index, item) in items[..3].iter().enumerate() {
            let found = movie.call("root1.list.indexOf", slice::from_ref(item));
            assert_eq!(found, Some(Data::Number(index as f64)), "{item:?}");
        }
        // Looking for a place goes on from the one that is asked for.
        assert_eq!(movie.call("root1.list.indexOf", &["zwei".into(), 2.0.into()]), Some(Data::Number(-1.0)));
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_movie_gets_what_the_game_answers() {
    game().with_scaleform(files(), |scaleform| {
        let mut movie = scaleform.open_menu(menu("Console")).unwrap();
        let function = format!("{CONSOLE}.BGSCodeObj.executeCommand");
        assert_eq!(movie.call(&function, &[]), Some(Data::Nothing));
        for answer in [Data::Number(7.0), "done".into(), Data::List(vec![Data::Bool(false)])] {
            movie.answer(&Answers::always("executeCommand", answer.clone()));
            assert_eq!(movie.call(&function, slice::from_ref(&answer)), Some(answer));
        }
        let arguments: Vec<_> = movie.take_calls().into_iter().map(|call| call.arguments).collect();
        let expected =
            [vec![], vec![Data::Number(7.0)], vec!["done".into()], vec![Data::List(vec![Data::Bool(false)])]];
        assert_eq!(arguments, expected);
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn what_is_not_there_gives_nothing() {
    game().with_scaleform(files(), |scaleform| {
        let missing = scaleform.open(r"Interface\NoMenu.swf");
        assert!(missing.is_err());
        drop(missing);

        let mut movie = scaleform.open_menu(menu("Console")).unwrap();
        for path in ["root1.nothing", "nothing.x", "root1.nothing.x"] {
            assert_eq!(movie.variable(path), None, "{path}");
            assert_eq!(movie.call(path, &[]), None, "{path}");
        }
        assert!(!movie.set_variable("root1.nothing.x", &Data::Null));
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn menus_know_the_screen_and_what_somebody_plays_with() {
    let number = |number: f64| Some(Data::Number(number));
    game().with_scaleform(files(), |scaleform| {
        // The defaults of `fSafeZoneXWide` and `fSafeZoneYWide`. Number 0 stands for mouse and keyboard.
        let mut movie = scaleform.open_menu(menu("MainMenu")).unwrap();
        for (name, value) in [("SafeX", 64.0), ("SafeY", 36.0), ("uiPlatform", 0.0)] {
            assert_eq!(movie.variable(&format!("root1.Menu_mc.{name}")), number(value), "{name}");
        }
        act(&mut movie, [Input::MouseMove { x: 320.0, y: 180.0 }]);
        assert_eq!([movie.variable("root1.mouseX"), movie.variable("root1.mouseY")], [number(320.0), number(180.0)]);
        drop(movie);

        // This one has 1280 to 800 pixels, and is stretched to a screen with 720 lines.
        let mut movie = scaleform.open_menu(menu("FaderMenu (16:10)")).unwrap();
        act(&mut movie, [Input::MouseMove { x: 320.0, y: 180.0 }]);
        assert_eq!([movie.variable("root1.mouseX"), movie.variable("root1.mouseY")], [number(320.0), number(200.0)]);
    });
}

/// What this changes in the game while movies run, besides the objects of Scaleform itself.
#[derive(PartialEq)]
struct Lent {
    code: Vec<u8>,
    /// The function that opens files.
    opener: usize,
    /// Width and height.
    screen: [u32; 2],
    random: [u32; 10],
}

impl Lent {
    fn read(game: &Game) -> Self {
        const CODE: std::ops::Range<usize> = 0x1_4000_1000..0x1_42c0_c000;
        // SAFETY: all of these lie within the image, and nothing runs the game meanwhile.
        unsafe {
            Self {
                code: slice::from_raw_parts(game.global::<u8>(CODE.start), CODE.len()).to_vec(),
                opener: *game.global(0x1_42eb_9728),
                screen: *game.global(0x1_4654_1f68),
                random: *game.global(0x1_438a_0458),
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_game_is_as_before_when_the_movies_end() {
    /// `BSScaleformFileOpener::OpenFileEx`
    const ORIGINAL_OPENER: usize = 0x1_4211_4720;

    let mut game = game();
    let before = Lent::read(&game);
    game.with_scaleform(files(), |scaleform| {
        // The only movie that asks for random numbers in its first second.
        let mut movie = scaleform.open(r"Interface\Pipboy_RadioPage.swf").unwrap();
        run(&mut movie, FRAMES);
        drop(movie);
        scaleform.open_menu(menu("HUDMenu")).unwrap();
    });
    let after = Lent::read(&game);
    // Tests before this one may have left these two changed already.
    assert_eq!((after.opener, after.screen), (ORIGINAL_OPENER, [0, 0]));
    assert!(before == after, "code or random numbers of the game are not as they were");
}
