//! What clips play, and lists of files.

use std::{ffi::CString, fmt::Write, ptr, sync::OnceLock};

use f4_animation::library::{Clips, FileList, Found, GraphId, files::Owner};
use f4_core::{name::Name, random::Random};
use f4_oracle::{
    game::{Game, game},
    numbers::same,
    shading::Memory,
};

use crate::{
    original::{Address, Text, array, field, with_reader, with_stream},
    world::{graph_files, some},
};

const SINGLE_FILE: &str = r"Meshes\AnimTextData\BehaviorClipInformationAndSubgraphAnimationOffsetsSingleFile.txt";

/// An `AnimationClipDataSingleton` of the game, which has read the single file. It is made only once.
fn singleton(game: &Game) -> Address {
    const CREATE: usize = 0x1_4160_e050;
    static SINGLETON: OnceLock<Address> = OnceLock::new();

    // The game makes its own one before it knows the files, so this is another one. It becomes the one that others use.
    *SINGLETON.get_or_init(|| {
        let singleton = ptr::from_mut(Box::leak(Memory::new())).expose_provenance();
        // SAFETY: the signature of its constructor. The object is smaller than its place, and stays.
        unsafe { game.function::<unsafe extern "win64" fn(Address)>(CREATE)(singleton) };
        singleton
    })
}

/// Lets the game read a file in `AnimationOffsets`, unless it has read one for the same graph.
pub fn load_graph(game: &Game, id: GraphId, contents: &[u8]) -> bool {
    let path = CString::new(format!(r"Meshes\AnimTextData\AnimationOffsets\{id}.txt")).unwrap();
    let data = Memory::new();
    singleton(game);
    with_stream(game, contents, |stream| {
        type Load = unsafe extern "win64" fn(*const Memory, *const i8, Address) -> bool;
        // SAFETY: the signature of `SubgraphAndOffsetDBData::LoadImpl`, which only writes the number into the object.
        unsafe { game.function::<Load>(0x1_4161_94d0)(&raw const *data, path.as_ptr(), stream) }
    })
}

/// Lets the game read the clips of a behavior graph.
pub fn load_behavior(game: &Game, contents: &[u8]) -> bool {
    with_reader(game, contents, |reader| {
        type Load = unsafe extern "win64" fn(Address, Address, *const u64, bool) -> bool;
        // SAFETY: the signature of `ReadClipGeneratorDataHelper`. The time of the file is not used.
        unsafe { game.function::<Load>(0x1_4160_fd70)(singleton(game), reader, &0, true) }
    })
}

/// A clip and the animation that it plays: a `AnimationClipData`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
struct Original {
    clip: Address,
    track: Address,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ClipEvent<'a> {
    name: Text<'a>,
    time: f32,
    is_from_end: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct TrackEvent<'a> {
    name: Text<'a>,
    time: f32,
}

impl Original {
    fn find(game: &Game, graph: GraphId, clip: &str, chosen: &str) -> Option<Self> {
        type Find = unsafe extern "win64" fn(Address, *const u64, *const Text, *const Text, *mut Original) -> bool;
        let (clip, chosen) = (Text::new(game, clip), Text::new(game, chosen));
        let mut found = Self { clip: 0, track: 0 };
        // SAFETY: the signature of `GetClipInformation`.
        let is_found =
            unsafe { game.function::<Find>(0x1_4160_ea00)(singleton(game), &graph.0, &clip, &chosen, &raw mut found) };
        is_found.then_some(found)
    }

    fn event(&self, game: &Game, name: &str) -> Option<f32> {
        type Find = unsafe extern "win64" fn(*const Original, *const Text, *mut f32) -> bool;
        let mut time = 0.0;
        // SAFETY: the signature of `GetEventTime`.
        let is_found = unsafe { game.function::<Find>(0x1_4160_e890)(self, &Text::new(game, name), &raw mut time) };
        is_found.then_some(time)
    }

