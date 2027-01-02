//! What a save says goes into the running world and comes out of it again: the owner's saves give the same bytes, and the
//! game's own functions make the same of made-up data.

use std::{
    collections::BTreeMap,
    env, fs,
    fs::File,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock},
    time::SystemTime,
};

use f4_core::random::Random;
use f4_formats::{
    plugin::{self, Header, Record, Tag},
    save::{Kind, Save},
};
use f4_forms::{
    FormId, Forms, Link,
    load_order::{Found, LoadOrder},
};
use f4_gameplay::{
    saved::{Globals, SavedInventory},
    statistics::Statistics,
};
use f4_oracle::{
    data,
    game::{Game, game},
    shading::Memory,
};
use f4_save::{
    ChangedActor, ChangedForm, ChangedObject, ChangedReference, Extra, FormNumbers, ObjectChanges, Part, PartContents,
    Reader, ReferenceChanges, SavedPlugins, Text, Writer,
    actor::{LastThought, OnlyActor},
    cell::{CellChanges, CellFlags, ChangedCell, SkyCell},
    extra::{ChangedName, Essential, Lock, NameSource, Override, Teleport},
    location::EncounterZoneChanges,
    quest::GlobalValue,
    reference::{ACTOR_EXTRA, ChangedPlace, FormFlags, Place, Position},
    sky::{Sky, Weather},
};
use f4_world::{
    Reference, References,
    calendar::Calendar,
    cells::{self, CellRecords, CellSettings, Cells, Change, Clock, ResetHours, square_at},
    enabling::EnableParent,
    saved::{
        Loading, PlayerPlace, SavedCell, SavedCells, SavedReference, SavedReferences, SavedZone, SavedZones, SkyRest,
    },
};
use glam::{Vec2, Vec3};

#[path = "save_load/people.rs"]
mod people;

/// The player's own reference, which no plugin has. It is always there.
fn player() -> Reference {
    let mut player = Reference::actor(FormId(0x14));
    player.base = Some(Link::new(FormId(7)));
    player.flags |= CellRecords::IS_ALWAYS_THERE;
    player
}

/// The saves in `private/saves`, or in the folder that `F4_SAVES` names. Tests only read them.
fn saves() -> Vec<Vec<u8>> {
    let folder = env::var_os("F4_SAVES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves"), PathBuf::from);
    let files = fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "fos"));
    files.sort();
    assert!(!files.is_empty(), "no saves in {}", folder.display());
    files.iter().map(|path| fs::read(path).unwrap()).collect()
}

/// A save with its parts read.
struct Contents<'a> {
    save: Save<'a>,
    numbers: FormNumbers,
    /// The plugins of the save, in its own load order, so that all forms keep their numbers.
    plugins: SavedPlugins,
}

impl<'a> Contents<'a> {
    fn read(data: &'a [u8]) -> Self {
        let save = Save::read(data).unwrap();
        let numbers = FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect());
        let plugins = SavedPlugins::new(&save.plugins, &save.small_plugins, &order_of(&save));
        let same = |id: u32| assert_eq!(plugins.convert(FormId(id)), Some(FormId(id)));
        (0..save.plugins.len() as u32).for_each(|plugin| same(plugin << 24 | 0x801));
        (0..save.small_plugins.len() as u32).for_each(|plugin| same(0xfe00_0801 | plugin << 12));
        Self { save, numbers, plugins }
    }

    fn part(&self, part: Part) -> PartContents {
        let data = self.bytes(part);
        PartContents::read(part, Reader::new(data, &self.numbers, self.save.layout)).unwrap()
    }

    fn bytes(&self, part: Part) -> &'a [u8] {
        let parts = self.save.first.iter().chain(&self.save.second).chain(&self.save.third);
        parts.into_iter().find(|found| found.number == part.number()).unwrap().contents
    }

    /// The bytes of a part that goes into the next save.
    fn write(&mut self, part: &PartContents) -> Vec<u8> {
        let mut writer = Writer::new(&mut self.numbers);
        part.write(&mut writer);
        writer.finish()
    }

    /// All changed forms of these kinds: the number, the bits, the contents, and the bytes of those.
    fn forms(&self, tags: &[&[u8; 4]]) -> Vec<(FormId, u32, ChangedForm, Vec<u8>)> {
        let is_wanted = |kind: Kind| tags.iter().any(|tag| kind.tag().0 == **tag);
        let forms = self.save.changed_forms.iter().filter(|form| is_wanted(form.kind));
        forms
            .map(|form| {
                let id = Reader::new(&form.form, &self.numbers, form.layout).form().unwrap();
                let data = form.unpack().unwrap().into_owned();
                let reader = Reader::new(&data, &self.numbers, form.layout);
                (id, form.changes, ChangedForm::read(form.kind, id, form.changes, reader).unwrap(), data)
            })
            .collect()
    }

    fn references(&self) -> Vec<(SavedReference, Vec<u8>)> {
        let forms = self.forms(&[b"REFR", b"ACHR"]).into_iter();
        let reference = |(id, changes, contents, data)| {
            (SavedReference { id, changes: ReferenceChanges::from_bits_retain(changes), contents }, data)
        };
        forms.map(reference).collect()
    }
}

/// The load order that a save was made with, so that every form has the number that the save has for it.
fn order_of(save: &Save<'_>) -> LoadOrder {
    let names = save.plugins.iter().map(|name| (name, false)).chain(save.small_plugins.iter().map(|name| (name, true)));
    let mut found: Vec<Found> = Vec::new();
    for (name, small) in names {
        // Each needs the one before it, so that they stay in this order.
        let masters = found.last().map(|before| before.name.clone()).into_iter().collect();
        let header = Header { master: true, small, version: 1.0, masters, ..Header::default() };
        let name = f4_formats::reader::text(name).into_owned();
        found.push(Found { name, written: SystemTime::UNIX_EPOCH, header });
    }
    let chosen: String = found.iter().map(|plugin| format!("*{}\n", plugin.name)).collect();
    LoadOrder::new(found, &[], &chosen).unwrap()
}

