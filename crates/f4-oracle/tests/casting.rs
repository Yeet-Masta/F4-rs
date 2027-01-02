//! Casting magic, and what it then does to people, against the game.

mod casting {
    pub mod casters;
    mod made;
    pub mod original;
    pub mod scene;
    pub mod stage;
}
#[path = "magic_kinds/body.rs"]
mod body;
#[path = "actor_values/buffer.rs"]
mod buffer;
#[path = "magic/made_up.rs"]
mod made_up;
#[path = "magic_kinds/memory.rs"]
mod memory;
#[path = "magic_kinds/theirs.rs"]
#[expect(dead_code, reason = "no answer about disguises comes late here")]
mod theirs;
#[path = "magic/world.rs"]
#[expect(dead_code, reason = "this test needs no texts")]
mod world;

use casting::{
    casters, original,
    scene::{Theatre, act, address, cast, magic, seeds, tuning},
    stage,
};
use f4_gameplay::{
    conditions::people::magic::Hand,
    magic::{
        active::{ActiveEffects, Rules},
        cast::{Channel, Choice, Who},
    },
};
use world::World;

/// Random people, whom random magic hits, for many frames.
#[test]
#[ignore = "needs the game's executable and files"]
fn people_under_magic_feel_the_same() {
    for world in [World::real(), World::made_up()] {
        let theatre = Theatre::new(world);
        let (mut added, mut events) = (0, 0);
        for seed in seeds() {
            theatre.play(seed, |scene, random| {
                for _ in 0..200 {
                    if !scene.is_over {
                        act(scene, random);
                        events += 1;
                    }
                }
                added += scene.effects.iter().map(ActiveEffects::len).sum::<usize>();
            });
        }
        assert_ne!(added, 0);
        println!("{events} events");
        assert!(events > 190 * seeds().len());
    }
}

/// Random people, who cast random magic at themselves and each other, for many frames.
#[test]
#[ignore = "needs the game's executable and files"]
fn people_cast_the_same() {
    for world in [World::real(), World::made_up()] {
        let theatre = Theatre::new(world);
        let (mut added, mut frames) = (0, 0);
        for seed in seeds() {
            theatre.play(seed, |scene, random| {
                let hands = [Hand::Left, Hand::Right, Hand::Voice, Hand::Instant];
                let keys = scene.stage.keys.iter();
                let mut channels: Vec<_> = keys
                    .map(|&key| {
                        let [left, right, voice, at_once] = hands.map(|hand| Who::Person(key, hand));
                        let object = Who::Object { object: key.into(), blamed: None };
                        [left, right, voice, at_once, object].map(Channel::new)
                    })
                    .collect();
                casters::begin(scene.game, scene.people);
                scene.needs_numbers = true;
                for _ in 0..200 {
                    if !scene.is_over {
                        cast(scene, &mut channels, random);
                        frames += 1;
                    }
                }
                added += scene.effects.iter().map(ActiveEffects::len).sum::<usize>();
            });
        }
        assert_ne!(added, 0);
        println!("{frames} things happened");
        assert!(frames > 190 * seeds().len());
    }
}

/// Which effects decide how far all magic reaches.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_effects_decide() {
    for plugins in [World::real(), World::made_up()] {
        let game = plugins.game();
        let rules = Rules::new(&plugins.forms, Box::leak(Box::default()), tuning(&game, 0));
        for (id, item) in magic(plugins) {
            let Choice { main, widest, placed, summons_giant } = Choice::of(&item, &rules);
            let theirs = casters::choose(&game, plugins, id);
            assert_eq!(([main, widest], placed, summons_giant), theirs, "{id}");
        }
    }
}
