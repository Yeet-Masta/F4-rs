//! What collides with what, against the game's own filter.

use f4_core::random::Random;
use f4_oracle::game::game;
use f4_physics::{Filter, Layers, Sought};

use super::original;

/// A filter with few groups and the layers that are special, so that each case comes up.
fn any_filter(random: &mut Random) -> Filter {
    const SPECIAL: [u8; 6] = [Layers::BIPED, 12, Layers::CHARACTER, Layers::DEAD_BIPED, Layers::BIPED_ALONE, 63];
    let layer = if random.below(4) == 0 { random.below(64) as u8 } else { SPECIAL[random.below(6) as usize] };
    Filter {
        layer,
        part: random.below(32) as u8,
        group: [0, 1, 1, 2, 2, u16::MAX][random.below(6) as usize],
        is_linked: random.below(3) == 0,
        is_off: random.below(20) == 0,
    }
}

fn any_bits(random: &mut Random) -> u64 {
    u64::from(random.number()) << 32 | u64::from(random.number())
}

#[test]
#[ignore = "needs the game's executable"]
fn filters_decide_as_in_the_game() {
    let game = game();
    game.havok();
    let mut random = Random::new(1);
    let mut collided = 0;
    for _ in 0..50 {
        let layers = Layers {
            // Three of four bits are set, so that other rules decide often enough.
            collides: std::array::from_fn(|_| any_bits(&mut random) | any_bits(&mut random)),
            triggers: 1 << 12 | 1 << random.below(64),
        };
        original::set_layers(&game, &layers);
        for _ in 0..4000 {
            let [one, other] = [(); 2].map(|()| any_filter(&mut random));
            let theirs = original::collide(&game, one, other);
            assert_eq!(layers.collide(one, other), theirs, "{one:?} and {other:?}");
            assert_eq!(layers.finds(Sought { filter: one, layers: None }, other), theirs);
            collided += u32::from(theirs);
            let named = any_bits(&mut random);
            let ours = layers.finds(Sought { filter: one, layers: Some(named) }, other);
            assert_eq!(ours, original::finds(&game, one, named, other), "{one:?} finds {other:?} in {named:#x}");
        }
    }
    assert!((50_000..150_000).contains(&collided), "{collided} of 200000 collide");
}

/// All pairs of limbs that are in the same body.
#[test]
#[ignore = "needs the game's executable"]
fn limbs_collide_as_in_the_game() {
    let game = game();
    game.havok();
    let layers = Layers { collides: [u64::MAX; 64], triggers: 0 };
    original::set_layers(&game, &layers);
    let limb = |part| Filter { layer: Layers::BIPED, part, group: 3, ..Filter::default() };
    for one in 0..32 {
        for other in 0..32 {
            let theirs = original::collide(&game, limb(one), limb(other));
            assert_eq!(layers.collide(limb(one), limb(other)), theirs, "parts {one} and {other}");
        }
    }
}