/// The game's own plugins that a save was made with. Others, such as creations, are not there.
struct Plugins {
    forms: Arc<Forms>,
    records: Arc<CellRecords>,
}

/// The game and its add-ons, in the order in which they are loaded.
const OFFICIAL: [&str; 7] = [
    "Fallout4.esm",
    "DLCRobot.esm",
    "DLCworkshop01.esm",
    "DLCCoast.esm",
    "DLCworkshop02.esm",
    "DLCworkshop03.esm",
    "DLCNukaWorld.esm",
];

impl Plugins {
    /// Those with which a save begins. If a save had others between them, the numbers of its forms would not fit.
    fn of(save: &Save<'_>) -> Arc<Self> {
        static LOADED: OnceLock<Mutex<BTreeMap<Vec<&str>, Arc<Plugins>>>> = OnceLock::new();
        let is = |saved: &[u8], name: &str| saved.eq_ignore_ascii_case(name.as_bytes());
        let official = save.plugins.iter().map_while(|saved| OFFICIAL.into_iter().find(|name| is(saved, name)));
        let official: Vec<_> = official.collect();
        let mut loaded = LOADED.get_or_init(Mutex::default).lock().unwrap();
        Arc::clone(loaded.entry(official.clone()).or_insert_with(|| Arc::new(Self::load(&official))))
    }

    fn load(names: &[&str]) -> Self {
        let contents: Vec<_> = names.iter().map(|name| fs::read(data::folder().join(name)).unwrap()).collect();
        let found = names.iter().zip(&contents).map(|(&name, data)| Found {
            name: name.to_owned(),
            written: SystemTime::UNIX_EPOCH,
            header: plugin::read(data).unwrap().0,
        });
        let order = LoadOrder::new(found.collect(), &[], "").unwrap();
        assert!(order.plugins().iter().map(|plugin| &*plugin.name).eq(names.iter().copied()), "another order");
        let mut forms = Forms::default();
        for (plugin, data) in order.plugins().iter().zip(&contents) {
            forms.load(plugin, data, None).unwrap();
        }
        let mut records = CellRecords::default();
        for (plugin, data) in order.plugins().iter().zip(&contents) {
            let file = File::open(data::folder().join(&plugin.name)).unwrap();
            records.add(plugin, data, Box::new(Mutex::new(file)), &forms).unwrap();
        }
        Self { forms: Arc::new(forms), records: Arc::new(records) }
    }
}

/// A world that a save was loaded into.
struct World {
    plugins: Arc<Plugins>,
    cells: Cells,
    references: References,
    player: PlayerPlace,
    saved_references: SavedReferences,
    saved_cells: SavedCells,
    saved_zones: SavedZones,
    sky: Vec<SkyCell>,
    hours: u32,
    /// How many references came into the world or changed in it.
    changed: usize,
}

impl World {
    /// Loads the references and cells of a save, in the order in which the game does.
    fn load(save: &Contents<'_>) -> Self {
        let plugins = Plugins::of(&save.save);
        let PartContents::PlayerLocation(place) = save.part(Part::PlayerLocation) else { panic!("another part") };
        let PartContents::Cells(around) = save.part(Part::Cells) else { panic!("another part") };
        let PartContents::Globals(globals) = save.part(Part::Globals) else { panic!("another part") };
        let PartContents::SkyCells(sky) = save.part(Part::SkyCells) else { panic!("another part") };
        let mut calendar = Calendar::new(&plugins.forms);
        Globals::load(&globals, &mut calendar, &plugins.forms);

        let mut cells = Cells::new(CellSettings::default(), ResetHours::default());
        let mut references = References::default();
        cells.start(Arc::clone(&plugins.records), &mut references, &plugins.forms);
        references.add(player()).unwrap();
        let player = PlayerPlace::load(&place, &plugins.forms).unwrap();
        let mut saved_cells = SavedCells::default();
        saved_cells.load_around(&around, player.world, player.middle);
        let mut world = Self {
            plugins,
            cells,
            references,
            player,
            saved_references: SavedReferences::default(),
            saved_cells,
            saved_zones: SavedZones::default(),
            sky,
            hours: calendar.whole_hours_passed(),
            changed: 0,
        };
        world.go(&save.plugins, |cells, game| player.enter(cells, game));
        let references = save.references().into_iter().map(|(reference, _)| reference);
        let (saved_references, changed) =
            world.with(&save.plugins, |loading| SavedReferences::load(references, loading));
        world.saved_references = saved_references;
        world.changed = changed.len();
        let cells = save.forms(&[b"CELL"]).into_iter().map(|(id, changes, contents, _)| {
            let ChangedForm::Cell(contents) = contents else { panic!("no cell") };
            SavedCell { id, changes: CellChanges::from_bits_retain(changes), contents }
        });
        let zones = save.forms(&[b"ECZN"]).into_iter().map(|(id, changes, contents, _)| {
            let ChangedForm::EncounterZone(contents) = contents else { panic!("no area") };
            SavedZone { id, changes: EncounterZoneChanges::from_bits_retain(changes), contents }
        });
        world.saved_zones = SavedZones::load(zones, &mut world.cells.zones, &world.plugins.forms);
        world.saved_cells.load(cells, &mut world.cells.states, &world.plugins.forms);
        world
    }

    fn with<R>(&mut self, plugins: &SavedPlugins, action: impl FnOnce(&mut Loading<'_, '_>) -> R) -> R {
        // So much longer than usual that no cell is as at first again.
        let clock = Clock { hours: self.hours, is_cleared: &|_| false, factors: Some([1e6; 2]) };
        let game = &mut cells::Game { references: &mut self.references, forms: &self.plugins.forms, clock };
        action(&mut Loading { cells: &mut self.cells, game, sky: &self.sky, plugins })
    }

