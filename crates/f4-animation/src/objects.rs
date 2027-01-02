//! Animations of things: doors, machines, lamps, and everything else that is no person.
//!
//! A thing moves in one of two ways. Its mesh can have sequences, such as `Open` and `Close`, or a behavior graph can move
//! its bones. Either way the world has a list of the things that move, so that it can leave out all others. [`Watch`]
//! says when one with a graph leaves that list, and [`Ended`] when one with sequences does.
//!
//! [`Saved`] decides whether a save keeps what a thing does, and [`Resumed`] how it looks when it comes back.

use f4_core::name::Name;

/// The sequence in which something opens.
pub const OPEN: &str = "Open";
/// The sequence in which something closes.
pub const CLOSE: &str = "Close";
/// The sequences that nobody has to start. They say nothing about what has happened to a thing.
pub const IDLE: [&str; 2] = ["Idle", "SpecialIdle"];

/// Looks now and then whether the behavior graph of a thing still moves anything.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Watch {
    /// How long it takes until the next look, in seconds.
    pub until_look: f32,
    /// Whether the thing was at rest at the last look.
    pub is_at_rest: bool,
    /// Whether it has left the list of things that move.
    pub has_left: bool,
}

/// What a [`Watch`] has found out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Found {
    /// Nothing new.
    Nothing,
    /// The thing has come to rest. It stays in the list for this frame, so that it is seen in its last place.
    CameToRest,
    /// It leaves the list.
    Leaves,
}

impl Watch {
    /// How long it takes until the next look if something still moves, in seconds.
    const PAUSE: f32 = 2.0;
    /// The same after an event, in seconds.
    const PAUSE_AFTER_EVENT: f32 = 1.0;

    /// For a thing that is in the list.
    pub fn new(until_look: f32) -> Self {
        Self { until_look, is_at_rest: false, has_left: false }
    }

    /// Lets time go by. `is_at_rest` looks at the graph, which takes some time.
    pub fn update(&mut self, seconds: f32, is_at_rest: impl FnOnce() -> bool) -> Found {
        if self.has_left {
            return Found::Nothing;
        }
        if self.is_at_rest {
            self.is_at_rest = false;
            self.has_left = true;
            return Found::Leaves;
        }
        self.until_look -= seconds;
        if self.until_look >= 0.0 {
            return Found::Nothing;
        }
        self.is_at_rest = is_at_rest();
        self.until_look = if self.is_at_rest { 0.0 } else { Self::PAUSE };
        if self.is_at_rest { Found::CameToRest } else { Found::Nothing }
    }

    /// The graph has reacted to an event, or comes out of a save. Returns whether the thing has to go into the list again.
    pub fn wake(&mut self) -> bool {
        self.until_look = Self::PAUSE_AFTER_EVENT;
        self.is_at_rest = false;
        std::mem::take(&mut self.has_left)
    }
}

/// What has come to its end among the sequences of a mesh.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended<'a> {
    /// The sequences that stop now, in their order. The last one is what the thing has done last: it is kept for saves.
    pub finished: Vec<&'a str>,
    /// Whether nothing plays any more, and the thing leaves the list of things that move. What is attached to something
    /// else can stay, as the other one moves it.
    pub is_still: bool,
}

impl<'a> Ended<'a> {
    /// Looks at all sequences that play, each with whether it is over.
    pub fn of(playing: impl IntoIterator<Item = (&'a str, bool)>) -> Self {
        let mut ended = Self { finished: Vec::new(), is_still: true };
        for (name, is_over) in playing {
            if is_over {
                ended.finished.push(name);
            } else {
                ended.is_still = false;
            }
        }
        ended
    }
}

/// What decides whether a save keeps the animation of a thing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Saved {
    /// Whether it has a behavior graph.
    pub has_graph: bool,
    /// Whether it is furniture and somebody is at it.
    pub is_in_use: bool,
    /// Whether it is a door whose other side does not exist.
    pub leads_nowhere: bool,
    /// Whether it has done anything in the past.
    pub has_finished: bool,
    /// Whether one of its sequences plays, other than those that nobody has to start.
    pub is_playing: bool,
}