    /// The place and then the turn at a time, as four numbers each.
    fn at(&self, game: &Game, time: f32) -> [[f32; 4]; 2] {
        type At = unsafe extern "win64" fn(Address, *const f32, *mut [f32; 4]);
        let (mut place, mut turn) = ([0.0; 4], [0.0; 4]);
        // SAFETY: the signatures of `GetTranslationAtTime` and `GetRotationAtTime`, which take the time by value.
        unsafe {
            type Value = unsafe extern "win64" fn(Address, f32, *mut [f32; 4]);
            const { assert!(size_of::<At>() == size_of::<Value>()) };
            game.function::<Value>(0x1_4161_0600)(self.track, time, &raw mut place);
            game.function::<Value>(0x1_4161_0650)(self.track, time, &raw mut turn);
        }
        [place, turn]
    }

    /// Everything that the game has about the clip and its animation, to compare it with [`ours`].
    fn describe(&self, game: &Game) -> String {
        // SAFETY: the fields of `ClipGeneratorData` and `BoundAnimationData`, which end with their events.
        unsafe {
            let (animation, [speed, start]): (Text, [f32; 2]) = (field(self.clip, 0), field(self.clip, 8));
            let [count, is_mirrored, is_dynamic]: [u8; 3] = field(self.clip, 0x10);
            let events: Vec<ClipEvent> =
                (0..count).map(|index| field(self.clip, 0x18 + usize::from(index) * 0x10)).collect();
            let events = events.iter().map(|event| (event.name.read(game), event.time, event.is_from_end)).collect();
            let (path, duration): (Text, f32) = (field(self.track, 0x28), field(self.track, 0x30));
            let count: u8 = field(self.track, 0x34);
            let said: Vec<TrackEvent> =
                (0..count).map(|index| field(self.track, 0x38 + usize::from(index) * 0x10)).collect();
            let said = said.iter().map(|event| (event.time, event.name.read(game))).collect();
            let clip = (animation.read(game), speed, start, is_mirrored != 0, is_dynamic != 0);
            describe(clip, events, &path.read(game), duration, said)
        }
    }
}

/// A clip and its animation as text. The events of a clip have no order.
fn describe(
    clip: (String, f32, f32, bool, bool),
    mut events: Vec<(String, f32, bool)>,
    path: &str,
    duration: f32,
    said: Vec<(f32, String)>,
) -> String {
    events.iter_mut().for_each(|event| event.0.make_ascii_lowercase());
    events.sort_by(|one, other| one.0.cmp(&other.0));
    let mut text = format!("{clip:?} {events:?} {path} {duration}").to_ascii_lowercase();
    for (time, name) in said {
        write!(text, " {time}:{}", name.to_ascii_lowercase()).unwrap();
    }
    text
}

fn ours(found: &Found) -> String {
    let Found { clip, animation, track } = found;
    let about = (clip.animation.to_string(), clip.speed, clip.start, clip.is_mirrored, clip.is_dynamic);
    let events = clip.events.iter().map(|event| (event.name.to_string(), event.time, event.is_from_end)).collect();
    let said = track.events.iter().map(|(time, name)| (*time, name.to_string())).collect();
    describe(about, events, animation, track.duration, said)
}

/// Compares everything about a clip of a graph, and where the animation leads at some times.
pub fn compare(game: &Game, clips: &Clips, random: &mut Random, graph: GraphId, clip: Name, chosen: &str) -> bool {
    let chosen_name = (!chosen.is_empty()).then(|| Name::new(chosen));
    let found = clips.find(graph, clip, chosen_name);
    let original = Original::find(game, graph, &clip, chosen);
    assert_eq!(found.is_some(), original.is_some(), "{graph} {clip}");
    let (Some(found), Some(original)) = (found, original) else { return false };
    assert_eq!(ours(&found), original.describe(game), "{graph} {clip}");
    let duration = found.track.duration;
    for time in [0.0, -1.0, duration, random.unit() * duration, random.unit() * duration] {
        let turn = found.track.turn(time);
        let ours = [found.track.place(time).extend(0.0).to_array(), [turn.w, turn.x, turn.y, turn.z]];
        let theirs = original.at(game, time);
        // The last bit of what is between two turns differs, as the original adds up in another order.
        let close = |one: f32, other: f32| (one - other).abs() < 1e-6;
        let is_same = ours[0].iter().zip(&theirs[0]).all(|(&one, &other)| same(one, other))
            && ours[1].iter().zip(&theirs[1]).all(|(&one, &other)| close(one, other));
        assert!(is_same, "{graph} {clip} at {time}: {ours:?}, {theirs:?}");
    }
    let events = found.clip.events.iter().map(|event| event.name);
    for event in events.chain(found.track.events.iter().map(|event| event.1)).chain([clip]) {
        let (ours, theirs) = (found.event(event), original.event(game, &event));
        assert_eq!(ours, theirs, "{graph} {clip} {event}");
    }
    true
}

