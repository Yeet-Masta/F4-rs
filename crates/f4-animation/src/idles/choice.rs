//! Going down the trees.

use std::hash::Hash;

use f4_core::name::Name;

use super::{IdleFlags, IdleTrees};

/// What somebody wants to do.
#[derive(Clone, Copy, Debug)]
pub struct Wish<'a, I, A> {
    /// The graphs whose trees count, in this order: first those that take the place of somebody's own, such as that of
    /// what they hold, then their own.
    pub graphs: &'a [Name],
    /// What they want to do.
    pub action: A,
    /// The idles that they have played and that need more time until they can come again.
    pub resting: &'a [I],
}

impl<I, A: Copy + Eq + Hash> Wish<'_, I, A> {
    /// The first idles of all trees for it. A graph that is there twice counts once.
    fn roots<'a>(&'a self, trees: &'a IdleTrees<I, A>) -> impl Iterator<Item = I> + 'a
    where
        I: Copy + Eq + Hash,
    {
        let graphs = self.graphs.iter().enumerate().filter(|&(index, graph)| !self.graphs[..index].contains(graph));
        graphs.filter_map(|(_, &graph)| trees.root(graph, self.action))
    }
}

/// Where somebody is in an idle with several steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sequence<I> {
    /// The idle whose steps these are.
    pub idle: I,
    /// Which step comes next.
    pub next: usize,
}

impl<I: Copy + Eq + Hash, A: Copy + Eq + Hash> IdleTrees<I, A> {
    /// Whether somebody has any idle for an action, without looking at conditions.
    pub fn has_action(&self, graphs: &[Name], action: A) -> bool {
        graphs.iter().any(|&graph| self.root(graph, action).is_some())
    }

    /// The idle that fits what somebody wants to do. `holds` says whether the conditions of one are true.
    ///
    /// It is the first one, as deep in the tree as conditions are true. One that has to [rest](Wish::resting) is passed
    /// over, but those below it are not. It can be one with [steps](IdleFlags::SEQUENCE), which has no event itself:
    /// [`next`](Self::next) knows what to do then.
    pub fn choose(&self, wish: &Wish<'_, I, A>, mut holds: impl FnMut(I) -> bool) -> Option<I> {
        wish.roots(self).find_map(|root| {
            self.pick(root, wish.resting, &mut holds).filter(|&id| {
                self.idle(id).is_some_and(|idle| idle.event.is_some() || idle.flags.contains(IdleFlags::SEQUENCE))
            })
        })
    }

    /// The idle that somebody plays now: the next step if they are in a `sequence`, and otherwise what [fits](Self::choose).
    /// This notes in `sequence` how it goes on.
    ///
    /// A step can be an idle without an event, for which no graph does anything.
    pub fn next(
        &self,
        sequence: &mut Option<Sequence<I>>,
        wish: &Wish<'_, I, A>,
        mut holds: impl FnMut(I) -> bool,
    ) -> Option<I> {
        let first = match sequence {
            Some(_) => self.step(sequence, &mut holds),
            None => self.choose(wish, &mut holds),
        };
        let Some(mut id) = first else {
            *sequence = None;
            return None;
        };
        if self.idle(id)?.flags.contains(IdleFlags::SEQUENCE) {
            *sequence = Some(Sequence { idle: id, next: 0 });
            id = self.step(sequence, &mut holds)?;
        }
        Some(id)
    }

    /// Takes a step: the next idle, or the first one below it that fits.
    fn step(&self, sequence: &mut Option<Sequence<I>>, holds: &mut impl FnMut(I) -> bool) -> Option<I> {
        let Sequence { idle, next } = sequence.as_mut()?;
        let mut steps = self.steps(*idle).skip(*next);
        let step = steps.next()?;
        *next += 1;
        if steps.len() == 0 {
            *sequence = None;
        }
        let id = step?;
        Some(self.pick_below(id, &[], holds).unwrap_or(id))
    }

