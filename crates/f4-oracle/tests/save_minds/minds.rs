//! What people think.

use f4_save::actor::{
    Mind,
    mind::{CurrentPackage, Depth},
};
use std::collections::HashSet;

use f4_forms::FormId;
use f4_save::{FormNumbers, LongList, Measured, Text, actor::mind::KnownValue};

use crate::{
    made_up::{Maker, front, mind_bytes, place_of, read_mind},
    original::{FIRST_PERMANENT_VALUE, FIRST_VALUE, Original, Process, REMEMBERED_VALUES},
    same::assert_same,
};

/// Actor values that the game remembers. It always has all of those that it can.
fn values(maker: &mut Maker, first: u32) -> LongList<KnownValue> {
    LongList(
        (first..first + REMEMBERED_VALUES)
            .map(|value| KnownValue {
                value: FormId(value),
                amount: maker.random.unit(),
                is_outdated: maker.random.below(2) == 0,
            })
            .collect(),
    )
}

/// Takes out what the game cannot hold here, as it depends on records, models or bodies.
fn strip(mind: &mut Mind) {
    mind.basics.package = CurrentPackage(None);
    if let Depth::MiddleHigh { near, .. } | Depth::High { near, .. } = &mut mind.depth {
        near.single_package = CurrentPackage(None);
        near.effects.clear();
        // What is gone is left out.
        near.held.retain(|held| held.base != FormId(0));
        near.queue.retain(|queued| queued.item != FormId(0));
    }
    if let Depth::High { close, .. } = &mut mind.depth {
        close.body = Measured(None);
        close.body_layout = 68;
        close.avoided_places.clear();
        close.idles = None;
        // Texts of the game end at the first 0, and have room for 1,024 bytes while they are read.
        let plain = |text: &mut Text| text.0 = text.0.iter().take(1000).map(|byte| byte % 26 + b'a').collect();
        plain(&mut close.attack_event);
        for response in close.greeting.iter_mut().flat_map(|greeting| &mut greeting.responses) {
            [&mut response.text, &mut response.voice].into_iter().for_each(plain);
        }
        // The game sorts them, and the order of two of the same person depends on how.
        let mut known = HashSet::new();
        close.knowledge.retain(|knowledge| known.insert(knowledge.who));
    }
}

/// What the game changes while it loads somebody.
fn as_loaded(mind: &mut Mind, numbers: &mut FormNumbers) {
    /// The game looks at others in so many steps.
    const DETECTION_STEPS: u32 = 12;

    mind.basics.places.retain(|&place| place != FormId(0));
    mind.basics.places.reverse();
    if let Depth::MiddleHigh { near, .. } | Depth::High { near, .. } = &mut mind.depth {
        near.queue.reverse();
    }
    if let Depth::High { close, .. } = &mut mind.depth {
        close.business.detection_counter %= DETECTION_STEPS;
        if let Some(greeting) = &mut close.greeting
            && usize::try_from(greeting.current).is_ok_and(|current| current >= greeting.responses.len())
        {
            greeting.current = -1;
        }
        // No sound goes on that lips could follow, and one thing is never there.
        (close.business.moves_lips, close.business.unused) = (false, false);
        // One number is there three times.
        let [_, last] = close.business.last_turn_direction_again;
        (close.business.last_turn_direction, close.business.last_turn_direction_again) = (last, [last; 2]);
        for awareness in close.knowledge.iter_mut().filter_map(|knowledge| knowledge.awareness.as_mut()) {
            // The game has as many bits for them.
            awareness.visible_part &= 7;
            awareness.cause &= 3;
        }
        close.knowledge.sort_by_key(|knowledge| place_of(knowledge.who, numbers));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn made_up_minds_are_loaded_and_saved_the_same() {
    let original = Original::new();
    let mut maker = Maker::new(std::env::var("SEED").map_or(1, |s| s.parse().unwrap()));
    for turn in 0..100 {
        let level = turn % 4;
        let mut mind = *maker.person(&front::mind(level)).mind.expect("they think");
        strip(&mut mind);
        if let Some(sizes) = &mut mind.basics.sizes {
            sizes.values = values(&mut maker, FIRST_VALUE);
            sizes.permanent_values = values(&mut maker, FIRST_PERMANENT_VALUE);
        }
        let (bytes, mut numbers) = mind_bytes(&mind);
        let mut process = Process::new(&original, level);
        process.load(&original, &bytes);
        let theirs = read_mind(mind.attention(), &process.save(&original), &numbers);
        as_loaded(&mut mind, &mut numbers);
        assert_same(&mind, &theirs);
    }
}
