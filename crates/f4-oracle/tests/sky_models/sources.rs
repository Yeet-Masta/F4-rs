//! Where things have the color of their light from, and which color that is.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    ffi::c_void,
    fs, thread,
    time::SystemTime,
};

use f4_core::random::Random;
use f4_formats::plugin::{self, Fields, Group, GroupKind, Item, Items, Tag};
use f4_forms::{
    FormType, Forms, Link,
    form::FormId,
    global::Global,
    light::Light,
    load_order::{Found, LoadOrder, Plugin},
    placed::PlacedObject,
    region::Region,
    weather::{SkyColor, Weather},
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
    shading::{Memory, nothing},
};
use f4_scene::sky::{FlashSettings, LightSource, LitFromOutside, RegionWeathers, Sky, SkyModels};
use glam::Vec3;

use crate::{
    Functions, LIGHT, MOVING_STATIC, SKY, SOURCE, STATIC, THINGS, TYPE, functions, moment, prepare, records::Records,
    thing,
};

/// Where a region has the weather that it has now, and where regions and lights have the color that they give others.
const REGION_WEATHER: usize = 0x38;
const REGION_COLOR: usize = 0x40;
const LIGHT_COLOR: usize = 0x1a0;
/// The color of a light in its record.
const OWN_COLOR: usize = 0x150;
/// Where a cell has what it only has while it is loaded.
const LOADED: usize = 0xd0;
/// The place of the two tables in that: what has a source, and lamps.
const TABLES: [usize; 2] = [0, 0x30];
/// What the sky gives its models.
const SKY_MODELS: usize = 0x144;
/// Where the test keeps the address of the light that a lamp makes.
const LAMP: usize = 0x800;
const LAMP_COLOR: usize = 0x12c;

/// What the game did with something that it put into a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Noted {
    /// The address of the color that it gave to its parts.
    color: Option<usize>,
    /// The table that it came into, with the value that it has there.
    table: Option<(usize, usize)>,
    belongs_to_sky: bool,
}

thread_local! {
    static NOTED: RefCell<Noted> = RefCell::default();
    static HAS_PARTS: RefCell<bool> = RefCell::default();
}

/// Stands for `ExtraDataList::GetEmittanceSource`. The list is the source itself here.
extern "win64" fn source(list: usize) -> usize {
    list
}

/// Stands for `FindEmittanceProperty`, which looks for parts with the flag.
extern "win64" fn has_parts(_: usize) -> bool {
    HAS_PARTS.with_borrow(|has| *has)
}

/// Stands for `BSShaderManager::SetExternalEmittanceRecurse`.
extern "win64" fn give_color(_: usize, color: usize) {
    NOTED.with_borrow_mut(|noted| noted.color = Some(color));
}

/// Stands for `Sky::AddSkyStaticReference`.
extern "win64" fn add_to_sky(_: usize, _: usize) {
    NOTED.with_borrow_mut(|noted| noted.belongs_to_sky = true);
}

/// Stands for the functions that put something into a table.
unsafe extern "win64" fn put(table: usize, _: usize, _: u32, _: usize, value: *const usize, _: usize) -> bool {
    // SAFETY: the game gives the place of the value.
    NOTED.with_borrow_mut(|noted| noted.table = Some((table, unsafe { *value })));
    true
}

/// Stands for `TESObjectREFR::GetLight`.
unsafe extern "win64" fn light_of(lamp: usize, found: *mut usize) -> bool {
    /// Where a light counts how often it is used.
    const USES: usize = 0x8;
    // SAFETY: the test keeps the address there, and the game gives a place for it. The light has room for the count.
    unsafe {
        let light = *((lamp + LAMP) as *const usize);
        ((light + USES) as *mut u32).write(100);
        *found = light;
    }
    true
}

/// A plugin with its contents.
struct Loaded {
    plugin: Plugin,
    contents: Vec<u8>,
}

/// The plugins that [`Records`] reads.
const PLUGINS: [&str; 3] = ["Fallout4.esm", "DLCCoast.esm", "DLCNukaWorld.esm"];
/// Those that it does not.
const SMALLER_PLUGINS: [&str; 4] = ["DLCRobot.esm", "DLCworkshop01.esm", "DLCworkshop02.esm", "DLCworkshop03.esm"];

