//! Lets the legs of a body keep up with it.

use std::collections::HashMap;

use f4_animation::{
    graph::Graph,
    library::AnimationSet,
    speeds::{Change, Contour, SpeedLimits, Speeds},
};
use f4_formats::Result;
use f4_navigation::walk::speed::SLOWEST;

/// What tells a graph how fast somebody goes, so that their feet do not slide.
#[derive(Debug)]
pub struct Legs {
    /// For each state machine that walks, what to tell the graph for which speed.
    machines: HashMap<String, Contour>,
    limits: SpeedLimits,
    /// What the graph heard last besides the speed.
    told: Vec<Change>,
    walks: bool,
}

impl Legs {
    /// The legs of somebody who stands. Without a file for these animations, feet can slide.
    ///
    /// # Errors
    ///
    /// If that file is damaged or cannot be read.
    pub fn new<K>(movement: &AnimationSet<K>, find: &mut impl FnMut(&str) -> Result<Option<Vec<u8>>>) -> Result<Self> {
        let limits = SpeedLimits::default();
        let mut machines = HashMap::new();
        if let Some(data) = find(&format!(r"AnimTextData\AnimationSpeedInfo\{}.txt", movement.id()))? {
            let speeds = Speeds::read(&data, &limits)?;
            // Each is called after the graph that has it.
            machines.extend(speeds.machines().filter_map(|name| {
                let (_, machine) = name.rsplit_once('/')?;
                Some((machine.to_owned(), speeds.contour(name)?.clone()))
            }));
        }
        Ok(Self { machines, limits, told: Vec::new(), walks: false })
    }

    /// Lets somebody go ahead at a speed.
    pub fn go(&mut self, graph: &mut Graph, speed: f32) {
        /// The people of the game only have animations for walking ahead while they hold nothing. They turn for the rest.
        const AHEAD: f32 = 0.0;
        let walks = speed >= SLOWEST;
        if walks {
            let machine = graph.states().iter().find_map(|state| self.machines.get(&state.machine));
            let answer = machine.map(|contour| contour.answer(&self.limits, speed, AHEAD, &self.told));
            if let Some(answer) = answer
                && let Some(reached) = answer.speed
            {
                for name in ["Speed", "SpeedSmoothed"] {
                    graph.set_real(name, reached.speed());
                }
                for change in &answer.changes {
                    match *change {
                        Change::State(name, state) => _ = graph.set_integer(&name, state),
                        Change::Playback(name, rate) => _ = graph.set_real(&name, rate),
                        // It is for somebody who walks at another speed already.
                        Change::Event(name) if !self.told.contains(change) => _ = graph.send(&name),
                        Change::Event(_) => {}
                    }
                }
                self.told = answer.changes;
            }
        }
        if walks != self.walks {
            graph.send(if walks { "moveStart" } else { "moveStop" });
            self.walks = walks;
        }
    }
}
