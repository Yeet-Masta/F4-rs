//! Idles for using something: the ways into a chair and out of it, and what else can be done with a thing.
//!
//! [`sets_for`] finds the sets of animations that somebody has for a thing. Each of them, and the [own graph](own_graphs)
//! of whoever uses it, is a [`Graph`]. [`find`] gives all idles that these have for an action, each with the clip that it
//! plays. Where a clip leads is in [`Track`](crate::library::Track).

use std::hash::Hash;

use f4_core::name::Name;

use super::IdleTrees;
use crate::library::{
    AnimationSet, GraphId, Races, Role,
    idles::{GRAPH, REPLACED},
};

/// The sets of animations with which somebody can use something.
///
/// `user` has the labels of whoever uses it, or nothing if it does not matter who does, and `used` those of the thing.
/// Without both, all sets of the race for this role are there.
///
/// A set that wants the most labels of the user wins. Of several for the same labels of the user, the one that wants the
/// most labels of the thing wins. So there is more than one only if they want other labels of the user, but equally many.
pub fn sets_for<'a, R: Copy + Eq + Hash, K: Copy + Eq>(
    races: &'a Races<R, K>,
    race: R,
    role: Role,
    is_first_person: bool,
    user: Option<&[K]>,
    used: Option<&[K]>,
) -> Vec<&'a AnimationSet<K>> {
    let all = races.sets_of(race).filter(|set| (set.role, set.is_first_person) == (role, is_first_person));
    let Some(used) = used else {
        return if user.is_none() { all.collect() } else { Vec::new() };
    };
    let mut found: Vec<&AnimationSet<K>> = Vec::new();
    // Those that want more labels come first.
    for set in all.filter(|set| user.is_none_or(|user| has_all(user, &set.labels)) && has_all(used, &set.target_labels))
    {
        let wants_fewer = user.is_some() && found.first().is_some_and(|best| best.labels.len() > set.labels.len());
        let is_known =
            |other: &&AnimationSet<K>| other.labels.len() == set.labels.len() && has_all(&other.labels, &set.labels);
        if !wants_fewer && !found.iter().any(is_known) {
            found.push(set);
        }
    }
    found
}

fn has_all<K: Eq>(labels: &[K], wanted: &[K]) -> bool {
    wanted.iter().all(|label| labels.contains(label))
}

/// A behavior graph, as far as it matters for the idles that it can play.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Graph {
    /// The number of the graph with its folders.
    pub id: GraphId,
    /// The file of the behavior graph.
    pub behavior: Name,
    /// The graph whose trees of idles it uses, which mostly is itself.
    pub idles: Name,
    /// The folders with its animations. The graph of a whole body has none here.
    pub folders: Vec<String>,
}

/// Whether somebody is a man or a woman.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Sex {
    Male,
    Female,
}

/// The graphs for the whole body of a race. `bodies` has that of men and that of women. Without a sex, both count, but
/// only once if they are the same.
///
/// If men and women of the race `move_alike`, there is none at all for a woman.
pub fn own_graphs([male, female]: [Option<&Graph>; 2], move_alike: bool, sex: Option<Sex>) -> Vec<Graph> {
    let male = male.filter(|_| sex != Some(Sex::Female));
    let female = female.filter(|female| {
        !move_alike
            && match sex {
                Some(Sex::Male) => false,
                Some(Sex::Female) => true,
                None => male.is_none_or(|male| male.id != female.id),
            }
    });
    [male, female].into_iter().flatten().cloned().collect()
}

/// What is known about the files of animations.
pub trait Files {
    /// The clip that a behavior graph plays first after an event.
    fn clip_for(&self, behavior: Name, event: Name) -> Option<Name>;

    /// Whether a graph with its folders has this clip. `animation` is the path of the animation for clips that play what
    /// they are told to, without its extension.
    fn has_clip(&self, graph: GraphId, clip: Name, animation: Option<Name>) -> bool;

    /// Whether there is an animation with this path.
    fn exists(&self, path: &str) -> bool;
}

/// An idle that somebody can play with one of their graphs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interaction<I> {
    /// The idle.
    pub idle: I,
    /// The graph that plays it.
    pub graph: GraphId,
    /// The clip that the graph plays.
    pub clip: Name,
    /// The file of the animation, if the idle names one.
    pub animation: Option<String>,
}

