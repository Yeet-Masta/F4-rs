//! All grids of a settlement.

use std::collections::BTreeSet;

use f4_forms::FormId;

use super::{GateLimits, GateState, Grid, Line, Thing, Things};

/// The power of a settlement: grids that have nothing to do with each other.
#[derive(Clone, Debug, Default)]
pub struct Network {
    /// In the order in which they came.
    grids: Vec<Grid>,
}

/// What got power or lost it.
///
/// Whoever gets this tells scripts and animations of the things in it that [use power](Thing::uses_power), and turns
/// lamps and turrets on or off.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// Things that have power now.
    pub on: Vec<FormId>,
    /// Things that have no power any more.
    pub off: Vec<FormId>,
    /// What logic gates do now, also those that did the same before. Nothing means that a gate could not decide, as no
    /// power came to it: it is off.
    pub gates: Vec<(FormId, Option<GateState>)>,
}

/// What came out where power flowed anew.
#[derive(Default)]
pub(super) struct Flowing {
    /// What power came to, also if a gate leads it out of the grid.
    pub powered: BTreeSet<FormId>,
    /// As in [`Change::gates`].
    pub gates: Vec<(FormId, Option<GateState>)>,
}

impl Flowing {
    /// What is different from before.
    fn since(self, before: &BTreeSet<FormId>) -> Change {
        let only_in = |a: &BTreeSet<FormId>, b| a.difference(b).copied().collect();
        Change { on: only_in(&self.powered, before), off: only_in(before, &self.powered), gates: self.gates }
    }
}

impl Network {
    /// The grids of a plugin or a save.
    pub fn new(grids: Vec<Grid>) -> Self {
        Self { grids }
    }

    /// All grids.
    pub fn grids(&self) -> &[Grid] {
        &self.grids
    }

    /// The grid that a thing belongs to.
    pub fn grid(&self, id: FormId) -> Option<&Grid> {
        self.grids.iter().find(|grid| grid.contains(id))
    }

    fn place(&self, id: FormId) -> Option<usize> {
        self.grids.iter().position(|grid| grid.contains(id))
    }

    /// Whether two things belong to the same grid.
    pub fn share_grid(&self, a: FormId, b: FormId) -> bool {
        self.grid(a).is_some_and(|grid| grid.contains(b))
    }

    /// Whether a thing has power. Generators always have it, unless they are switched off or broken.
    pub fn is_powered(&self, id: FormId, things: &impl Things) -> bool {
        let makes_its_own = |thing: &Thing| thing.is_generator() && !thing.stops_power();
        things.thing(id).as_ref().is_some_and(makes_its_own)
            || self.grid(id).is_some_and(|grid| grid.powered().contains(&id))
    }

    /// Whether power goes from one thing straight to the other, as [`Grid::is_wired`] says.
    pub fn is_wired(&self, a: FormId, b: FormId, things: &impl Things) -> bool {
        self.grid(a).is_some_and(|grid| grid.contains(b) && grid.is_wired(a, b, things))
    }

    /// Connects two things, by a wire or without one.
    pub fn connect(
        &mut self,
        a: FormId,
        b: FormId,
        wire: Option<FormId>,
        things: &impl Things,
        limits: &GateLimits,
    ) -> Change {
        let places = [self.place(a), self.place(b)];
        let before = self.powered_in(&places);
        let place = match places {
            [Some(first), Some(second)] if first != second => {
                let other = self.grids.remove(second);
                let place = first - usize::from(second < first);
                self.grids[place].merge(other);
                place
            }
            [Some(place), _] | [None, Some(place)] => place,
            [None, None] => {
                self.grids.push(Grid::default());
                self.grids.len() - 1
            }
        };
        let grid = &mut self.grids[place];
        grid.add(a, Line { to: b, wire });
        grid.sum_up(things);
        let mut flowing = Flowing::default();
        grid.update(things, limits, &mut flowing);
        flowing.since(&before)
    }

