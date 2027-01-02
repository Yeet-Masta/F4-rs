//! Which terminal opens which door of a settlement: those that are wired to each other.

use std::collections::HashSet;

use f4_forms::FormId;

use super::power::{Grid, Network, Things};

/// How the names of keywords begin that link a door to its terminal. It is the setting `sTerminalLinkKeywordPrefix`.
const LINK_LABEL: &str = "LinkTerminal";

/// Whether a keyword with this name is for links to terminals. The first such keyword of a door counts.
pub fn is_link_label(name: &str) -> bool {
    name.get(..LINK_LABEL.len()).is_some_and(|start| start.eq_ignore_ascii_case(LINK_LABEL))
}

/// A door, or anything else that a terminal can control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Controlled {
    /// The thing.
    pub id: FormId,
    /// Whether it belongs to the settlement, and its base names a terminal.
    pub is_controllable: bool,
    /// Whether it has a keyword for the link, as [`is_link_label`] says. Nothing can be linked without one.
    pub has_label: bool,
    /// The terminal that it is linked to.
    pub terminal: Option<FormId>,
}

/// Links doors anew after the lines of a settlement have changed.
///
/// `terminals` are those of the settlement in the order in which they came. If a door is wired to several, the last one
/// gets it. `controlled` has everything that can be linked, and everything that is.
pub fn establish(controlled: &mut [Controlled], terminals: &[FormId], network: &Network, things: &impl Things) {
    let connected = |id: FormId| network.grids().iter().position(|grid| grid.contains(id));
    let mut has_terminal = false;
    for &terminal in terminals {
        let Some(place) = connected(terminal) else { continue };
        has_terminal = true;
        let near = wired_to(terminal, &network.grids()[place], things);
        for thing in controlled.iter_mut().filter(|thing| thing.has_label) {
            let is_in_grid = thing.is_controllable && connected(thing.id) == Some(place);
            if is_in_grid && near.contains(&thing.id) {
                thing.terminal = Some(terminal);
            } else if !is_in_grid && thing.terminal == Some(terminal) {
                // One that only shares power without wires now keeps its link, as in the original.
                thing.terminal = None;
            }
        }
    }
    if !has_terminal {
        for thing in controlled.iter_mut().filter(|thing| thing.is_controllable && connected(thing.id).is_some()) {
            thing.terminal = None;
        }
    }
}

/// Everything that is connected to a thing by wires, or by parts that share power when they are snapped to each other.
fn wired_to(start: FormId, grid: &Grid, things: &impl Things) -> HashSet<FormId> {
    let shares = |id| things.thing(id).is_some_and(|thing| thing.shares_when_snapped);
    let (mut found, mut open) = (HashSet::from([start]), vec![start]);
    while let Some(id) = open.pop() {
        for line in grid.lines(id) {
            let leads = line.wire.is_some() || shares(id) && shares(line.to);
            if leads && found.insert(line.to) {
                open.push(line.to);
            }
        }
    }
    found
}
