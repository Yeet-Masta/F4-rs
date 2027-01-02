//! All movies of the game, without the game behind them.

use f4_oracle::scaleform::Files;
use ruffle_experiment::{
    both::{Both, with_scaleform},
    mods::GAME,
};

use super::{FRAMES, errors, lone_calls, surprises};

/// Movies that do not do the same in both players.
const DIFFERENT: [(&str, &str); 13] = [
    (r"Interface\Exported\Placeholder.gfx", "scripts of an older kind, which the game does not run"),
    (r"Interface\Exported\RaceSex_menu.gfx", "scripts of an older kind, which the game does not run"),
    (r"Interface\Exported\SafeZone.gfx", "scripts of an older kind, which the game does not run"),
    (r"Interface\Exported\TutorialMenu.gfx", "scripts of an older kind, which the game does not run"),
    (r"Interface\Exported\TextEntry.gfx", "does not say which kind of scripts it has, so that Ruffle takes the older"),
    (r"Interface\BarterMenu.swf", "a script of a frame ends with an error, as the game is missing, and Ruffle goes on"),
    (r"Interface\ContainerMenu.swf", "as the last one"),
    (r"Programs\GJ_Defrag.swf", "as the last one"),
    (r"Programs\Grognak.swf", "an error in the game's player, which Ruffle does not have"),
    (r"Interface\fonts_console.swf", "samples of letters, with `<=>` among them"),
    (r"Interface\fonts_en.swf", "as the last one"),
    (r"Programs\fonts_programs.swf", "as the last one"),
    (r"Programs\Automatron\fonts_programs.swf", "as the last one"),
];

/// One of eight, which takes some seconds, or all of them if `F4_ALL_MOVIES` is set.
#[test]
#[ignore = "needs the game's executable and files"]
fn movies_do_the_same() {
    let files = Files::open(&GAME);
    let step = if std::env::var_os("F4_ALL_MOVIES").is_some() { 1 } else { 8 };
    let paths: Vec<_> = files.movies().into_iter().map(str::to_owned).collect();
    let mut surprising = Vec::new();
    with_scaleform(&files, |scaleform| {
        for path in paths.iter().step_by(step) {
            let is_same = Both::open(scaleform, &files, path).is_ok_and(|mut both| {
                both.run(FRAMES);
                let [game, ruffle] = errors(&mut both);
                surprises(&mut both).is_empty() && lone_calls(&mut both).iter().all(Vec::is_empty) && game == ruffle
            });
            let is_expected = !DIFFERENT.iter().any(|(different, _)| different == path);
            if is_same != is_expected {
                surprising.push(path);
            }
        }
    });
    assert!(surprising.is_empty(), "the same although we know a difference, or the other way round: {surprising:?}");
}
