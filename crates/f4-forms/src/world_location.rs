//! Locations: parts of the world such as towns and houses, and who and what is there.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Link,
    faction::Faction,
    keyword::{Keywords, LocationRefType},
    music::MusicType,
    person::Person,
    record::Field,
};

/// A part of the world.
///
/// Other plugins add to most of its lists instead of replacing them.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldLocation {
    /// Its name.
    pub title: Option<String>,
    /// Its labels.
    pub keywords: Keywords,
    /// The greater one that it is a part of.
    pub parent: Option<Link<WorldLocation>>,
    /// The faction for crimes that nobody reported.
    pub crime_faction: Option<Link<Faction>>,
    /// Its music.
    pub music: Option<Link<MusicType>>,
    /// The object that stands for it in the world.
    pub marker: Option<Link<Any>>,
    /// The object that stands for it for horses.
    pub horse_marker: Option<Link<Any>>,
    /// How far around the marker it is.
    pub radius: f32,
    /// How much farther or nearer the game draws actors.
    pub actor_fade: f32,
    /// Its objects with a special meaning, such as the boss.
    pub special_references: Vec<SpecialReference>,
    /// Its people of whom there is only one.
    pub people: Vec<UniquePerson>,
    /// Which cells belong to it, in the order of the records.
    ///
    /// A cell belongs to the location that says so last.
    pub cells: Vec<CellChange>,
    /// The objects that are not there at first.
    pub disabled: Vec<Link<Any>>,
    /// The objects that are only there with others.
    pub enable_parents: Vec<EnableParent>,
    /// The objects that the first plugin has in it. See [`persistent_references`](Self::persistent_references).
    persistent: Vec<UnloadedReference>,
    /// Those of other plugins.
    added: Vec<UnloadedReference>,
    /// Those of the first plugin that others took away.
    removed: Vec<Link<Any>>,
    /// Whether this is another plugin than the first.
    is_changed: bool,
}

/// An object with a special meaning for a [`WorldLocation`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpecialReference {
    /// What it means.
    pub kind: Link<LocationRefType>,
    /// The object, and where it is.
    pub reference: UnloadedReference,
}

/// An object in a cell that need not be loaded.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UnloadedReference {
    /// The object.
    pub reference: Option<Link<Any>>,
    /// The world or the cell with it.
    pub parent: Option<Link<Any>>,
    /// The place of its cell in the world, as x and y, if it has one.
    pub cell: Option<[i16; 2]>,
}

/// Someone who is there only once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UniquePerson {
    /// Who it is.
    pub person: Link<Person>,
    /// The object in the world that is this person.
    pub reference: Option<Link<Any>>,
    /// The location where the editor put them.
    pub home: Option<Link<WorldLocation>>,
}

/// Cells of a world that belong to a [`WorldLocation`] or to none.
#[derive(Clone, Debug, PartialEq)]
pub struct CellChange {
    /// The world.
    pub world: Option<Link<Any>>,
    /// The places of the cells, as x and y.
    pub cells: Vec<[i16; 2]>,
    /// Whether they belong to the location from now on. If not, they belong to none.
    pub do_belong: bool,
}

/// An object that is only there with another one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnableParent {
    /// The object.
    pub reference: Option<Link<Any>>,
    /// The other one.
    pub parent: Option<Link<Any>>,
    /// Bits that say how it follows the other one.
    pub flags: u8,
}

impl Default for WorldLocation {
    fn default() -> Self {
        Self {
            title: None,
            keywords: Keywords::default(),
            parent: None,
            crime_faction: None,
            music: None,
            marker: None,
            horse_marker: None,
            radius: 0.0,
            actor_fade: 1.0,
            special_references: Vec::new(),
            people: Vec::new(),
            cells: Vec::new(),
            disabled: Vec::new(),
            enable_parents: Vec::new(),
            persistent: Vec::new(),
            added: Vec::new(),
            removed: Vec::new(),
            is_changed: false,
        }
    }
}

