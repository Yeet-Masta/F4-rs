//! Somebody whose graph runs.

use f4_animation::{
    graph::{Graph, Played, Project},
    library::Races,
    speeds::Change,
};
use f4_core::random::Random;
use f4_forms::FormId;

use super::{
    Channels, Moving,
    channels::{Frame, Moment},
    parts::{Bodies, Library, Look, Parts, View},
    start::Build,
};

/// An action that puts somebody into the state in which they begin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Beginning {
    /// `ActionInstantInitializeToBaseState`, by which they are there at once.
    AtOnce,
    /// `ActionInitializeToBaseState`, for graphs that have nothing for the first one.
    Usual,
}

/// The graphs of somebody, with all that belongs to them.
#[derive(Clone, Debug)]
pub struct Body {
    /// What others see, and for the player also what they see of themselves.
    graphs: Vec<Graph>,
    /// Which one runs. The other one stands still.
    view: View,
    parts: Parts,
    channels: Channels,
    /// What was told to the graph last, so that the legs keep up with the ground.
    last_changes: Vec<Change>,
}

/// What came of a frame.
#[derive(Clone, Debug)]
pub struct Moved {
    /// The pose, the movement of the whole body, and the events that came out of the graph.
    pub played: Played,
    /// What somebody began to do.
    pub moments: Vec<Moment>,
}

impl Body {
    /// Somebody with the graphs of these projects: that of their race, and for the player also the one for their own eyes.
    ///
    /// Each graph gets its own number for its dice. Nothing of it has parts yet: [`begin`](Self::begin) asks for them.
    #[must_use]
    pub fn new(projects: &[&Project], build: &Build, moving: &Moving, random: &mut Random) -> Self {
        let mut graphs: Vec<_> = projects.iter().map(|project| Graph::new(project, random.number())).collect();
        for (graph, view) in graphs.iter_mut().zip([View::Outside, View::Own]) {
            build.tell(graph, view, moving);
        }
        let channels = Channels::new(moving, &graphs, build.is_player);
        Self { graphs, view: View::Outside, parts: Parts::default(), channels, last_changes: Vec::new() }
    }

    /// Asks for what somebody needs to walk, to use their weapon, and to use furniture if they do.
    pub fn begin(
        &mut self,
        look: &Look,
        furniture: Option<&[FormId]>,
        races: &Races<FormId, FormId>,
        library: &mut dyn Library,
    ) {
        let (parts, mut bodies) = self.with_bodies(races, library);
        parts.begin(look, furniture, &mut bodies);
        parts.update(&mut bodies);
    }

    /// Puts somebody into the state in which they begin, once [everything](Parts::is_complete) has been read. `event_of`
    /// says which event their idles have for an action. Gives `false` if the graph has nothing for it.
    pub fn take_first_state(
        &mut self,
        random: &mut Random,
        mut event_of: impl FnMut(Beginning) -> Option<String>,
    ) -> bool {
        const WEAPON: &str = "iSyncWeaponDrawState";
        /// So much time has to pass for a pose.
        const MOMENT: f32 = 0.000_1;

        self.set_integer(WEAPON, 2);
        let start = random.unit();
        for graph in &mut self.graphs {
            graph.set_real("fRandomClipStartTimePercentage", start);
        }
        let has_begun = event_of(Beginning::AtOnce).is_some_and(|event| self.send(&event)) || {
            self.set_integer(WEAPON, 0);
            event_of(Beginning::Usual).is_some_and(|event| self.send(&event))
        };
        if let Some(graph) = self.running() {
            graph.step(MOMENT);
        }
        self.set_integer(WEAPON, 0);
        has_begun
    }

    /// Lets a frame pass: reads what has arrived, tells the graph what somebody does, and lets it play. `event_of` says
    /// which event their idles have for something that they begin to do.
    ///
    /// `frame.last_changes` is not looked at, as it is known here.
    pub fn play(
        &mut self,
        moving: &Moving,
        frame: &Frame,
        races: &Races<FormId, FormId>,
        library: &mut dyn Library,
        mut event_of: impl FnMut(Moment) -> Option<String>,
    ) -> Option<Moved> {
        let (parts, mut bodies) = self.with_bodies(races, library);
        parts.update(&mut bodies);
        let graph = self.graphs.get_mut(self.view as usize)?;
        let told = self.channels.tell(moving, graph, &Frame { last_changes: &self.last_changes, ..*frame });
        // What was told in the last frame already is not told again, or its events would come all the time.
        for change in told.changes.iter().filter(|change| !self.last_changes.contains(change)) {
            match change {
                Change::Event(event) => _ = graph.send(event),
                Change::State(variable, state) => _ = graph.set_integer(variable, *state),
                Change::Playback(variable, rate) => _ = graph.set_real(variable, *rate),
            }
        }
        for event in told.moments.iter().filter_map(|&moment| event_of(moment)) {
            graph.send(&event);
        }
        self.last_changes = told.changes;
        Some(Moved { played: graph.play(frame.seconds), moments: told.moments })
    }

    /// Sends an event to the graph that runs, and says whether it changed anything.
    pub fn send(&mut self, event: &str) -> bool {
        self.running().is_some_and(|graph| graph.send(event))
    }

    /// Changes through whose eyes one sees somebody. Gives `false` if there is no graph for it.
    pub fn look_from(&mut self, view: View) -> bool {
        let has_graph = (view as usize) < self.graphs.len();
        if has_graph {
            self.view = view;
        }
        has_graph
    }

    /// The graph that runs.
    #[must_use]
    pub fn graph(&self) -> Option<&Graph> {
        self.graphs.get(self.view as usize)
    }

    /// The parts that somebody has beside their own graphs.
    #[must_use]
    pub fn parts(&self) -> &Parts {
        &self.parts
    }

    /// The parts, and what they need to change.
    pub fn with_bodies<'a>(
        &'a mut self,
        races: &'a Races<FormId, FormId>,
        library: &'a mut dyn Library,
    ) -> (&'a mut Parts, Bodies<'a>) {
        (&mut self.parts, Bodies { graphs: &mut self.graphs, races, library })
    }

    fn running(&mut self) -> Option<&mut Graph> {
        self.graphs.get_mut(self.view as usize)
    }

    fn set_integer(&mut self, variable: &str, value: i32) {
        for graph in &mut self.graphs {
            graph.set_integer(variable, value);
        }
    }
}
