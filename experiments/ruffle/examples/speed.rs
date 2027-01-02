//! Measures how long the two players take for the HUD, without drawing it.

use std::time::Instant;

use f4_oracle::{
    player::{Data, Opening},
    scaleform::{Files, MENUS},
};
use ruffle_experiment::{
    both::{Both, with_scaleform},
    mods::{GAME, Mods},
};

const FRAMES: u32 = 2000;

/// The middle and the 99th of 100 times, in milliseconds.
fn summary(mut times: Vec<f64>) -> String {
    times.sort_by(f64::total_cmp);
    let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize];
    format!("{:.3} ms, 99 % below {:.3} ms, longest {:.3} ms", at(0.5), at(0.99), at(1.0))
}

/// Runs the HUD while its meters move, as they do in a fight.
fn measure(both: &mut Both, name: &str) {
    const FRAME: f32 = 1.0 / 60.0;
    let mut times = [Vec::new(), Vec::new()];
    for frame in 0..FRAMES {
        let share = Data::Number(f64::from(frame % 100) / 100.0);
        let meters = ["LeftMeters_mc.HPMeter_mc", "RightMeters_mc.ActionPointMeter_mc"];
        let paths = meters.map(|meter| format!("root1.{meter}.MeterBar_mc.Percent"));
        let start = Instant::now();
        for path in &paths {
            both.game.set_variable(path, &share);
        }
        both.game.advance(FRAME);
        let middle = Instant::now();
        for path in &paths {
            both.ruffle.set_variable(path, &share);
        }
        both.ruffle.advance(FRAME);
        let times_now = [middle - start, middle.elapsed()];
        for (times, time) in times.iter_mut().zip(times_now) {
            times.push(time.as_secs_f64() * 1e3);
        }
    }
    let [game, ruffle] = times.map(summary);
    println!("{name}: the game {game}\n{name}: Ruffle {ruffle}");
}

fn main() {
    let files = Files::open(&GAME);
    let mods = std::env::args().nth(1).is_some().then(Mods::framework);
    let files = mods.as_ref().map_or(&files, |mods| &mods.files);
    with_scaleform(files, |scaleform| {
        for name in ["HUDMenu", "PipboyMenu", "MainMenu"] {
            let menu = MENUS.iter().find(|menu| menu.name == name).expect("the menu is in the list");
            drop(Both::open_menu(scaleform, files, menu));
            let functions = scaleform.functions(menu);
            let start = Instant::now();
            drop(scaleform.open_menu(menu));
            let middle = Instant::now();
            drop(ruffle_experiment::Movie::open_menu(files, menu, functions, &Opening::default()));
            println!("{name} opens: the game {:?}, Ruffle {:?}", middle - start, middle.elapsed());
        }
        let menu = MENUS.iter().find(|menu| menu.name == "HUDMenu").expect("the game has a HUD");
        let mut both = Both::open_menu(scaleform, files, menu).expect("the HUD can be opened");
        both.run(30);
        measure(&mut both, "HUD");
        if mods.is_some() {
            for text in [
                "| HUDFramework | LoadWidget | iHUDController.swf | 1 | 110 | 120 | 1 | 1 | 1 |",
                "| HUDFramework | GenericUpdate | 1 | 1 | 0 | 0.3 | 0 | 0 | 0 | 0 | 0 |",
            ] {
                both.call("root1.HUDFramework.callback", &[text.into()]);
                both.run(30);
            }
            measure(&mut both, "HUD with mods");
        }
    });
}