    /// Takes away the connection between two things. Their grid can fall apart.
    pub fn disconnect(
        &mut self,
        a: FormId,
        b: FormId,
        wire: Option<FormId>,
        things: &impl Things,
        limits: &GateLimits,
    ) -> Change {
        let Some(place) = self.place(a) else { return Change::default() };
        let before = self.powered_in(&[Some(place)]);
        let new = self.take_apart(place, a, Line { to: b, wire }, things);
        let mut flowing = Flowing::default();
        for place in [Some(place), new].into_iter().flatten() {
            self.grids[place].update(things, limits, &mut flowing);
        }
        self.grids.retain(|grid| !grid.is_empty());
        flowing.since(&before)
    }

    /// Takes a thing away with all of its connections.
    pub fn remove(&mut self, id: FormId, things: &impl Things, limits: &GateLimits) -> Change {
        let before = self.powered();
        let lines = self.grid(id).map(|grid| grid.lines(id).collect::<Vec<_>>()).unwrap_or_default();
        for line in lines {
            // Lines to what is not in the world stay, and so do those whose wire is not.
            let wire = line.wire.filter(|&wire| things.thing(wire).is_some());
            if let Some(place) = self.place(id).filter(|_| things.thing(line.to).is_some()) {
                self.take_apart(place, id, Line { wire, ..line }, things);
                self.grids.retain(|grid| !grid.is_empty());
            }
        }
        let mut flowing = Flowing::default();
        self.grids.iter_mut().for_each(|grid| grid.update(things, limits, &mut flowing));
        flowing.since(&before)
    }

    /// Lets the power flow anew after `changed` was switched, broken or repaired. What happens to that thing itself is
    /// not in the result.
    pub fn refresh(&mut self, changed: FormId, things: &impl Things, limits: &GateLimits) -> Change {
        let mut change = Change::default();
        for grid in &mut self.grids {
            let before = grid.powered().clone();
            let mut flowing = Flowing::default();
            grid.sum_up(things);
            grid.update(things, limits, &mut flowing);
            let Change { on, off, gates } = flowing.since(&before);
            change.on.extend(on);
            change.off.extend(off);
            change.gates.extend(gates);
        }
        change.on.retain(|&id| id != changed);
        change.off.retain(|&id| id != changed);
        change
    }

    /// What is left of the power, or is missing if it is negative. The original stops at the first grid that leaves
    /// nothing over, so what comes after that does not count.
    pub fn balance(&self) -> f32 {
        let mut balance = 0.0;
        for grid in &self.grids {
            balance += grid.capacity() - grid.load();
            if balance <= 0.0 {
                break;
            }
        }
        balance
    }

    /// Takes out a line, and gives the place of the new grid if the old one fell apart.
    fn take_apart(&mut self, place: usize, a: FormId, line: Line, things: &impl Things) -> Option<usize> {
        let grid = &mut self.grids[place];
        let side = grid.side_without(a, line.to, things);
        grid.remove(a, line);
        let Some(side) = side else {
            grid.sum_up(things);
            return None;
        };
        let new = grid.split(a, line.to, &side, things);
        self.grids.push(new);
        Some(self.grids.len() - 1)
    }

    fn powered(&self) -> BTreeSet<FormId> {
        self.grids.iter().flat_map(Grid::powered).copied().collect()
    }

    fn powered_in(&self, places: &[Option<usize>]) -> BTreeSet<FormId> {
        places.iter().flatten().flat_map(|&place| self.grids[place].powered()).copied().collect()
    }

    /// Connects something that only takes power to what gives it without wires. Gives nothing if it has power already,
    /// or if nothing is near enough. `settlement` is everything in the settlement, in the order in which it came.
    pub fn connect_receiver(
        &mut self,
        id: FormId,
        settlement: &[FormId],
        things: &impl Things,
        limits: &GateLimits,
    ) -> Option<Change> {
        let thing = things.thing(id).filter(Thing::is_receiver)?;
        if self.is_powered(id, things) {
            return None;
        }
        let reaches = |other: FormId| things.thing(other).is_some_and(|other| other.reaches(&thing));
        let in_grid = |grid: &Grid| grid.things().find(|other| reaches(*other) && grid.powered().contains(other));
        let without_grid = || settlement.iter().copied().find(|&other| reaches(other) && self.grid(other).is_none());
        let radiator = self.grids.iter().find_map(in_grid).or_else(without_grid)?;
        Some(self.connect_without_wire(radiator, id, things, limits))
    }

