//! Files with graphs, changed so that a single modifier is all that is in them.

use std::ops::Range;

use f4_formats::hkx::{Object, Packfile, Value};

/// A file of Havok that can be changed.
///
/// Places are counted from the start of the section with the objects, as [`Packfile`] does.
pub struct Edited {
    bytes: Vec<u8>,
    /// Where the header of the section with the objects is.
    header: usize,
}

/// Where the header of a section has the start of its contents, of both lists of links, and the end of everything.
const START: usize = 20;
const NEAR_LINKS: usize = 24;
const FAR_LINKS: usize = 28;
const OBJECTS: usize = 32;
const END: usize = 44;

fn number(bytes: &[u8], place: usize) -> usize {
    u32::from_le_bytes(bytes[place..place + 4].try_into().unwrap()) as usize
}

impl Edited {
    pub fn new(bytes: Vec<u8>) -> Self {
        const HEADER: usize = 64;
        const SECTION_HEADER: usize = 64;
        const ROOT_SECTION: usize = 24;
        let extra = usize::from(u16::from_le_bytes(bytes[62..HEADER].try_into().unwrap()));
        let header = HEADER + extra + SECTION_HEADER * number(&bytes, ROOT_SECTION);
        let edited = Self { bytes, header };
        assert_eq!(edited.part(END), edited.bytes.len(), "the objects are in the last section");
        edited
    }

    /// Where a part of the section begins in the file, by where the header says so.
    fn part(&self, part: usize) -> usize {
        number(&self.bytes, self.header + START) + number(&self.bytes, self.header + part)
    }

    fn set(&mut self, at: usize, value: usize) {
        self.bytes[at..at + 4].copy_from_slice(&u32::try_from(value).unwrap().to_le_bytes());
    }

    /// Where the list has the target of the link at a place. Each entry has `size` bytes, and the target is the last.
    fn target(&self, links: Range<usize>, size: usize, place: usize) -> usize {
        let mut entries = links.step_by(size);
        let entry = entries.find(|&entry| number(&self.bytes, entry) == place).expect("there is a link at this place");
        entry + size - 4
    }

    /// Lets a link lead to another object.
    pub fn link(&mut self, place: usize, object: usize) {
        let target = self.target(self.part(FAR_LINKS)..self.part(OBJECTS), 12, place);
        self.set(target, object);
    }

    /// Changes a text, which there has to be one of already.
    pub fn set_text(&mut self, place: usize, text: &str) {
        const ALIGNMENT: usize = 16;
        let end = self.part(NEAR_LINKS);
        let mut added = text.as_bytes().to_vec();
        added.resize((text.len() + 1).next_multiple_of(ALIGNMENT), 0);
        let count = added.len();
        self.bytes.splice(end..end, added);
        for part in (NEAR_LINKS..=END).step_by(4) {
            self.set(self.header + part, number(&self.bytes, self.header + part) + count);
        }
        let target = self.target(self.part(NEAR_LINKS)..self.part(FAR_LINKS), 8, place);
        self.set(target, end - number(&self.bytes, self.header + START));
    }

    /// Changes the bytes of a member.
    pub fn put(&mut self, place: usize, value: &[u8]) {
        let at = number(&self.bytes, self.header + START) + place;
        self.bytes[at..at + value.len()].copy_from_slice(value);
    }

    pub fn finish(self) -> Vec<u8> {
        self.bytes
    }
}

/// Where a member of an object is.
pub fn place(object: Object, member: &str) -> usize {
    let mut members = object.class().expect("the class is known").ancestry().flat_map(|class| class.members);
    object.place() + members.find(|found| found.name == member).unwrap_or_else(|| panic!("no {member}")).offset
}

pub fn first<'a>(file: &'a Packfile, class: &str) -> Option<Object<'a>> {
    file.objects().find(|object| object.class_name() == class)
}

/// The object that a member leads to.
pub fn linked<'a>(object: Object<'a>, member: &str) -> Option<Object<'a>> {
    if let Value::Link(linked) = object.get(member)? { linked } else { None }
}

pub fn objects<'a>(object: Object<'a>, member: &str) -> Vec<Object<'a>> {
    object.get(member).unwrap().as_list().unwrap().iter().map(|item| item.as_object().unwrap()).collect()
}

pub fn text(object: Object, member: &str) -> String {
    if let Some(Value::Text(Some(text))) = object.get(member) { text.to_string() } else { String::new() }
}

/// What an object and its parts lead to, without the rest of the graph.
pub fn walk<'a>(object: Object<'a>, see: &mut impl FnMut(Object<'a>)) {
    see(object);
    for (_, value) in object.members() {
        match value {
            Value::Link(Some(next)) | Value::Struct(next) => walk(next, see),
            Value::List(list) => list.iter().filter_map(|item| item.as_object()).for_each(|next| walk(next, see)),
            _ => {}
        }
    }
}

/// The names of the events or variables in a file with a graph.
pub fn names(file: &Packfile, member: &str) -> Vec<String> {
    let strings = first(file, "hkbBehaviorGraphStringData").unwrap();
    let names = strings.get(member).unwrap().as_list().unwrap();
    names.iter().map(|name| if let Value::Text(Some(name)) = name { name.to_string() } else { String::new() }).collect()
}

/// The number that stands for no event.
pub const NO_EVENT: i32 = -1;

/// What holds the modifier that is left in a graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    /// It is there all the time.
    Graph,
    /// Events turn it on and off.
    Events,
}

/// The file with nothing in its graph but a modifier, over something that only plays. There is none if the file has
/// nothing to hold it.
pub fn only(data: &[u8], file: &Packfile, modifier: Object, holder: Holder) -> Option<Edited> {
    let modified = first(file, "hkbModifierGenerator")?;
    let played = first(file, "hkbReferencePoseGenerator").or_else(|| first(file, "hkbClipGenerator"))?;
    let mut edited = Edited::new(data.to_vec());
    edited.link(place(first(file, "hkbBehaviorGraph")?, "rootGenerator"), modified.place());
    edited.link(place(modified, "generator"), played.place());
    match holder {
        Holder::Graph => edited.link(place(modified, "modifier"), modifier.place()),
        Holder::Events => {
            // The game crashes if one of these begins within another one and is on from the start.
            let mut is_on = false;
            walk(modifier, &mut |part| is_on |= matches!(part.get("activeByDefault"), Some(Value::Bool(true))));
            if is_on {
                return None;
            }
            let driven = driven(file)?;
            let mut has_holder = false;
            walk(modifier, &mut |part| has_holder |= part.place() == driven.place());
            if has_holder {
                return None;
            }
            edited.link(place(modified, "modifier"), driven.place());
            edited.link(place(driven, "modifier"), modifier.place());
        }
    }
    // A clip may send events of its own.
    for trigger in linked(played, "triggers").into_iter().flat_map(|list| objects(list, "triggers")) {
        let Some(Value::Struct(event)) = trigger.get("event") else { panic!("a trigger without an event") };
        edited.put(place(event, "id"), &NO_EVENT.to_le_bytes());
    }
    Some(edited)
}

/// Something that turns a modifier on and off with two events.
pub fn driven<'a>(file: &'a Packfile) -> Option<Object<'a>> {
    file.objects().find(|object| {
        let is_event = |member| object.get(member).and_then(|event| event.as_integer()).is_some_and(|event| event >= 0);
        object.class_name() == "hkbEventDrivenModifier" && is_event("activateEventId") && is_event("deactivateEventId")
    })
}