impl WorldLocation {
    /// The objects that belong to it even while their cells are not loaded.
    ///
    /// The original has empty places for those that a plugin took away. They are left out here.
    pub fn persistent_references(&self) -> impl Iterator<Item = &UnloadedReference> {
        let is_there = |entry: &&UnloadedReference| entry.reference.is_none_or(|link| !self.removed.contains(&link));
        self.persistent.iter().filter(is_there).chain(&self.added)
    }
}

impl UnloadedReference {
    /// How long one is in a record.
    const SIZE: usize = 12;
    /// What records have if there is no place.
    const NO_CELL: [i16; 2] = [i16::MAX; 2];

    fn read(field: &mut Field<'_>) -> Self {
        let (reference, parent) = (field.link(), field.link());
        Self { reference, parent, cell: Some(read_cell(field)).filter(|&cell| cell != Self::NO_CELL) }
    }

    fn read_all(field: &mut Field<'_>) -> impl Iterator<Item = Self> {
        std::iter::from_fn(|| (field.left() >= Self::SIZE).then(|| Self::read(field)))
    }
}

/// Reads the place of a cell, which is y before x in records.
pub(crate) fn read_cell(field: &mut Field<'_>) -> [i16; 2] {
    let [y, x] = [field.number().unwrap_or(0), field.number().unwrap_or(0)];
    [x, y]
}

impl FormType for WorldLocation {
    const TAG: Tag = Tag(*b"LCTN");

    fn again(&self) -> Self {
        Self {
            title: None,
            keywords: Keywords::default(),
            parent: None,
            crime_faction: None,
            music: None,
            marker: None,
            horse_marker: None,
            radius: 0.0,
            actor_fade: 1.0,
            is_changed: true,
            ..self.clone()
        }
    }

    fn part(&self) -> Option<Self> {
        Some(Self { is_changed: true, ..self.clone() })
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"PNAM" => self.parent = field.link(),
            b"FNAM" => self.crime_faction = field.link(),
            b"NAM1" => self.music = field.link(),
            b"MNAM" => self.marker = field.link(),
            b"NAM0" => self.horse_marker = field.link(),
            b"RNAM" => field.set(&mut self.radius),
            b"ANAM" => field.set(&mut self.actor_fade),
            // A color for the editor.
            b"CNAM" => field.skip(),
            b"ACUN" | b"LCUN" => {
                while field.left() >= 12 {
                    let (person, reference, home) = (field.link(), field.link(), field.link());
                    self.people.extend(person.map(|person| UniquePerson { person, reference, home }));
                }
            }
            b"RCUN" => {
                for person in field.links().into_iter().flatten() {
                    if let Some(place) = self.people.iter().position(|other| other.person == person) {
                        self.people.remove(place);
                    }
                }
            }
            b"ACSR" | b"LCSR" => {
                while field.left() >= 4 + UnloadedReference::SIZE {
                    let (kind, reference) = (field.link(), UnloadedReference::read(field));
                    self.special_references.extend(kind.map(|kind| SpecialReference { kind, reference }));
                }
            }
            b"RCSR" => {
                for link in field.links() {
                    if let Some(place) = self.special_references.iter().position(|it| it.reference.reference == link) {
                        self.special_references.remove(place);
                    }
                }
            }
            b"ACEC" | b"LCEC" | b"RCEC" => {
                let do_belong = &field.tag.0 != b"RCEC";
                let world = field.link();
                let cells = std::iter::from_fn(|| (field.left() >= 4).then(|| read_cell(field))).collect();
                self.cells.push(CellChange { world, cells, do_belong });
            }
            b"ACID" | b"LCID" => self.disabled.extend(field.links().into_iter().flatten()),
            b"ACEP" | b"LCEP" => {
                while field.left() >= 12 {
                    let (reference, parent) = (field.link(), field.link());
                    let [flags, _, _, _]: [u8; 4] = field.number().unwrap_or_default();
                    self.enable_parents.push(EnableParent { reference, parent, flags });
                }
            }
            // The game looks for them in the first plugin only, each time that it needs them.
            b"LCPR" if self.is_changed => field.skip(),
            b"LCPR" => self.persistent = UnloadedReference::read_all(field).collect(),
            b"ACPR" => self.added.extend(UnloadedReference::read_all(field)),
            b"RCPR" => self.removed.extend(field.links().into_iter().flatten()),
            _ => {}
        }
    }
}
