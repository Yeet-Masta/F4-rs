//! The game's menus run in our player of Flash movies.

use f4_flash::{Flash, Wanted};
use f4_oracle::{
    game::game,
    scaleform::{FRAME, Files, MENUS, Request},
};
use f4_ui::{Movie, movie::Nobody};

/// How long each menu runs, in frames of the game.
const FRAMES: u32 = 60;

/// Their movies are for the older kind of scripts, which the game does not run.
const NOT_OPENED: [&str; 2] = ["SafeZoneMenu", "TutorialMenu"];

/// What a movie asked for, and the frame that it is at after it ran.
#[derive(Debug)]
struct Run {
    requests: Vec<Request>,
    frame: Option<u32>,
}

/// Runs a movie in our player, and gives it the files that are there.
fn run_ours(files: &Files, path: &str) -> Run {
    let contents = files.read(path).unwrap();
    let mut movie = Flash::open(path, &contents).unwrap();
    let mut requests = vec![Request { path: path.to_owned(), is_found: true }];
    for _ in 0..FRAMES {
        for request in movie.take_requests() {
            let Wanted::File(path) = request.wanted() else { panic!("{path} asks for {request:?}") };
            let (path, contents) = (path.clone(), files.read(path));
            requests.push(Request { path, is_found: contents.is_some() });
            request.answer(contents);
        }
        movie.advance(FRAME, &mut Nobody);
    }
    Run { requests, frame: movie.frame().map(u32::from) }
}

/// Without the order, and without what the two players are known to do in different ways: how they write paths, and how
/// often they ask for movies with fonts. The game's has most of them from its start.
fn comparable(requests: &[Request]) -> Vec<(String, bool)> {
    let mut comparable: Vec<_> = requests
        .iter()
        .map(|request| (request.path.replace('\\', "/"), request.is_found))
        .filter(|(path, _)| !path.contains("/fonts_"))
        .collect();
    comparable.sort();
    comparable
}

#[test]
#[ignore = "needs the game's executable and files"]
fn all_menus_run_and_ask_for_the_same_files() {
    let files = Files::open(&["Fallout4 - Interface.ba2", "DLCRobot - Main.ba2"]);
    let (mut count, mut with_frames) = (0, 0);
    game().with_scaleform(files.clone(), |scaleform| {
        for menu in MENUS.iter().filter(|menu| !NOT_OPENED.contains(&menu.name)) {
            let theirs = {
                let mut movie = scaleform.open(menu.movie).unwrap();
                (0..FRAMES).for_each(|_| movie.advance(FRAME));
                let frame = movie.shown().and_then(|stage| stage.find("root1")?.frame);
                Run { requests: movie.take_requests(), frame }
            };
            let ours = run_ours(&files, menu.movie);
            assert!(ours.requests.iter().all(|request| request.is_found), "{}: {ours:?}", menu.name);
            assert_eq!(comparable(&ours.requests), comparable(&theirs.requests), "{}", menu.name);
            // The game's player knows no frame if the class of the movie is a `Sprite`.
            if theirs.frame.is_some() {
                assert_eq!(ours.frame, theirs.frame, "{}", menu.name);
                with_frames += 1;
            }
            count += 1;
        }
    });
    assert_eq!((count, with_frames), (46, 40));
}
