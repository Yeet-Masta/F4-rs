//! What a behavior graph does after an event, without running it.
//!
//! The editor wrote down for each graph which clips can play after each of its events: a file for each graph in
//! `AnimTextData\AnimEventInfo`. So somebody can know where a chair or an attack leads before the graph plays it.
//!
//! Some graphs are only there to wrap another one, such as that for walking with an injured arm. They have no idles of
//! their own: [`Events::idles_of`] says whose they use.

use std::{borrow::Cow, collections::HashMap};

use f4_core::name::Name;
use f4_formats::{Result, reader::Reader};

use super::{
    lines::{next, whole},
    version,
};
use crate::idles::interactions::GraphEvent;

/// The first version whose files name the graph that is wrapped.
const NAMES_WRAPPED: u32 = 2;

/// What the files say about one graph.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Behavior {
    /// The graph that it wraps, if the file names one.
    wrapped: Option<Name>,
    events: Vec<GraphEvent>,
}

/// The events of all behavior graphs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Events {
    /// By the file of the graph.
    behaviors: HashMap<Name, Behavior>,
}

impl Events {
    /// Adds what a file says about its graph, or replaces what was known. `DirList.txt` in the same folder is none of these
    /// files.
    ///
    /// # Errors
    ///
    /// If there is less or more in the file than it says. Nothing has changed then.
    pub fn add(&mut self, data: &[u8]) -> Result<()> {
        let mut reader = Reader::new(data);
        let version = version(&mut reader)?;
        let behavior = Name::new(&next(&mut reader)?);
        let wrapped = if version >= NAMES_WRAPPED { Some(Name::new(&next(&mut reader)?)) } else { None };
        let mut events = Vec::new();
        for _ in 0..whole(&next(&mut reader)?) {
            let name = Name::new(&expected(&mut reader)?);
            let is_motion_driven = whole(&next(&mut reader)?) > 0;
            let clips = (0..whole(&next(&mut reader)?)).map(|_| Ok(Name::new(&expected(&mut reader)?)));
            events.push(GraphEvent { name, clips: clips.collect::<Result<_>>()?, is_motion_driven });
        }
        finish(reader)?;
        let wrapped = wrapped.filter(|wrapped| !wrapped.is_empty());
        self.behaviors.insert(behavior, Behavior { wrapped, events });
        Ok(())
    }

    /// The events of a graph, in the order of its file. Some are there more than once.
    pub fn of(&self, behavior: Name) -> &[GraphEvent] {
        self.behaviors.get(&behavior).map_or(&[], |behavior| &behavior.events)
    }

    /// The clip that a graph plays first after an event. If the event is there more than once, only the first one counts,
    /// also if it has no clip.
    pub fn first_clip(&self, behavior: Name, event: Name) -> Option<Name> {
        self.of(behavior).iter().find(|known| known.name == event)?.clips.first().copied()
    }

    /// The graph whose trees of idles a graph uses: itself, or the one that it wraps.
    ///
    /// Only graphs with `Wrapping` in their names wrap others.
    pub fn idles_of(&self, behavior: Name) -> Name {
        let wrapped = |&outer: &Name| self.behaviors.get(&outer)?.wrapped.filter(|_| is_wrapping(&outer));
        // The original never ends if graphs wrap each other in a circle.
        std::iter::successors(Some(behavior), wrapped).take(self.behaviors.len() + 1).last().unwrap_or(behavior)
    }
}

fn is_wrapping(behavior: &str) -> bool {
    const WRAPPING: &[u8] = b"Wrapping";
    behavior.as_bytes().windows(WRAPPING.len()).any(|part| part.eq_ignore_ascii_case(WRAPPING))
}

/// The next line, which has to be there. Files can say that they have more than they do.
pub(super) fn expected<'a>(reader: &mut Reader<'a>) -> Result<Cow<'a, str>> {
    if reader.left() == 0 { Err(reader.invalid("there should be more lines")) } else { next(reader) }
}

/// Checks that only empty lines are left.
pub(super) fn finish(mut reader: Reader) -> Result<()> {
    while reader.left() > 0 {
        if !next(&mut reader)?.is_empty() {
            return Err(reader.invalid("there are more lines than the file says"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::Events;
    use crate::idles::interactions::GraphEvent;

    fn events(files: &[&str]) -> Events {
        let mut events = Events::default();
        files.iter().for_each(|file| events.add(file.as_bytes()).unwrap());
        events
    }

    #[test]
    fn events_have_clips() {
        let events = events(&[
            "V2\r\nA.hkx\r\n\r\n3\r\nsitDown\r\n1\r\n2\r\nSit\r\nSit2\r\nstop\r\n0\r\n0\r\nSTOP\r\n0\r\n1\r\nEnd\r\n",
        ]);
        let event = |name: &str, clips: &[&str], is_motion_driven| GraphEvent {
            name: Name::new(name),
            clips: clips.iter().map(|clip| Name::new(clip)).collect(),
            is_motion_driven,
        };
        let all = [event("sitDown", &["Sit", "Sit2"], true), event("stop", &[], false), event("stop", &["End"], false)];
        assert_eq!(events.of(Name::new("a.HKX")), all);
        let first = |event: &str| events.first_clip(Name::new("A.hkx"), Name::new(event));
        assert_eq!(first("SitDown"), Some(Name::new("Sit")));
        assert_eq!(first("stop"), None, "only the first one counts");
        assert_eq!(first("jump"), None);
        assert!(events.of(Name::new("B.hkx")).is_empty());
    }

    #[test]
    fn old_files_wrap_nothing() {
        let events = events(&["V1\nWrapping.hkx\n1\nstop\n0\n1\nEnd\n"]);
        let graph = Name::new("Wrapping.hkx");
        assert_eq!(events.first_clip(graph, Name::new("stop")), Some(Name::new("End")));
        assert_eq!(events.idles_of(graph), graph);
    }

    #[test]
    fn wrapping_graphs_use_idles_of_others() {
        let events = events(&[
            "V2\nOuterWrapping.hkx\ninnerWRAPPING.hkx\n0\n",
            "V2\nInnerWrapping.hkx\nCore.hkx\n0\n",
            "V2\nCore.hkx\nOther.hkx\n0\n",
            "V2\nWrapping1.hkx\nWrapping2.hkx\n0\n",
            "V2\nWrapping2.hkx\nWrapping1.hkx\n0\n",
        ]);
        let idles_of = |graph: &str| events.idles_of(Name::new(graph));
        assert_eq!(idles_of("OuterWrapping.hkx"), Name::new("Core.hkx"));
        assert_eq!(idles_of("Core.hkx"), Name::new("Core.hkx"), "its name does not say that it wraps another one");
        assert_eq!(idles_of("Unknown.hkx"), Name::new("Unknown.hkx"));
        idles_of("Wrapping1.hkx"); // This ends.
    }

    #[test]
    fn the_last_file_of_a_graph_counts() {
        let events = events(&["V2\nA.hkx\n\n1\nstop\n0\n1\nEnd\n", "V2\na.hkx\n\n0\n"]);
        assert!(events.of(Name::new("A.hkx")).is_empty());
    }

    #[test]
    fn counts_have_to_fit() {
        for file in
            ["V2\nA.hkx\n\n4000000000\nstop\n0\n0\n", "V2\nA.hkx\n\n1\nstop\n0\n2\nEnd\n", "V2\nA.hkx\n\n0\nstop\n"]
        {
            assert!(Events::default().add(file.as_bytes()).is_err(), "{file}");
        }
    }
}
