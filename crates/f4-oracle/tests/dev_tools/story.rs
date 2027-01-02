//! What the log of the story says: the same lines as `BGSStoryManager::AddLogEntry` writes. That both write the same
//! things in the same order is compared in `quests`.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::{c_char, c_void},
};

use f4_core::random::Random;
use f4_forms::FormId;
use f4_gameplay::quests::{
    describe::{Names, NodeOutcome, QuestOutcome, StoryLog, StoryLogging, StoryNote},
    event::{Event, KINDS},
};
use f4_oracle::game::game;

use super::{
    describe::{make_form, write},
    original::memory,
};

thread_local! {
    static LINES: RefCell<Vec<String>> = RefCell::default();
}

/// Stands in for the constructor of `BSLog`.
unsafe extern "win64" fn open(
    log: usize,
    name: *const c_char,
    folder: *const c_char,
    has_times: bool,
    kept: u32,
    _buffer: u32,
) -> usize {
    // SAFETY: the game passes two texts.
    let [name, folder] = [name, folder].map(|text| unsafe { f4_oracle::game::text(text.cast()) });
    assert_eq!((&*name, &*folder, has_times, kept), ("StoryManager", "Logs/StoryManager", true, 4));
    log
}

/// Stands in for `BSLog::WriteEntry`.
unsafe extern "win64" fn write_line(_: usize, text: *const c_char, _flushes: bool) -> bool {
    // SAFETY: the game passes a text.
    LINES.with_borrow_mut(|lines| lines.push(unsafe { f4_oracle::game::text(text.cast()) }));
    true
}

const KIND: &str = "Kill Actor Event";
const ABOUT: &str = "victim: Dogmeat, killer: none";

/// Stands in for `BGSStoryEventManager::GetEventData`.
extern "win64" fn kind_of_event(_: usize, _: u32) -> usize {
    /// Where a kind of event has its name.
    const NAME: usize = 0x10;
    let kind = memory(0x28);
    let name = std::ffi::CString::new(KIND).unwrap();
    write(kind, NAME, name.into_raw().expose_provenance());
    kind
}

/// Stands in for `BGSStoryEventManager::BuildDisplayStringForEvent`.
unsafe extern "win64" fn describe_event(_: usize, to: *mut u8, size: u32, _: usize) {
    assert!(ABOUT.len() < size as usize);
    // SAFETY: the game has so much room, and wants a zero at the end.
    unsafe {
        to.copy_from_nonoverlapping(ABOUT.as_ptr(), ABOUT.len());
        to.add(ABOUT.len()).write(0);
    }
}

/// Names of forms, by their numbers.
struct Known(BTreeMap<u32, String>);

impl Names for Known {
    fn form(&self, form: FormId) -> Option<String> {
        self.0.get(&form.0).cloned()
    }

    fn kind(&self, _: [u8; 4]) -> String {
        KIND.into()
    }

