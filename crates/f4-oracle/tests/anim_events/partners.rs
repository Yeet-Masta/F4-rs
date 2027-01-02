//! What files in `SyncAnimData` say about animations for two.

use std::collections::{HashMap, HashSet};

use f4_animation::library::{GraphId, Partners, partners::Reply};
use f4_core::{maths::Transform, name::Name, random::Random};
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use glam::{EulerRot, Quat};

use crate::{
    files,
    original::{Address, Scrap, Text, functions, object},
    streams::with_reader,
};

/// Lets the game read a file, as it does with each in the folder.
fn load(game: &Game, contents: &[u8]) {
    with_reader(game, contents, |reader| {
        // SAFETY: the signature of `ReadSyncAnimData`.
        unsafe { game.function::<unsafe extern "win64" fn(Address) -> Address>(0x1_4081_3450)(reader) };
    });
}

/// Starts what keeps the files, and lets it read those of the owner.
fn start(game: &mut Game) {
    /// The one `BGSSynchronizedAnimationManager`.
    const INSTANCE: Address = 0x1_459d_7608;
    game.behaviors();
    // SAFETY: the signature of its constructor, which also puts it there. It stays.
    unsafe {
        if *game.global::<Address>(INSTANCE) == 0 {
            let manager = Box::leak(Memory::new());
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4081_0500)(manager);
            assert_ne!(*game.global::<Address>(INSTANCE), 0);
        }
    }
    let paths = files::in_folder(game.behaviors(), "SyncAnimData");
    for path in paths {
        let data = game.behaviors().file(path).unwrap();
        load(game, &data);
    }
}

/// The scene and the place of an event for the game.
fn original_mark(game: &Game, graph: GraphId, event: Name) -> Option<(u32, Vec<[f32; 4]>)> {
    type Find = unsafe extern "win64" fn(*const u64, *const Text, *mut Memory) -> bool;
    type Has = unsafe extern "win64" fn(*const u64, *const Text) -> bool;
    let mut data = Memory::new();
    let event = Text::new(&event);
    data.set(0x48, Text::new(""));
    // SAFETY: the signatures of `GetSynchronizedEventData` and `IsSyncEvent`.
    unsafe {
        let is_found = game.function::<Find>(0x1_4081_3bf0)(&graph.0, &raw const event, &raw mut *data);
        assert_eq!(is_found, game.function::<Has>(0x1_4081_3cc0)(&graph.0, &raw const event));
        is_found.then(|| (data.get(0x40), data.get::<[[f32; 4]; 4]>(0).to_vec()))
    }
}

/// A `BGSBehaviorRootData`, of which only the number counts here.
#[repr(C)]
#[derive(Clone, Copy)]
struct Root {
    names: [Address; 2],
    graph: GraphId,
    is_first_person: u64,
}

/// Where somebody has the list of their graphs here.
const GRAPHS: usize = 0x800;

/// Stands for `GetBehaviorRootData`.
unsafe extern "win64" fn graphs_of(somebody: *const Memory, _: bool, found: *mut Scrap<Root>) -> bool {
    // SAFETY: the test has written the number of graphs and the graphs there. The game has made room for 5.
    unsafe {
        let graphs: [GraphId; 5] = (*somebody).get(GRAPHS + 8);
        let count: usize = (*somebody).get(GRAPHS);
        let roots = graphs[..count].iter().map(|&graph| Root { names: [0; 2], graph, is_first_person: 0 });
        (*found).fill(&roots.collect::<Vec<_>>());
    }
    true
}

fn somebody(graphs: &[GraphId]) -> Box<Memory> {
    thread_local! {
        static FUNCTIONS: &'static [Address; 0x120] = functions(&[(0x4b8, graphs_of as *const _)]);
    }
    let mut somebody = object(0x41, FUNCTIONS.with(|functions| *functions));
    somebody.set(GRAPHS, graphs.len());
    for (index, graph) in graphs.iter().enumerate() {
        somebody.set(GRAPHS + 8 + index * 8, *graph);
    }
    somebody
}

