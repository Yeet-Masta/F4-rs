//! Graphs that belong together: one with all that it refers to, and the animations that they play.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    io,
    sync::Arc,
};

use f4_core::name::Name;
use f4_formats::{Error, Result, hkx::Packfile};
use glam::Vec4;

use super::{
    machines::{Machines, playing_parts},
    names::{LocalEvent, Names},
    node::{Kind, LocalNode, Node, Payload},
    read::{self, EventFlags},
    variables,
};
use crate::animation::Animation;

/// Reads a file of the owner by its path below `Meshes`, or gives nothing if it is missing.
pub type Files<'a> = dyn FnMut(&str) -> Result<Option<Vec<u8>>> + 'a;

/// A graph with all that it refers to, which never changes while it runs.
#[derive(Clone, Debug)]
pub(super) struct Family {
    pub nodes: Vec<Node>,
    /// The graph that the others belong to.
    pub root: LocalNode,
    /// Which events each graph knows. It ignores all others.
    pub graphs: Vec<HashMap<LocalEvent, EventFlags>>,
    pub events: Names,
    pub variables: Names,
    /// What each variable holds, and its first value.
    pub starts: Vec<(variables::Kind, i32)>,
    /// What those that stand for vectors begin with.
    pub vectors: Vec<Vec4>,
    /// How many stand for what hands hold.
    pub grips: usize,
    pub properties: Names,
    /// What each clip plays, by its node.
    pub clips: HashMap<LocalNode, Arc<Source>>,
    /// The state machines, and the transitions whose events always count.
    pub machines: Machines<LocalNode, LocalEvent>,
    /// The machine whose states are added graphs, if something has a place for it.
    pub added: Option<LocalNode>,
}

/// What a graph has to know about an animation. The pose at rest is one without a length.
#[derive(Clone, Debug, Default)]
pub(super) struct Source {
    /// In seconds.
    pub duration: f32,
    /// Whether it is added to what plays already.
    pub is_additive: bool,
    /// Events by the time at which they are sent.
    pub notes: Box<[(f32, LocalEvent, Option<Payload>)]>,
    /// What it does with the bones. Without it, or if it cannot be read, they are at rest.
    pub animation: Option<Animation>,
}