    fn pick(&self, id: I, resting: &[I], holds: &mut impl FnMut(I) -> bool) -> Option<I> {
        let idle = self.idle(id)?;
        if idle.is_deleted || !holds(id) {
            return None;
        }
        let counts = idle.event.is_some() || idle.flags.intersects(IdleFlags::SEQUENCE | IdleFlags::BLOCKS);
        let itself = (counts && !resting.contains(&id)).then_some(id);
        if idle.flags.contains(IdleFlags::SEQUENCE) {
            return itself;
        }
        self.pick_below(id, resting, holds).or(itself)
    }

    fn pick_below(&self, id: I, resting: &[I], holds: &mut impl FnMut(I) -> bool) -> Option<I> {
        self.below(id).iter().find_map(|&child| self.pick(child, resting, holds))
    }

    /// All idles that somebody could play for an action, and not only the first. One counts if its conditions and those
    /// of all above it are true.
    ///
    /// Deleted ones count, unless they are the first of a tree.
    pub fn all(&self, graphs: &[Name], action: A, mut holds: impl FnMut(I) -> bool) -> Vec<I> {
        let mut found = Vec::new();
        for root in (Wish { graphs, action, resting: &[] }).roots(self) {
            if self.idle(root).is_some_and(|idle| !idle.is_deleted) {
                self.gather(root, true, &mut holds, &mut found);
            }
        }
        found
    }

    /// The same in the tree of one graph, but without deleted idles and those below them.
    pub fn all_of(&self, graph: Name, action: A, mut holds: impl FnMut(I) -> bool) -> Vec<I> {
        let mut found = Vec::new();
        if let Some(root) = self.root(graph, action) {
            self.gather(root, false, &mut holds, &mut found);
        }
        found
    }

    fn gather(&self, id: I, with_deleted: bool, holds: &mut impl FnMut(I) -> bool, found: &mut Vec<I>) {
        let Some(idle) = self.idle(id) else { return };
        if idle.is_deleted && !with_deleted || !holds(id) {
            return;
        }
        found.extend(idle.event.map(|_| id));
        for &child in self.below(id) {
            self.gather(child, with_deleted, holds, found);
        }
    }

    /// Whether the conditions of an idle and of all above it are true. This is for idles that somebody names, such as
    /// those of a marker, and not for an action.
    pub fn is_possible(&self, id: I, holds: impl FnMut(I) -> bool) -> bool {
        std::iter::successors(Some(id), |&id| self.parent(id)).all(holds)
    }

    /// Which idles of a marker, a package or the like somebody can play. `knows` says whether their graph can play one.
    pub fn possible<'a>(
        &'a self,
        listed: impl IntoIterator<Item = I> + 'a,
        knows: impl Fn(I) -> bool + 'a,
        mut holds: impl FnMut(I) -> bool + 'a,
    ) -> impl Iterator<Item = I> + 'a {
        self.with_event(listed).filter(move |&id| knows(id) && self.is_possible(id, &mut holds))
    }

    /// Whether somebody can play any of these idles, and so has something to do at a marker. Without idles, everybody can
    /// use it.
    pub fn is_any_possible<'a>(
        &'a self,
        listed: impl IntoIterator<Item = I, IntoIter: Clone> + 'a,
        knows: impl Fn(I) -> bool + 'a,
        holds: impl FnMut(I) -> bool + 'a,
    ) -> bool {
        let listed = listed.into_iter();
        self.with_event(listed.clone()).next().is_none() || self.possible(listed, knows, holds).next().is_some()
    }

    /// The idles of a list that have an event. The original takes the others out of such lists when it has read them.
    fn with_event<'a>(&'a self, listed: impl IntoIterator<Item = I> + 'a) -> impl Iterator<Item = I> + 'a {
        listed.into_iter().filter(|&id| self.idle(id).is_some_and(|idle| idle.event.is_some()))
    }
}
