//! The game's own behavior graphs, run by tests: what M6.5 compares its port with.

mod controls;
mod coverage;
mod files;
mod people;

use f4_oracle::havok::{Behaviors, Bone, Character, Clip, Event, State};

/// The time that the tests let pass at once.
const STEP: f32 = 1.0 / 30.0;

/// Everything that one can ask a graph after a step.
#[derive(Debug, PartialEq)]
struct Answer {
    events: Vec<Event>,
    states: Vec<State>,
    clips: Vec<Clip>,
    pose: Vec<Bone>,
}

/// Lets time pass once, and asks for everything.
fn watch(character: &mut Character) -> Answer {
    let events = character.step(STEP);
    Answer { events, states: character.states(), clips: character.clips(), pose: character.pose() }
}

/// The state that a state machine is in, if it is active.
fn state_of<'a>(states: &'a [State], machine: &str) -> Option<&'a State> {
    states.iter().find(|state| state.machine == machine)
}

/// An animation that plays, by what the graph calls it. The game keeps one spelling of each name, whichever it met first.
fn playing<'a>(clips: &'a [Clip], name: &str) -> Option<&'a Clip> {
    clips.iter().find(|clip| clip.name.eq_ignore_ascii_case(name))
}

/// A graph that is added to a character: its file, and the folders of its animations.
type Added<'a> = (&'a str, &'a [&'a str]);

/// A character with added graphs, all of which the game must have.
fn load<'a>(behaviors: Behaviors<'a>, project: &str, graphs: &[Added]) -> Character<'a> {
    let character = behaviors.character(project);
    let mut character = character.unwrap_or_else(|| panic!("the game refuses {project}"));
    for (graph, folders) in graphs {
        assert!(character.add_graph(graph, folders).is_some(), "the game cannot add {graph} to {project}");
    }
    character
}
