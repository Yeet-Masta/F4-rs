//! What is wrong with shapes, bodies and cloth: messages with numbers, and which of them somebody wants to see.

use std::{collections::HashSet, fmt, panic::Location};

use f4_core::settings;

/// How bad something is that a [`Message`] tells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Importance {
    /// It is good to know.
    #[default]
    Report,
    /// Something may not work.
    Warning,
    /// Something is not as it must be.
    Assert,
    /// Something does not work.
    Error,
}

/// Where in the code a message comes from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Source {
    /// The file, with or without folders.
    pub file: String,
    /// The line in it.
    pub line: u32,
}

/// Something that whoever makes meshes or looks for an error should know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// How bad it is.
    pub importance: Importance,
    /// The number of this kind of message.
    pub id: Option<u32>,
    /// What it says.
    pub text: String,
    /// Where it comes from.
    pub source: Source,
}

settings! {
    /// Which messages of the engine are left out.
    pub struct MessageSettings {
        /// Whether nobody hears what is not as it must be.
        hides_asserts: bool = Ini("bDisableHavokAsserts:HAVOK", false),
    }
}

/// Which messages to leave out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MessageFilter {
    /// What is less important than this.
    pub least: Importance,
    /// Whether asserts that have a number are left out.
    pub hides_asserts: bool,
    /// The numbers of those that are left out.
    pub hidden: HashSet<u32>,
    /// Those without a number that are left out, by where they come from.
    hidden_sources: HashSet<Source>,
    /// The numbers that messages without one get now. The last one counts.
    topics: Vec<u32>,
}

impl fmt::Display for Importance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Report => "Report",
            Self::Warning => "Warning",
            Self::Assert => "Assert",
            Self::Error => "Error",
        })
    }
}

impl Source {
    /// The name of the file in small letters, and the line: two sources are the same wherever the files are.
    fn short(&self) -> Self {
        let name = self.file.rsplit(['\\', '/']).next().unwrap_or_default();
        Self { file: name.to_ascii_lowercase(), line: self.line }
    }
}

impl Message {
    /// A message from the place in the code that calls this.
    #[track_caller]
    pub fn new(importance: Importance, id: Option<u32>, text: impl Into<String>) -> Self {
        let place = Location::caller();
        Self { importance, id, text: text.into(), source: Source { file: place.file().into(), line: place.line() } }
    }
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { importance, id, text, source: Source { file, line } } = self;
        write!(f, "{file}({line}): ")?;
        if let Some(id) = id {
            write!(f, "[0x{id:08X}] ")?;
        }
        write!(f, "{importance}: {text}")
    }
}

impl MessageFilter {
    /// The one that the game begins with. It leaves out what its own files would say all the time.
    pub fn of_game(settings: &MessageSettings) -> Self {
        const HIDDEN: [u32; 16] = [
            0xa781_b89f,
            0x490a_d614,
            0xad90_6071,
            0x2ff8_c16f,
            0x71c7_2fe7,
            0x34bd_3b6e,
            0xd891_b23b,
            0x6173_b782,
            0x7c81_b452,
            0x3aa3_eb74,
            0xf0dc_cfce,
            0xa83f_81d5,
            0x5f87_c60d,
            0x5f87_c60e,
            0x5f87_c60f,
            0x78d0_5102,
        ];
        const SOURCES: [(&str, &[u32]); 2] = [
            ("hkVisualDebugger.cpp", &[38, 86, 93, 106, 110, 115, 126, 133, 191, 246, 277]),
            ("hkaSkeletonMapperUtils.cpp", &[561]),
        ];
        let mut filter = Self { hides_asserts: settings.hides_asserts, hidden: HIDDEN.into(), ..Self::default() };
        for (file, line) in SOURCES.into_iter().flat_map(|(file, lines)| lines.iter().map(move |line| (file, *line))) {
            filter.hide(&Source { file: file.into(), line });
        }
        filter
    }

    /// Leaves out messages without a number that come from a line of a file. Only the name of the file counts.
    pub fn hide(&mut self, source: &Source) {
        self.hidden_sources.insert(source.short());
    }