/// Where the files of graphs and animations are.
#[derive(Clone, Copy, Debug)]
pub(super) enum Folders<'a> {
    /// Files are named by their paths in the folder of the project.
    Project { folder: &'a str, animations: &'a Listed },
    /// Only the names of files count. Graphs are beside the first one, and animations in the first of these folders that
    /// has them.
    Added { graphs: &'a str, animations: &'a [&'a str] },
}

/// The paths of the animations that a character lists, by the names of their files.
pub(super) type Listed = HashMap<Name, String>;

/// What tells the animations of a graph apart. Two in different folders are the same if their files have the same name.
pub(super) fn file_name(path: &str) -> Name {
    Name::new(path.rfind('\\').map_or(path, |place| &path[place..]))
}

/// Joins two paths. Files name others as they were called before they were made for the game, when some ended with `hkt`.
pub(super) fn join(folder: &str, path: &str) -> String {
    let mut parts: Vec<_> = folder.split(['\\', '/']).filter(|part| !part.is_empty()).collect();
    for part in path.split(['\\', '/']).filter(|part| !part.is_empty() && *part != ".") {
        if part == ".." {
            parts.pop();
        } else {
            parts.push(part);
        }
    }
    let path = parts.join(r"\");
    let stem = path.rsplit_once('.').map_or(&*path, |(stem, _)| stem);
    format!("{stem}.hkx")
}

/// The folder and the name of a file.
pub(super) fn split(path: &str) -> (&str, &str) {
    path.rsplit_once(['\\', '/']).unwrap_or(("", path))
}

impl Folders<'_> {
    fn graph(self, path: &str) -> String {
        match self {
            Self::Project { folder, .. } => join(folder, path),
            Self::Added { graphs, .. } => join(graphs, split(path).1),
        }
    }

    fn animations(self, path: &str) -> Vec<String> {
        match self {
            Self::Project { folder, animations } => {
                vec![join(folder, animations.get(&file_name(path)).map_or(path, |listed| listed))]
            }
            Self::Added { animations, .. } => animations.iter().map(|folder| join(folder, split(path).1)).collect(),
        }
    }
}

/// A file that has to be there.
pub(super) fn required(files: &mut Files, path: &str) -> Result<Vec<u8>> {
    let missing = || Error::Io(io::Error::new(io::ErrorKind::NotFound, format!("{path} is missing")));
    files(path)?.ok_or_else(missing)
}

impl Family {
    /// Loads a graph with all that it refers to. Files that are missing are left out, except for the first one.
    pub fn load(path: &str, folders: Folders, files: &mut Files) -> Result<Self> {
        let mut family = Self {
            nodes: Vec::new(),
            root: LocalNode(0),
            graphs: Vec::new(),
            events: Names::default(),
            variables: Names::default(),
            starts: Vec::new(),
            vectors: Vec::new(),
            grips: 0,
            properties: Names::default(),
            clips: HashMap::new(),
            machines: Machines::default(),
            added: None,
        };
        let mut roots = HashMap::new();
        let mut wanted = VecDeque::from([(path.to_owned(), required(files, path)?)]);
        let mut known = HashSet::from([Name::new(path)]);
        // Who refers to which file.
        let mut references = Vec::new();
        while let Some((path, data)) = wanted.pop_front() {
            let found = read::graph(&Packfile::read(&data)?, &mut family, matches!(folders, Folders::Project { .. }))?;
            roots.insert(Name::new(&path), found.root);
            for (node, name) in found.references {
                let path = folders.graph(&name);
                references.push((node, Name::new(&path)));
                if known.insert(Name::new(&path))
                    && let Some(data) = files(&path)?
                {
                    wanted.push_back((path, data));
                }
            }
        }
        family.root = roots.get(&Name::new(path)).copied().unwrap_or(family.root);
        for (reference, path) in references {
            if let Some(node) = family.nodes.get_mut(reference.0 as usize) {
                node.kind = Kind::Reference { graph: roots.get(&path).copied() };
            }
        }
        family.check_depth()?;
        family.load_clips(folders, files)?;
        family.machines = Machines::of(&family);
        Ok(family)
    }

    pub fn node(&self, node: LocalNode) -> Option<&Node> {
        self.nodes.get(node.0 as usize)
    }

    /// Adds a node, and gives its number.
    pub fn add(&mut self, node: Node) -> LocalNode {
        let number = LocalNode(self.nodes.len() as u32); // files cannot have that many
        self.nodes.push(node);
        number
    }

    /// Finds out whether no node is within itself, and none so deep in others that walks through the graph would need too
    /// much memory.
    pub fn check_depth(&self) -> Result<()> {
        /// Those of the game have 38 at most.
        const MOST: usize = 250;
        let wrong = |problem: &str| Err(Error::Invalid { position: 0, problem: problem.into() });
        // How deep the things below each node go, or 0 while this is not known.
        let mut depths = vec![0_usize; self.nodes.len()];
        let mut is_open = vec![false; self.nodes.len()];
        for start in 0..self.nodes.len() {
            let mut left = vec![start];
            while let Some(&node) = left.last() {
                if depths[node] > 0 {
                    left.pop();
                    continue;
                }
                let parts = self.nodes[node].kind.parts();
                let mut parts = parts.iter().map(|part| part.0 as usize).filter(|part| *part < self.nodes.len());
                if is_open[node] {
                    let deepest = parts.map(|part| depths[part]).max().unwrap_or_default();
                    (depths[node], is_open[node]) = (deepest + 1, false);
                    left.pop();
                } else if parts.clone().any(|part| is_open[part]) {
                    return wrong("a part of a graph that is within itself");
                } else {
                    is_open[node] = true;
                    left.extend(parts.by_ref().filter(|part| depths[*part] == 0));
                }
            }
        }
        if depths.iter().any(|depth| *depth > MOST) { wrong("a graph that is too deep") } else { Ok(()) }
    }

    /// Finds what each clip plays. One whose animation is missing plays the pose at rest, which has no length.
    ///
    /// Of several animations whose files have the same name, the first one counts for all.
    fn load_clips(&mut self, folders: Folders, files: &mut Files) -> Result<()> {
        let mut known = HashMap::<Name, Arc<Source>>::new();
        let clips = self.nodes.iter().enumerate().filter_map(|(number, node)| match &node.kind {
            Kind::Clip(clip) => {
                let animation = (!clip.is_chosen_outside).then(|| clip.animation.clone());
                Some((LocalNode(number as u32), animation))
            }
            _ => None,
        });
        for (node, animation) in clips.collect::<Vec<_>>() {
            let Some(animation) = animation else {
                self.clips.insert(node, Arc::new(Source::default()));
                continue;
            };
            let name = file_name(&animation);
            let source = if let Some(source) = known.get(&name) {
                Arc::clone(source)
            } else {
                let source = Arc::new(self.source(&folders.animations(&animation), files)?);
                known.insert(name, Arc::clone(&source));
                source
            };
            self.clips.insert(node, source);
        }
        Ok(())
    }

    fn source(&self, paths: &[String], files: &mut Files) -> Result<Source> {
        for path in paths {
            if let Some(data) = files(path)?
                && let Some(source) = read::source(&Packfile::read(&data)?, &self.events)?
            {
                return Ok(source);
            }
        }
        Ok(Source::default())
    }
}

impl Kind {
    /// Everything that can be active because this is.
    fn parts(&self) -> Vec<LocalNode> {
        let others: Vec<_> = match self {
            Self::Machine(machine) => {
                let ways = machine.states.iter().flat_map(|state| &state.ways).chain(&machine.wildcards);
                ways.map(|way| way.effect).collect()
            }
            Self::Selector(selector) => vec![selector.effect],
            Self::Modified { modifier, .. } => vec![*modifier],
            Self::Modifiers { modifiers, .. } => modifiers.iter().copied().map(Some).collect(),
            Self::Driven(driven) => vec![driven.modifier],
            Self::Once { at_start, at_end, .. } => vec![*at_start, *at_end],
            Self::Graph { .. }
            | Self::Reference { .. }
            | Self::Added { .. }
            | Self::Clip(_)
            | Self::Blend(_)
            | Self::Layers(_)
            | Self::Wrapper { .. }
            | Self::Offset { .. }
            | Self::Bones { .. }
            | Self::Cyclic(_)
            | Self::Rest
            | Self::Sequence(_)
            | Self::Transition(_)
            | Self::Modifier { .. } => Vec::new(),
        };
        playing_parts(self).into_iter().chain(others).flatten().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_joined() {
        assert_eq!(join(r"Actors\Crow", r"Behaviors\Crow.hkt"), r"Actors\Crow\Behaviors\Crow.hkx");
        assert_eq!(join(r"Actors\Crow", r"..\Shared/Fly.hkx"), r"Actors\Shared\Fly.hkx");
        assert_eq!(join("", "Door"), "Door.hkx");
        let animations = ["A", "B"];
        let added = Folders::Added { graphs: "Behaviors", animations: &animations };
        assert_eq!(added.graph(r"Elsewhere\Walk.hkt"), r"Behaviors\Walk.hkx");
        assert_eq!(added.animations(r"Animations\Walk.hkx"), [r"A\Walk.hkx", r"B\Walk.hkx"]);
    }
}
