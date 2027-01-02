//! What files in `AnimEventInfo` say about the events of graphs.

use std::{fmt::Write, ptr};

use f4_animation::{idles::interactions::GraphEvent, library::Events};
use f4_core::{name::Name, random::Random};
use f4_oracle::game::{Game, game};

use crate::{
    original::{Address, Text, field},
    streams::with_stream,
};

/// The one `BehaviorGraphSpecificDataLookupSingleton` of the game.
const INSTANCE: Address = 0x1_458c_ec20;

/// The events of a graph as the game has them.
fn original_events(game: &Game, behavior: Name) -> Vec<GraphEvent> {
    /// What the game calls for each event: an `IAnimationEventDataForEachFunctor`.
    #[repr(C)]
    struct Collector {
        functions: *const [Address; 2],
        found: Vec<GraphEvent>,
    }

    unsafe extern "win64" fn collect(collector: *mut Collector, event: Address) -> u32 {
        const CONTINUE: u32 = 1;
        // SAFETY: the game passes what it got, and an `ImportantEventData`: a name, and a small array of names, which is in
        // the object itself if the highest bit of its capacity is set.
        unsafe {
            let (name, capacity, count): (Text, u32, u32) = (field(event, 0), field(event, 8), field(event, 0x18));
            let clips = if capacity >> 31 == 1 { event + 0x10 } else { field(event, 0x10) };
            let clips = (0..count as usize).map(|index| Name::new(&field::<Text>(clips, index * 8).read()));
            let clips = clips.collect();
            let is_motion_driven = field::<u8>(event, 0x20) != 0;
            (*collector).found.push(GraphEvent { name: Name::new(&name.read()), clips, is_motion_driven });
        }
        CONTINUE
    }

    type Each = unsafe extern "win64" fn(*const Text, *mut Collector);
    let functions = [0, collect as *const () as Address];
    let mut collector = Collector { functions: &raw const functions, found: Vec::new() };
    // SAFETY: the signature of `ForEachImportantEventData`.
    unsafe { game.function::<Each>(0x1_4002_aee0)(&Text::new(&behavior), &raw mut collector) };
    collector.found
}

fn original_clip(game: &Game, behavior: Name, event: Name) -> Option<Name> {
    type Find = unsafe extern "win64" fn(*const Text, *const Text, *mut Text) -> bool;
    let mut clip = Text::new("");
    // SAFETY: the signature of `GetClipGeneratorForEvent`.
    let is_found =
        unsafe { game.function::<Find>(0x1_4002_aec0)(&Text::new(&behavior), &Text::new(&event), &raw mut clip) };
    is_found.then(|| Name::new(&clip.read()))
}

fn original_idles(game: &Game, behavior: Name) -> Name {
    let mut name = Text::new(&behavior);
    // SAFETY: the signature of `GetRemappedBehaviorName`.
    let is_other =
        unsafe { game.function::<unsafe extern "win64" fn(*mut Text) -> bool>(0x1_4002_af10)(&raw mut name) };
    let name = Name::new(&name.read());
    assert_eq!(is_other, name != behavior, "{behavior}");
    name
}

/// Lets the game read a file, as it does with each in the folder.
pub fn load(game: &Game, contents: &[u8]) {
    /// The number of a file, and that of `DirList.txt`, which is not read.
    const FILE: [u32; 2] = [1, 2];
    const LIST: [u32; 2] = [3, 4];
    type Load = unsafe extern "win64" fn(*const (*const [u32; 2], Address), *const [u32; 2], Address) -> u32;
    with_stream(game, contents, |stream| {
        // SAFETY: the signature of what reads each file, which has the number of the list and the store.
        unsafe {
            let store = *game.global::<Address>(INSTANCE);
            assert_ne!(store, 0);
            game.function::<Load>(0x1_4002_ba10)(&(ptr::from_ref(&LIST), store), &FILE, stream);
        }
    });
}

fn compare(game: &Game, events: &Events, behavior: Name) -> usize {
    let ours = events.of(behavior);
    assert_eq!(ours, original_events(game, behavior), "{behavior}");
    for event in ours.iter().map(|event| event.name).chain([Name::new("no such event")]) {
        assert_eq!(events.first_clip(behavior, event), original_clip(game, behavior, event), "{behavior} {event}");
    }
    assert_eq!(events.idles_of(behavior), original_idles(game, behavior));
    ours.len()
}

#[test]
#[ignore = "needs the game and its files"]
fn graphs_have_the_same_events() {
    let mut game = game();
    let (events, behaviors) = crate::files::events(game.behaviors());
    let count: usize = behaviors.iter().map(|&behavior| compare(&game, &events, behavior)).sum();
    let wrapping = behaviors.iter().filter(|&&behavior| events.idles_of(behavior) != behavior).count();
    println!("{} graphs, {wrapping} use the idles of others, {count} events", behaviors.len());
    assert!(behaviors.len() > 100 && wrapping > 30 && count > 5_000);
    assert_eq!(compare(&game, &events, Name::new("no such graph.hkx")), 0);
}

#[test]
#[ignore = "needs the game and its files"]
fn all_versions_of_events_are_read_alike() {
    const NAMES: [&str; 6] = ["Sit", "sit", "GetUp", "syncAttackLeft", "a b", "1"];
    const LAST: u32 = 3;
    let mut game = game();
    game.behaviors();
    let mut random = Random::new(31);
    let mut events = Events::default();
    let (mut found, mut wrapping) = ([0; LAST as usize], 0);
    for round in 0..3_000 {
        let any = |random: &mut Random| NAMES[random.below(NAMES.len() as u32) as usize];
        let version = random.below(LAST) + 1;
        let end = if random.below(2) == 0 { "\r\n" } else { "\n" };
        // Each one wraps one with a lower number, so that they do not go around in a circle.
        let name =
            |number: u32| format!("{}{number}.hkx", ["Plain", "MadeUpWrapping", "madeupwrapping"][number as usize % 3]);
        let behavior = name(round % 1_000);
        let mut file = format!("V{version}{end}{behavior}{end}");
        if version >= 2 {
            let wrapped = (random.below(4) > 0 && round % 1_000 > 0).then(|| name(random.below(round % 1_000)));
            write!(file, "{}{end}", wrapped.unwrap_or_default()).unwrap();
        }
        let count = random.below(6);
        write!(file, "{count}{end}").unwrap();
        for _ in 0..count {
            let clips = random.below(5).saturating_sub(1);
            write!(file, "{}{end}{}{end}{clips}{end}", any(&mut random), random.below(3)).unwrap();
            for _ in 0..clips {
                write!(file, "{}{end}", any(&mut random)).unwrap();
            }
        }
        // The same graph comes again later, with another file.
        load(&game, file.as_bytes());
        events.add(file.as_bytes()).unwrap();
        let behavior = Name::new(&behavior);
        assert_eq!(events.of(behavior), original_events(&game, behavior), "{file}");
        for event in NAMES {
            let event = Name::new(event);
            assert_eq!(events.first_clip(behavior, event), original_clip(&game, behavior, event), "{file}");
        }
        let idles = events.idles_of(behavior);
        assert_eq!(idles, original_idles(&game, behavior), "{file}");
        wrapping += usize::from(idles != behavior);
        found[version as usize - 1] += count;
    }
    println!("{found:?} events, {wrapping} times the idles of another graph");
    assert!(found.iter().all(|&count| count > 1_000) && wrapping > 500);
}
