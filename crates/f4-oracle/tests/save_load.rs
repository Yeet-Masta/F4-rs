//! What a save says goes into the running world and comes out of it again: the owner's saves give the same bytes, and the
//! game's own functions make the same of made-up data.

use std::{
    collections::BTreeMap,
    env, fs,
    fs::File,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::SystemTime,
};

use f4_formats::{
    plugin::{self, Header},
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
use f4_oracle::data;
use f4_save::{
    ChangedForm, FormNumbers, Part, PartContents, Reader, ReferenceChanges, SavedPlugins, Writer,
    cell::{CellChanges, SkyCell},
    location::EncounterZoneChanges,
    quest::GlobalValue,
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
    forms: Forms,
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
        Self { forms, records: Arc::new(records) }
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
            let Some(f4_save::reference::Place::Near(position)) = place else { continue };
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
    for data in saves() {
        let mut save = Contents::read(&data);
        let mut world = World::load(&save);
        let before = world.changed;
        let following = compare(&mut save, &world);
        // To places where something waits, and back.
        let visited = world.visit_places_that_wait(&save);
        let place = world.player;
        world.go(&save.plugins, |cells, game| place.enter(cells, game));
        println!(
            "{visited} places, {before} of {} references changed at once, and {} at the end; {following} follow others",
            save.references().len(),
            world.changed
        );
        assert!(visited > 2 && world.changed > before + 20, "nothing waited for its cell");
        assert!(following < 10, "{following} are not as the save says");
        compare(&mut save, &world);
    }
}

/// The world gives the same bytes as the save had, but for references that are only there with others: as in the
/// original (`TESObjectREFR::InitLoadGame`), these follow the others when a save is loaded, whatever it says. Gives how many
/// of them were not as the save said.
fn compare(save: &mut Contents<'_>, world: &World) -> usize {
    let references = world.saved_references.saved(&world.cells, &world.references, |_| None);
    assert_eq!(references.left_out, []);
    let mut ours: BTreeMap<_, _> = references.references.into_iter().map(|form| (form.id, form)).collect();
    let (mut wrong, mut following) = (Vec::new(), 0);
    for (theirs, data) in save.references() {
        let Some(mut ours) = ours.remove(&theirs.id) else {
            wrong.push(format!("{theirs:?} is missing"));
            continue;
        };
        if let (Some(ours), Some(theirs_flags)) = (flags(&mut ours.contents), flags(&mut theirs.contents.clone()))
            && *ours ^ *theirs_flags == Reference::DISABLED
        {
            assert_eq!(Some(*ours & Reference::DISABLED != 0), is_parent_disabled(theirs.id, world), "{:?}", theirs.id);
            following += 1;
            *ours = *theirs_flags;
        }
        let mut writer = Writer::new(&mut save.numbers);
        ours.contents.write(&mut writer);
        if ours.changes != theirs.changes || writer.finish() != data {
            wrong.push(format!("{theirs:?}\n became {ours:?}"));
        }
    }
    wrong.extend(ours.keys().map(|id| format!("{id:?} is new")));
    assert!(wrong.is_empty(), "{} are different, such as {}", wrong.len(), wrong[0]);
    following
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
