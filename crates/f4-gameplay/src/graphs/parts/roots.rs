//! The graphs that somebody has, as idles look at them.

use f4_animation::{
    graph::{Behavior, Graph},
    library::{AnimationSet, Events, GraphId},
};
use f4_core::name::Name;
use f4_forms::FormId;

use super::{Bodies, Held, View};

/// A graph that somebody has beside their own.
#[derive(Clone, Debug)]
pub struct Root {
    /// The view that it is for.
    pub view: View,
    /// Its graph and folders.
    pub set: AnimationSet<FormId>,
    /// How many things need it. None do if it only plays to its end.
    pub wanted: u32,
    /// Whether it plays now.
    pub is_playing: bool,
    behavior: Option<Behavior>,
}

/// All graphs that somebody has beside their own, in the order in which they came.
#[derive(Clone, Debug, Default)]
pub struct Roots {
    all: Vec<Root>,
    stance: Option<GraphId>,
}

impl Roots {
    /// The graphs in their order.
    pub fn iter(&self) -> impl Iterator<Item = &Root> {
        self.all.iter()
    }

    /// The graph that says how high somebody holds their head and their weapon, as [`Stances`] knows it: the one that began
    /// to play last, or the first one that plays if that has ended.
    ///
    /// [`Stances`]: f4_animation::speeds::stances::Stances
    #[must_use]
    pub fn stance(&self) -> Option<GraphId> {
        self.stance
    }

    /// The names by which idles know the graphs for a view, those that came last first.
    pub fn for_idles(&self, view: View, events: &Events) -> Vec<Name> {
        let wanted = self.all.iter().rev().filter(|root| root.view == view && root.wanted > 0);
        wanted.map(|root| events.idles_of(root.set.behavior)).collect()
    }

    /// The set whose folders idles come from: that of the first graph for a view that plays. One that was given back counts
    /// only if `with_ending`.
    #[must_use]
    pub fn playing(&self, view: View, with_ending: bool) -> Option<&AnimationSet<FormId>> {
        let counts = |root: &&Root| root.view == view && root.is_playing && (with_ending || root.wanted > 0);
        self.all.iter().find(counts).map(|root| &root.set)
    }

    /// Notes that somebody wants these graphs.
    pub(super) fn ask_for(&mut self, held: Vec<Held>) -> Vec<Held> {
        for Held { view, set, behavior } in &held {
            if let Some(root) = self.find(set.id()) {
                root.wanted += 1;
            } else {
                let (set, behavior) = (set.clone(), behavior.clone());
                self.all.push(Root { view: *view, set, wanted: 1, is_playing: false, behavior });
            }
        }
        held
    }

    /// Gives graphs back.
    pub(super) fn release(&mut self, held: &mut Vec<Held>, bodies: &mut Bodies) {
        for held in held.drain(..) {
            bodies.take_away(&held);
            let id = held.set.id();
            if let Some(index) = self.all.iter().position(|root| root.set.id() == id) {
                let root = &mut self.all[index];
                root.wanted = root.wanted.saturating_sub(1);
                if root.wanted == 0 && !root.is_playing {
                    self.all.remove(index);
                }
            }
        }
    }

    /// Notes that a graph has been read.
    pub(super) fn arrived(&mut self, id: GraphId, behavior: &Behavior) {
        if let Some(root) = self.find(id) {
            root.behavior = Some(behavior.clone());
        }
    }

    /// Looks at which graphs play now, after those that began and those that ended since the last time.
    pub(super) fn look(&mut self, graphs: &[Graph]) {
        let is_playing = |root: &Root| {
            let graph = graphs.get(root.view.index());
            graph.zip(root.behavior.as_ref()).is_some_and(|(graph, behavior)| graph.is_playing(behavior))
        };
        let [began, ended] = [true, false].map(|begins| {
            let changed = self.all.iter().filter(|root| root.is_playing != begins && is_playing(root) == begins);
            changed.map(|root| root.set.id()).collect::<Vec<_>>()
        });
        began.into_iter().for_each(|id| self.began(id));
        ended.into_iter().for_each(|id| self.ended(id));
    }

    fn began(&mut self, id: GraphId) {
        if let Some(root) = self.find(id) {
            root.is_playing = true;
            self.stance = Some(id);
        }
    }

    fn ended(&mut self, id: GraphId) {
        let Some(index) = self.all.iter().position(|root| root.set.id() == id) else { return };
        self.all[index].is_playing = false;
        let playing = self.all.iter().find(|root| root.wanted > 0 && root.is_playing);
        self.stance = playing.map(|root| root.set.id());
        if self.all[index].wanted == 0 {
            self.all.remove(index);
        }
    }

    fn find(&mut self, id: GraphId) -> Option<&mut Root> {
        self.all.iter_mut().find(|root| root.set.id() == id)
    }
}