#[test]
#[ignore = "needs the game and its files"]
fn clips_play_the_same_animations() {
    let mut game = game();
    let mut clips = Clips::read(&game.behaviors().file(SINGLE_FILE).unwrap()).unwrap();
    let in_single_file: Vec<_> = clips.graphs().map(|(id, _)| id).collect();
    let files = graph_files(game.behaviors(), "AnimationOffsets");
    assert!(in_single_file.len() > 300 && files.len() > 2400);
    for (&id, path) in some(&files, 60) {
        let data = game.behaviors().file(path).unwrap();
        clips.add_graph(id, &data).unwrap();
        assert!(load_graph(&game, id, &data), "{path}");
    }
    let mut random = Random::new(5);
    let (mut graphs, mut found, mut missing) = (0, 0, 0);
    let mut all: Vec<_> = clips.graphs().collect();
    all.sort_unstable_by_key(|graph| graph.0);
    for (graph, behavior) in all {
        graphs += 1;
        let mut names: Vec<_> = clips.clips_of(behavior).collect();
        names.sort_by_key(|name| name.to_ascii_lowercase());
        for clip in names.into_iter().chain([Name::new("no such clip")]) {
            let counter = if compare(&game, &clips, &mut random, graph, clip, "") { &mut found } else { &mut missing };
            *counter += 1;
        }
    }
    println!("{graphs} graphs, {found} clips with an animation, {missing} without");
    assert!(graphs > 350 && found > 10_000 && missing > 300);
}

#[test]
#[ignore = "needs the game and its files"]
fn lists_have_the_same_files() {
    type Files = unsafe extern "win64" fn(Address) -> Address;
    type Root = unsafe extern "win64" fn(*const Text, *mut Text) -> bool;

    let mut game = game();
    let is_list =
        |path: &&str| path.starts_with(r"meshes\animtextdata\animationfiledata\") && !path.ends_with("dirlist.txt");
    let (mut projects, mut graphs) = (0, 0);
    for path in game.behaviors().files().into_iter().filter(is_list) {
        let list = FileList::read("", &game.behaviors().file(path).unwrap()).unwrap();
        // SAFETY: the signatures of `GetSubgraphFilenames`, `GetBehaviorProjectFilenames` and `GetProjectRootBehavior`. The
        // game gives an array of names.
        let files: &[Text] = unsafe {
            array(match &list.owner {
                Owner::Graph(id) => {
                    graphs += 1;
                    game.function::<Files>(0x1_416e_8810)(ptr::from_ref(&id.0).expose_provenance())
                }
                Owner::Project(name) => {
                    projects += 1;
                    let (name, mut root) = (Text::new(&game, name), Text::new(&game, ""));
                    let has_root = game.function::<Root>(0x1_416e_87d0)(&raw const name, &raw mut root);
                    assert_eq!(
                        list.root_behavior().map(str::to_ascii_lowercase),
                        has_root.then(|| root.read(&game).to_ascii_lowercase())
                    );
                    game.function::<Files>(0x1_416e_87f0)(ptr::from_ref(&name).expose_provenance())
                }
            })
        };
        let theirs: Vec<_> = files.iter().map(|file| file.read(&game).to_ascii_lowercase()).collect();
        let ours: Vec<_> = list.files.iter().map(|file| file.to_ascii_lowercase()).collect();
        assert_eq!(ours, theirs, "{path}");
    }
    println!("{projects} projects, {graphs} graphs");
    assert!(projects > 200 && graphs > 2700);
}