    fn connect_without_wire(
        &mut self,
        radiator: FormId,
        receiver: FormId,
        things: &impl Things,
        limits: &GateLimits,
    ) -> Change {
        let is_radiator = things.thing(radiator).is_some_and(|thing| thing.radius > 0.0);
        let is_receiver = things.thing(receiver).is_some_and(|thing| thing.is_receiver());
        if is_radiator && is_receiver && !self.is_powered(receiver, things) {
            self.connect(radiator, receiver, None, things, limits)
        } else {
            Change::default()
        }
    }

    /// Connects what gives power without wires to everything in `near` that has none. `near` is what the world of
    /// physics finds within its radius.
    pub fn connect_radiator(
        &mut self,
        id: FormId,
        near: &[FormId],
        things: &impl Things,
        limits: &GateLimits,
    ) -> Vec<Change> {
        near.iter().map(|&receiver| self.connect_without_wire(id, receiver, things, limits)).collect()
    }

    /// Connects something anew that was moved, as far as power without wires goes. `near` is what the world of
    /// physics finds within its radius, if it has one, and `settlement` is as for
    /// [`connect_receiver`](Self::connect_receiver).
    pub fn move_thing(
        &mut self,
        id: FormId,
        near: &[FormId],
        settlement: &[FormId],
        things: &impl Things,
        limits: &GateLimits,
    ) -> Vec<Change> {
        let Some(thing) = things.thing(id) else { return Vec::new() };
        let mut changes = Vec::new();
        if thing.radius > 0.0
            && let Some(grid) = self.grid(id)
        {
            let without_wire: Vec<_> = grid.lines(id).filter(|line| line.wire.is_none()).map(|line| line.to).collect();
            let is_too_far = |other: FormId| {
                let other_thing = things.thing(other).filter(Thing::is_receiver);
                !near.contains(&other) && other_thing.is_some_and(|other| !thing.reaches(&other))
            };
            let mut lost: Vec<_> = without_wire.iter().copied().filter(|&other| is_too_far(other)).collect();
            // The original takes them as they are in memory, which is any order.
            lost.sort_unstable();
            for other in lost {
                changes.push(self.disconnect(id, other, None, things, limits));
            }
            let new: Vec<_> = near.iter().copied().filter(|other| !without_wire.contains(other)).collect();
            changes.extend(self.connect_radiator(id, &new, things, limits));
        }
        if thing.is_receiver() {
            changes.push(self.move_receiver(id, &thing, settlement, things, limits));
        }
        changes
    }

    fn move_receiver(
        &mut self,
        id: FormId,
        thing: &Thing,
        settlement: &[FormId],
        things: &impl Things,
        limits: &GateLimits,
    ) -> Change {
        let Some(place) = self.place(id) else {
            return self.connect_receiver(id, settlement, things, limits).unwrap_or_default();
        };
        // Whatever it is connected to, by a wire or not, the first one counts.
        let source = self.grids[place].lines(id).map(|line| line.to).find(|&to| things.thing(to).is_some());
        let gives = |source: &Thing| !source.stops_power() && source.reaches(thing);
        if source.and_then(|source| things.thing(source)).as_ref().is_some_and(gives) {
            if self.grids[place].powered().contains(&id) {
                return Change::default();
            }
        } else {
            self.grids[place].turn_off(id);
        }
        if let Some(source) = source {
            // The power does not flow anew here. What the thing leaves behind can have none until something else changes.
            self.take_apart(place, id, Line { to: source, wire: None }, things);
            self.grids.retain(|grid| !grid.is_empty());
            if let Some(change) = self.connect_receiver(id, settlement, things, limits) {
                return change;
            }
        }
        Change { off: vec![id], ..Change::default() }
    }
}
