//! Who and what a quest is about.

use crate::{
    Any, Link,
    condition::Conditions,
    faction::Faction,
    item::Contents,
    keyword::{Keyword, Keywords},
    leveled::LeveledItem,
    message::Message,
    package::Package,
    person::{Person, SpecialPackages},
    quest::Quest,
    record::Field,
    voice::VoiceType,
};

/// A name in a quest for somebody, something or some place, which the game chooses when the quest begins.
#[derive(Clone, Debug, PartialEq)]
pub struct Alias {
    /// Its number in the quest.
    pub number: u32,
    /// What it can stand for.
    pub kind: AliasKind,
    /// Its name.
    pub name: Option<String>,
    /// Bits that say how it is chosen.
    pub flags: u32,
    /// How it is chosen.
    pub fill: Fill,
    /// What it must be like.
    pub conditions: Option<Conditions>,
    /// The number of an alias for several things that this one is added to.
    pub added_to: Option<u32>,
    /// What this gives to whom it stands for, as long as the quest goes on.
    pub gifts: AliasGifts,
}

/// What an [`Alias`] can stand for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AliasKind {
    /// Somebody or something.
    Reference,
    /// Several of them, of which so many are chosen at first.
    References(u8),
    /// A place.
    Location,
}

/// How an [`Alias`] is chosen. Aliases that are meant here are numbers in the quest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    /// By the conditions.
    Conditions {
        /// The one that is closest to this alias.
        closest_to: Option<u32>,
    },
    /// Always the same, or nothing until a script sets it.
    Forced(Option<Link<Any>>),
    /// By the place that another alias stands for.
    FromAlias {
        /// The other one.
        alias: u32,
        /// What it must be there: its kind of reference, or a label for a place.
        filter: Option<Link<Any>>,
    },
    /// By the event that began the quest.
    FromEvent {
        /// The four letters of the event.
        event: [u8; 4],
        /// The letters of what the event is about.
        data: [u8; 4],
    },
    /// A new one is made.
    Created {
        /// What is made.
        object: Option<Link<Any>>,
        /// The alias where it is put, and in the highest bit whether it is put into it.
        at: u32,
        /// How strong it is.
        level: u32,
    },
    /// By an alias of another quest.
    External {
        /// The quest.
        quest: Option<Link<Quest>>,
        /// The number there.
        alias: u32,
    },
    /// The only one of this person.
    Unique(Option<Link<Person>>),
    /// Something close to another alias.
    Near {
        /// The other one.
        alias: u32,
        /// How it belongs to that one.
        kind: u32,
    },
}

/// What an [`Alias`] gives to whom it stands for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AliasGifts {
    /// Labels.
    pub keywords: Keywords,
    /// Items.
    pub contents: Contents,
    /// Packages that replace others.
    pub special_packages: SpecialPackages,
    /// Packages that come first.
    pub packages: Vec<Option<Link<Package>>>,
    /// Spells.
    pub spells: Vec<Option<Link<Any>>>,
    /// Factions.
    pub factions: Vec<Option<Link<Faction>>>,
    /// Labels for links to other aliases.
    pub links: Vec<(Option<Link<Keyword>>, u32)>,
    /// A name.
    pub name: Option<Link<Message>>,
    /// A voice.
    pub voice: Option<Link<VoiceType>>,
    /// Items that are found when they are dead.
    pub death_items: Option<Link<LeveledItem>>,
}

impl Alias {
    /// Begins one with its first field.
    pub(crate) fn begin(field: &mut Field<'_>) -> Self {
        let kind = match &field.tag.0 {
            b"ALLS" => AliasKind::Location,
            b"ALCS" => AliasKind::References(0),
            _ => AliasKind::Reference,
        };
        Self {
            number: field.number().unwrap_or(0),
            kind,
            name: None,
            flags: 0,
            fill: Fill::Conditions { closest_to: None },
            conditions: None,
            added_to: None,
            gifts: AliasGifts::default(),
        }
    }