    /// Does something with the cells, and lets the save follow.
    fn go(&mut self, plugins: &SavedPlugins, go_on: impl FnOnce(&mut Cells, &mut cells::Game<'_>) -> Vec<Change>) {
        let mut saved = std::mem::take(&mut self.saved_references);
        let changed = self.with(plugins, |loading| {
            let changes = go_on(loading.cells, loading.game);
            saved.follow(&changes, loading)
        });
        self.changed += changed.len();
        self.saved_references = saved;
    }
}

impl World {
    /// Goes to some places where the save has something that was not in the world yet, and says to how many.
    fn visit_places_that_wait(&mut self, save: &Contents<'_>) -> usize {
        const MOST: usize = 8;
        let mut places = BTreeMap::new();
        for (SavedReference { id, contents, .. }, _) in save.references() {
            let place = match contents {
                ChangedForm::Object(object) => object.place.place,
                ChangedForm::Actor(actor) => actor.place.place,
                other => panic!("{other:?} is no reference"),
            };
            let Some(Place::Near(position)) = place else { continue };
            if self.saved_references.is_waiting(id) {
                let square = square_at(Vec3::from(position.position).truncate());
                *places.entry((position.location, square)).or_insert(0) += 1;
            }
        }
        // Those with the most.
        let mut places: Vec<_> = places.into_iter().map(|(place, count)| (count, place)).collect();
        places.sort_unstable();
        let plugins = Arc::clone(&self.plugins);
        let mut visited = 0;
        for (_, (location, square)) in places.into_iter().rev() {
            if let Some(world) = plugins.forms.worlds.get(location) {
                let place = Vec2::from(square.map(|at| f32::from(at) + 0.5)) * 4096.0;
                self.go(&save.plugins, |cells, game| cells.enter_world(world, place, game));
            } else if plugins.forms.cells.get(location).is_some() {
                self.go(&save.plugins, |cells, game| cells.enter_room(Link::new(location), game));
            } else {
                continue;
            }
            visited += 1;
            if visited == MOST {
                break;
            }
        }
        visited
    }
}

/// Everything about references goes into the world and comes out again, also after the player was elsewhere.
#[test]
#[ignore = "needs saves and plugins of the game"]
fn references_go_into_the_world_and_back() {
    let (mut following, mut astray) = (0, 0);
    for data in saves() {
        let mut save = Contents::read(&data);
        let mut world = World::load(&save);
        let before = world.changed;
        compare(&mut save, &world);
        // To places where something waits, and back.
        let visited = world.visit_places_that_wait(&save);
        let place = world.player;
        world.go(&save.plugins, |cells, game| place.enter(cells, game));
        let exceptions = compare(&mut save, &world);
        let (all, changed) = (save.references().len(), world.changed);
        println!(
            "{visited} places, {before} of {all} references changed at once, {changed} at the end: {exceptions:?}"
        );
        assert!(visited > 2 && changed > before + 20, "nothing waited for its cell");
        following += exceptions.following;
        astray += exceptions.astray;
    }
    assert!((1..10).contains(&following) && (1..4).contains(&astray), "{following} follow others, {astray} are astray");
}

/// How many references are not as the save says, for the reasons that the original has.
#[derive(Clone, Copy, Debug, Default)]
struct Exceptions {
    /// Those that are only there with others: these follow the others when a save is loaded, whatever it says
    /// (`TESObjectREFR::InitLoadGame`).
    following: usize,
    /// Those that the save has in the cell of their record, but at a place in another one. They are where their record
    /// says (`BGSSaveLoadInitialData::LoadInitialData`).
    astray: usize,
}

/// The world gives the same bytes as the save had, but for these exceptions, of which each is checked.
fn compare(save: &mut Contents<'_>, world: &World) -> Exceptions {
    let references = world.saved_references.saved(&world.cells, &world.references, |_| None);
    assert_eq!(references.left_out, []);
    let mut ours: BTreeMap<_, _> = references.references.into_iter().map(|form| (form.id, form)).collect();
    let (mut wrong, mut exceptions) = (Vec::new(), Exceptions::default());
    for (theirs, data) in save.references() {
        let Some(mut ours) = ours.remove(&theirs.id) else {
            wrong.push(format!("{theirs:?} is missing"));
            continue;
        };
        if let (Some(ours), Some(theirs_flags)) = (flags(&mut ours.contents), flags(&mut theirs.contents.clone()))
            && *ours ^ *theirs_flags == Reference::DISABLED
        {
            assert_eq!(Some(*ours & Reference::DISABLED != 0), is_parent_disabled(theirs.id, world), "{:?}", theirs.id);
            exceptions.following += 1;
            *ours = *theirs_flags;
        }
        if let (Some(ours), Some(theirs_near)) = (near(&mut ours.contents), near(&mut theirs.contents.clone()))
            && ours.position != theirs_near.position
        {
            let square = |position: &Position| square_at(Vec3::from(position.position).truncate());
            let home = square_of_record(theirs.id, world);
            assert_eq!((square(ours), ours.location), (home, theirs_near.location));
            assert_ne!(square(theirs_near), home, "{:?} is not astray", theirs.id);
            exceptions.astray += 1;
            *ours = theirs_near.clone();
        }
        let mut writer = Writer::new(&mut save.numbers);
        ours.contents.write(&mut writer);
        if ours.changes != theirs.changes || writer.finish() != data {
            wrong.push(format!("{theirs:?}\n became {ours:?}"));
        }
    }
    wrong.extend(ours.keys().map(|id| format!("{id:?} is new")));
    assert!(wrong.is_empty(), "{} are different, such as {}", wrong.len(), wrong[0]);
    exceptions
}

/// Where a save has a reference that is in the cell of its record.
fn near(contents: &mut ChangedForm) -> Option<&mut Position> {
    let place = match contents {
        ChangedForm::Object(object) => &mut object.place,
        ChangedForm::Actor(actor) => &mut actor.place,
        other => panic!("{other:?} is no reference"),
    };
    match place.place.as_mut()? {
        Place::Near(position) => Some(position),
        Place::Far(_) | Place::Created(_) => None,
    }
}

/// The square that the record of something in the world, or of a cell that was there, has it in.
fn square_of_record(id: FormId, world: &World) -> [i16; 2] {
    let record = world.references.key(id).and_then(|key| world.cells.record(key));
    let kept = || world.cells.kept().find(|kept| kept.reference.id() == id)?.origin.as_ref();
    record.or_else(|| Some(&kept()?.thing)).unwrap().square()
}

/// The flags of the record that a save has for a reference.
fn flags(contents: &mut ChangedForm) -> Option<&mut u32> {
    let reference = match contents {
        ChangedForm::Object(object) => &mut object.reference,
        ChangedForm::Actor(actor) => &mut actor.reference,
        other => panic!("{other:?} is no reference"),
    };
    Some(&mut reference.form_flags.as_mut()?.record)
}

/// Whether a reference has to be away as what it is only there with says.
fn is_parent_disabled(id: FormId, world: &World) -> Option<bool> {
    let references = &world.references;
    let link = match references.key(id) {
        Some(key) => references.extra.enabling.parent(key)?,
        // Its cell is not loaded any more.
        None => {
            let kept = world.cells.kept().find(|kept| kept.reference.id() == id)?;
            EnableParent::from(kept.origin.as_ref()?.thing.enable_parent()?)
        }
    };
    let parent = references.get(references.key(link.parent.id)?)?;
    Some(parent.is_disabled() != (link.flags & EnableParent::IS_OPPOSITE != 0))
}

/// What belongs to no form goes into the world and comes out again.
#[test]
#[ignore = "needs saves and plugins of the game"]
fn parts_go_into_the_world_and_back() {
    for data in saves() {
        let mut save = Contents::read(&data);
        let plugins = Plugins::of(&save.save);

        let PartContents::Statistics(saved) = save.part(Part::Statistics) else { panic!("another part") };
        let mut statistics = Statistics::default();
        statistics.load(&saved);
        same_part(&mut save, &PartContents::Statistics(statistics.saved()));

        let PartContents::Weather(saved) = save.part(Part::Weather) else { panic!("another part") };
        let hour = saved.sky.hour;
        let (course, rest) = SkyRest::load(*saved);
        assert!(course.climate.and_then(|climate| plugins.forms.get(climate)).is_some(), "no climate");
        same_part(&mut save, &PartContents::Weather(Box::new(rest.saved(&course, hour))));

        let mut world = World::load(&save);
        let position = world.player.position;
        world.player.update(&world.cells, position);
        same_part(&mut save, &PartContents::PlayerLocation(world.player.saved()));
        let (around, middle) = (world.player.world, world.player.middle);
        same_part(&mut save, &PartContents::Cells(world.saved_cells.saved_around(around, middle, 5)));
    }
}

fn same_part(save: &mut Contents<'_>, ours: &PartContents) {
    let (theirs, part) = (save.bytes(ours.part()), ours.part());
    assert!(save.write(ours) == theirs, "other bytes for {part:?}: {ours:?} and not {:?}", save.part(part));
}

/// The values of global variables are those of the save.
#[test]
#[ignore = "needs saves and plugins of the game"]
fn globals_go_into_the_game_and_back() {
    /// The flag of a variable that never changes.
    const IS_CONSTANT: u32 = 1 << 6;
    /// A variable that is constant, or not there, in another version of the plugins than these.
    const OF_OTHER_VERSION: FormId = FormId(0x0024_a0db);

    let mut same_bytes = 0;
    for data in saves() {
        let mut save = Contents::read(&data);
        let plugins = Plugins::of(&save.save);
        let records = &plugins.forms.globals;
        let PartContents::Globals(saved) = save.part(Part::Globals) else { panic!("another part") };
        let mut calendar = Calendar::new(&plugins.forms);
        let globals = Globals::load(&saved, &mut calendar, &plugins.forms);
        let ours = globals.saved(&calendar, &plugins.forms);
        for value in &ours.values {
            let asked = globals.get(Link::new(value.global), &calendar, &plugins.forms);
            assert_eq!(asked.map(f32::to_bits), Some(value.value.to_bits()));
        }
        let PartContents::Weather(weather) = save.part(Part::Weather) else { panic!("another part") };
        assert!((weather.sky.hour - calendar.hour).abs() < 0.01, "{} and {}", weather.sky.hour, calendar.hour);

        // Plugins that are not there have some of their own, and let some change that are constant without them.
        let by_number = |values: &[GlobalValue]| -> BTreeMap<FormId, u32> {
            values.iter().map(|value| (value.global, value.value.to_bits())).collect()
        };
        let (mut theirs, mut ours_by_number) = (by_number(&saved.values), by_number(&ours.values));
        let has_others = save.save.plugins.len() > OFFICIAL.len() || !save.save.small_plugins.is_empty();
        theirs.retain(|id, _| {
            let of_others = records.get(*id).map_or(id.0 > 0x7ff, |global| global.flags & IS_CONSTANT != 0);
            assert!(!of_others || has_others, "{id:?}");
            !of_others
        });
        if !theirs.contains_key(&OF_OTHER_VERSION) {
            ours_by_number.remove(&OF_OTHER_VERSION);
        }
        let as_recorded = |id, value| records.get(id).is_some_and(|global| global.data.value.to_bits() == value);
        let changed = theirs.iter().filter(|&(&id, &value)| !as_recorded(id, value)).count();
        println!("{} of {} globals, {changed} changed", theirs.len(), saved.values.len());
        assert!(changed > 10);
        assert_eq!(ours_by_number, theirs);

        if !has_others {
            same_part(&mut save, &PartContents::Globals(ours));
            same_bytes += 1;
        }
    }
    // With only plugins that are there, the order is the same too.
    assert!(same_bytes > 0);
}

/// Changed cells go into the world and come out again.
#[test]
#[ignore = "needs saves and plugins of the game"]
fn cells_go_into_the_world_and_back() {
    for data in saves() {
        let mut save = Contents::read(&data);
        let world = World::load(&save);
        let mut worlds: Vec<_> = save.save.world_numbers.iter().copied().map(FormId).collect();
        let before = worlds.clone();
        let ours = world.saved_cells.saved(&world.cells, &world.plugins.forms, &mut worlds);
        assert_eq!(worlds, before);
        let theirs = save.forms(&[b"CELL"]);
        let mut theirs: BTreeMap<_, _> =
            theirs.into_iter().map(|(id, changes, _, data)| (id, (changes, data))).collect();
        println!("{} cells", theirs.len());
        for cell in ours {
            let Some((changes, data)) = theirs.remove(&cell.id) else { panic!("{cell:?} is new") };
            assert_eq!(cell.changes.bits(), changes, "{cell:?}");
            let mut writer = Writer::new(&mut save.numbers);
            ChangedForm::Cell(cell.contents.clone()).write(&mut writer);
            assert!(writer.finish() == data, "other bytes for {cell:?}");
        }
        assert_eq!(theirs.len(), 0, "{:?} are missing", theirs.keys());

        let ours = world.saved_zones.saved(&world.cells.zones);
        let here = world.cells.zones.here();
        let theirs = save.forms(&[b"ECZN"]);
        println!("{} areas with enemies", theirs.len());
        for (id, changes, _, data) in &theirs {
            let ours = ours.iter().find(|zone| zone.id == *id).unwrap();
            assert_eq!(ours.changes.bits(), *changes, "{ours:?}");
            let mut writer = Writer::new(&mut save.numbers);
            ChangedForm::EncounterZone(ours.contents.clone()).write(&mut writer);
            assert!(writer.finish() == *data, "other bytes for {ours:?}");
        }
        // The player may have come into one while the cells were loaded.
        let mut new = ours.iter().filter(|ours| !theirs.iter().any(|(id, ..)| *id == ours.id));
        assert!(new.all(|zone| here.is_some_and(|here| here.id == zone.id)), "more areas than the save has");
    }
}

/// All that anybody carries goes into the rules of the game and comes out again.
#[test]
#[ignore = "needs saves of the game"]
fn inventories_go_into_the_game_and_back() {
    for data in saves() {
        let save = Contents::read(&data);
        let (mut stacks, mut kinds) = (0, BTreeMap::<u8, usize>::new());
        for (SavedReference { id, contents, .. }, _) in save.references() {
            let reference = match contents {
                ChangedForm::Object(object) => object.reference,
                ChangedForm::Actor(actor) => actor.reference,
                other => panic!("{other:?} is no reference"),
            };
            let Some(theirs) = reference.inventory else { continue };
            for stack in theirs.0.iter().flat_map(|item| &item.stacks.0) {
                stacks += 1;
                stack.extra.iter().for_each(|extra| *kinds.entry(extra.number()).or_default() += 1);
            }
            let (inventory, rest) = SavedInventory::load(theirs.clone(), &save.plugins);
            assert_eq!(rest.saved(&inventory, id), theirs, "what {id:?} has");
        }
        println!("{stacks} stacks with these kinds of extra data: {kinds:x?}");
        assert!(stacks > 500);
    }
}

/// The game, with an object for the save that it loads.
struct Original {
    game: MutexGuard<'static, Game>,
    /// The `BGSSaveLoadGame` and the `BGSSaveLoadManager`, which functions ask about the state of loading.
    _objects: [Box<Memory>; 2],
}

/// The version of the layout that the last versions of the game write.
const LAYOUT: u8 = 68;

impl Original {
    fn new() -> Self {
        /// `pSaveLoadGame` and `pSaveLoadManager`.
        const SAVE: usize = 0x1_45a7_3360;
        const MANAGER: usize = 0x1_45a7_35c8;
        /// Where a `BGSSaveLoadGame` has the version of the layout.
        const LAYOUT_OF_SAVE: usize = 0x364;

        let game = game();
        let (mut save, manager) = (Memory::new(), Memory::new());
        // SAFETY: the constructor fills an object that is large enough. Both stay as long as the game is used.
        unsafe {
            game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_40cd_b990)(&raw const *save);
            game.global::<*const Memory>(SAVE).write(&raw const *save);
            game.global::<*const Memory>(MANAGER).write(&raw const *manager);
        }
        save.set(LAYOUT_OF_SAVE, LAYOUT);
        Self { game, _objects: [save, manager] }
    }