impl Saved {
    /// Whether a sequence counts for [`is_playing`](Self::is_playing).
    pub fn counts(sequence: &str) -> bool {
        !IDLE.iter().any(|idle| sequence.eq_ignore_ascii_case(idle))
    }

    /// Whether the animation is kept when the cell of the thing goes.
    pub fn when_unloading(self) -> bool {
        self.has_graph && !self.is_in_use || self.has_sequences()
    }

    /// Whether it is kept in a save. Furniture that is in use counts only while its cell is there.
    pub fn when_saving(self, is_cell_attached: bool) -> bool {
        self.has_graph && (!self.is_in_use || is_cell_attached) || self.has_sequences()
    }

    fn has_sequences(self) -> bool {
        !self.has_graph && !self.leads_nowhere && (self.has_finished || self.is_playing)
    }
}

/// How a thing with sequences looks when it comes out of a save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resumed<'a> {
    /// The sequence that gives the pose.
    pub sequence: &'a str,
    /// Whether it is at its end, and not at its start.
    pub is_at_end: bool,
    /// Whether the thing is open now, if it is one that opens and the save says it.
    pub is_open: Option<bool>,
}

impl<'a> Resumed<'a> {
    /// The pose after the sequence that had `finished` last. `opens` says whether the thing is of a kind that opens and
    /// closes.
    ///
    /// Something that has opened stands at the start of `Close`, so that it can close from there.
    pub fn after(finished: &'a str, opens: bool) -> Self {
        let is = |name: &str| opens && finished.eq_ignore_ascii_case(name);
        if is(OPEN) {
            Self { sequence: CLOSE, is_at_end: false, is_open: Some(true) }
        } else if is(CLOSE) {
            Self { sequence: OPEN, is_at_end: false, is_open: Some(false) }
        } else {
            Self { sequence: finished, is_at_end: true, is_open: None }
        }
    }
}

