//! What the clips of a graph play, how long that takes, and what they say while they play.
//!
//! One file, `BehaviorClipInformationAndSubgraphAnimationOffsetsSingleFile.txt`, has all behavior graphs of the game and
//! many graphs with their folders. Files in `AnimationOffsets` have one of the latter each, and those of mods in
//! `ClipGeneratorData` one of the former.

use std::{collections::HashMap, ops::Sub};

use f4_core::{maths::rotation::blend, name::Name};
use f4_formats::{Result, reader::Reader};
use glam::{Quat, Vec3};
use half::f16;

use super::{
    GraphId,
    lines::{name, next, real, whole},
    version,
};

/// Names in the order of a file, with one more thing each.
type Named<T> = Vec<(Name, T)>;

/// The first version whose files go on with binary numbers after the first line.
const BINARY: u32 = 3;
/// The first version whose files name their graph, and whose clips have events before their end.
const NAMES_GRAPH: u32 = 4;
/// The first version whose animations have events, and whose clips can play what somebody else chooses.
const HAS_EVENTS: u32 = 2;

/// A clip of a behavior graph: an animation with a name of its own, and how it is played.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    /// The animation, by the name that it has in the graph. Which file that is depends on the folders.
    pub animation: Name,
    /// How fast it plays, where 1 is as it was made.
    pub speed: f32,
    /// How much is left out at the start, in seconds.
    pub start: f32,
    /// Whether left and right change places.
    pub is_mirrored: bool,
    /// Whether it plays any animation that it is told to, and `animation` means nothing.
    pub is_dynamic: bool,
    /// What the graph says while it plays. Each event is there once.
    pub events: Vec<ClipEvent>,
}

/// Something that a graph says during a clip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipEvent {
    /// Its name.
    pub name: Name,
    /// When, in seconds.
    pub time: f32,
    /// Whether `time` counts back from the end.
    pub is_from_end: bool,
}

impl ClipEvent {
    /// When it happens in an animation that takes so long.
    fn at(&self, duration: f32) -> f32 {
        if self.is_from_end { duration - self.time } else { self.time }
    }
}

/// How long an animation takes, where it leads, and what it says.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// How long it takes, in seconds.
    pub duration: f32,
    /// Places on the way after the start, with their times.
    places: Vec<(f32, Vec3)>,
    /// How one is turned on the way after the start, with the times.
    turns: Vec<(f32, Quat)>,
    /// What the animation itself says, in the order of its file, with the times.
    pub events: Vec<(f32, Name)>,
}

impl Track {
    /// Where somebody is after this time, seen from where they start.
    pub fn place(&self, time: f32) -> Vec3 {
        between(&self.places, time, Vec3::ZERO, |from, to, part| from * (1.0 - part) + to * part)
    }

    /// How somebody is turned after this time, compared with the start.
    pub fn turn(&self, time: f32) -> Quat {
        between(&self.turns, time, Quat::IDENTITY, blend)
    }

    /// When the animation itself says something for the first time.
    pub fn event(&self, name: Name) -> Option<f32> {
        self.events.iter().find(|(_, event)| *event == name).map(|&(time, _)| time)
    }
}

/// The value at a time. Each one in the list is for its time, and `start` for time 0.
fn between<T: Copy>(list: &[(f32, T)], time: f32, start: T, mix: impl Fn(T, T, f32) -> T) -> T {
    let Some(&(last, end)) = list.last() else { return start };
    let time = if time > last { last } else { time.max(0.0) };
    let Some(index) = list.iter().position(|&(there, _)| there >= time) else { return end };
    let (from, before) = index.checked_sub(1).map_or((0.0, start), |index| list[index]);
    let (to, after) = list[index];
    let step = to.sub(from);
    mix(before, after, if step > f32::EPSILON { (time - from) / step } else { 1.0 })
}

