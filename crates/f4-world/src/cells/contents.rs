//! What plugins put into cells.

use std::{
    borrow::Cow,
    collections::HashMap,
    fmt,
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    ops::Range,
    sync::{Arc, Mutex, PoisonError},
};

use f4_formats::{
    Error,
    plugin::{self, GroupKind, Item, Items, Record},
};
use f4_forms::{
    Form, FormId, FormType, Forms, Link,
    cell::Cell,
    land::Land,
    load_order::Plugin,
    placed::{
        EnableParent, PlacedArrow, PlacedBarrier, PlacedBeam, PlacedCone, PlacedFlame, PlacedGrenade, PlacedHazard,
        PlacedMissile, PlacedObject, PlacedPerson,
    },
    record::Origin,
    world::World,
};

use super::grid::{Place, square_at};
use crate::{ReferenceKey, References, references::NumberTaken};

/// The bytes of a plugin, of which parts are read while the game runs.
pub trait PluginData: Send + Sync {
    /// Reads a part.
    ///
    /// # Errors
    ///
    /// If it cannot be read, or is not there any more.
    fn part(&self, part: Range<usize>) -> io::Result<Cow<'_, [u8]>>;
}

impl PluginData for Vec<u8> {
    fn part(&self, part: Range<usize>) -> io::Result<Cow<'_, [u8]>> {
        self.get(part).map(Cow::Borrowed).ok_or_else(|| io::ErrorKind::UnexpectedEof.into())
    }
}

impl PluginData for Mutex<File> {
    fn part(&self, part: Range<usize>) -> io::Result<Cow<'_, [u8]>> {
        // Whoever had it before sets the place anew as well, so a panic there does no harm.
        let mut file = self.lock().unwrap_or_else(PoisonError::into_inner);
        file.seek(SeekFrom::Start(part.start as u64))?;
        let mut data = Vec::new();
        (&mut *file).take(part.len() as u64).read_to_end(&mut data)?;
        if data.len() == part.len() { Ok(data.into()) } else { Err(io::ErrorKind::UnexpectedEof.into()) }
    }
}

