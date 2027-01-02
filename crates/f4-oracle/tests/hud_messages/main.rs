//! `f4_ui::hud::{messages, notifications, subtitles}` against the game's own models, without a movie. What its movie shows
//! of them is compared in `hud_frame`.

mod models;
#[path = "../scaleform/objects/player.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod player;
mod senders;
mod subtitles;
#[path = "../hud_frame/world.rs"]
mod world;

use f4_core::formulas::experience::Levels;
use f4_oracle::game::{Game, game};
use f4_ui::hud::{
    modes::{Mode, Part},
    notifications::{Gain, Settings, Told},
    panel::Moment,
};
use proptest::{prelude::*, test_runner::TestRunner};

use self::{
    models::{Comes, Event, Models, Shown, any_event, any_gain},
    world::{Given, World, set, take_sounds},
};

fn cases(cases: u32) -> ProptestConfig {
    ProptestConfig { cases, failure_persistence: None, ..ProptestConfig::default() }
}

/// Settings by chance that the game has as well, or the usual ones for a seed of 0.
fn settings(game: &Game, seed: u32) -> Settings {
    let _: Levels = game.settings(0);
    Settings {
        messages: game.settings(seed),
        timing: game.settings(seed),
        pauses: game.settings(seed),
        counting: game.settings(seed),
        perks: game.settings(seed),
        subtitles: game.settings(seed),
    }
}

/// Something happens, or some frames pass, each with so many milliseconds.
#[derive(Clone, Debug)]
enum Step {
    Event(Event),
    Modes(Vec<Mode>),
    Console(bool),
    Wait(u32, u32),
}

/// Without a HUD, nobody else tells the models what the player does.
fn set_modes(models: &Models, modes: &[Mode]) {
    let fits = |part: Part| part.shown().is_shown(modes);
    set(models.messages, 0x15c, fits(Part::Messages));
    for (offset, part) in
        [(0x34, Part::QuestUpdates), (0x54, Part::ExperienceMeter), (0x74, Part::TutorialText), (0x94, Part::Messages)]
    {
        set(models.notifications, offset, fits(part));
    }
}

/// Lets both decide for some frames after each step, and compares them after each frame. Gives what is shown at the end.
fn compare(game: &Game, seed: u32, steps: &[Step]) -> Result<Shown, TestCaseError> {
    let world = World::new(Given::default());
    let (models, mut ours) = (Models::new(), models::Ours::default());
    let mut told = Told { settings: settings(game, seed), ..Told::default() };
    let (mut modes, mut is_console_open, mut now) = (Vec::new(), false, Moment::default());
    set_modes(&models, &modes);
    for step in steps {
        let mut wait = (1, 33);
        match step {
            Step::Event(event) => {
                ours.tell(event, &mut told, &now);
                models.tell(event);
            }
            Step::Modes(open) => {
                modes.clone_from(open);
                set_modes(&models, &modes);
            }
            Step::Console(is_open) => {
                is_console_open = *is_open;
                world.change(|given| given.is_console_open = *is_open);
            }
            Step::Wait(count, each) => wait = (*count, *each),
        }
        for _ in 0..wait.0 {
            now.milliseconds += u64::from(wait.1);
            now.seconds = wait.1 as f32 / 1000.0;
            world.set_time(now.milliseconds, now.seconds);
            let sounds = ours.update(&mut told, &now, &modes, is_console_open);
            models.update();
            prop_assert_eq!(ours.shown(&told), models.shown(), "after {:?}", step);
            prop_assert_eq!(sounds.iter().map(ToString::to_string).collect::<Vec<_>>(), take_sounds());
        }
    }
    Ok(ours.shown(&told))
}

fn run(steps: impl Strategy<Value = Vec<Step>>, count: u32) {
    let mut game = game();
    let _stand_ins = (world::stand_ins(&mut game), models::stand_ins(&mut game));
    let mut runner = TestRunner::new(cases(count));
    let result = runner.run(&(0..40_u32, steps), |(seed, steps)| compare(&game, seed, &steps).map(|_| ()));
    settings(&game, 0);
    result.unwrap_or_else(|failure| panic!("{failure}"));
}

fn wait() -> impl Strategy<Value = Step> {
    (1..60_u32, prop::sample::select(vec![0, 7, 33, 33, 120, 900])).prop_map(|(count, each)| Step::Wait(count, each))
}

/// Two quests that give just the same: after the first one, nothing goes on, as the game takes the second for the first.
#[test]
#[ignore = "needs the game's executable"]
fn the_same_experience_twice_blocks_all_news() {
    let gain = Gain { level: 1, before: 10.0, points: 5.0, comes_with_news: true };
    let complete = |number| Step::Event(Event::QuestCompleted(number, 0, gain, Comes::Before));
    let steps = [complete(0), complete(1), Step::Wait(200, 200)];
    let mut game = game();
    let _stand_ins = (world::stand_ins(&mut game), models::stand_ins(&mut game));
    let shown = compare(&game, 0, &steps).unwrap();
    assert_eq!(shown.headline, Some(["Completed", models::quest_name(0)].map(String::from)));
}

/// Without a HUD, messages and objectives wait, and all others take their turns.
#[test]
#[ignore = "needs the game's executable"]
fn news_take_the_same_turns() {
    let modes = prop::sample::select(vec![Mode::All, Mode::All, Mode::Pause, Mode::Container, Mode::Workshop]);
    let step = prop_oneof![
        8 => any_event().prop_map(Step::Event),
        1 => modes.prop_map(|mode| Step::Modes(vec![mode])),
        1 => any::<bool>().prop_map(Step::Console),
        5 => wait(),
    ];
    run(prop::collection::vec(step, 1..50), 1500);
}

/// Points add up, levels are reached, and one hears it at the same time.
#[test]
#[ignore = "needs the game's executable"]
fn experience_is_counted_the_same() {
    let step = prop_oneof![2 => any_gain().prop_map(|gain| Step::Event(Event::Gain(gain))), 3 => wait()];
    run(prop::collection::vec(step, 1..40), 1500);
}
