//! Power in a settlement: what is connected to what, and what has power.
//!
//! Things that are connected form a [`Grid`]. What its generators give goes along the lines, from one thing to the
//! next, until it is used up. Switches and broken things stop it, and logic gates give power or not depending on
//! who gives power to them.

mod flow;
mod grid;
mod network;
mod table;

use f4_core::settings::settings;
use f4_forms::{FormId, placed::PowerLink};
use glam::Vec3;

pub use self::{
    flow::GateState,
    grid::{Grid, Line, SavedLine},
    network::{Change, Network},
};

settings! {
    /// How logic gates find out whether they give power.
    pub struct GateLimits {
        /// How often a gate waits for something that gives it power before it takes it for off.
        most_visits: u32 = Ini("uWorkshopLogicGateLoopFailsafe:Workshop", 100),
    }
}

/// What power has to know about the things in a settlement.
pub trait Things {
    /// The thing with this number, or nothing if it is not in the world.
    fn thing(&self, id: FormId) -> Option<Thing>;

    /// The wires of a thing, or the two ends of a wire, as the world keeps them.
    fn power_links(&self, id: FormId) -> &[PowerLink];
}

/// A thing of a settlement, as far as power goes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Thing {
    /// What it gives: the actor value `PowerGenerated` of its base.
    pub generated: f32,
    /// What it takes: `PowerRequired` of its base.
    pub required: f32,
    /// How far it gives power without wires, in game units: `PowerRadiation` of its base.
    pub radius: f32,
    /// Whether it uses power: it has the keyword `WorkshopCanBePowered`, or the actor value
    /// `WorkshopCanBePoweredAV`.
    pub uses_power: bool,
    /// Whether wires can be fixed to it: it has the keyword `WorkshopPowerConnection`, or the actor value of that
    /// name.
    pub takes_wires: bool,
    /// Whether it shares power with what it is snapped to: the actor value `WorkshopSnapTransmitsPower`.
    pub shares_when_snapped: bool,
    /// Whether it is a wire.
    pub is_wire: bool,
    /// Whether it is a switch.
    pub is_switch: bool,
    /// Whether it is open. An open switch stops power.
    pub is_open: bool,
    /// Whether it is broken.
    pub needs_repair: bool,
    /// What it does with the power of others, if it is a logic gate.
    pub gate: Option<Gate>,
    /// Whether it gives power at the moment, if it is a logic gate that could decide. Each [`Change`] says what it is
    /// from then on. The original keeps it in the actor value `LogicOutput`: 1, 0, or -1 if the gate could not decide.
    pub gate_output: Option<bool>,
    /// Where it is.
    pub position: Vec3,
    /// The radius of its model.
    pub size: f32,
}

impl Thing {
    /// Whether it only takes power and never passes it on.
    pub fn is_receiver(&self) -> bool {
        self.uses_power && !self.takes_wires && self.radius <= 0.0 && !self.shares_when_snapped
    }

    /// Whether power ends here: it is an open switch, broken, or a gate that is off. Receivers never pass it on anyway.
    pub fn stops_power(&self) -> bool {
        let is_open = self.is_switch && self.is_open;
        let is_off = self.gate.is_some() && self.gate_output != Some(true);
        !self.is_receiver() && (is_open || self.needs_repair || is_off)
    }

    /// Whether it gives power.
    pub fn is_generator(&self) -> bool {
        self.generated > 0.0
    }

    /// Whether it gives power without wires to something else. That begins at the edge of the other thing's model.
    pub fn reaches(&self, other: &Self) -> bool {
        let reach = other.size + self.radius;
        self.radius > 0.0 && reach * reach >= self.position.distance_squared(other.position)
    }
}

/// When a logic gate gives power: the actor value `LogicOperation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gate {
    /// If all of its inputs are on.
    And,
    /// If one is on, or more.
    Or,
    /// If exactly one is on.
    Xor,
    /// If not all are on.
    Nand,
    /// If none is on.
    Nor,
    /// If all are on, or none.
    Xnor,
    /// Never. The actor value has a number that means nothing.
    Unknown,
}

impl Gate {
    /// What an actor value means, or nothing if the thing is no gate.
    pub fn from_value(value: f32) -> Option<Self> {
        // The original cuts off the fraction. What is out of range is some other number, which means nothing either.
        Some(match value.trunc() {
            0.0 => return None,
            1.0 => Self::And,
            2.0 => Self::Or,
            3.0 => Self::Xor,
            4.0 => Self::Nand,
            5.0 => Self::Nor,
            6.0 => Self::Xnor,
            _ => Self::Unknown,
        })
    }

    /// Whether it is on with so many inputs, of which `on` are on.
    pub fn is_on(self, inputs: usize, on: usize) -> bool {
        match self {
            Self::And => on == inputs,
            Self::Or => on >= 1,
            Self::Xor => on == 1,
            Self::Nand => on != inputs,
            Self::Nor => on == 0,
            Self::Xnor => on == 0 || on == inputs,
            Self::Unknown => false,
        }
    }
}

/// On which side of a thing a wire is. Other numbers mean that it does not matter.
mod side {
    pub(super) const INPUT: u32 = 1;
    pub(super) const OUTPUT: u32 = 2;
}

/// What is at the other end of a wire from `id`, if it is a wire.
fn other_end(things: &impl Things, wire: FormId, id: FormId) -> Option<FormId> {
    things.thing(wire).filter(|wire| wire.is_wire)?;
    let links = things.power_links(wire).iter().filter_map(|link| link.object);
    let mut ends = links.map(|end| end.id).filter(|&end| things.thing(end).is_some());
    let first = ends.next()?;
    if first == id { ends.next() } else { Some(first) }
}

/// What is connected to one side of a thing.
fn connected(things: &impl Things, id: FormId, side: u32) -> impl Iterator<Item = FormId> {
    let links = things.power_links(id).iter().filter(move |link| link.kind == side);
    links.filter_map(move |link| other_end(things, link.object?.id, id))
}

/// Whether `other` is connected to the output of a gate.
fn is_at_output(things: &impl Things, gate: FormId, other: FormId) -> bool {
    let mut links = things.power_links(gate).iter();
    let link = links.find(|link| link.object.and_then(|wire| other_end(things, wire.id, gate)) == Some(other));
    link.is_some_and(|link| link.kind == side::OUTPUT)
}

#[cfg(test)]
mod tests {
    use super::Gate;

    #[test]
    fn gates_follow_their_names() {
        let results = |gate: Gate| [0, 1, 2].map(|on| gate.is_on(2, on));
        assert_eq!(results(Gate::And), [false, false, true]);
        assert_eq!(results(Gate::Or), [false, true, true]);
        assert_eq!(results(Gate::Xor), [false, true, false]);
        assert_eq!(results(Gate::Nand), [true, true, false]);
        assert_eq!(results(Gate::Nor), [true, false, false]);
        assert_eq!(results(Gate::Xnor), [true, false, true]);
        assert_eq!(results(Gate::Unknown), [false; 3]);
        assert_eq!(Gate::from_value(0.9), None);
        assert_eq!(Gate::from_value(6.9), Some(Gate::Xnor));
        assert_eq!(Gate::from_value(-1.0), Some(Gate::Unknown));
    }
}