    /// Shows messages from a line of a file again.
    pub fn show(&mut self, source: &Source) {
        self.hidden_sources.remove(&source.short());
    }

    /// Shows messages of any importance and with any number again. What is hidden by where it comes from stays so.
    pub fn show_all(&mut self) {
        self.least = Importance::default();
        self.hidden.clear();
    }

    /// From now on, messages without a number have this one.
    pub fn begin_topic(&mut self, id: u32) {
        self.topics.push(id);
    }

    /// Goes back to the number before the last one.
    pub fn end_topic(&mut self) {
        self.topics.pop();
    }

    /// The message with the number of the topic if it has none, or nothing if it is left out.
    pub fn pass(&self, mut message: Message) -> Option<Message> {
        message.id = message.id.or(self.topics.last().copied());
        let is_hidden = match message.id {
            Some(id) => self.hidden.contains(&id) || (self.hides_asserts && message.importance == Importance::Assert),
            None => self.hidden_sources.contains(&message.source.short()),
        };
        (message.importance >= self.least && !is_hidden).then_some(message)
    }
}

/// A list of points that a piece of cloth computes with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BufferKind {
    /// The points that move.
    Particles,
    /// The same, for those that are computed with from the start.
    OwnParticles,
    /// What is drawn.
    Display,
    /// Points that never change.
    Static,
    /// Room for something in between.
    Scratch,
    /// A copy of another one.
    Shadow,
    /// A copy of points that never change.
    StaticShadow,
}

/// What is wrong with a list of points of a piece of cloth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BufferProblem {
    /// It could not be made.
    Missing,
    /// The one that was made is not like the file says.
    Different,
}

impl BufferProblem {
    /// What to say about it. `name` is that of the list in the file.
    #[track_caller]
    pub fn message(self, kind: BufferKind, name: &str) -> Message {
        let (number, kind) = match kind {
            BufferKind::Particles => (0xfa, "Particle"),
            BufferKind::OwnParticles => (0xfb, "Particle"),
            BufferKind::Display => (0xfc, "Display"),
            BufferKind::Static => (0xfd, "Static"),
            BufferKind::Scratch => (0xfe, "Scratch"),
            BufferKind::Shadow => (0xff, "Shadow"),
            BufferKind::StaticShadow => (0x00, "Static shadow"),
        };
        let (group, text) = match self {
            Self::Missing => (0xabba_1600, format!("{kind} buffer \"{name}\" failed to instantiate")),
            Self::Different => {
                (0xabba_4600, format!("{kind} buffer definition \"{name}\" does not match generated buffer"))
            }
        };
        Message::new(Importance::Warning, Some(group | number), text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_say_where_they_come_from() {
        let message = BufferProblem::Missing.message(BufferKind::Shadow, "Skirt");
        assert!(message.source.file.ends_with("messages.rs"));
        let Source { file, line } = &message.source;
        let text = format!("{file}({line}): [0xABBA16FF] Warning: Shadow buffer \"Skirt\" failed to instantiate");
        assert_eq!(message.to_string(), text);
    }

    #[test]
    fn hidden_messages_do_not_pass() {
        let mut filter = MessageFilter::of_game(&MessageSettings { hides_asserts: true });
        let message = |importance, id| Message::new(importance, id, "");
        assert_eq!(filter.pass(message(Importance::Error, Some(0xa83f_81d5))), None);
        assert_eq!(filter.pass(message(Importance::Assert, Some(1))), None);
        assert!(filter.pass(message(Importance::Assert, None)).is_some());
        filter.begin_topic(0x490a_d614);
        assert_eq!(filter.pass(message(Importance::Error, None)), None);
        filter.end_topic();
        filter.least = Importance::Warning;
        assert_eq!(filter.pass(message(Importance::Report, None)), None);

        let source = |file: &str| Source { file: file.into(), line: 561 };
        let from = |file| Message { source: source(file), ..message(Importance::Error, None) };
        assert_eq!(filter.pass(from("C:\\Havok\\HKASkeletonMapperUtils.cpp")), None);
        filter.show(&source("hkaSkeletonMapperUtils.cpp"));
        assert!(filter.pass(from("hkaSkeletonMapperUtils.cpp")).is_some());
    }
}
