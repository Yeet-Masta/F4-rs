//! Nodes of the story manager, and idles.

use std::{collections::BTreeMap, ffi::c_void};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form, Link,
    idle::Idle,
    story::{StoryBranch, StoryEvent, StoryNode, StoryQuests},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare, compare_one, compare_records,
    conditions::{conditions, same_conditions},
    field, linked, map_entries,
    models::same_path,
    raw,
};

pub const SPECIAL: Special = Special::NONE;

fn same_story_node(ours: &StoryNode, theirs: &GameForm) {
    // SAFETY: the places and types are those of `BGSStoryManagerNodeBase`.
    unsafe {
        assert_eq!([raw(ours.parent), raw(ours.previous)], theirs.get::<[u64; 2]>(0x28));
        assert_eq!([ours.most_quests, ours.flags], theirs.get::<[u32; 2]>(0x38));
    }
    same_conditions(&ours.conditions.list, &conditions(theirs, 0x40));
}

/// What a `BSTHashMap` from quests to numbers at this offset has.
fn quest_numbers(form: &GameForm, offset: usize) -> BTreeMap<u64, u32> {
    // SAFETY: the callers know that there is one.
    unsafe { map_entries(form.address + offset, 0x10) }
        .iter()
        // SAFETY: the quest and the number are at the front of each entry.
        .map(|entry| unsafe { (entry.get(0), entry.get(8)) })
        .collect()
}

fn same_story_quests(ours: &Form<StoryQuests>, theirs: &GameForm) {
    // The game takes the plugin of the form for these, and the test has none.
    let raw = |quest| raw(quest) & 0xff_ffff;
    let StoryQuests { node, quests_to_start, hours_until_reset, quests, .. } = &ours.data;
    same_story_node(node, theirs);
    // SAFETY: the places and types are those of `BGSStoryManagerQuestNode`.
    unsafe {
        let children: Vec<_> = quests.iter().map(|quest| raw(quest.quest)).collect();
        assert_eq!((children, *quests_to_start), (theirs.array::<u64>(0x48), theirs.get(0xc0)));
    }
    let flags = quests.iter().filter_map(|quest| Some((raw(quest.quest), quest.flags?)));
    assert_eq!(flags.collect::<BTreeMap<_, _>>(), quest_numbers(theirs, 0x60));
    let hours = quests.iter().map(|quest| (raw(quest.quest), quest.hours_until_reset));
    let hours = std::iter::once((0, *hours_until_reset)).chain(hours);
    let hours: BTreeMap<_, _> = hours.filter_map(|(quest, hours)| Some((quest, hours?.to_bits()))).collect();
    assert_eq!(hours, quest_numbers(theirs, 0x90));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn story_nodes_and_idles_mean_the_same() {
    let texts = [b"CTDA", b"CIS1", b"CIS2", b"CITC", b"QNAM"];
    compare_records::<StoryBranch>(&texts, &[], false, |ours, theirs| same_story_node(&ours.data.node, theirs));
    // The number of conditions twice, with one too many behind it.
    let [count, condition] = [(*b"CITC", 4), (*b"CTDA", 32)].map(|(tag, size)| {
        let mut value = vec![0; size];
        value[0] = 1;
        field(Tag(tag), &value)
    });
    let text = field(Tag(*b"CIS1"), b"text\0");
    let twice = [&count, &condition, &count, &condition, &condition, &text].map(Vec::as_slice).concat();
    compare_one::<StoryBranch>(131, &twice, |ours, theirs| same_story_node(&ours.data.node, theirs));
    // SAFETY: the event is there.
    compare_records::<StoryEvent>(&texts, &[], false, |ours, theirs| unsafe {
        same_story_node(&ours.data.node, theirs);
        assert_eq!(u64::from(u32::from_le_bytes(ours.data.event)), theirs.get::<u64>(0x60));
    });
    compare_records::<StoryQuests>(&texts, &[], false, same_story_quests);
    let mut random = Random::new(1);
    for _ in 0..3000 {
        let number = |tag, number: u32| field(Tag(tag), &number.to_le_bytes());
        let mut data = Vec::new();
        if random.below(2) == 0 {
            data.extend(number(*b"MNAM", random.below(5)));
        }
        if random.below(2) == 0 {
            data.extend(number(*b"HNAM", random.below(100)));
        }
        let quests = random.below(5);
        // Fewer than there are: the others are ignored.
        data.extend(number(*b"QNAM", random.below(quests + 1)));
        for _ in 0..quests {
            data.extend(number(*b"NNAM", 1 + random.below(3)));
            if random.below(2) == 0 {
                data.extend(number(*b"FNAM", random.below(4)));
            }
            if random.below(2) == 0 {
                data.extend(number(*b"RNAM", random.below(100)));
            }
        }
        compare_one(131, &data, same_story_quests);
    }

    // The game adds each animation to a list of all, which does not exist here.
    unsafe extern "win64" fn add_nothing(_: usize, _: usize) {}
    // SAFETY: this is `TESIdleManager::AddLoadedIdle`, with the same parameters.
    unsafe { game().replace(0x1_405a_a220, add_nothing as *const c_void) };
    let same_idle = |ours: &Form<Idle>, theirs: &GameForm| {
        let ours = &ours.data;
        same_conditions(&ours.conditions, &conditions(theirs, 0x20));
        // SAFETY: the places and types are those of `TESIdleForm`.
        unsafe {
            assert_eq!((ours.loops, ours.flags), (theirs.get(0x28), theirs.get(0x2a)));
            assert_eq!(ours.replay_delay, theirs.get::<u16>(0x2c));
            // The game only keeps actions above animations in its list of all animations.
            let parent =
                ours.parent.filter(|parent| !linked::is_linked() || linked::target(Link::<Idle>::new(parent.id)) != 0);
            assert_eq!([raw(parent), raw(ours.previous)], theirs.get::<[u64; 2]>(0x38));
        }
        same_path(&ours.behavior, theirs, 0x48);
        same_path(&ours.event, theirs, 0x50);
        same_path(&ours.animation, theirs, 0x58);
    };
    compare::<Idle>(&[b"CTDA", b"CIS1", b"CIS2", b"DNAM", b"ENAM", b"GNAM"], &[], false, same_idle);
    for tag in [b"DNAM", b"ENAM", b"GNAM"] {
        compare_one(131, &[field(Tag(*tag), b"One\0"), field(Tag(*tag), b"\0")].concat(), same_idle);
    }
}
