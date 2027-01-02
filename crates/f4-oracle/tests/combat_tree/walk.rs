//! Made-up trees, walked by the game's machine and by ours.

use std::env;

use f4_core::{name::Name, random::Random};
use f4_oracle::game::game;

use crate::{
    made::{Answers, Event, Maker, Seen, TREES},
    original::Original,
    ours::Ours,
};

/// How many frames a case has.
const FRAMES: u32 = 40;

/// Walks through the trees of a case with both, and compares them after everything that happens.
fn walk(seed: u32) -> Vec<Seen> {
    let trees = Maker::new(seed).trees();
    let answers = Answers::new(seed);
    let original = Original::new(game(), &trees, answers.clone());
    let random = original.random(seed + 1);
    let (mut original, mut ours) = (original, Ours::new(trees, answers, random));
    // What happens beside time, and how much of that passes.
    let mut outside = Random::new(seed + 2);

    original.start();
    ours.start();
    let mut all = Vec::new();
    let mut before = Vec::new();
    for frame in 0..FRAMES {
        let what = match outside.below(40) {
            0 => {
                original.stop();
                ours.stop();
                if original.is_lost() {
                    return all;
                }
                original.start();
                ours.start();
                "a new start"
            }
            1 | 2 => {
                let tree = TREES[outside.below(3) as usize];
                original.abort_at(tree);
                ours.abort_at(tree);
                "a tree broken off"
            }
            3 | 4 => {
                let data = ours.save();
                original.load(&data);
                ours.load(&data);
                "loading"
            }
            5..10 => {
                let event = if outside.below(2) == 0 { Event::NewThreat } else { Event::UnreachableTarget };
                original.tell(event);
                ours.tell(event);
                "an event"
            }
            _ => "nothing",
        };
        let seconds = [0.0, 0.01, 0.3, 1.0][outside.below(4) as usize];
        original.update(seconds);
        ours.update(seconds);
        if original.is_lost() {
            return all;
        }

        let (theirs, seen) = (original.seen(), ours.seen());
        assert_eq!(seen, theirs, "case {seed}, frame {frame} after {what}, at {:?} from {before:?}", ours.place());
        let (theirs, saved) = (original.save(), ours.save());
        if let Some(place) = first_difference(&saved, &theirs) {
            let rest = |data: &[u8]| data[place.min(data.len())..].iter().take(40).copied().collect::<Vec<_>>();
            let (ours_rest, theirs_rest) = (rest(&saved), rest(&theirs));
            panic!(
                "case {seed}, frame {frame} after {what}, at {:?}: from byte {place} of {} on, {ours_rest:x?} and not \
                 {theirs_rest:x?}",
                ours.place(),
                theirs.len()
            );
        }
        all.extend(seen);
        before = ours.place();
    }
    all
}

/// Changes the name of a node in a save, as if the trees had changed since. Only of one that a thread is in, and not of the
/// first of a thread: the game does not survive it if a thread is on its way to nowhere.
fn forget_a_node(data: &mut [u8], place: &[Vec<Name>], random: &mut Random) -> bool {
    let nodes: Vec<_> = place.iter().flatten().copied().collect();
    let places = |name: Name| -> Vec<_> {
        let mut text = (name.len() as u16).to_le_bytes().to_vec();
        text.extend(name.bytes());
        data.windows(text.len()).enumerate().filter(|(_, other)| *other == text).map(|(place, _)| place + 2).collect()
    };
    let is_only_there = |name: &Name| places(*name).len() == nodes.iter().filter(|other| *other == name).count();
    let names: Vec<_> = place.iter().flat_map(|path| path.iter().skip(1)).copied().filter(is_only_there).collect();
    let Some(&name) = names.get(random.below(names.len() as u32) as usize) else { return false };
    let places = places(name);
    data[places[random.below(places.len() as u32) as usize]] = b'g';
    true
}

/// Where two saves begin to differ.
fn first_difference(ours: &[u8], theirs: &[u8]) -> Option<usize> {
    let same = ours.iter().zip(theirs).take_while(|(ours, theirs)| ours == theirs).count();
    (same < ours.len().max(theirs.len())).then_some(same)
}

#[test]
#[ignore = "needs the game's executable"]
fn both_walk_through_the_same_nodes_in_the_same_frames() {
    /// Cases that are always run. `F4_TREE_CASES` is for more.
    const CASES: u32 = 2_000;

    let first: u32 = env::var("F4_TREE_FIRST").map_or(0, |first| first.parse().unwrap());
    let cases = env::var("F4_TREE_CASES").map_or(CASES, |count| count.parse().unwrap());
    let seen: usize = (first..first + cases).map(|seed| walk(seed).len()).sum();
    assert!(seen > cases as usize * 50, "only {seen} in {cases} cases");
}

#[test]
#[ignore = "needs the game's executable"]
fn saves_from_other_trees_are_read_as_far_as_possible() {
    const CASES: u32 = 400;

    let mut changed = 0;
    for seed in 0..CASES {
        let trees = Maker::new(seed).trees();
        let answers = Answers::new(seed);
        let mut original = Original::new(game(), &trees, answers.clone());
        let random = original.random(seed + 1);
        let mut ours = Ours::new(trees, answers, random);
        let mut outside = Random::new(seed + 2);
        ours.start();
        for _ in 0..outside.below(8) {
            ours.update(0.3);
        }
        let mut data = ours.save();
        changed += usize::from(forget_a_node(&mut data, &ours.place(), &mut outside));
        original.load(&data);
        ours.load(&data);
        let (theirs, saved) = (original.save(), ours.save());
        assert!(saved == theirs, "case {seed}: {saved:x?} and not {theirs:x?} from {data:x?}");
        // What the game does next is not always sound.
        for _ in 0..FRAMES {
            ours.update(0.3);
        }
    }
    assert!(changed > 200, "only {changed}");
}