fn original_reply(game: &Game, graphs: &[GraphId], event: Name, other: &[GraphId]) -> Reply {
    type Reply_ = unsafe extern "win64" fn(*const Memory, *const Text, *const Memory, *mut Text) -> bool;
    let mut found = Text::new("");
    let (one, other) = (somebody(graphs), somebody(other));
    // SAFETY: the signature of `GetMatchingSyncEvent` for somebody in the world.
    let is_for_two = unsafe {
        game.function::<Reply_>(0x1_4081_3a70)(&raw const *one, &Text::new(&event), &raw const *other, &raw mut found)
    };
    match found.read() {
        name if name.is_empty() => {
            if is_for_two {
                Reply::Impossible
            } else {
                Reply::Alone
            }
        }
        name => Reply::With(Name::new(&name)),
    }
}

/// The rows of a transform as the game has them.
fn rows(Transform { rotation, translation, scale }: &Transform) -> Vec<[f32; 4]> {
    let axes = [rotation.x_axis, rotation.y_axis, rotation.z_axis].map(|axis| axis.extend(0.0).to_array());
    axes.into_iter().chain([translation.extend(*scale).to_array()]).collect()
}

fn compare_mark(game: &Game, partners: &Partners, graph: GraphId, event: Name) -> bool {
    let ours = partners.mark(graph, event).map(|mark| (mark.scene, rows(&mark.place)));
    let theirs = original_mark(game, graph, event);
    assert_eq!(ours, theirs, "{graph} {event}");
    ours.is_some()
}

/// The names of all events for two, each once and always in the same order.
fn names_of(partners: &Partners) -> Vec<Name> {
    let names = partners.graphs().flat_map(|graph| partners.events_of(graph));
    let mut names: Vec<Name> = names.collect::<HashSet<_>>().into_iter().collect();
    names.sort_by_key(|name| name.to_ascii_lowercase());
    names
}

#[test]
#[ignore = "needs the game and its files"]
fn animations_for_two_are_the_same() {
    let mut game = game();
    start(&mut game);
    let partners = files::partners(game.behaviors());
    let mut graphs: Vec<GraphId> = partners.graphs().collect();
    graphs.sort_unstable();
    let names = names_of(&partners);
    let (mut marks, mut replies, mut alone, mut impossible) = (0, 0, 0, 0);
    for &graph in &graphs {
        for &event in &names {
            marks += usize::from(compare_mark(&game, &partners, graph, event));
        }
    }
    // Many graphs have the same events. One of each kind is asked about all others, and then any two.
    let mut kinds = HashMap::new();
    for &graph in &graphs {
        kinds.entry(partners.events_of(graph).collect::<Vec<_>>()).or_insert(graph);
    }
    let mut kinds: Vec<GraphId> = kinds.into_values().collect();
    kinds.sort_unstable();
    let all_kinds = kinds.iter().flat_map(|&one| kinds.iter().map(move |&other| (one, other)));
    let random = &mut Random::new(35);
    let mut any = || graphs[random.below(graphs.len() as u32) as usize];
    let pairs: Vec<_> = all_kinds.chain((0..500).map(|_| (any(), any()))).collect();
    for (one, other) in pairs {
        for event in partners.events_of(one) {
            let ours = partners.reply(&[one], event, &[other]);
            assert_eq!(ours, original_reply(&game, &[one], event, &[other]), "{one} {event} {other}");
            match ours {
                Reply::Alone => alone += 1,
                Reply::Impossible => impossible += 1,
                Reply::With(_) => replies += 1,
            }
        }
    }
    println!(
        "{} graphs, {} events, {marks} marks, {replies} replies, {impossible} impossible",
        graphs.len(),
        names.len()
    );
    assert_eq!(alone, 0);
    assert!(graphs.len() > 100 && marks > 1_000 && replies > 1_000 && impossible > 1_000);
}