/// A clip together with the animation that it plays for somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found<'a> {
    /// The clip.
    pub clip: &'a Clip,
    /// The path of the animation below `Meshes`, without its extension.
    pub animation: Name,
    /// What is known about the animation.
    pub track: &'a Track,
}

impl Found<'_> {
    /// When an event happens for the first time, whether the graph says it or the animation. In seconds of the animation:
    /// what the clip leaves out, and its speed, do not count.
    pub fn event(&self, name: Name) -> Option<f32> {
        let of_clip = self.clip.events.iter().find(|event| event.name == name);
        let of_clip = of_clip.map(|event| event.at(self.track.duration));
        let first = |one: f32, other: f32| if one >= other { other } else { one };
        of_clip.into_iter().chain(self.track.event(name)).reduce(first)
    }
}

/// A graph with its folders.
#[derive(Clone, Debug, PartialEq)]
struct Graph {
    /// The file of the behavior graph.
    behavior: Name,
    /// The path of each animation, by the name that it has in the graph.
    animations: HashMap<Name, Name>,
}

/// What is known about the clips of all graphs.
#[derive(Clone, Debug, Default)]
pub struct Clips {
    /// The clips of each behavior graph, by their names.
    behaviors: HashMap<Name, HashMap<Name, Clip>>,
    graphs: HashMap<GraphId, Graph>,
    /// By the path of the animation.
    tracks: HashMap<Name, Track>,
}

impl Clips {
    /// Reads the file that has most of it.
    ///
    /// # Errors
    ///
    /// If it is damaged.
    pub fn read(data: &[u8]) -> Result<Self> {
        let mut clips = Self::default();
        let mut reader = Reader::new(data);
        for _ in 0..whole(&next(&mut reader)?) {
            is_not_over(&reader)?;
            next(&mut reader)?; // a checksum of the path of the graph, which follows anyway
            let (behavior, its_clips) = read_clips(&mut reader)?;
            clips.behaviors.insert(behavior, its_clips);
        }
        for _ in 0..whole(&next(&mut reader)?) {
            is_not_over(&reader)?;
            let id = GraphId::read(&next(&mut reader)?);
            clips.read_graph(id, &mut reader)?;
        }
        reader.finish()?;
        Ok(clips)
    }

    /// Adds the clips of a behavior graph: a file in `ClipGeneratorData`. Nothing changes if they are known.
    ///
    /// # Errors
    ///
    /// If the file is damaged.
    pub fn add_behavior(&mut self, data: &[u8]) -> Result<()> {
        let mut reader = Reader::new(data);
        let (behavior, clips) = read_clips(&mut reader)?;
        reader.finish()?;
        self.behaviors.entry(behavior).or_insert(clips);
        Ok(())
    }

    /// Adds the animations of a graph with its folders, or replaces them: a file in `AnimationOffsets`. What was known about
    /// an animation stays as it was.
    ///
    /// # Errors
    ///
    /// If the file is damaged. Nothing was added then.
    pub fn add_graph(&mut self, id: GraphId, data: &[u8]) -> Result<()> {
        let mut reader = Reader::new(data);
        let mut added = Self::default();
        added.read_graph(id, &mut reader)?;
        reader.finish()?;
        self.graphs.extend(added.graphs);
        for (path, track) in added.tracks {
            self.tracks.entry(path).or_insert(track);
        }
        Ok(())
    }