    /// Lets a `LoadGame` of the game read these bytes for an object that is at an address. All of them have to be read.
    fn load(&self, function: usize, object: usize, changes: u32, data: &[u8]) {
        /// Where a `BGSLoadFormBuffer` has its position, and the bits of the form.
        const POSITION: usize = 0x24;
        const CHANGES: usize = 0x40;
        const LAYOUT_OF_FORM: usize = 0x4b;
        let mut buffer = Memory::new();
        // SAFETY: the constructor fills an object that is large enough, and the signature is that of each `LoadGame`.
        // The buffer has the data and its length.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4012_3f00)(&raw mut *buffer);
            buffer.set(0x08, data.as_ptr());
            buffer.set(0x20, data.len() as u32);
            buffer.set(CHANGES, changes);
            buffer.set(LAYOUT_OF_FORM, LAYOUT);
            self.game.function::<unsafe extern "win64" fn(usize, *mut Memory)>(function)(object, &raw mut *buffer);
        }
        assert_eq!(buffer.get::<u32>(POSITION) as usize, data.len(), "the game read another number of bytes");
    }

    /// The bytes that a `SaveGame` of the game writes about an object.
    fn save(&self, function: usize, object: usize, changes: u32) -> Vec<u8> {
        /// Where a `BGSSaveFormBuffer` has the bits of the form.
        const CHANGES: usize = 0x1b;
        let bytes = vec![0_u8; 0x1000];
        let mut buffer = Memory::new();
        // SAFETY: as above. The buffer has more room than is needed, so the game does not look for more.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_40d0_9300)(&raw mut *buffer);
            buffer.set(0x08, bytes.as_ptr());
            buffer.set(0x10, bytes.len() as u32);
            buffer.set(0x14, 0_u32);
            buffer.set(CHANGES, changes);
            self.game.function::<unsafe extern "win64" fn(usize, *mut Memory)>(function)(object, &raw mut *buffer);
            let length = buffer.get::<u32>(0x14) as usize;
            std::slice::from_raw_parts(buffer.get::<*const u8>(0x08), length).to_vec()
        }
    }

    /// Makes a list of extra data that is empty.
    fn extra_data(&self) -> usize {
        let list = Box::leak(Memory::new()).address();
        // SAFETY: the constructor of `ExtraDataList`, which fills an object that is large enough.
        unsafe { self.game.function::<unsafe extern "win64" fn(usize)>(0x1_4008_0750)(list) };
        list
    }
}