    /// Takes what a field says, and tells whether another one can follow.
    pub(crate) fn read(&mut self, field: &mut Field<'_>) -> bool {
        let tag = field.tag;
        match &tag.0 {
            b"ALED" => {
                field.skip();
                if matches!(self.fill, Fill::Conditions { .. }) && self.conditions.is_none() {
                    self.fill = Fill::Forced(None);
                }
                return false;
            }
            b"ALMI" => {
                if let AliasKind::References(most) = &mut self.kind {
                    field.set(most);
                }
            }
            // The same number again.
            b"ALST" => field.skip(),
            b"ALID" => self.name = Some(field.text()),
            b"FNAM" => {
                let short = field.left() < 4;
                self.flags =
                    if short { field.number::<u16>().unwrap_or(0).into() } else { field.number().unwrap_or(0) };
            }
            // Older records have flags as fields without anything.
            b"BNAM" => self.flags |= 1,
            b"ONAM" => self.flags |= 2,
            b"QNAM" if self.kind != AliasKind::Location => self.flags |= 4,
            b"CTDA" | b"CIS1" | b"CIS2" => self.conditions.get_or_insert_default().read(field),
            b"ALFI" => self.added_to = alias(field).or(self.added_to),
            // The original does not read it. It is the same as `ALFV`.
            b"VTCK" => field.skip(),
            _ if self.fill.read(field, self.kind) => {}
            _ if self.kind != AliasKind::Location => self.gifts.read(field),
            _ => {}
        }
        true
    }
}

/// Reads the number of another alias.
fn alias(field: &mut Field<'_>) -> Option<u32> {
    field.number().filter(|&alias| alias != u32::MAX)
}

impl Fill {
    /// Takes what a field says if it is about this.
    fn read(&mut self, field: &mut Field<'_>, kind: AliasKind) -> bool {
        let is_place = kind == AliasKind::Location;
        // What is there without the second field. The original has another number for places.
        let missing = if is_place { u32::MAX } else { 0 };
        match (&field.tag.0, &mut *self) {
            (b"ALFR", _) if !is_place => *self = Self::Forced(field.link()),
            (b"ALFL", _) if is_place => *self = Self::Forced(field.link()),
            (b"ALFA", _) => *self = Self::FromAlias { alias: field.number().unwrap_or(0), filter: None },
            (b"ALRT", Self::FromAlias { filter, .. }) if !is_place => *filter = field.link(),
            (b"KNAM", Self::FromAlias { filter, .. }) if is_place => *filter = field.link(),
            (b"ALFE", _) => *self = Self::FromEvent { event: letters(field), data: missing.to_le_bytes() },
            (b"ALFD", Self::FromEvent { data, .. }) => *data = letters(field),
            (b"ALCO", _) if !is_place => *self = Self::Created { object: field.link(), at: 0, level: 0 },
            (b"ALCA", Self::Created { at, .. }) => field.set(at),
            (b"ALCL", Self::Created { level, .. }) => field.set(level),
            (b"ALEQ", _) => *self = Self::External { quest: field.link(), alias: missing },
            (b"ALEA", Self::External { alias, .. }) => field.set(alias),
            (b"ALUA", _) if !is_place => *self = Self::Unique(field.link()),
            (b"ALNA", _) if !is_place => *self = Self::Near { alias: field.number().unwrap_or(0), kind: 0 },
            (b"ALNT", Self::Near { kind, .. }) => field.set(kind),
            (b"ALCC", _) => *self = Self::Conditions { closest_to: alias(field) },
            _ => return false,
        }
        true
    }
}

/// Reads four letters.
fn letters(field: &mut Field<'_>) -> [u8; 4] {
    field.number::<u32>().unwrap_or(0).to_le_bytes()
}

impl AliasGifts {
    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"COCT" | b"CNTO" | b"COED" => self.contents.read(field),
            b"SPOR" | b"OCOR" | b"GWOR" | b"ECOR" | b"FCPL" | b"RCLR" => self.special_packages.read(field),
            b"ALPC" => self.packages.push(field.link()),
            b"ALSP" => self.spells.push(field.link()),
            b"ALFC" => self.factions.push(field.link()),
            b"ALLA" => {
                while field.left() >= 8 {
                    self.links.push((field.link(), field.number().unwrap_or(0)));
                }
            }
            b"ALDN" => self.name = field.link().or(self.name),
            b"ALFV" => self.voice = field.link(),
            b"ALDI" => self.death_items = field.link(),
            _ => {}
        }
    }
}