    /// What a clip plays in a graph. `chosen` is the path of the animation for clips that play what they are told to.
    pub fn find(&self, graph: GraphId, clip: Name, chosen: Option<Name>) -> Option<Found<'_>> {
        let graph = self.graphs.get(&graph)?;
        let clip = self.behaviors.get(&graph.behavior)?.get(&clip)?;
        let animation = if clip.is_dynamic { chosen? } else { *graph.animations.get(&clip.animation)? };
        Some(Found { clip, animation, track: self.tracks.get(&animation)? })
    }

    /// The path of an animation below `Meshes`, without its extension, by the name that it has in a graph.
    pub fn animation(&self, graph: GraphId, name: Name) -> Option<Name> {
        self.graphs.get(&graph)?.animations.get(&name).copied()
    }

    /// What is known about an animation, by its path below `Meshes` without the extension.
    pub fn track(&self, animation: Name) -> Option<&Track> {
        self.tracks.get(&animation)
    }

    /// The graphs with folders that are known, each with the file of its behavior graph, in no order.
    pub fn graphs(&self) -> impl Iterator<Item = (GraphId, Name)> {
        self.graphs.iter().map(|(&id, graph)| (id, graph.behavior))
    }

    /// The names of the clips of a behavior graph, in no order.
    pub fn clips_of(&self, behavior: Name) -> impl Iterator<Item = Name> {
        self.behaviors.get(&behavior).into_iter().flat_map(|clips| clips.keys().copied())
    }

    fn read_graph(&mut self, id: GraphId, reader: &mut Reader) -> Result<()> {
        let version = version(reader)?;
        let mut graph = Graph { behavior: Name::new(""), animations: HashMap::new() };
        if version >= NAMES_GRAPH {
            graph.behavior = name(reader)?;
            for _ in 0..reader.read::<u32>()? {
                graph.animations.insert(name(reader)?, name(reader)?);
            }
        }
        let tracks = if version >= BINARY { binary_tracks(reader)? } else { text_tracks(version, reader)? };
        for (path, mut track) in tracks {
            if version < NAMES_GRAPH {
                track.events.sort_by(|(one, _), (other, _)| one.total_cmp(other));
            }
            track.places.iter_mut().for_each(|(time, _)| *time = rounded(*time));
            track.turns.iter_mut().for_each(|(time, _)| *time = rounded(*time));
            self.tracks.entry(path).or_insert(track);
        }
        self.graphs.insert(id, graph);
        Ok(())
    }
}

/// The original keeps times in 16 bits.
fn rounded(time: f32) -> f32 {
    f16::from_f32(time).to_f32()
}

/// Stops at counts that are higher than what there is. Lines go on without an end.
fn is_not_over(reader: &Reader) -> Result<()> {
    if reader.left() == 0 { Err(reader.invalid("there should be more")) } else { Ok(()) }
}

/// The clips of a behavior graph, and its file. Files of old versions do not name it.
fn read_clips(reader: &mut Reader) -> Result<(Name, HashMap<Name, Clip>)> {
    let version = version(reader)?;
    let behavior = if version >= NAMES_GRAPH { name(reader)? } else { Name::new("") };
    let clips = if version >= BINARY { binary_clips(version, reader)? } else { text_clips(version, reader)? };
    Ok((behavior, clips.into_iter().collect()))
}

/// Adds an event, unless it is there.
fn add_event(events: &mut Vec<ClipEvent>, event: ClipEvent) {
    if events.iter().all(|other| other.name != event.name) {
        events.push(event);
    }
}

fn binary_clips(version: u32, reader: &mut Reader) -> Result<Named<Clip>> {
    let mut clips = Vec::new();
    for _ in 0..reader.read::<u32>()? {
        let (clip, animation) = (name(reader)?, name(reader)?);
        // The original does not use what is left out at the end.
        let [speed, start, _end] = reader.read::<[f32; 3]>()?;
        let [is_mirrored, is_dynamic] = reader.read::<[u8; 2]>()?.map(|byte| byte != 0);
        let mut events = Vec::new();
        for _ in 0..reader.read::<u32>()? {
            let (name, time) = (name(reader)?, reader.read()?);
            let is_from_end = version >= NAMES_GRAPH && reader.read::<u8>()? != 0;
            add_event(&mut events, ClipEvent { name, time, is_from_end });
        }
        clips.push((clip, Clip { animation, speed, start, is_mirrored, is_dynamic, events }));
    }
    Ok(clips)
}

