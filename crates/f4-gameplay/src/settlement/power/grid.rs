//! Things that are connected with each other.

use std::collections::{BTreeSet, HashSet};

use f4_core::crc::crc32;
use f4_forms::FormId;

use super::{
    GateLimits, Thing, Things,
    flow::{Powered, flow},
    network::Flowing,
    table::{Key, Table},
};

/// A line from one thing to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Line {
    /// The thing at the other end.
    pub to: FormId,
    /// The wire, if there is one. Things that are snapped to each other, or get power without wires, have none.
    pub wire: Option<FormId>,
}

impl Key for Line {
    fn checksum(self) -> u32 {
        let wire = self.wire.map_or(0, |wire| wire.0);
        crc32(0, self.to.0.to_le_bytes().into_iter().chain(wire.to_le_bytes()))
    }
}

/// A line as plugins and saves have it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SavedLine {
    /// The thing at one end.
    pub from: FormId,
    /// The line from there.
    pub line: Line,
}

/// Things that are connected, what they give and take, and which of them have power.
#[derive(Clone, Debug, Default)]
pub struct Grid {
    /// The lines of each thing. Both ends of a line have it.
    lines: Table<FormId, Table<Line, ()>>,
    capacity: f32,
    load: f32,
    powered: BTreeSet<FormId>,
}

impl Grid {
    /// A grid with these lines, in which nothing has power yet.
    pub fn new(lines: impl IntoIterator<Item = SavedLine>) -> Self {
        let mut grid = Self::default();
        lines.into_iter().for_each(|SavedLine { from, line }| grid.add(from, line));
        grid
    }

    /// A grid as it was saved.
    ///
    /// If `capacity` is negative, as in old saves, both sums are made anew.
    pub fn restore(
        lines: impl IntoIterator<Item = SavedLine>,
        [capacity, load]: [f32; 2],
        powered: impl IntoIterator<Item = FormId>,
        things: &impl Things,
    ) -> Self {
        let mut grid = Self { capacity, load, powered: powered.into_iter().collect(), ..Self::new(lines) };
        if capacity < 0.0 {
            grid.sum_up(things);
        }
        grid
    }

    /// The lines as they are saved: one for each two things, in the order of the original. If there is a second line
    /// between the same things, it is lost, as in the original.
    pub fn saved_lines(&self) -> Vec<SavedLine> {
        let mut saved = Vec::new();
        let mut pairs = HashSet::new();
        for (from, lines) in self.lines.iter() {
            for (line, ()) in lines.iter() {
                if pairs.insert((from.min(line.to), from.max(line.to))) {
                    saved.push(SavedLine { from, line });
                }
            }
        }
        saved
    }

    /// All things that are connected.
    pub fn things(&self) -> impl Iterator<Item = FormId> {
        self.lines.iter().map(|(id, _)| id)
    }

    /// Whether a thing belongs to it.
    pub fn contains(&self, id: FormId) -> bool {
        self.lines.get(id).is_some()
    }

    /// The lines of a thing.
    pub fn lines(&self, id: FormId) -> impl Iterator<Item = Line> {
        self.lines.get(id).into_iter().flat_map(Table::iter).map(|(line, ())| line)
    }

    /// Whether power goes from one thing to the other through a wire, or because they are snapped to each other.
    pub fn is_wired(&self, a: FormId, b: FormId, things: &impl Things) -> bool {
        let shares = |id| things.thing(id).is_some_and(|thing| thing.shares_when_snapped);
        let needs_wire = !(shares(a) && shares(b));
        let leads = |from, to| self.lines(from).any(|line| line.to == to && (line.wire.is_some() || !needs_wire));
        leads(a, b) || leads(b, a)
    }

    /// What its generators give.
    pub fn capacity(&self) -> f32 {
        self.capacity
    }

    /// What everything in it takes, also what has no power.
    pub fn load(&self) -> f32 {
        self.load
    }

    /// The things that have power.
    pub fn powered(&self) -> &BTreeSet<FormId> {
        &self.powered
    }

    pub(super) fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Adds a line, and both of its ends. Nothing can be connected to itself.
    pub(super) fn add(&mut self, from: FormId, line: Line) {
        let Line { to, wire } = line;
        if from == to {
            return;
        }
        for (id, line) in [(from, line), (to, Line { to: from, wire })] {
            if !self.contains(id) {
                self.lines.insert(id, Table::default());
            }
            if let Some(lines) = self.lines.get_mut(id) {
                lines.insert(line, ());
            }
        }
    }