/// Reads plugins, and puts them in their order.
fn plugins(names: &[&str]) -> Vec<Loaded> {
    let mut contents: HashMap<_, _> =
        names.iter().map(|&name| (name.to_owned(), fs::read(data::folder().join(name)).unwrap())).collect();
    let found = contents.iter().map(|(name, contents)| Found {
        name: name.clone(),
        written: SystemTime::UNIX_EPOCH,
        header: plugin::read(contents).unwrap().0,
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let plugins = order.plugins().iter();
    plugins.map(|plugin| Loaded { contents: contents.remove(&plugin.name).unwrap(), plugin: plugin.clone() }).collect()
}

/// Everything that is placed and has a source, as the number of what it is and that of the source.
fn placed_with_source(items: Items<'_>, plugin: &Plugin, all: &mut BTreeMap<(FormId, FormId), usize>) {
    for item in items {
        match item.unwrap() {
            Item::Group(Group { kind: GroupKind::Type(tag), .. }) if ![*b"CELL", *b"WRLD"].contains(&tag.0) => {}
            Item::Group(Group { items, .. }) => placed_with_source(items, plugin, all),
            Item::Record(record) if record.tag == PlacedObject::TAG => {
                let data = record.data().unwrap();
                let (mut object, mut source) = (None, None);
                for field in Fields::new(&data) {
                    let field = field.unwrap();
                    let number = || plugin.form_id(u32::from_le_bytes(field.data[..4].try_into().unwrap()));
                    match &field.tag.0 {
                        b"NAME" => object = Some(number()),
                        b"XEMI" => source = Some(number()),
                        _ => {}
                    }
                }
                if let (Some(object), Some(source)) = (object, source) {
                    *all.entry((object, source)).or_default() += 1;
                }
            }
            Item::Record(_) => {}
        }
    }
}

/// How often each thing is placed with each source in some plugins.
fn all_placed_with_source(plugins: &[Loaded]) -> BTreeMap<(FormId, FormId), usize> {
    let mut all: BTreeMap<_, usize> = BTreeMap::new();
    thread::scope(|scope| {
        let of_plugin = |Loaded { plugin, contents }: &Loaded| {
            let mut all = BTreeMap::new();
            placed_with_source(plugin::read(contents).unwrap().1, plugin, &mut all);
            all
        };
        let parts: Vec<_> = plugins.iter().map(|plugin| scope.spawn(move || of_plugin(plugin))).collect();
        for (pair, count) in parts.into_iter().flat_map(|part| part.join().unwrap()) {
            *all.entry(pair).or_default() += count;
        }
    });
    all
}

/// A plugin that only has the groups of these types, as reading all of it takes long.
fn only(contents: &[u8], tags: &[Tag]) -> Vec<u8> {
    const HEAD: usize = 24;
    // The size of a record is without its head, and that of a group with it.
    let size = |place: usize| u32::from_le_bytes(contents[place + 4..place + 8].try_into().unwrap()) as usize;
    let mut place = HEAD + size(0);
    let mut kept = contents[..place].to_vec();
    while place < contents.len() {
        let group = &contents[place..place + size(place)];
        if tags.iter().any(|tag| group[8..12] == tag.0) {
            kept.extend(group);
        }
        place += group.len();
    }
    kept
}

/// Adds the lights of the plugins to our forms, and lets the game read those that are `wanted`.
fn read_lights(game: &Game, records: &mut Records, plugins: &[Loaded], wanted: &[FormId]) -> HashMap<FormId, GameForm> {
    let mut originals = HashMap::new();
    for Loaded { plugin, contents } in plugins {
        let only_lights = only(contents, &[Light::TAG]);
        records.forms.load(plugin, &only_lights, None).unwrap();
        for group in plugin::read(&only_lights).unwrap().1 {
            let Item::Group(Group { items, .. }) = group.unwrap() else { continue };
            for item in items {
                let Item::Record(record) = item.unwrap() else { continue };
                let id = plugin.form_id(record.id);
                if wanted.contains(&id) {
                    let data = record.data().unwrap();
                    originals.insert(id, game.load_form_with(Light::TAG, record.flags, record.version, &data));
                }
            }
        }
    }
    originals
}

/// The parts of the game that are not here.
fn replace(game: &mut Game) {
    prepare(game);
    // SAFETY: the signatures of what the functions stand for. What does nothing switches things in a cell.
    unsafe {
        for (address, function) in [
            (0x1400905d0, source as *const c_void),
            (0x1404834a0, has_parts as *const c_void),
            (0x1427d6160, give_color as *const c_void),
            (0x1403f8b20, light_of as *const c_void),
            (0x1403e64e0, put as *const c_void),
            (0x1403e6650, put as *const c_void),
            (0x1403b9e00, nothing as *const c_void),
            (0x1403c2010, nothing as *const c_void),
        ] {
            game.replace(address, function);
        }
    }
}

/// The types of forms that sources have here. The last one gives no light.
const REGION: u8 = 0x3d;
const OTHER: u8 = 0x1e;

/// A thing in the game that stands for one of ours.
struct Placed {
    thing: Box<Memory>,
    _object: Box<Memory>,
    source: Option<Box<Memory>>,
}

impl Placed {
    /// A thing of this type whose source has that type. It can belong to the sky.
    fn new(game: &Game, functions: &Functions, (kind, belongs): (u8, bool), source: Option<u8>) -> Self {
        let mut object = Memory::new();
        object.set(0, functions.as_ptr());
        object.set(TYPE, kind);
        if belongs {
            // SAFETY: the signature of `SetIsSkyObject`, and a form with the functions that it calls.
            unsafe {
                game.function::<unsafe extern "win64" fn(*mut Memory, bool)>(0x1403468d0)(&raw mut *object, true);
            };
        }
        let source = source.map(|kind| {
            let mut source = Memory::new();
            source.set(TYPE, kind);
            source
        });
        let mut thing = thing(object.address(), functions);
        thing.set(SOURCE, source.as_ref().map_or(0, |source| source.address()));
        Self { thing, _object: object, source }
    }

    /// What the game does when it comes into a cell, as `AttachReference3D` has it.
    fn attach(&self, game: &mut Game, cell: &mut Memory, has_parts: bool) -> Noted {
        THINGS.set(HashMap::from([(1, self.thing.address())]));
        HAS_PARTS.set(has_parts);
        NOTED.take();
        // SAFETY: the signatures of `CheckUsesExternalEmittance`, `AddSkyStaticReference` and `AddEmittanceRef`. The
        // stand-ins have all that these read.
        unsafe {
            if game.function::<unsafe extern "win64" fn(*const Memory) -> bool>(0x140480e80)(&raw const *self.thing) {
                game.with_replaced(0x140655d40, add_to_sky as *const c_void, |game| {
                    game.function::<unsafe extern "win64" fn(*mut Memory, *const u32)>(0x1403e1ae0)(cell, &1);
                });
            }
        }
        NOTED.take()
    }

    /// What the game should do by our answer, with the address of its sky and of the part of the cell with its tables.
    fn expected(&self, ours: Option<LitFromOutside>, [sky, loaded]: [usize; 2]) -> Noted {
        let [things, lamps] = TABLES.map(|table| loaded + table + 8);
        let source = self.source.as_ref().map_or(0, |source| source.address());
        let parts = |color| Noted { color: Some(source + color), table: Some((things, source)), belongs_to_sky: false };
        match ours {
            None => Noted::default(),
            Some(LitFromOutside::SkyModel) => {
                Noted { color: Some(sky + SKY_MODELS), table: None, belongs_to_sky: true }
            }
            Some(LitFromOutside::Parts(LightSource::Region(_))) => parts(REGION_COLOR),
            Some(LitFromOutside::Parts(LightSource::Light(_))) => parts(LIGHT_COLOR),
            Some(LitFromOutside::Lamp(_)) => Noted { table: Some((lamps, self.thing.address())), ..Noted::default() },
        }
    }
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn the_same_things_are_lit_from_outside() {
    let mut game = game();
    let mut records = Records::new(&mut game);
    read_lights(&game, &mut records, &plugins(&PLUGINS), &[]);
    replace(&mut game);
    let forms = &records.forms;
    let region = forms.regions.iter().next().unwrap().id;
    let weather = forms.weathers.iter().next().unwrap().id;
    let light = forms.lights.iter().next().unwrap().id;
    let cloud = forms.weathers.iter().flat_map(|weather| weather.data.sky_objects.iter().flatten()).next().unwrap().id;
    let models = SkyModels::new(forms);
    let (functions, sky) = (functions(), Memory::new());
    let [mut cell, loaded] = [(); 2].map(|()| Memory::new());
    cell.set(LOADED, loaded.address());
    // SAFETY: a place for an address. The sky stays until the test is over.
    unsafe { game.global::<usize>(SKY).write(sky.address()) };
    // A weather is nothing that one can place, and stands for a thing that no weather lists.
    let things =
        [(LIGHT, false, light), (STATIC, true, cloud), (STATIC, false, weather), (MOVING_STATIC, false, weather)];
    let sources = [None, Some((REGION, region)), Some((LIGHT, light)), Some((OTHER, weather))];
    for (kind, belongs, object) in things {
        for source in sources {
            let placed = Placed::new(&game, &functions, (kind, belongs), source.map(|(kind, _)| kind));
            for has_parts in [false, true] {
                let theirs = placed.attach(&mut game, &mut cell, has_parts);
                let source_of_ours = source.map(|(_, id)| Link::new(id));
                let ours = LitFromOutside::new(Link::new(object), has_parts, source_of_ours, &models, forms);
                // The game gives white light to lamps with something else for a source, which changes nothing.
                let is_white = kind == LIGHT && source == Some((OTHER, weather));
                assert!(!is_white || ours.is_none());
                let expected = if is_white { Some(LitFromOutside::Lamp(None)) } else { ours };
                let expected = placed.expected(expected, [sky.address(), loaded.address()]);
                assert_eq!(expected, theirs, "{kind:x} {source:?} {has_parts} {ours:?}");
            }
        }
    }
    // SAFETY: as above.
    unsafe { game.global::<usize>(SKY).write(0) };
    THINGS.take();
}

/// Lets the game update the colors of a cell. Each table has the address of something by its number.
fn update(game: &Game, tables: [&[(u32, usize)]; 2]) {
    /// Where a table has how many places there are, and where these are.
    const SIZE: usize = 0xc;
    const PLACES: usize = 0x28;
    /// Any address says that a place is taken.
    const TAKEN: usize = 1;
    let [mut cell, mut loaded] = [(); 2].map(|()| Memory::new());
    let places = tables.map(|table| table.iter().map(|&(number, value)| [number as usize, value, TAKEN]).collect());
    for (at, places) in TABLES.into_iter().zip(&places) {
        let places: &Vec<[usize; 3]> = places;
        loaded.set(at + SIZE, places.len() as u32);
        loaded.set(at + PLACES, if places.is_empty() { 0 } else { places.as_ptr() as usize });
    }
    cell.set(LOADED, loaded.address());
    // SAFETY: the signature of `TESObjectCELL::UpdateManagedNodes`, and a cell with all that it reads.
    unsafe { game.function::<unsafe extern "win64" fn(*mut Memory, f32)>(0x1403ae880)(&raw mut *cell, 0.0) };
}

/// Kinds of colors that one could take for each other.
const KINDS: [SkyColor; 10] = [
    SkyColor::EffectLighting,
    SkyColor::SkyStatics,
    SkyColor::Ambient,
    SkyColor::Sunlight,
    SkyColor::Sun,
    SkyColor::SkyUpper,
    SkyColor::Horizon,
    SkyColor::CloudsFarAway,
    SkyColor::FogFar,
    SkyColor::SunGlare,
];

/// How often each of the other [`KINDS`] would have given another color. What is the same too often is not tested.
#[derive(Default)]
struct Differences {
    compared: usize,
    different: [usize; KINDS.len()],
}

impl Differences {
    fn add(&mut self, sky: &Sky<'_>, ours: Vec3) {
        self.compared += 1;
        for (count, which) in self.different.iter_mut().zip(KINDS) {
            *count += usize::from(!sky.color(which).abs_diff_eq(ours, 0.01));
        }
    }

    fn check(&self, own: SkyColor) {
        let Self { compared, different } = self;
        println!("{own:?}: {compared} colors, different from others: {different:?}");
        let mut others = KINDS.into_iter().zip(different).filter(|&(which, _)| which != own);
        assert!(others.all(|(_, &count)| count > compared / 10), "the test cannot tell colors apart: {different:?}");
    }
}

/// The color that the game's sky gives its models.
fn color_of_models(game: &Game, sky: &mut Memory) -> Vec3 {
    // SAFETY: the signature of `Sky::UpdateColors`. There are no rooms, so it only reads what a moment has.
    unsafe { game.function::<unsafe extern "win64" fn(*mut Memory)>(0x14064ea90)(sky) };
    sky.get(SKY_MODELS)
}

/// A kind of lamp with its source, and what stands for one in the game.
struct Lamp {
    id: FormId,
    source: Option<FormId>,
    lit: Option<LitFromOutside>,
    thing: Box<Memory>,
    /// The light that it makes.
    made: Box<Memory>,
}

/// The owner's sources with their forms in the game.
struct Sample<'a> {
    records: &'a Records,
    lights: &'a HashMap<FormId, GameForm>,
    /// What gives its color to parts of things.
    sources: Vec<LightSource>,
    lamps: Vec<Lamp>,
}

impl<'a> Sample<'a> {
    /// All pairs of a thing and its source, and some lamps that have none.
    fn new(
        all: impl IntoIterator<Item = (FormId, FormId)>,
        records: &'a Records,
        lights: &'a HashMap<FormId, GameForm>,
        functions: &Functions,
    ) -> Self {
        let (forms, mut sources, mut lamps) = (&records.forms, Vec::new(), Vec::new());
        let models = SkyModels::new(forms);
        let lit = |object, source: Option<FormId>| {
            LitFromOutside::new(Link::new(object), true, source.map(Link::new), &models, forms)
        };
        for (object, source) in all {
            match lit(object, Some(source)) {
                Some(LitFromOutside::Parts(source)) => sources.push(source),
                Some(LitFromOutside::Lamp(_)) => lamps.push((object, Some(source))),
                lit => panic!("{object} has {source}, which gives {lit:?}"),
            }
        }
        // Lamps without a source take that of the player, and those with something else keep their color.
        let no_light = forms.weathers.iter().next().unwrap().id;
        let others: Vec<_> = lamps.iter().map(|&(lamp, _)| lamp).step_by(20).collect();
        lamps.extend(others.iter().flat_map(|&lamp| [(lamp, None), (lamp, Some(no_light))]));
        sources.sort_by_key(|&source| id(source).0);
        sources.dedup();
        println!("{} sources of things, {} kinds of lamps", sources.len(), lamps.len());
        assert!(sources.len() > 50 && lamps.len() > 100);

        let mut sample = Self { records, lights, sources, lamps: Vec::new() };
        for (id, source) in lamps {
            let (mut thing, made) = (thing(sample.address(id), functions), Memory::new());
            thing.set(SOURCE, source.map_or(0, |source| sample.address(source)));
            thing.set(LAMP, made.address());
            sample.lamps.push(Lamp { id, source, lit: lit(id, source), thing, made });
        }
        sample
    }

    /// The address of a form of the game.
    fn address(&self, id: FormId) -> usize {
        self.lights.get(&id).map_or_else(|| self.records.address(id), |light| light.address)
    }

    /// The tables of a cell that has all of them. The game finds the lamps by the numbers in theirs.
    fn tables(&self) -> [Vec<(u32, usize)>; 2] {
        let sources = self.sources.iter().map(|&source| self.address(id(source)));
        let lamps = self.lamps.iter().map(|lamp| lamp.thing.address());
        [(1..).zip(sources).collect(), (1..).zip(lamps).collect()]
    }

    /// Compares the colors that the game has just given to all sources.
    fn compare_sources(&self, sky: &Sky<'_>, weathers: &RegionWeathers, of_regions: &mut Differences) {
        let forms = &self.records.forms;
        for &source in &self.sources {
            let field = match source {
                LightSource::Region(_) => REGION_COLOR,
                LightSource::Light(_) => LIGHT_COLOR,
            };
            // SAFETY: regions and lights of the game have their color there.
            let theirs = unsafe { *((self.address(id(source)) + field) as *const Vec3) };
            let ours = sky.light_of(source, weathers, forms).unwrap();
            assert!(ours.abs_diff_eq(theirs, 1e-4), "{source:?}: {ours} {theirs} {sky:?}");
            if let LightSource::Region(region) = source {
                let weather = &forms.get(weathers.weather(region)).unwrap().data;
                of_regions.add(&Sky { weather, change: None, ..*sky }, ours);
            }
        }
    }

    /// Compares the light that all lamps make now.
    fn compare_lamps(&self, sky: &Sky<'_>, weathers: &RegionWeathers, outside: Option<Link<Region>>) {
        let forms = &self.records.forms;
        for Lamp { id, source, lit, made, .. } in &self.lamps {
            let color = lit.map_or(Vec3::ONE, |lit| sky.light_from_outside(lit, outside, weathers, forms).unwrap());
            let [red, green, blue, _] = forms.lights.get(*id).unwrap().data.color;
            let ours = color * Vec3::new(red.into(), green.into(), blue.into()) / 255.0;
            let theirs: Vec3 = made.get(LAMP_COLOR);
            assert!(ours.abs_diff_eq(theirs, 1e-4), "{id} {source:?}: {ours} {theirs}");
        }
    }
}

fn id(source: LightSource) -> FormId {
    match source {
        LightSource::Region(region) => region.id,
        LightSource::Light(light) => light.id,
    }
}

/// Lets all regions of the game follow the weather, and compares which one each has then.
fn compare_regions(game: &Game, records: &Records, weather: FormId, ours: &RegionWeathers) {
    const USUAL: FormId = FormId(0x15e);
    for region in records.forms.regions.iter() {
        // SAFETY: the signature of `TESRegion::SetCurrentWeather`, and where a region has its weather.
        let theirs = unsafe {
            let address = records.address(region.id);
            game.function::<unsafe extern "win64" fn(usize, usize)>(0x14028b790)(address, records.address(weather));
            *((address + REGION_WEATHER) as *const usize)
        };
        let ours = ours.weather(Link::new(region.id)).id;
        // Those without any get the usual one as soon as somebody asks for its color.
        let theirs = if theirs == 0 { Some(USUAL) } else { records.id(theirs) };
        assert_eq!(Some(ours), theirs, "{}", region.id);
    }
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn sources_of_the_owner_have_the_same_color() {
    const MOMENTS: u32 = 300;
    const REGIONS: usize = 0x1458d3300;
    const WORLD: usize = 0x145aa4288;
    const OUTSIDE_REGION: usize = 0x48;
    let plugins = plugins(&PLUGINS);
    let all = all_placed_with_source(&plugins);
    let mut game = game();
    let mut records = Records::new(&mut game);
    let wanted: Vec<_> = all.keys().flat_map(|&(object, source)| [object, source]).collect();
    let lights = read_lights(&game, &mut records, &plugins, &wanted);
    replace(&mut game);
    let (records, forms, functions) = (&records, &records.forms, functions());
    let sample = Sample::new(all.into_keys(), records, &lights, &functions);
    let [sources, lamps] = sample.tables();
    THINGS.set(lamps.iter().copied().collect());

    let flashes: FlashSettings = game.settings(0);
    let regions = Records::ids(forms.regions.iter());
    let value = |global: Link<Global>| Some(forms.get(global)?.data.value);
    let (mut random, mut dice) = (Random::new(3), game.random(77));
    let mut weathers = RegionWeathers::default();
    let [mut of_regions, mut of_models] = [(); 2].map(|()| Differences::default());
    let [mut player, world] = [(); 2].map(|()| Memory::new());
    // SAFETY: places for the addresses of objects that stay until the test is over.
    unsafe {
        game.global::<usize>(REGIONS).write(player.address());
        game.global::<usize>(WORLD).write(world.address());
    }
    for _ in 0..MOMENTS {
        let (sky, mut original) = moment(records, &flashes, &mut random);
        let weather = forms.weathers.iter().find(|weather| std::ptr::eq(&weather.data, sky.weather)).unwrap().id;
        weathers.follow(Link::new(weather), forms, &value, &mut dice);
        compare_regions(&game, records, weather, &weathers);
        // SAFETY: the signature of `BSRandom::Float0To1`.
        let next = unsafe { game.function::<unsafe extern "win64" fn() -> f32>(0x141b12ec0)() };
        assert_eq!(dice.unit(), next, "another number of random numbers");

        let outside = (random.below(4) != 0).then(|| regions[random.below(regions.len() as u32) as usize]);
        player.set(OUTSIDE_REGION, outside.map_or(0, |region| records.address(region)));
        // SAFETY: a place for the address of the sky, which stays until the next moment.
        unsafe { game.global::<usize>(SKY).write(original.address()) };
        update(&game, [&sources, &lamps]);
        sample.compare_sources(&sky, &weathers, &mut of_regions);
        sample.compare_lamps(&sky, &weathers, outside.map(Link::new));

        let theirs = color_of_models(&game, &mut original);
        let ours = sky.light_from_outside(LitFromOutside::SkyModel, None, &weathers, forms).unwrap();
        assert!(ours.abs_diff_eq(theirs, 1e-4), "{ours} {theirs} {sky:?}");
        of_models.add(&sky, ours);
    }
    // SAFETY: as above. Other tests need none of these.
    unsafe {
        for place in [SKY, REGIONS, WORLD] {
            game.global::<usize>(place).write(0);
        }
    }
    THINGS.take();
    of_regions.check(SkyColor::EffectLighting);
    of_models.check(SkyColor::SkyStatics);
}

/// The color of a light is where the test thinks: what the game has read is what is in the record.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn lights_have_their_color() {
    let plugins = plugins(&PLUGINS);
    let mut game = game();
    let mut records = Records::new(&mut game);
    read_lights(&game, &mut records, &plugins, &[]);
    let wanted: Vec<_> = Records::ids(records.forms.lights.iter()).into_iter().step_by(20).collect();
    for (id, original) in read_lights(&game, &mut records, &plugins, &wanted) {
        let color = records.forms.lights.get(id).unwrap().data.color;
        // SAFETY: the game's lights have four bytes there.
        assert_eq!(color, unsafe { original.get::<[u8; 4]>(OWN_COLOR) }, "{id}");
    }
}

/// Everything that is placed in the owner's files with a source gets a color from it.
#[test]
#[ignore = "needs the game's plugins"]
fn all_sources_of_the_owner_give_light() {
    let plugins = plugins(&[&PLUGINS[..], &SMALLER_PLUGINS].concat());
    let mut forms = Forms::default();
    for Loaded { plugin, contents } in &plugins {
        forms.load(plugin, &only(contents, &[Light::TAG, Region::TAG, Weather::TAG]), None).unwrap();
    }
    let models = SkyModels::new(&forms);
    let sky = Sky::new(&forms.weathers.iter().next().unwrap().data, Box::leak(Box::default()), 12.0);
    let [mut of_regions, mut of_lights, mut lamps] = [0; 3];
    for ((object, source), count) in all_placed_with_source(&plugins) {
        let lit = LitFromOutside::new(Link::new(object), true, Some(Link::new(source)), &models, &forms);
        let counted = match lit {
            Some(LitFromOutside::Parts(LightSource::Region(_))) => &mut of_regions,
            Some(LitFromOutside::Parts(LightSource::Light(_))) => &mut of_lights,
            Some(LitFromOutside::Lamp(Some(_))) => &mut lamps,
            _ => panic!("{object} has {source}, which gives {lit:?}"),
        };
        *counted += count;
        assert!(sky.light_from_outside(lit.unwrap(), None, &RegionWeathers::default(), &forms).is_some());
    }
    println!("{of_regions} things with regions, {of_lights} with lights, {lamps} lamps");
    assert!(of_regions > 4_000 && of_lights > 12_000 && lamps > 10_000, "{of_regions} {of_lights} {lamps}");
}