fn text_clips(version: u32, reader: &mut Reader) -> Result<Named<Clip>> {
    let mut clips = Vec::new();
    for _ in 0..whole(&next(reader)?) {
        is_not_over(reader)?;
        let (clip, animation) = (Name::new(&next(reader)?), Name::new(&next(reader)?));
        let (speed, start, _end) = (real(&next(reader)?), real(&next(reader)?), next(reader)?);
        let is_mirrored = whole(&next(reader)?) > 0;
        let is_dynamic = version >= HAS_EVENTS && whole(&next(reader)?) > 0;
        let mut events = Vec::new();
        for _ in 0..whole(&next(reader)?) {
            is_not_over(reader)?;
            if let Some((name, time)) = next(reader)?.split_once(':') {
                add_event(&mut events, ClipEvent { name: Name::new(name), time: real(time), is_from_end: false });
            }
        }
        clips.push((clip, Clip { animation, speed, start, is_mirrored, is_dynamic, events }));
    }
    Ok(clips)
}

fn binary_tracks(reader: &mut Reader) -> Result<Named<Track>> {
    let mut tracks = Vec::new();
    for _ in 0..reader.read::<u32>()? {
        let (path, duration) = (name(reader)?, reader.read()?);
        let count = reader.read::<u32>()? as usize;
        let places = reader.list::<[f32; 4]>(count)?;
        let count = reader.read::<u32>()? as usize;
        let turns = reader.list::<[f32; 5]>(count)?;
        let mut events = Vec::new();
        for _ in 0..reader.read::<u32>()? {
            events.push((reader.read()?, name(reader)?));
        }
        tracks.push((path, track(duration, places, turns, events)));
    }
    Ok(tracks)
}

fn text_tracks(version: u32, reader: &mut Reader) -> Result<Named<Track>> {
    /// The numbers in a line, as many as there should be.
    fn numbers<const N: usize>(reader: &mut Reader) -> Result<[f32; N]> {
        is_not_over(reader)?;
        let line = next(reader)?;
        let mut numbers = line.split(' ').map(real);
        Ok(std::array::from_fn(|_| numbers.next().unwrap_or(0.0)))
    }

    let mut tracks = Vec::new();
    for _ in 0..whole(&next(reader)?) {
        is_not_over(reader)?;
        let (path, duration) = (Name::new(&next(reader)?), real(&next(reader)?));
        let places = (0..whole(&next(reader)?)).map(|_| numbers(reader)).collect::<Result<_>>()?;
        let turns = (0..whole(&next(reader)?)).map(|_| numbers(reader)).collect::<Result<_>>()?;
        let count = if version >= HAS_EVENTS { whole(&next(reader)?) } else { 0 };
        let mut events = Vec::new();
        for _ in 0..count {
            is_not_over(reader)?;
            let line = next(reader)?;
            let event = line.split_once(' ').map_or("", |(_, event)| event);
            events.push((real(&line), Name::new(event)));
        }
        tracks.push((path, track(duration, places, turns, events)));
    }
    Ok(tracks)
}

/// Makes a track from lines of numbers: a time and then a place, or a turn with its real part last.
fn track(duration: f32, places: Vec<[f32; 4]>, turns: Vec<[f32; 5]>, events: Vec<(f32, Name)>) -> Track {
    let mut places: Vec<_> = places.into_iter().map(|[time, place @ ..]| (time, Vec3::from(place))).collect();
    let mut turns: Vec<_> = turns.into_iter().map(|[time, turn @ ..]| (time, Quat::from_array(turn))).collect();
    // One that does nothing is how files say that there is none.
    if let [(_, Vec3::ZERO)] = places[..] {
        places.clear();
    }
    if matches!(turns[..], [(_, turn)] if turn == Quat::IDENTITY) {
        turns.clear();
    }
    Track { duration, places, turns, events }
}