    /// Takes out a line, and the things that have no other one.
    pub(super) fn remove(&mut self, from: FormId, line: Line) {
        let Line { to, wire } = line;
        for (id, line) in [(from, line), (to, Line { to: from, wire })] {
            self.remove_end(id, line);
        }
    }

    fn remove_end(&mut self, id: FormId, line: Line) {
        if let Some(lines) = self.lines.get_mut(id) {
            lines.remove(line);
            if lines.is_empty() {
                self.lines.remove(id);
            }
        }
    }

    /// Takes in all things of another grid. The sums have to be made anew.
    pub(super) fn merge(&mut self, other: Self) {
        for (id, lines) in other.lines.into_things() {
            if !self.contains(id) {
                self.lines.insert(id, lines);
            }
        }
    }

    /// The things on the side of `a` if the grid falls apart without the line between `a` and `b`.
    ///
    /// If one of them has no other line, it does not fall apart: that one just leaves the grid.
    pub(super) fn side_without(&self, a: FormId, b: FormId, things: &impl Things) -> Option<HashSet<FormId>> {
        let is_leaf = |id| self.lines.get(id).is_some_and(|lines| lines.len() == 1);
        if self.contains(a) && self.contains(b) && (is_leaf(a) || is_leaf(b)) {
            return None;
        }
        let mut side = HashSet::from([a]);
        let mut open = vec![a];
        while let Some(id) = open.pop() {
            for line in self.lines(id) {
                if (id, line.to) == (a, b) || things.thing(line.to).is_none() {
                    continue;
                }
                if line.to == b {
                    return None;
                }
                if side.insert(line.to) {
                    open.push(line.to);
                }
            }
        }
        Some(side)
    }

    /// Moves everything that is not on the side of `a` to a grid of its own.
    pub(super) fn split(&mut self, a: FormId, b: FormId, side: &HashSet<FormId>, things: &impl Things) -> Self {
        let mut other = Self::default();
        for (id, lines) in self.lines.extract(|id| things.thing(id).is_some() && !side.contains(&id)) {
            other.lines.insert(id, lines);
        }
        // A second line between the two is lost as well.
        self.forget(a, b);
        other.forget(b, a);
        self.sum_up(things);
        other.sum_up(things);
        other
    }

    /// Takes out what is left of the lines from one thing to another.
    fn forget(&mut self, from: FormId, to: FormId) {
        if let Some(lines) = self.lines.get_mut(from) {
            lines.extract(|line| line.to == to);
        }
    }

    /// Adds up what is given and taken. Open switches and broken things count for neither.
    pub(super) fn sum_up(&mut self, things: &impl Things) {
        (self.capacity, self.load) = (0.0, 0.0);
        for (id, _) in self.lines.iter() {
            let Some(thing) = things.thing(id).filter(|thing| !thing.stops_power()) else { continue };
            self.capacity += thing.generated;
            if thing.uses_power {
                self.load += thing.required;
            }
        }
    }

    /// Finds out which things have power, and adds what came out to `change`.
    pub(super) fn update(&mut self, things: &impl Things, limits: &GateLimits, flowing: &mut Flowing) {
        let Powered { things: powered, gates } = flow(self, things, limits);
        self.powered = powered.iter().copied().filter(|&id| self.contains(id)).collect();
        let is_gate = |id: &FormId| things.thing(*id).is_some_and(|thing| thing.gate.is_some());
        flowing.gates.extend(self.things().filter(is_gate).map(|id| (id, gates.get(&id).copied())));
        let outside = gates.iter().filter(|(id, _)| !self.contains(**id));
        flowing.gates.extend(outside.map(|(&id, &gate)| (id, Some(gate))));
        flowing.powered.extend(powered);
    }

    /// Takes the power from one thing, until the next [`update`](Self::update).
    pub(super) fn turn_off(&mut self, id: FormId) {
        self.powered.remove(&id);
    }

    /// Whether a thing that only passes on power without wires gets none itself: no wire leads to it, and it touches
    /// nothing that shares power.
    pub(super) fn is_cut_off(&self, id: FormId, thing: &Thing, things: &impl Things) -> bool {
        let passes_on = thing.radius > 0.0 && thing.takes_wires && !thing.is_generator();
        let is_source =
            |line: Line| line.wire.is_some() || things.thing(line.to).is_some_and(|other| other.shares_when_snapped);
        passes_on && self.contains(id) && !self.lines(id).any(is_source)
    }
}
