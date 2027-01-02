//! How power spreads through a grid.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use f4_forms::FormId;

use super::{Gate, GateLimits, Grid, Thing, Things, connected, is_at_output};
use crate::settlement::snapping::Side;

/// What a logic gate does at the moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GateState {
    /// Whether one of its inputs is on. Its light shows that.
    pub has_input: bool,
    /// Whether it gives power.
    pub is_on: bool,
}

/// What came out.
#[derive(Default)]
pub(super) struct Powered {
    /// What power came to. The outputs of gates can lead out of the grid.
    pub things: BTreeSet<FormId>,
    /// Gates that could decide. The others wait for something that never gets power.
    pub gates: BTreeMap<FormId, GateState>,
}

/// Lets the power of a grid flow.
pub(super) fn flow(grid: &Grid, things: &impl Things, limits: &GateLimits) -> Powered {
    let mut flow = Flow {
        grid,
        things,
        limits,
        load: 0.0,
        queue: Vec::new(),
        done: HashSet::new(),
        later: Vec::new(),
        inputs: Vec::new(),
        powered: BTreeSet::new(),
        gates: BTreeMap::new(),
    };
    flow.begin();
    // The sums of a grid leave out what stops power, so there can be generators and nothing that they give.
    if grid.capacity() > 0.0 {
        while flow.pass() {}
    }
    Powered { things: flow.powered, gates: flow.gates }
}

/// Something that is connected to the input of a gate.
struct Input {
    from: FormId,
    /// Whether it is on, once that is known.
    is_on: Option<bool>,
    /// How often the gate has waited for it.
    visits: u32,
}

/// What a gate knows about its inputs.
#[derive(Default)]
struct Tally {
    known: usize,
    on: usize,
    /// Those that are open switches, or broken, or have no power.
    stopped: usize,
    /// Those that are gates.
    gates: usize,
    /// Those that are gates and have no power themselves.
    gates_without_power: usize,
}

struct Flow<'a, T> {
    grid: &'a Grid,
    things: &'a T,
    limits: &'a GateLimits,
    /// What everything takes that power has come to.
    load: f32,
    /// What power comes to, in this order.
    queue: Vec<FormId>,
    done: HashSet<FormId>,
    /// What gates wait for, and what the next pass looks at.
    later: Vec<FormId>,
    /// The inputs of each gate that has any, in the order of the grid.
    inputs: Vec<(FormId, Vec<Input>)>,
    powered: BTreeSet<FormId>,
    gates: BTreeMap<FormId, GateState>,
}