/// What an event of its behavior graph means for a thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reaction<'a> {
    /// A sound begins or ends, as the event and its text say.
    Sound,
    /// The graph goes, and all sounds that it began end.
    StopSounds,
    /// What is used together with the thing is used now.
    UseOthers,
    /// This node of its mesh comes loose, and falls.
    Loosen(&'a str),
    /// This bone is not seen any more.
    Hide(&'a str),
    /// It has opened. A lamp is off then.
    Opened,
    /// It has closed. A lamp is on then.
    Closed,
}

impl<'a> Reaction<'a> {
    /// What an event means. `text` comes with it, and `opens` says whether the thing is of a kind that opens and closes.
    pub fn to(event: &str, text: &'a str, opens: bool) -> Option<Self> {
        /// Sounds that need the text, as it names them.
        const SOUNDS: [&str; 4] = ["SoundPlay", "SoundPlayAt", "SoundStop", "SoundRelease"];
        const ALL_SOUNDS_END: &str = "SoundAnimationEnd";

        let is = |name: &str| event.eq_ignore_ascii_case(name);
        let has_text = !text.is_empty();
        if is(ALL_SOUNDS_END) || has_text && SOUNDS.into_iter().any(is) {
            Some(Self::Sound)
        } else if is("GraphDeleting") {
            Some(Self::StopSounds)
        } else if is("ObjectActivated") {
            Some(Self::UseOthers)
        } else if is("TurnDynamic") {
            has_text.then_some(Self::Loosen(text))
        } else if is("CullBone") {
            has_text.then_some(Self::Hide(text))
        } else if opens && (is(OPEN) || is("IsOff")) {
            Some(Self::Opened)
        } else if opens && (is(CLOSE) || is("IsOn")) {
            Some(Self::Closed)
        } else {
            None
        }
    }
}

/// The behavior graph of a project, whose trees of idles the thing uses too: [`IdleTrees`](crate::idles::IdleTrees) know it
/// by this name.
///
/// `project` is the path of the project that the mesh of a thing names, or of the mesh if nothing is there yet.
/// `root_behavior` gives the graph with which a project starts, by its name without folders and extension
/// ([`FileList::root_behavior`](crate::library::FileList::root_behavior)).
pub fn graph_of_project(project: &str, root_behavior: impl FnOnce(&str) -> Option<String>) -> Option<Name> {
    let (folder, file) = project.rsplit_once(['\\', '/']).unwrap_or(("", project));
    let behavior = root_behavior(file.rsplit_once('.').map_or(file, |(stem, _)| stem))?;
    let mut path: Vec<&str> = Vec::new();
    for part in folder.split(['\\', '/']).filter(|_| !folder.is_empty()).chain(behavior.split(['\\', '/'])) {
        match part {
            "." => {}
            ".." => _ = path.pop()?,
            _ => path.push(part),
        }
    }
    Some(Name::new(&path.join("\\")))
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::{Ended, Found, Reaction, Resumed, Saved, Watch, graph_of_project};

    #[test]
    fn things_at_rest_leave_one_frame_later() {
        let mut watch = Watch::new(0.5);
        assert_eq!(watch.update(0.5, || unreachable!("it is not time yet")), Found::Nothing);
        assert_eq!(watch.update(0.1, || false), Found::Nothing);
        assert_eq!(watch.until_look, 2.0);
        assert_eq!(watch.update(2.5, || true), Found::CameToRest);
        assert_eq!(watch.update(0.0, || true), Found::Leaves);
        assert_eq!(watch.update(9.0, || true), Found::Nothing);
        assert!(watch.wake() && !watch.wake());
        assert_eq!(watch.update(0.9, || true), Found::Nothing);
    }

    #[test]
    fn a_mesh_is_still_when_all_has_ended() {
        let ended = Ended::of([("Open", true), ("Spin", false)]);
        assert_eq!((ended.finished, ended.is_still), (vec!["Open"], false));
        assert!(Ended::of([("Open", true)]).is_still && Ended::of([]).is_still);
    }

    #[test]
    fn furniture_in_use_is_saved_while_it_is_there() {
        let chair = Saved { has_graph: true, is_in_use: true, ..Saved::default() };
        assert!(!chair.when_unloading() && !chair.when_saving(false) && chair.when_saving(true));
        let door = Saved { has_finished: true, ..Saved::default() };
        assert!(door.when_unloading() && door.when_saving(false));
        assert!(!Saved { leads_nowhere: true, ..door }.when_unloading());
        assert!(Saved::counts("Open") && !Saved::counts("idle"));
    }

    #[test]
    fn open_doors_can_be_closed_after_loading() {
        let open = Resumed { sequence: "Close", is_at_end: false, is_open: Some(true) };
        assert_eq!(Resumed::after("open", true), open);
        let other = Resumed { sequence: "Open", is_at_end: true, is_open: None };
        assert_eq!(Resumed::after("Open", false), other);
    }

    #[test]
    fn events_need_what_they_are_about() {
        assert_eq!(Reaction::to("cullbone", "Hand", false), Some(Reaction::Hide("Hand")));
        assert_eq!(Reaction::to("CullBone", "", false), None);
        assert_eq!(Reaction::to("SoundPlay", "", false), None);
        assert_eq!(Reaction::to("IsOn", "", true), Some(Reaction::Closed));
        assert_eq!(Reaction::to("Open", "", false), None);
    }

    #[test]
    fn graphs_are_found_from_their_project() {
        let graph =
            |root: &str| graph_of_project(r"Props/Door\Door.nif", |name| (name == "Door").then(|| root.to_owned()));
        assert_eq!(graph(r"Behaviors\Door.hkx"), Some(Name::new(r"Props\Door\Behaviors\Door.hkx")));
        assert_eq!(graph(r"..\.\Any.hkx"), Some(Name::new(r"Props\Any.hkx")));
        assert_eq!(graph(r"..\..\..\Any.hkx"), None);
        assert_eq!(graph_of_project("Door.hkx", |_| None), None);
    }
}