/// `ExtraDataList::LoadGame` and `SaveGame`.
const LOAD_EXTRA: usize = 0x1_4009_d540;
const SAVE_EXTRA: usize = 0x1_4009_bfa0;

/// Somebody of a plugin with these changes, of whom nothing is said but this extra data.
fn somebody(id: FormId, changes: ReferenceChanges, extra: Option<Vec<Extra>>) -> SavedReference {
    let last = LastThought { hour: -1.0, day: 0 };
    let actor = ChangedActor {
        place: ChangedPlace { place: None, physics: None },
        attention: None,
        flags: 0,
        reference: ChangedReference { extra, ..ChangedReference::default() },
        actor: Some(OnlyActor::Thinking { last, unread: Vec::new() }),
    };
    SavedReference { id, changes, contents: ChangedForm::Actor(Box::new(actor)) }
}

/// A list of extra data as a save has it.
fn list_bytes(extra: Vec<Extra>) -> Vec<u8> {
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    let reference = ChangedReference { extra: Some(extra), ..ChangedReference::default() };
    let place = ChangedPlace { place: None, physics: None };
    ChangedForm::Object(Box::new(ChangedObject { place, reference })).write(&mut writer);
    writer.finish()
}

fn read_list(data: &[u8]) -> Vec<Extra> {
    let numbers = FormNumbers::default();
    let reader = Reader::new(data, &numbers, LAYOUT);
    ChangedObject::read(FormId(0x0100_0800), ReferenceChanges::GAME_ONLY, reader).unwrap().reference.extra.unwrap()
}