impl<T: Things> Flow<'_, T> {
    /// Finds where power comes from, and what gates depend on.
    fn begin(&mut self) {
        for id in self.grid.things() {
            let Some(thing) = self.things.thing(id) else { continue };
            if thing.is_generator() {
                if self.is_stopped(id, &thing) {
                    self.done.insert(id);
                } else {
                    self.enqueue(id);
                }
            }
            if thing.gate.is_some() {
                let inputs = connected(self.things, id, Side::Input);
                let inputs: Vec<_> = inputs.map(|from| Input { from, is_on: None, visits: 0 }).collect();
                if !inputs.is_empty() {
                    self.inputs.push((id, inputs));
                }
            }
        }
    }

    /// Goes through everything that power comes to. Says whether there is more to do.
    fn pass(&mut self) -> bool {
        let mut place = 0;
        while let Some(&id) = self.queue.get(place) {
            place += 1;
            if self.done.contains(&id) {
                continue;
            }
            let Some(thing) = self.things.thing(id) else { continue };
            match thing.gate {
                Some(gate) if !self.inputs.is_empty() => self.visit_gate(id, gate, self.output(id, &thing).is_some()),
                _ => self.visit(id, &thing),
            }
        }
        if self.later.is_empty() {
            return self.give_up_waiting();
        }
        for id in std::mem::take(&mut self.later) {
            if !self.done.contains(&id) {
                self.enqueue(id);
            }
        }
        true
    }

    fn enqueue(&mut self, id: FormId) {
        if !self.queue.contains(&id) {
            self.queue.push(id);
        }
    }

    /// Whether power does not get through a thing.
    fn is_stopped(&self, id: FormId, thing: &Thing) -> bool {
        self.stops_power(id, thing) || self.grid.is_cut_off(id, thing, self.things)
    }

    /// Whether power ends at a thing. Gates are off until they have decided.
    fn stops_power(&self, id: FormId, thing: &Thing) -> bool {
        Thing { gate_output: self.output(id, thing), ..*thing }.stops_power()
    }

    /// Whether a gate is on, once it has decided. Wires can still lead to one that has just left the grid. That one
    /// stays as it was.
    fn output(&self, id: FormId, thing: &Thing) -> Option<bool> {
        let before = || thing.gate_output.filter(|_| !self.grid.contains(id));
        self.gates.get(&id).map(|gate| gate.is_on).or_else(before)
    }

    fn is_gate(&self, id: FormId) -> bool {
        self.things.thing(id).is_some_and(|thing| thing.gate.is_some())
    }

    /// Power comes to an ordinary thing, and goes on to what is connected to it.
    fn visit(&mut self, id: FormId, thing: &Thing) {
        if thing.uses_power {
            self.load += thing.required;
        }
        if self.load <= self.grid.capacity() && !self.grid.is_cut_off(id, thing, self.things) {
            self.powered.insert(id);
        }
        self.done.insert(id);
        if self.is_stopped(id, thing) || thing.is_receiver() {
            return;
        }
        for line in self.grid.lines(id) {
            if line.to != id && !self.done.contains(&line.to) && self.goes_to(id, thing, line.to) {
                self.enqueue(line.to);
            }
        }
    }

    /// Whether power may go from one thing to another. It only leaves gates at their output, and only enters at the
    /// input.
    fn goes_to(&self, id: FormId, thing: &Thing, to: FormId) -> bool {
        let Some(other) = self.things.thing(to) else { return false };
        if thing.gate.is_some() {
            is_at_output(self.things, id, to)
        } else {
            other.gate.is_none() || !is_at_output(self.things, to, id)
        }
    }

    /// Power comes to a gate, which decides if it has not yet and everything about its inputs is known.
    fn visit_gate(&mut self, id: FormId, gate: Gate, has_decided: bool) {
        let place = self.inputs.iter().position(|(other, _)| *other == id);
        let Some(place) = place.filter(|_| !has_decided) else {
            self.powered.insert(id);
            self.done.insert(id);
            return;
        };
        let mut inputs = std::mem::take(&mut self.inputs[place].1);
        let mut tally = Tally::default();
        for input in &mut inputs {
            self.ask(input, &mut tally);
        }
        if tally.known == inputs.len() {
            self.decide(id, gate, inputs.len(), &tally);
        }
        self.inputs[place].1 = inputs;
    }

    /// Finds out whether an input of a gate is on.
    fn ask(&mut self, input: &mut Input, tally: &mut Tally) {
        let from = input.from;
        let Some(source) = self.things.thing(from) else { return };
        let output = self.output(from, &source).filter(|_| source.gate.is_some());
        let has_power = self.powered.contains(&from);
        if let Some(is_on) = input.is_on {
            tally.known += 1;
            if let Some(output) = output {
                tally.gates += 1;
                tally.on += usize::from(output);
                tally.gates_without_power += usize::from(!has_power);
            } else if is_on || has_power && !self.is_stopped(from, &source) {
                tally.on += 1;
            }
        } else if self.done.contains(&from) {
            let is_on = if source.gate.is_some() {
                tally.gates += 1;
                if output.is_some() {
                    tally.known += 1;
                    tally.gates_without_power += usize::from(!has_power);
                }
                output == Some(true)
            } else {
                tally.known += 1;
                let is_stopped = self.is_stopped(from, &source);
                let is_on = (has_power || source.is_generator()) && !is_stopped;
                tally.stopped += usize::from(!is_on && (is_stopped || source.is_switch));
                is_on
            };
            tally.on += usize::from(is_on);
            input.is_on = Some(is_on);
        } else {
            let can_decide = source.gate.is_none() || self.inputs.iter().any(|(id, _)| *id == from);
            if can_decide && input.visits < self.limits.most_visits {
                input.visits += 1;
                let has_power = (source.is_generator() || has_power) && !self.stops_power(from, &source);
                if has_power || source.gate.is_some() {
                    self.later.push(from);
                }
            } else {
                input.is_on = Some(false);
                self.done.insert(from);
                tally.known += 1;
            }
        }
    }

    /// A gate knows all of its inputs.
    fn decide(&mut self, id: FormId, gate: Gate, inputs: usize, tally: &Tally) {
        let &Tally { mut on, stopped, gates, gates_without_power, .. } = tally;
        if on > 0 || gates_without_power != gates {
            self.powered.insert(id);
        }
        if on >= gates_without_power {
            on -= gates_without_power;
        }
        // A gate has no power of its own, so what it gives has to come from one of its inputs.
        let has_source = gates_without_power != inputs && (on > 0 || gates_without_power != gates);
        let is_on = has_source && gate.is_on(inputs, on);
        self.gates.insert(id, GateState { has_input: on > 0, is_on });
        if stopped < inputs && gates_without_power != inputs {
            let outputs: Vec<_> = connected(self.things, id, Side::Output).collect();
            for output in outputs {
                if is_on || self.is_gate(output) {
                    self.enqueue(output);
                    self.done.remove(&output);
                }
            }
        }
        self.done.insert(id);
    }

    /// Nothing moves any more. Gates that power never came to take other gates for off, and ask the rest once more.
    fn give_up_waiting(&mut self) -> bool {
        let mut again = Vec::new();
        let mut inputs = std::mem::take(&mut self.inputs);
        for (gate, inputs) in &mut inputs {
            let has_decided = |gate| self.things.thing(gate).is_some_and(|thing| self.output(gate, &thing).is_some());
            if self.done.contains(gate) || has_decided(*gate) {
                continue;
            }
            let mut was_waiting = false;
            for input in inputs.iter_mut().filter(|input| input.is_on.is_none()) {
                was_waiting = true;
                if self.is_gate(input.from) {
                    input.is_on = Some(false);
                }
            }
            if was_waiting && inputs.iter().any(|input| input.is_on != Some(false)) {
                again.push(*gate);
            }
        }
        self.inputs = inputs;
        let is_more = !again.is_empty();
        again.into_iter().for_each(|gate| self.enqueue(gate));
        is_more
    }
}
