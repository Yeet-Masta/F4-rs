//! What happens in the world that a quest can begin with.

use f4_forms::FormId;

/// A kind of event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventKind {
    /// The four letters that records name it by.
    pub letters: [u8; 4],
    /// Whether it is dealt with before all others.
    pub is_urgent: bool,
    /// What it tells, by the letters that records name it by.
    pub members: &'static [([u8; 4], Member)],
}

/// What a member of an event is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Member {
    /// An object or an actor in the world.
    Reference,
    /// Any other form.
    Form,
    /// A place.
    Place,
    /// A number.
    Number,
    /// A label.
    Keyword,
}

const A: ([u8; 4], Member) = (*b"R1\0\0", Member::Reference);
const B: ([u8; 4], Member) = (*b"R2\0\0", Member::Reference);
const FORM: ([u8; 4], Member) = (*b"F1\0\0", Member::Form);
const PLACE: ([u8; 4], Member) = (*b"L1\0\0", Member::Place);
const NUMBER: ([u8; 4], Member) = (*b"V1\0\0", Member::Number);
const NEW_PLACE: ([u8; 4], Member) = (*b"L2\0\0", Member::Place);
const LABEL: ([u8; 4], Member) = (*b"K1\0\0", Member::Keyword);
const MADE: ([u8; 4], Member) = (*b"O1\0\0", Member::Form);
const QUEST: ([u8; 4], Member) = (*b"Q1\0\0", Member::Form);
const SECOND_NUMBER: ([u8; 4], Member) = (*b"V2\0\0", Member::Number);

/// All kinds of events that the game knows.
pub const KINDS: [EventKind; 38] = [
    // Victim, killer, place, whether it is a crime, and what the victim thought of the killer.
    usual(*b"KILL", &[A, B, PLACE, NUMBER, SECOND_NUMBER]),
    // Victim, attacker, place, crime.
    usual(*b"ASSU", &[A, B, PLACE, NUMBER]),
    // Victim, mine.
    usual(*b"TMEE", &[A, B]),
    // Who, from where, to where.
    usual(*b"CLOC", &[A, PLACE, NEW_PLACE]),
    usual(*b"CLRL", &[PLACE]),
    // What a script likes.
    usual(*b"SCPT", &[LABEL, PLACE, A, B, NUMBER, SECOND_NUMBER]),
    // Two talk, or greet.
    usual(*b"ADIA", &[PLACE, A, B]),
    usual(*b"AHEL", &[PLACE, A, B]),
    // The player speaks to somebody.
    EventKind { letters: *b"AFAV", is_urgent: true, members: &[PLACE, A] },
    // The player gets something: owner, container, place, what, how, and its value.
    usual(*b"AIPL", &[A, B, PLACE, FORM, NUMBER, SECOND_NUMBER]),
    // The player loses something: owner, object, place, what, how, and its value.
    usual(*b"REMP", &[A, B, PLACE, FORM, NUMBER, SECOND_NUMBER]),
    // Workbench, place, what was made.
    usual(*b"CRFT", &[A, PLACE, MADE]),
    // Who, lock, crime.
    usual(*b"LOCK", &[A, B, NUMBER]),
    // By whom, illness.
    usual(*b"INFC", &[A, FORM]),
    usual(*b"CURE", &[FORM]),
    usual(*b"NVPE", &[A, FORM]),
    // Who finds whom, and where.
    usual(*b"DEAD", &[A, B, PLACE]),
    usual(*b"LEVL", &[NUMBER]),
    // Two people, and what one thinks of the other before and after.
    usual(*b"CHRR", &[A, B, NUMBER, SECOND_NUMBER]),
    usual(*b"INTM", &[A]),
    usual(*b"BRIB", &[A, NUMBER]),
    usual(*b"FLAT", &[A]),
    usual(*b"PRFV", &[A]),
    // Criminal, guard, faction, how much.
    usual(*b"PFIN", &[A, B, FORM, NUMBER]),
    // Guard, faction, place, how much.
    usual(*b"JAIL", &[A, FORM, PLACE, NUMBER]),
    // Place, faction, how much, how many days.
    usual(*b"STIJ", &[PLACE, FORM, NUMBER, SECOND_NUMBER]),
    usual(*b"ESJA", &[PLACE, FORM]),
    // Victim, trespasser, place, crime.
    usual(*b"TRES", &[A, B, PLACE, NUMBER]),
    // Victim, criminal, faction, how much, crime.
    usual(*b"ADCR", &[A, B, FORM, NUMBER, SECOND_NUMBER]),
    // Guard, criminal, place, crime.
    usual(*b"ARRT", &[A, B, PLACE, NUMBER]),
    // Who, at whom, where, spell.
    usual(*b"CAST", &[A, B, PLACE, FORM]),
    // Somebody is loaded.
    usual(*b"OAAT", &[PLACE, A]),
    usual(*b"LCLD", &[PLACE]),
    EventKind { letters: EventKind::QUEST_START, is_urgent: true, members: &[QUEST] },
    // Who sees what, where, and whether they were told to.
    usual(*b"AOBJ", &[A, B, PLACE, NUMBER]),
    // Who aims, and with what.
    usual(*b"IRON", &[A, FORM]),
    // What, and whether it went well.
    usual(*b"HACK", &[A, NUMBER]),
    usual(*b"PICK", &[A, NUMBER]),
];

const fn usual(letters: [u8; 4], members: &'static [([u8; 4], Member)]) -> EventKind {
    EventKind { letters, is_urgent: false, members }
}

impl EventKind {
    /// Somebody wants a certain quest to begin.
    pub const QUEST_START: [u8; 4] = *b"QSTR";

    /// The kind with these letters.
    pub fn named(letters: [u8; 4]) -> Option<&'static Self> {
        KINDS.iter().find(|kind| kind.letters == letters)
    }
}

/// What a member of an [`Event`] says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// Any kind of form, or none.
    Form(Option<FormId>),
    /// A number.
    Number(i32),
}

/// Something that happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// What kind of event it is.
    pub kind: &'static EventKind,
    /// What it tells, in the order of [`EventKind::members`].
    pub told: Vec<Told>,
}

impl Event {
    /// The event that asks for this quest.
    pub(super) fn quest_start(quest: FormId) -> Option<Self> {
        let kind = EventKind::named(EventKind::QUEST_START)?;
        Some(Self { kind, told: vec![Told::Form(Some(quest))] })
    }

    /// The form that a member names, and what kind of member that is.
    pub fn form(&self, letters: [u8; 4]) -> Option<(Member, FormId)> {
        let place = self.kind.members.iter().position(|member| member.0 == letters)?;
        match self.told.get(place)? {
            Told::Form(form) => Some((self.kind.members[place].1, (*form)?)),
            Told::Number(_) => None,
        }
    }

    /// The reference that a member names.
    pub fn reference(&self, letters: [u8; 4]) -> Option<FormId> {
        self.form(letters).filter(|(member, _)| *member == Member::Reference).map(|(_, reference)| reference)
    }

    /// All references that it names, in their order.
    pub fn references(&self) -> impl Iterator<Item = FormId> {
        self.kind.members.iter().zip(&self.told).filter_map(|(member, told)| match (member.1, told) {
            (Member::Reference, Told::Form(reference)) => *reference,
            _ => None,
        })
    }
}