/// Extra data without forms, as the game finds none in this test. Each kind is there once at most.
fn some_extra(name_flags: u16, random: &mut Random) -> Vec<Extra> {
    let mut number = || random.between(0.01, 0.99);
    let [health, charge, time] = [number(), number(), number() * 100.0];
    let mut word = || random.below(1000);
    let [count, rounds, rank, tries, list, outfit, level] = [(); 7].map(|()| word());
    let answers = [None, Some(true), Some(false)];
    let [essential, protected] = [(); 2].map(|()| Override(answers[random.below(3) as usize]));
    let name = ["Lucky", "Old Faithful", "x"][random.below(3) as usize];
    let all = [
        Extra::Count(2 + count as u16),
        Extra::Health(health),
        Extra::Charge(charge),
        Extra::TimeLeft(time),
        Extra::Ammo(rounds),
        Extra::LeveledItem(1 + list),
        Extra::Outfit(FormId(1 + outfit)),
        Extra::Favorite(random.below(12) as i8 - 1),
        Extra::NotWearable(()),
        Extra::OwnerRank(rank as i32 - 500),
        Extra::ModRank(1 + tries),
        Extra::Lock(Lock { level: level as u8, flags: random.below(8) as u8, key: FormId(0), tries }),
        Extra::Ghost(true),
        Extra::Teleport(Teleport {
            position: [charge, time, health],
            angles: [health, charge, time],
            flags: random.below(8) as u8,
            door: FormId(0),
        }),
        Extra::Name(ChangedName {
            source: NameSource::Given(Text(name.as_bytes().into())),
            flags: name_flags,
            replacements: Vec::new(),
        }),
    ];
    let mut chosen: Vec<_> = all.into_iter().filter(|_| random.below(2) == 0).collect();
    if (essential, protected) != (Override(None), Override(None)) {
        chosen.push(Extra::Essential(Essential { is_essential: essential, is_protected: protected }));
    }
    // In any order.
    for place in (1..chosen.len()).rev() {
        chosen.swap(place, random.below(place as u32 + 1) as usize);
    }
    chosen
}