/// A file with scenes for a few graphs. Some events are there twice, and some scenes have many events.
fn made_up(version: u32, graphs: &[GraphId], random: &mut Random) -> String {
    const NAMES: [&str; 8] = ["Shake", "shake", "Hug", "Bite", "BeBitten", "pa_A", "pa_B", "1 2"];
    let end = if random.below(2) == 0 { "\r\n" } else { "\n" };
    let mut lines = vec![format!("V{version}")];
    let lists = if version == 1 { 1 } else { random.below(4) };
    if version > 1 {
        lines.push(lists.to_string());
    }
    for _ in 0..lists {
        let graph = |random: &mut Random| graphs[random.below(graphs.len() as u32) as usize].to_string();
        if version == 2 {
            lines.push(graph(random));
        }
        let count = random.below(7);
        lines.push(count.to_string());
        for _ in 0..count {
            lines.push(NAMES[random.below(NAMES.len() as u32) as usize].to_owned());
            let scene = u64::from(random.below(3)) | u64::from(random.below(2)) << 32;
            lines.push(scene.to_string());
            if version <= 3 {
                lines.push("unused".to_owned());
            }
            // Places with whole numbers are sometimes equally far away.
            let place = [(); 3].map(|()| random.below(7) as f32 - 3.0);
            lines.push(format!("{} {} {:.6}", place[0], place[1], place[2]));
            let turn = Quat::from_euler(EulerRot::XYZ, random.unit() * 6.0, random.unit(), random.unit());
            lines.push(format!("{:.6} {:.6} {:.6} {:.6}", turn.w, turn.x, turn.y, turn.z));
            if version <= 3 {
                lines.extend([(); 3].map(|()| "unused".to_owned()));
            }
        }
        if version >= 3 {
            let count = random.below(4);
            lines.push(count.to_string());
            lines.extend((0..count).map(|_| graph(random)));
        }
    }
    lines.iter().fold(String::new(), |file, line| file + line + end)
}

#[test]
#[ignore = "needs the game and its files"]
fn all_versions_of_partners_are_read_alike() {
    const LAST: u32 = 5;
    let mut game = game();
    start(&mut game);
    let random = &mut Random::new(32);
    let mut marks = [0; LAST as usize];
    let mut replies = [0; 3];
    for round in 0..3_000 {
        let graphs: Vec<GraphId> = (0..4).map(|index| GraphId((1 << 40) + round * 4 + index)).collect();
        let mut partners = Partners::default();
        // The second file can say something else about the same graphs.
        for _ in 0..2 {
            let version = random.below(LAST) + 1;
            let file = made_up(version, &graphs, random);
            partners.add(file.as_bytes()).unwrap_or_else(|error| panic!("{error}: {file}"));
            load(&game, file.as_bytes());
            let names = ["Shake", "Hug", "Bite", "BeBitten", "pa_A", "pa_B", "1 2", "none"].map(Name::new);
            for &graph in &graphs {
                let found = names.iter().filter(|name| compare_mark(&game, &partners, graph, **name)).count();
                marks[version as usize - 1] += found;
            }
            for event in names {
                let mut some = || graphs.iter().copied().filter(|_| random.below(2) == 0).collect::<Vec<_>>();
                let (one, other) = (some(), some());
                let ours = partners.reply(&one, event, &other);
                assert_eq!(ours, original_reply(&game, &one, event, &other), "{one:?} {event} {other:?} {file}");
                replies[match ours {
                    Reply::Alone => 0,
                    Reply::Impossible => 1,
                    Reply::With(_) => 2,
                }] += 1;
            }
        }
    }
    println!("{marks:?} marks, {replies:?} replies");
    assert!(marks[1..].iter().all(|&count| count > 1_000) && replies.iter().all(|&count| count > 1_000));
}

/// The original keeps lists with the same scenes and places only once. It does not look at the names, so the second graph
/// gets the events of the first. Here each one has its own.
#[test]
#[ignore = "needs the game and its files"]
fn graphs_with_the_same_places_keep_their_events() {
    let mut game = game();
    start(&mut game);
    let [first, second] = [GraphId(2 << 40 | 1), GraphId(2 << 40 | 2)];
    let mut partners = Partners::default();
    for (graph, name) in [(first, "OnlyFirst"), (second, "OnlySecond")] {
        let file = format!("V4\n1\n1\n{name}\n77\n1.5 2.5 77.25\n1 0 0 0\n1\n{graph}\n");
        partners.add(file.as_bytes()).unwrap();
        load(&game, file.as_bytes());
    }
    let [one, two] = ["OnlyFirst", "OnlySecond"].map(Name::new);
    assert!(original_mark(&game, second, one).is_some() && original_mark(&game, second, two).is_none());
    assert!(partners.mark(second, one).is_none() && partners.mark(second, two).is_some());
    assert!(compare_mark(&game, &partners, first, one));
}
