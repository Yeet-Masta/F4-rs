//! Which parts a head consists of.

use f4_forms::{
    Form, Forms, Link,
    head::HeadPart,
    person::{Person, PersonStats},
    race::{Head, Race},
};

/// The kinds of parts that rules are about, as [`HeadPart::kind`] has them.
pub(super) mod kind {
    pub const FACE: u32 = 1;
    pub const HAIR: u32 = 3;
    pub const BEARD: u32 = 4;
}

/// Bits of [`HeadPart::flags`].
pub(super) mod flag {
    /// Only men have it.
    pub const FOR_MEN: u8 = 1 << 1;
    /// Only women have it.
    pub const FOR_WOMEN: u8 = 1 << 2;
    /// It belongs to another part, and nobody has it alone.
    pub const IS_EXTRA: u8 = 1 << 3;
    /// It has the textures of the skin of the body.
    pub const HAS_BODY_TEXTURES: u8 = 1 << 5;
}

/// Whether a head has only one part of a kind: a face, eyes, hair, a beard, eyebrows, teeth and the back of the head.
fn is_single(kind: u32) -> bool {
    matches!(kind, 1..=4 | 6 | 8 | 9)
}

/// Whether somebody has the head of a woman.
pub(super) fn is_woman(person: &Person) -> bool {
    person.stats.flags & PersonStats::IS_FEMALE != 0
}

/// The race of somebody, and what it says about heads of their sex.
pub(super) fn race<'a>(person: &Person, forms: &'a Forms) -> Option<(&'a Form<Race>, &'a Head)> {
    let race = forms.get(person.race?)?;
    Some((race, &race.data.heads[usize::from(is_woman(person))]))
}

/// The parts of somebody's head. Those that belong to another one are behind it.
///
/// The race has parts for what the person does not say. Of most kinds, only the first part counts.
pub fn parts<'a>(person: &Person, forms: &'a Forms) -> Vec<&'a Form<HeadPart>> {
    let mut parts = Collected { forms, kinds: 0, found: Vec::new() };
    for &part in person.looks.head_parts.iter().flatten() {
        parts.add(part);
    }
    if let Some((_, head)) = race(person, forms) {
        for part in usual_parts(head, is_woman(person), forms) {
            parts.add(part);
        }
    }
    parts.found
}

/// The parts that a race has for everybody, without those that nobody of this sex can have alone.
fn usual_parts(head: &Head, is_woman: bool, forms: &Forms) -> Vec<Link<HeadPart>> {
    let refused = flag::IS_EXTRA | if is_woman { flag::FOR_MEN } else { flag::FOR_WOMEN };
    let mut kinds = Vec::new();
    let mut links: Vec<Link<HeadPart>> = head.parts.iter().map(|part| Link::new(part.id)).collect();
    links.retain(|&link| {
        let Some(HeadPart { kind, flags, .. }) = forms.get(link).map(|part| &part.data) else { return false };
        let is_kept = flags & refused == 0 && !(is_single(*kind) && kinds.contains(kind));
        if is_kept {
            kinds.push(*kind);
        }
        is_kept
    });
    links
}

/// Whether a part can belong to another one: it must be made for that, and there must be people who can have both.
fn belongs(extra: &HeadPart, part: &HeadPart) -> bool {
    let fits = if part.flags & flag::FOR_WOMEN != 0 {
        extra.flags & flag::FOR_MEN == 0
    } else {
        part.flags & flag::FOR_MEN == 0 || extra.flags & flag::FOR_WOMEN == 0
    };
    extra.flags & flag::IS_EXTRA != 0 && fits
}

/// The parts that were found so far.
struct Collected<'a> {
    forms: &'a Forms,
    /// A bit for each kind that there is.
    kinds: u32,
    found: Vec<&'a Form<HeadPart>>,
}

impl Collected<'_> {
    /// Adds a part with what belongs to it, unless the head has one of its kind already.
    fn add(&mut self, link: Link<HeadPart>) {
        let Some(part) = self.forms.get(link) else { return };
        let bit = 1_u32.wrapping_shl(part.data.kind);
        if self.kinds & bit != 0 && is_single(part.data.kind) {
            return;
        }
        // The original would never end if parts belong to each other.
        if self.found.iter().any(|found| found.id == part.id) {
            return;
        }
        self.found.push(part);
        self.kinds |= bit;
        for &extra in part.data.extra_parts.iter().flatten() {
            if self.forms.get(extra).is_some_and(|extra| belongs(&extra.data, &part.data)) {
                self.add(extra);
            }
        }
    }
}