    fn event(&self, _: &Event) -> String {
        ABOUT.into()
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_story_says_the_same() {
    const ADD_ENTRY: usize = 0x1_407e_ebe0;
    /// The value of `bEnableStoryManagerLogging:General`.
    const IS_ON: usize = 0x1_4374_abd0;
    /// The value of `iStoryManagerLoggingEvent:General`.
    const ONLY: usize = 0x1_4374_abe8;
    /// Where an event has the place of its kind among all.
    const INDEX: usize = 4;
    /// Where a node has the one above it.
    const PARENT: usize = 0x28;
    /// Nodes above each other, and a quest.
    const NODES: u32 = 5;
    const QUEST: u32 = 0x900;

    let mut game = game();
    // Compares the names and defaults of the settings.
    game.settings::<StoryLogging>(0);
    // SAFETY: the stand-ins have the signatures of the originals.
    unsafe {
        game.replace(0x1_41cf_37f0, open as *const c_void);
        game.replace(0x1_41cf_3d20, write_line as *const c_void);
        game.replace(0x1_407e_d250, kind_of_event as *const c_void);
        game.replace(0x1_407e_d570, describe_event as *const c_void);
    }
    let nodes: Vec<usize> = (0..NODES).map(|number| make_form(number, 0, &format!("Node{number}"))).collect();
    write(nodes[0], PARENT, 0_usize);
    for pair in nodes.windows(2) {
        write(pair[1], PARENT, pair[0]);
    }
    let quest = make_form(QUEST, 0, "DN101");
    let names = (0..NODES).map(|number| (number, format!("Node{number}"))).chain([(QUEST, "DN101".into())]);
    let names = Known(names.collect());

    let (manager, event) = (memory(0x200), memory(0x40));
    write(event, 0, 0x2a_u32);
    let mut random = Random::new(3);
    write(IS_ON, 0, true);
    let same = |note: &StoryNote, kind: u32, form: usize, parent: usize, ends_event: bool, days: [f32; 2]| {
        // SAFETY: the signature of `AddLogEntry`. All objects have what it reads.
        let add = unsafe {
            std::mem::transmute::<
                *const c_void,
                unsafe extern "win64" fn(usize, u32, usize, usize, usize, bool, f32, f32),
            >(std::ptr::with_exposed_provenance(ADD_ENTRY))
        };
        // SAFETY: as above.
        unsafe { add(manager, kind, event, form, parent, ends_event, days[0], days[1]) };
        assert_eq!(LINES.take(), [note.text(&names)]);
    };
    let told = Event { kind: &KINDS[0], told: Vec::new() };
    same(&StoryNote::Begins { number: 0x2a, event: told }, 0, 0, 0, false, [0.0; 2]);
    same(&StoryNote::Ends, 2, 0, 0, false, [0.0; 2]);
    for (depth, &form) in nodes.iter().enumerate() {
        let node = FormId(depth as u32);
        let parent = depth.checked_sub(1).map_or(0, |above| nodes[above]);
        for (kind, outcome) in
            [(3, NodeOutcome::Passed), (4, NodeOutcome::Failed), (5, NodeOutcome::Full), (10, NodeOutcome::Reset)]
        {
            same(&StoryNote::Node { node, depth, outcome }, kind, form, parent, false, [0.0; 2]);
        }
        for _ in 0..20 {
            let [passed, needed] = [(); 2].map(|()| random.between(0.0, 200.0));
            for (kind, outcome) in [
                (6, QuestOutcome::Runs),
                (7, QuestOutcome::Waits { passed, needed }),
                (8, QuestOutcome::RanOnce),
                (9, QuestOutcome::HadItsTurn),
                (11, QuestOutcome::Passed { ends_event: true }),
                (11, QuestOutcome::Passed { ends_event: false }),
                (12, QuestOutcome::Failed),
                (13, QuestOutcome::EmptyAlias),
            ] {
                let note = StoryNote::Quest { quest: FormId(QUEST), list: node, depth: depth + 1, outcome };
                let ends_event = matches!(outcome, QuestOutcome::Passed { ends_event: true });
                same(&note, kind, quest, form, ends_event, [passed, needed]);
            }
        }
    }
    // Only some events may be wanted.
    for (kind, only) in
        (0..KINDS.len()).flat_map(|kind| [-1, -2, 0, kind as i32, kind as i32 + 1].map(|only| (kind, only)))
    {
        write(event, INDEX, kind as u32);
        for is_on in [false, true] {
            write(IS_ON, 0, is_on);
            write(ONLY, 0, only);
            call!(ADD_ENTRY, manager, 2, event, 0, 0, 0, 0, 0 => ());
            let log = StoryLog { settings: StoryLogging { is_on, only }, ..StoryLog::default() };
            let is_about = log.is_about(&Event { kind: &KINDS[kind], told: Vec::new() });
            assert_eq!(LINES.take().len(), usize::from(is_about), "{kind} {only} {is_on}");
        }
    }
    write(ONLY, 0, -1);
    write(IS_ON, 0, false);
}
