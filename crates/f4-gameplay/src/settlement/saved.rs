//! What a save says about a settlement: the lines of its power, and what is stored in the workbench.
//!
//! Everything else is found out anew: the resources when the cell is loaded, and the links of terminals with them.

use f4_forms::FormId;
use f4_save::{
    LongList,
    extra::{PowerGrid, Scrapped, Wire, Workshop},
};

use super::{
    building::Stored,
    power::{Grid, Line, Network, SavedLine, Things},
};

/// What a save says. `things` have to be in the world already.
pub fn restore(saved: &Workshop, things: &impl Things) -> (Network, Stored) {
    let grids = saved.grids.0.iter().map(|grid| {
        let lines = grid.wires.0.iter().map(|&Wire { ends: [from, to], wire }| {
            // Things that are connected without a wire have 0 there.
            let wire = Some(wire).filter(|wire| wire.0 != 0);
            SavedLine { from, line: Line { to, wire } }
        });
        Grid::restore(lines, [grid.capacity, grid.load], grid.powered.iter().copied(), things)
    });
    let stored = saved.scrapped.0.iter().map(|stored| (stored.base, stored.count));
    (Network::new(grids.collect()), Stored::new(stored.collect()))
}

/// What goes into the next save.
pub fn save(network: &Network, stored: &Stored) -> Workshop {
    let saved_wire = |SavedLine { from, line }: SavedLine| {
        const NO_WIRE: FormId = FormId(0);
        Wire { ends: [from, line.to], wire: line.wire.unwrap_or(NO_WIRE) }
    };
    let grids = network.grids().iter().map(|grid| PowerGrid {
        wires: LongList(grid.saved_lines().into_iter().map(saved_wire).collect()),
        capacity: grid.capacity(),
        load: grid.load(),
        powered: grid.powered().iter().copied().collect(),
    });
    let scrapped = stored.things().iter().map(|&(base, count)| Scrapped { base, count });
    Workshop { grids: LongList(grids.collect()), scrapped: LongList(scrapped.collect()) }
}