macro_rules! placed_things {
    ($($(#[$doc:meta])* $kind:ident($type:ty),)*) => {
        /// The record of something in a cell.
        #[derive(Clone, Debug)]
        pub enum PlacedThing {
            $($(#[$doc])* $kind(Box<Form<$type>>),)*
        }

        impl PlacedThing {
            /// Reads a record, which changes an `old` one or stands alone. Gives nothing if it is of another type.
            fn read(record: &Record<'_>, plugin: &Plugin, old: Option<&Self>) -> Option<Result<Self, Error>> {
                let origin = Origin { plugin, texts: None };
                match record.tag {
                    $(<$type>::TAG => {
                        let old = match old {
                            Some(Self::$kind(old)) => Some(&**old),
                            _ => None,
                        };
                        Some(Form::read(record, origin, old).map(|(form, _)| Self::$kind(Box::new(form))))
                    })*
                    _ => None,
                }
            }

            /// Its number.
            pub fn id(&self) -> FormId {
                match self {
                    $(Self::$kind(form) => form.id,)*
                }
            }

            /// The flags of its record.
            pub fn flags(&self) -> u32 {
                match self {
                    $(Self::$kind(form) => form.flags,)*
                }
            }

            /// Where the record puts it, in cells.
            pub fn square(&self) -> [i16; 2] {
                match self {
                    $(Self::$kind(form) => square_at(form.data.position.truncate()),)*
                }
            }

            /// Puts it into the world.
            ///
            /// # Errors
            ///
            /// If something with its number is there.
            pub fn place(
                &self,
                references: &mut References,
                cell: Option<Link<Cell>>,
                forms: &Forms,
            ) -> Result<ReferenceKey, NumberTaken> {
                match self {
                    $(Self::$kind(form) => references.place(form, cell, forms),)*
                }
            }

            /// What it is only there with.
            pub fn enable_parent(&self) -> Option<EnableParent> {
                match self {
                    $(Self::$kind(form) => form.data.enable_parent,)*
                }
            }

            /// The lock that its record gives it.
            pub(super) fn lock(&self) -> Option<f4_forms::placed::Lock> {
                match self {
                    $(Self::$kind(form) => form.data.lock,)*
                }
            }
        }
    };
}
placed_things! {
    /// An object.
    Object(PlacedObject),
    /// A person or creature.
    Person(PlacedPerson),
    /// A grenade or mine.
    Grenade(PlacedGrenade),
    /// A rocket or bullet.
    Missile(PlacedMissile),
    /// An arrow.
    Arrow(PlacedArrow),
    /// A beam.
    Beam(PlacedBeam),
    /// A flame.
    Flame(PlacedFlame),
    /// A cone.
    Cone(PlacedCone),
    /// A barrier.
    Barrier(PlacedBarrier),
    /// A dangerous place.
    Hazard(PlacedHazard),
}

/// Where something belongs that is always there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Home {
    Room(Link<Cell>),
    /// The square of a world that it is at.
    World(Link<World>),
}

/// Where in the plugins the contents of cells are, and the records of what is always there.
///
/// The other records are read when their cell is loaded, as the original does: all at once would need too much memory.
#[derive(Default)]
pub struct CellRecords {
    sources: Vec<Source>,
    parts: HashMap<Place, Vec<Part>>,
    always: Vec<(Home, Arc<PlacedThing>)>,
    /// Where in `always` things are.
    always_places: HashMap<FormId, usize>,
    /// The last plugin that has something which an earlier one has too.
    last: HashMap<FormId, usize>,
}

struct Source {
    plugin: Plugin,
    data: Box<dyn PluginData>,
}

/// A group of records for a cell.
struct Part {
    /// Which of the sources has it.
    source: usize,
    bytes: Range<usize>,
    /// Whether the things in it are always there, so that only the land is still to be read.
    is_always: bool,
}

impl fmt::Debug for CellRecords {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<_> = self.sources.iter().map(|source| &source.plugin.name).collect();
        formatter.debug_struct("CellRecords").field("plugins", &names).field("cells", &self.parts.len()).finish()
    }
}

/// The cells around a group of records.
#[derive(Clone, Copy, Default)]
struct Within {
    world: Option<Link<World>>,
    /// Things in this group are always there.
    is_always: bool,
    place: Option<Home>,
    square: Option<Place>,
}

impl CellRecords {
    /// The flag of a record of something that is always there, whether its cell is loaded or not.
    pub const IS_ALWAYS_THERE: u32 = 1 << 10;

    /// Looks for cells in a plugin, whose bytes are all there now. Later, parts of them are read from `data`.
    ///
    /// Plugins have to come in their order, and `forms` must have the cells of all of them already.
    ///
    /// What belongs to a plugin without the flag of a master is always there, as in the original: scripts of mods
    /// rely on it.
    ///
    /// # Errors
    ///
    /// If the plugin is broken.
    pub fn add(
        &mut self,
        plugin: &Plugin,
        bytes: &[u8],
        data: Box<dyn PluginData>,
        forms: &Forms,
    ) -> Result<(), Error> {
        self.sources.push(Source { plugin: plugin.clone(), data });
        let (_, items) = plugin::read(bytes)?;
        self.add_items(items, bytes.len(), Within::default(), forms)
    }

    /// Goes through a part of the newest plugin, which ends at this byte.
    fn add_items(&mut self, mut items: Items<'_>, end: usize, within: Within, forms: &Forms) -> Result<(), Error> {
        let source = self.sources.len() - 1;
        while let Some(item) = items.next() {
            match item? {
                Item::Record(record) if within.is_always => self.add_always(&record, within)?,
                Item::Record(record) => self.note_change(&record),
                Item::Group(group) => {
                    let group_end = end - items.left();
                    let Some(within) = self.enter(within, group.kind, forms) else { continue };
                    if let (GroupKind::CellTemporary(_), Some(place)) = (group.kind, within.square) {
                        let bytes = group_end - group.items.left()..group_end;
                        let is_always = within.is_always;
                        self.parts.entry(place).or_default().push(Part { source, bytes, is_always });
                        // Nothing in the first plugin changes what another one has.
                        if !is_always && self.sources[source].plugin.masters.is_empty() {
                            continue;
                        }
                    }
                    self.add_items(group.items, group_end, within, forms)?;
                }
            }
        }
        Ok(())
    }

    /// What is known in a group within another one. Nothing if there are no cells in it.
    fn enter(&self, within: Within, kind: GroupKind, forms: &Forms) -> Option<Within> {
        let plugin = &self.sources.last()?.plugin;
        let in_cell = |id: u32, is_always| {
            let id = plugin.form_id(id);
            let cell = forms.cells.get(id)?;
            let world = cell.data.world.or(within.world);
            let place = match (cell.data.is_room(), world) {
                (true, _) | (false, None) => Home::Room(Link::new(id)),
                (false, Some(world)) => Home::World(world),
            };
            let is_always = is_always || cell.flags & Cell::IS_PERSISTENT != 0 || !is_master(plugin);
            Some(Within { is_always, place: Some(place), square: place_of(cell, world), ..within })
        };
        match kind {
            GroupKind::Type(tag) => (tag == Cell::TAG || tag == World::TAG).then_some(within),
            GroupKind::World(id) => Some(Within { world: plugin.form_id(id).link(), ..within }),
            GroupKind::Cell(id) | GroupKind::CellTemporary(id) => in_cell(id, false),
            GroupKind::CellPersistent(id) => in_cell(id, true),
            GroupKind::Topic(_) | GroupKind::Quest(_) => None,
            GroupKind::InteriorBlock(_)
            | GroupKind::InteriorSubBlock(_)
            | GroupKind::ExteriorBlock { .. }
            | GroupKind::ExteriorSubBlock { .. } => Some(within),
        }
    }

    /// Notes which plugin has the last record of a thing that an earlier one has as well.
    fn note_change(&mut self, record: &Record<'_>) {
        if record.flags & Record::IGNORED == 0
            && let Some(id) = self.changed_id(record)
        {
            self.last.insert(id, self.sources.len() - 1);
            self.forget_always(id);
        }
    }

    /// The number of a thing from the newest plugin, if an earlier one has made it.
    fn changed_id(&self, record: &Record<'_>) -> Option<FormId> {
        let plugin = &self.sources.last()?.plugin;
        ((record.id >> 24) as usize <= plugin.masters.len().checked_sub(1)?).then(|| plugin.form_id(record.id))
    }

    fn add_always(&mut self, record: &Record<'_>, within: Within) -> Result<(), Error> {
        let (Some(home), Some(source)) = (within.place, self.sources.last()) else { return Ok(()) };
        if record.flags & Record::IGNORED != 0 {
            return Ok(());
        }
        let id = source.plugin.form_id(record.id);
        let old = self.always_places.get(&id).copied();
        let Some(thing) = PlacedThing::read(record, &source.plugin, old.map(|old| &*self.always[old].1)) else {
            return Ok(());
        };
        let thing = Arc::new(thing?);
        if self.changed_id(record).is_some() {
            self.last.insert(id, self.sources.len() - 1);
        }
        if let Some(old) = old {
            self.always[old] = (home, thing);
        } else {
            self.always_places.insert(id, self.always.len());
            self.always.push((home, thing));
        }
        Ok(())
    }

    fn forget_always(&mut self, id: FormId) {
        let Some(place) = self.always_places.remove(&id) else { return };
        self.always.swap_remove(place);
        if let Some((_, moved)) = self.always.get(place) {
            self.always_places.insert(moved.id(), place);
        }
    }

    /// What is always there, with where it belongs.
    pub(super) fn always(&self) -> impl Iterator<Item = (Home, &Arc<PlacedThing>)> {
        self.always.iter().filter(|(_, thing)| thing.flags() & Record::DELETED == 0).map(|(home, thing)| (*home, thing))
    }

    /// Reads what is in a cell, except for what is always there. The order is that of the plugins.
    ///
    /// # Errors
    ///
    /// If a plugin cannot be read or is broken there.
    pub fn read(&self, place: Place) -> Result<Vec<PlacedThing>, Error> {
        let mut things = Vec::new();
        let parts = self.parts.get(&place).into_iter().flatten().filter(|part| !part.is_always);
        for Part { source: number, bytes, .. } in parts {
            let source = &self.sources[*number];
            let data = source.data.part(bytes.clone())?;
            for item in Items::new(&data) {
                let Item::Record(record) = item? else { continue };
                let is_last = self.last.get(&source.plugin.form_id(record.id)).is_none_or(|last| last == number);
                if !is_last || record.flags & (Record::IGNORED | Record::DELETED) != 0 {
                    continue;
                }
                if let Some(thing) = PlacedThing::read(&record, &source.plugin, None) {
                    things.push(thing?);
                }
            }
        }
        Ok(things)
    }

    /// Reads the land of a cell, if a plugin has any. A later plugin changes what an earlier one says.
    ///
    /// # Errors
    ///
    /// If a plugin cannot be read or is broken there.
    pub fn land(&self, place: Place) -> Result<Option<Form<Land>>, Error> {
        let mut land = None;
        for Part { source, bytes, .. } in self.parts.get(&place).into_iter().flatten() {
            let Source { plugin, data } = &self.sources[*source];
            for item in Items::new(&data.part(bytes.clone())?) {
                let Item::Record(record) = item? else { continue };
                if record.tag == Land::TAG && record.flags & Record::IGNORED == 0 {
                    land = Some(Form::read(&record, Origin { plugin, texts: None }, land.as_ref())?.0);
                }
            }
        }
        Ok(land)
    }

    /// The cells that have something which is not always there.
    pub fn places(&self) -> impl Iterator<Item = Place> {
        let parts = self.parts.iter().filter(|(_, parts)| parts.iter().any(|part| !part.is_always));
        parts.map(|(&place, _)| place)
    }
}

/// Where a cell is. `world` is the one that its record is in.
fn place_of(cell: &Form<Cell>, world: Option<Link<World>>) -> Option<Place> {
    if cell.data.is_room() {
        return Some(Place::Room(Link::new(cell.id)));
    }
    Some(Place::Square(world?, cell.data.position()?.map(|place| place as i16)))
}

/// Whether other plugins may build on this one.
fn is_master(plugin: &Plugin) -> bool {
    let extension = plugin.name.rsplit_once('.').map_or("", |(_, extension)| extension);
    plugin.header.master || ["esm", "esl"].iter().any(|master| extension.eq_ignore_ascii_case(master))
}
