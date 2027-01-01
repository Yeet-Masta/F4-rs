//! Every movie in the archives.

use f4_oracle::{
    game::{Game, game},
    player::{Message, Place, Shown},
};

use super::{
    ARCHIVES, Answers, FRAMES, answers, files,
    swf::{Placed, Swf},
};

/// Movies for an older kind of scripts. The game starts Scaleform without it, so that they do not run there either.
const OLD: [&str; 4] = [
    r"Interface\Exported\Placeholder.gfx",
    r"Interface\Exported\RaceSex_menu.gfx",
    r"Interface\Exported\SafeZone.gfx",
    r"Interface\Exported\TutorialMenu.gfx",
];

/// Runs each of these movies, and gives the answers of those that Scaleform opens.
fn run_all<'a>(game: &mut Game, paths: impl Iterator<Item = &'a str>) -> Vec<(&'a str, Option<Answers>)> {
    game.with_scaleform(files(), |scaleform| {
        paths
            .map(|path| match scaleform.open(path) {
                Ok(mut movie) => (path, Some(answers(&mut movie))),
                Err(error) => {
                    let says_why = |message: &Message| matches!(message, Message::Player(text) if text.contains("AS2"));
                    assert!(error.messages.iter().any(says_why), "{path}: {error:?}");
                    (path, None)
                }
            })
            .collect()
    })
}

#[test]
#[ignore = "needs the game's executable and archives"]
fn every_movie_runs_for_a_second_and_answers_the_same_again() {
    let files = files();
    let paths = files.movies();
    assert!(paths.len() >= 349, "only {} movies in {ARCHIVES:?}", paths.len());

    let mut game = game();
    let first = run_all(&mut game, paths.iter().copied());
    // In the other order, so that nothing may be left of the movies before.
    let mut second = run_all(&mut game, paths.iter().rev().copied());
    second.reverse();

    for ((path, first), (_, second)) in first.iter().zip(&second) {
        assert_eq!(first.is_none(), OLD.contains(path), "{path}");
        assert_eq!(first, second, "{path}");
        let Some(answers) = first else { continue };
        let missing: Vec<_> = answers.requests.iter().filter(|request| !request.is_found).collect();
        assert!(missing.is_empty(), "{path} asks for {missing:?}");
        let root = answers.shown.as_ref().and_then(|stage| stage.find("root1"));
        assert!(root.is_some(), "{path} shows nothing");
    }
}

/// Whether something is where the file says. Scaleform calculates places from numbers with 32 bits, and multiplies with
/// 0.05 where the test divides by 20. The files have steps of 0.05 pixels and of 1 / 65536 for sizes.
fn is_at(shown: Place, expected: Place) -> bool {
    let is_near = |left: f64, right: f64| (left - right).abs() < 1e-6;
    // Half a turn to the left is half a turn to the right.
    let turned = (shown.rotation - expected.rotation).rem_euclid(360.0);
    is_near(shown.x, expected.x)
        && is_near(shown.y, expected.y)
        && is_near(shown.scale_x, expected.scale_x)
        && is_near(shown.scale_y, expected.scale_y)
        && is_near(turned.min(360.0 - turned), 0.0)
        && is_near(shown.alpha, expected.alpha)
}

/// Compares what a player shows with what the file says.
fn check(shown: &Shown, expected: &[Placed]) -> Result<(), String> {
    let is_right = |(shown, expected): (&Shown, &Placed)| {
        is_at(shown.place, expected.place) && expected.name.as_ref().is_none_or(|name| *name == shown.name)
    };
    if shown.children.len() == expected.len() && shown.children.iter().zip(expected).all(is_right) {
        return Ok(());
    }
    let shown: Vec<_> = shown.children.iter().map(|child| (&child.name, child.place)).collect();
    Err(format!("shows {shown:?}, and the file has {expected:?}"))
}

/// The control: here the answers are known without the game.
#[test]
#[ignore = "needs the game's executable and archives"]
fn movies_without_scripts_show_what_their_files_say() {
    let files = files();
    let (mut movies, mut frames, mut things, mut names) = (0, 0, 0, 0);
    let mut failures = Vec::new();
    game().with_scaleform(files.clone(), |scaleform| {
        for path in files.movies().into_iter().filter(|path| !OLD.contains(path)) {
            let file = Swf::read(&files.read(path).unwrap());
            if file.has_scripts {
                continue;
            }
            movies += 1;
            let mut movie = scaleform.open(path).unwrap();
            for (index, expected) in file.frames.iter().take(FRAMES as usize).enumerate() {
                if index > 0 {
                    movie.advance(1.0 / file.rate);
                }
                let stage = movie.shown().unwrap();
                let root = stage.find("root1").unwrap();
                let result = check(root, expected);
                if root.frame != Some(index as u32 + 1) || result.is_err() {
                    failures.push(format!("{path}, frame {} as {:?}: {result:?}", index + 1, root.frame));
                    break;
                }
                frames += 1;
                things += expected.len();
                names += expected.iter().filter(|placed| placed.name.is_some()).count();
            }
        }
    });
    assert!(
        failures.is_empty(),
        "{} of {movies} differ:\n{}",
        failures.len(),
        failures[..failures.len().min(8)].join("\n")
    );
    println!("{movies} movies, {frames} frames, {things} things, {names} of them with a name");
    assert!(movies >= 246 && frames >= 4000 && names >= 400, "too few to prove anything");
}
