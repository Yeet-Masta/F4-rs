//! `f4_ai::combat::formulas` against the game.

mod casting;
mod close;
mod cover;
mod flight;
mod guns;
mod melee;
mod ranged;
mod ranges;
mod scene;
mod temper;
mod threats;

use std::fs;

use f4_formats::plugin::{self, Item, Items, Record};
use f4_forms::{
    Form, FormType,
    combat::CombatStyle,
    load_order::{Plugin, Slot},
    record::Origin,
};
use f4_oracle::{
    data,
    game::{Game, game},
    numbers::many_cases,
};
use proptest::{prelude::*, test_runner::TestCaseResult};

use scene::{Dice, Scene};

/// Compares all formulas of a topic in one scene. The seed is that of the settings and of the random numbers.
type Compare = fn(&Game, &Scene, u32) -> TestCaseResult;

const TOPICS: [Compare; 10] = [
    temper::compare,
    close::compare,
    cover::compare,
    flight::compare,
    casting::compare,
    melee::compare,
    ranged::compare,
    ranges::compare,
    guns::compare,
    threats::compare,
];

/// Seeds of the settings. 0 stands for the game's own values.
fn settings() -> impl Strategy<Value = u32> {
    prop_oneof![1 => Just(0u32), 3 => any::<u32>()]
}

/// Compares the formulas of a topic for a made-up style.
fn compare_made_up(compare: Compare, settings: u32, seed: u32) -> TestCaseResult {
    let mut dice = Dice::new(seed);
    let style = dice.style();
    let mut game = game();
    let scene = Scene::new(&mut game, style, &mut dice);
    compare(&game, &scene, settings)
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn temper_is_the_same(settings in settings(), seed: u32) {
        compare_made_up(temper::compare, settings, seed)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn moving_close_to_the_enemy(settings in settings(), seed: u32) {
        compare_made_up(close::compare, settings, seed)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn fighting_from_cover(settings in settings(), seed: u32) {
        compare_made_up(cover::compare, settings, seed)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn fighting_in_the_air(settings in settings(), seed: u32) {
        compare_made_up(flight::compare, settings, seed)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn casting_and_healing(settings in settings(), seed: u32) {
        compare_made_up(casting::compare, settings, seed)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn blows_and_blocking(settings in settings(), seed: u32) {
        compare_made_up(melee::compare, settings, seed)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn moving_while_shooting(settings in settings(), seed: u32) {
        compare_made_up(ranged::compare, settings, seed)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn distances_from_the_target(settings in settings(), seed: u32) {
        compare_made_up(ranges::compare, settings, seed)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn shooting_with_guns(settings in settings(), seed: u32) {
        compare_made_up(guns::compare, settings, seed)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn getting_out_of_the_way(settings in settings(), seed: u32) {
        compare_made_up(threats::compare, settings, seed)?;
    }
}

/// The combat styles in the owner's plugins.
fn owners_styles() -> Vec<CombatStyle> {
    fn read(items: Items<'_>, styles: &mut Vec<CombatStyle>) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) if record.tag == CombatStyle::TAG => styles.push(read_style(&record)),
                Item::Record(_) => {}
                Item::Group(group) => read(group.items, styles),
            }
        }
    }
    let mut styles = Vec::new();
    for path in data::files("esm") {
        let contents = fs::read(path).unwrap();
        read(plugin::read(&contents).unwrap().1, &mut styles);
    }
    styles
}

fn read_style(record: &Record<'_>) -> CombatStyle {
    let plugin = Plugin {
        name: String::new(),
        header: plugin::Header::default(),
        slot: Slot::Normal(0xff),
        masters: (0..=0xff).map(Slot::Normal).collect(),
    };
    Form::read(record, Origin { plugin: &plugin, texts: None }, None).unwrap().0.data
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn every_style_of_the_owner() {
    /// How many scenes each style is tried in, and how many of them have the game's own settings.
    const SCENES: u32 = 60;
    const USUAL: u32 = 20;

    let styles = owners_styles();
    assert!(styles.len() > 50, "only {} styles", styles.len());
    for (style, number) in styles.iter().zip(1..) {
        for scene_number in 0..SCENES {
            let seed = number * SCENES + scene_number;
            let mut game = game();
            let scene = Scene::new(&mut game, style.clone(), &mut Dice::new(seed));
            let settings = if scene_number < USUAL { 0 } else { seed };
            for compare in TOPICS {
                if let Err(error) = compare(&game, &scene, settings) {
                    panic!("style {number}, scene {scene_number}: {error}\n{style:?}");
                }
            }
        }
    }
}

/// Fails if the game and the port have not used the same random numbers so far.
fn same_random_numbers(game: &Game, random: &mut f4_core::random::Random) -> TestCaseResult {
    // SAFETY: the signature of `BSRandom::Float`.
    let original = unsafe { game.function::<unsafe extern "win64" fn(f32, f32) -> f32>(0x1_41b1_2e50)(0.0, 1.0) };
    prop_assert_eq!(random.between(0.0, 1.0), original, "another count of random numbers was used");
    Ok(())
}