/// Two saves are loaded one after the other, and then somebody saves: the game and the world have the same extra data
/// each time. What the second save could say and does not is gone in both.
#[test]
#[ignore = "needs the game's executable"]
fn extra_data_changes_as_in_the_game() {
    const SOMEBODY: FormId = FormId(0x0000_0900);
    let original = Original::new();
    let order = LoadOrder::new(vec![found("Fallout4.esm")], &[], "").unwrap();
    let plugins = SavedPlugins::new(&[b"Fallout4.esm"], &[], &order);
    let forms = Forms::default();
    let mut random = Random::new(7);
    let (mut saved_kinds, mut gone, mut stayed) = (BTreeMap::<u8, usize>::new(), 0, 0);
    for _ in 0..3000 {
        let list = original.extra_data();
        let (mut cells, mut references) = (Cells::default(), References::default());
        let key = references.add(Reference::actor(SOMEBODY)).unwrap();
        let mut before = Vec::new();
        // The game adds the bits of a name to those that were there. It takes the name away before it loads another save.
        let name_flags = random.below(2) as u16;
        for _ in 0..3 {
            let changes = ReferenceChanges::from_bits_retain(random.below(u32::MAX) & random.below(u32::MAX));
            // Inventories and blocks would need their part.
            let changes = changes & WITH_EXTRA | ReferenceChanges::GAME_ONLY;
            // A save only has what its changes ask for.
            let mut extra = some_extra(name_flags, &mut random);
            extra.retain(|extra| extra.changes() & changes.bits() != 0);
            original.load(LOAD_EXTRA, list, changes.bits(), &list_bytes(extra.clone()));

            let clock = Clock { hours: 1, is_cleared: &|_| false, factors: None };
            let game = &mut cells::Game { references: &mut references, forms: &forms, clock };
            let mut loading = Loading { cells: &mut cells, game, sky: &[], plugins: &plugins };
            let (saved, changed) = SavedReferences::load([somebody(SOMEBODY, changes, Some(extra))], &mut loading);
            assert_eq!(changed, [key]);

            // All that there is, and then only what these changes ask for.
            for changes in [ReferenceChanges::all(), changes] {
                let mut theirs = read_list(&original.save(SAVE_EXTRA, list, changes.bits()));
                references.get_mut(key).unwrap().changes = changes - NEEDS_MORE;
                let ours = saved.saved(&cells, &references, |_| None).references.remove(0);
                let ChangedForm::Actor(ours) = ours.contents else { panic!("no actor") };
                let mut ours = ours.reference.extra.unwrap();
                ours.sort_by_key(Extra::number);
                theirs.sort_by_key(Extra::number);
                assert_eq!(ours, theirs, "{changes:?}");
                theirs.iter().for_each(|extra| *saved_kinds.entry(extra.number()).or_default() += 1);
                if changes == ReferenceChanges::all() {
                    let kinds: Vec<_> = theirs.iter().map(Extra::number).collect();
                    gone += before.iter().filter(|kind| !kinds.contains(kind)).count();
                    stayed += before.iter().filter(|kind| kinds.contains(kind)).count();
                    before = kinds;
                }
            }
            references.get_mut(key).unwrap().changes = changes;
        }
    }
    println!("{gone} things were gone and {stayed} stayed; saved: {saved_kinds:x?}");
    assert!(gone > 1000 && stayed > 1000);
    assert!(saved_kinds.len() > 13 && saved_kinds.values().all(|&count| count > 100), "{saved_kinds:x?}");
}

/// The changes that say something about extra data. What items have is saved for people too, as the same bit says whether
/// they live.
const WITH_EXTRA: ReferenceChanges = ACTOR_EXTRA.union(ReferenceChanges::from_bits_retain(ObjectChanges::ITEM.bits()));

/// Changes that need something that nobody has here.
const NEEDS_MORE: ReferenceChanges = ReferenceChanges::INVENTORY
    .union(ReferenceChanges::LEVELED_INVENTORY)
    .union(ReferenceChanges::MOVED)
    .union(ReferenceChanges::MOVED_BY_PHYSICS)
    .union(ReferenceChanges::ANIMATION)
    .union(ReferenceChanges::CELL)
    .union(ReferenceChanges::PROMOTED);

/// A plugin that is only known by its name.
fn found(name: &str) -> Found {
    Found {
        name: name.to_owned(),
        written: SystemTime::UNIX_EPOCH,
        header: Header { version: 1.0, ..Header::default() },
    }
}

/// What a script says about who can be killed is in the next save, also if it is a no.
#[test]
#[ignore = "needs the game's executable"]
fn a_no_is_not_a_yes() {
    /// `ExtraDataList::OverrideEssential` and `OverrideProtected`.
    const OVERRIDES: [usize; 2] = [0x1_4009_b980, 0x1_4009_ba30];
    let original = Original::new();
    for (essential, protected) in [(None, Some(false)), (Some(false), None), (Some(true), Some(false))] {
        let list = original.extra_data();
        for (function, answer) in OVERRIDES.into_iter().zip([essential, protected]) {
            if let Some(answer) = answer {
                // SAFETY: the signature of both.
                unsafe { original.game.function::<unsafe extern "win64" fn(usize, bool)>(function)(list, answer) };
            }
        }
        let data = original.save(SAVE_EXTRA, list, ReferenceChanges::GAME_ONLY.bits());
        let expected = Essential { is_essential: Override(essential), is_protected: Override(protected) };
        assert_eq!(read_list(&data), [Extra::Essential(expected.clone())]);
        assert_eq!(list_bytes(vec![Extra::Essential(expected)]), data);
    }
}