/// All idles that somebody with these `graphs` has for an action. `holds` says whether the conditions of one are true.
///
/// The idles of the first graph count for the others as well, as it is that of the whole body. Idles whose animation or
/// clip a graph does not have are left out.
pub fn find<I: Copy + Eq + Hash, A: Copy + Eq + Hash>(
    trees: &IdleTrees<I, A>,
    graphs: &[Graph],
    action: A,
    files: &impl Files,
    mut holds: impl FnMut(I) -> bool,
) -> Vec<Interaction<I>> {
    let Some(first) = graphs.first() else { return Vec::new() };
    let shared = trees.all_of(first.idles, action, &mut holds);
    let mut found = Vec::new();
    for (index, graph) in graphs.iter().enumerate() {
        let own = if index > 0 { trees.all_of(graph.idles, action, &mut holds) } else { Vec::new() };
        found.extend(shared.iter().chain(&own).filter_map(|&id| {
            let animation = match &trees.idle(id)?.animation {
                Some(name) => Some(graph.animation(name, files)?),
                None => None,
            };
            interaction(trees, graph, id, animation, files)
        }));
    }
    found
}

/// What an idle is with one graph, whether its conditions are true or not. `animation` is the file for idles that name
/// one, without parts that somebody has to replace.
pub fn interaction<I: Copy + Eq + Hash, A: Copy + Eq + Hash>(
    trees: &IdleTrees<I, A>,
    graph: &Graph,
    id: I,
    animation: Option<String>,
    files: &impl Files,
) -> Option<Interaction<I>> {
    let clip = files.clip_for(graph.behavior, trees.idle(id)?.event?)?;
    let stem = animation.as_deref().map(|path| Name::new(path.rsplit_once('.').map_or(path, |(stem, _)| stem)));
    files.has_clip(graph.id, clip, stem).then_some(Interaction { idle: id, graph: graph.id, clip, animation })
}

impl Graph {
    /// The graph of a set of animations. `idles` is the graph whose trees it uses: some have none of their own.
    pub fn of_set<K>(set: &AnimationSet<K>, idles: Name) -> Self {
        Self { id: set.id(), behavior: set.behavior, idles, folders: set.folders.clone() }
    }

    /// The file that an idle means. If its name begins with [`GRAPH`], that is the one in the first folder of this graph
    /// that has it. Graphs without a complete number leave all names as they are.
    fn animation(&self, name: &str, files: &impl Files) -> Option<String> {
        let GraphId(id) = self.id;
        if id as u32 == 0 || id >> 32 == 0 {
            return Some(name.to_owned());
        }
        let in_folders = name.strip_prefix(REPLACED).and_then(|rest| {
            let (part, file) = rest.split_at_checked(GRAPH.len())?;
            part.eq_ignore_ascii_case(GRAPH).then(|| file.trim_start_matches('\\'))
        });
        let Some(file) = in_folders else { return Some(name.to_owned()) };
        self.folders
            .iter()
            .map(|folder| format!(r"{}\{file}", folder.trim_end_matches('\\')))
            .find(|path| files.exists(path))
    }
}

/// An event of a behavior graph that the editor has written down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphEvent {
    /// Its name.
    pub name: Name,
    /// The clips that can play after it.
    pub clips: Vec<Name>,
    /// Whether the animation moves whoever plays it, and not the game.
    pub is_motion_driven: bool,
}

/// An attack that somebody can make, for those who have to know how far it reaches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attack {
    /// The event that begins it.
    pub event: Name,
    /// The graph that plays it.
    pub graph: GraphId,
    /// The first clip that it plays.
    pub clip: Name,
    /// See [`GraphEvent::is_motion_driven`].
    pub is_motion_driven: bool,
}

/// The attacks that somebody can make with their graphs. `events` has the events of a behavior graph, and `has_clip` says
/// whether a graph with its folders has a clip.
pub fn attacks(
    graphs: &[Graph],
    events: impl Fn(Name) -> Vec<GraphEvent>,
    mut has_clip: impl FnMut(GraphId, Name) -> bool,
) -> Vec<Attack> {
    let mut found = Vec::new();
    for graph in graphs {
        for GraphEvent { name, clips, is_motion_driven } in events(graph.behavior) {
            if let Some(&clip) = clips.first()
                && is_attack(&name)
                && has_clip(graph.id, clip)
            {
                found.push(Attack { event: name, graph: graph.id, clip, is_motion_driven });
            }
        }
    }
    found
}

/// Whether an event begins an attack with a weapon in the hand, alone or together with somebody.
fn is_attack(event: &str) -> bool {
    const STARTS: [&str; 2] = ["melee", "syncAttack"];
    STARTS.iter().any(|start| event.get(..start.len()).is_some_and(|found| found.eq_ignore_ascii_case(start)))
}