/// Which flags of a form a save changes, for references and for cells.
#[test]
#[ignore = "needs the game's executable"]
fn the_same_flags_change() {
    /// `TESForm::LoadGame`, and that of cells and their `SaveGame`.
    const LOAD_FORM: usize = 0x1_4015_2a90;
    const LOAD_CELL: usize = 0x1_403c_0ae0;
    const SAVE_CELL: usize = 0x1_403c_0a00;
    /// Where a form has the flags of its record, and a cell its own.
    const FLAGS: usize = 0x10;
    const CELL_FLAGS: usize = 0x40;

    let original = Original::new();
    let plugins = SavedPlugins::default();
    let mut random = Random::new(3);
    let object = original.game.create_form(Tag(*b"REFR")).unwrap();
    let cell = original.game.create_form(Tag(*b"CELL")).unwrap();
    for _ in 0..2000 {
        // What is deleted leaves the world, and what is always there is not a matter of the save alone.
        let [old, saved] = [(); 2].map(|()| random.below(u32::MAX) & !Record::DELETED);
        let changes = ReferenceChanges::FORM_FLAGS;
        // SAFETY: the flags of a form are there.
        unsafe { ((object.address + FLAGS) as *mut u32).write(old) };
        original.load(LOAD_FORM, object.address, changes.bits(), &[&saved.to_le_bytes()[..], &[0; 2]].concat());

        let (mut cells, mut references) = (Cells::default(), References::default());
        let mut reference = Reference::object(FormId(0x900));
        reference.flags = old;
        let key = references.add(reference).unwrap();
        let clock = Clock { hours: 1, is_cleared: &|_| false, factors: None };
        let game = &mut cells::Game { references: &mut references, forms: &Forms::default(), clock };
        let form_flags = Some(FormFlags { record: saved, game: 0 });
        let place = ChangedPlace { place: None, physics: None };
        let reference = ChangedReference { form_flags, ..ChangedReference::default() };
        let contents = ChangedForm::Object(Box::new(ChangedObject { place, reference }));
        let saved = SavedReference { id: FormId(0x900), changes, contents };
        SavedReferences::load([saved], &mut Loading { cells: &mut cells, game, sky: &[], plugins: &plugins });
        // SAFETY: as above.
        assert_eq!(references.get(key).unwrap().flags, unsafe { object.get::<u32>(FLAGS) });

        // A cell, whose flags are in two places of the game.
        let [old, saved] = [(); 2].map(|()| random.below(u32::MAX) as u16);
        let forms = forms_with_cell(FormId(0x901), old);
        let old = forms.cells.get(FormId(0x901)).unwrap().data.flags;
        // SAFETY: the flags of a cell are there.
        unsafe { ((cell.address + CELL_FLAGS) as *mut u16).write(old) };
        original.load(LOAD_CELL, cell.address, CellChanges::FLAGS.bits(), &saved.to_le_bytes());
        let mut cells = Cells::default();
        let contents = ChangedCell { flags: Some(CellFlags::from_bits_retain(saved)), ..ChangedCell::default() };
        let saved = SavedCell { id: FormId(0x901), changes: CellChanges::FLAGS, contents };
        let mut saved_cells = SavedCells::default();
        saved_cells.load([saved], &mut cells.states, &forms);
        let ours = cells.states.get(Link::new(FormId(0x901))).unwrap().flags;
        // SAFETY: as above.
        assert_eq!(ours, unsafe { cell.get::<u16>(CELL_FLAGS) });
        let theirs = original.save(SAVE_CELL, cell.address, CellChanges::FLAGS.bits());
        let ours = saved_cells.saved(&cells, &forms, &mut Vec::new());
        assert_eq!(ours[0].contents.flags.unwrap().bits().to_le_bytes(), *theirs);
    }
}

/// A plugin with a cell that has these flags.
fn forms_with_cell(id: FormId, flags: u16) -> Forms {
    let record = |tag: &[u8; 4], id: u32, data: &[u8]| {
        let size = (data.len() as u32).to_le_bytes();
        [&tag[..], &size, &[0; 4], &id.to_le_bytes(), &[0; 4], &131_u16.to_le_bytes(), &[0; 2], data].concat()
    };
    let field = |tag: &[u8; 4], data: &[u8]| [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat();
    let cell = record(b"CELL", id.0, &field(b"DATA", &flags.to_le_bytes()));
    let header = field(b"HEDR", &[&1.0_f32.to_le_bytes()[..], &[0; 8]].concat());
    let size = (cell.len() as u32 + 24).to_le_bytes();
    let group = [b"GRUP", &size[..], b"CELL", &[0; 12], &cell].concat();
    let data = [record(b"TES4", 0, &header), group].concat();
    let order = LoadOrder::new(vec![found("Fallout4.esm")], &[], "").unwrap();
    let mut forms = Forms::default();
    forms.load(&order.plugins()[0], &data, None).unwrap();
    forms
}

/// The numbers of the weather mean the same in the game's `Sky`, and it writes the same bytes.
#[test]
#[ignore = "needs the game's executable"]
fn the_sky_is_loaded_and_saved_alike() {
    /// `Sky::LoadGame` and `SaveGame`.
    const LOAD: usize = 0x1_4065_4d70;
    const SAVE: usize = 0x1_4065_4a90;
    /// Fields of a `Sky`, as `tests/sky` uses them too.
    const HOUR: usize = 0x358;
    const BEGAN: usize = 0x35c;
    const PROGRESS: usize = 0x360;
    const HURRIED_FROM: usize = 0x390;
    const FLAGS: usize = 0x394;
    /// Flags: something new, set from outside, hurried, at once, and to choose again.
    const MEANINGS: [u32; 5] = [1, 1 << 1, 1 << 3, 1 << 4, 1 << 21];
    /// Two weathers are there. Here there is none, as the game finds no forms.
    const IS_CHANGING: u32 = 1 << 22;

    let original = Original::new();
    let mut random = Random::new(5);
    for _ in 0..500 {
        let flags = random.below(u32::MAX) & !IS_CHANGING;
        let mut number = || random.between(0.0, 24.0);
        let hurried_from = if flags & MEANINGS[2] == 0 { 0.0 } else { number() };
        let sky = Sky {
            climate: FormId(0),
            weather: FormId(0),
            last_weather: FormId(0),
            default_weather: FormId(0),
            forced_weather: FormId(0),
            region: FormId(0),
            hour: number(),
            last_update: number(),
            transition: number(),
            flags,
            acceleration_start: hurried_from,
            water_fog: [(); 3].map(|()| number()),
            fog_height: number(),
            fog_power: number(),
            mode: 3,
        };
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        let saved = Weather { sky, effect: None, last_effect: None };
        PartContents::Weather(Box::new(saved.clone())).write(&mut writer);
        let data = writer.finish();

        let theirs = Memory::new();
        original.load(LOAD, theirs.address(), 0, &data);
        let (ours, rest) = SkyRest::load(saved);
        let their_flags: u32 = theirs.get(FLAGS);
        let meanings =
            [ours.is_new, ours.was_set, ours.hurried_from.is_some(), ours.changes_at_once, ours.chooses_again];
        assert_eq!(meanings, MEANINGS.map(|bit| their_flags & bit != 0));
        let numbers = [ours.began, ours.progress, ours.hurried_from.unwrap_or(0.0)];
        assert_eq!(numbers, [BEGAN, PROGRESS, HURRIED_FROM].map(|field| theirs.get::<f32>(field)));

        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        PartContents::Weather(Box::new(rest.saved(&ours, theirs.get(HOUR)))).write(&mut writer);
        assert_eq!(writer.finish(), data);
        assert_eq!(original.save(SAVE, theirs.address(), 0), data);
    }
}
