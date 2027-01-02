//! Settlements with what they have.

use std::{cell::RefCell, ffi::c_void};

use f4_core::random::Random;
use f4_forms::FormId;
use f4_oracle::game::Game;
use f4_ui::pipboy::{
    data::Group,
    workshops::{Needs, News, Settlements, Stock, Workshops, WorkshopsPage},
};

use super::{
    Address, leaked_text, make_reference,
    movies::{Movies, member},
    nothing, read, series,
    trees::{Both, Filling, set_global},
    values::Tree,
    with_game, write, zeros,
};

const WORKSHOPS: Filling = Filling { group: Group::Workshops, fill: 0x1_40c4_7e50, empty: 0x1_40c4_8730 };

/// An actor value of a workbench. It stands for the game's object at [`Value::address`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Value {
    Stock(Stock),
    Owned,
    MissingFood,
    MissingWater,
    MissingSafety,
    FutureHappiness,
    /// How many people need no bed.
    Robots,
    /// One that the page does not know.
    Other,
}

const VALUES: [Value; 14] = [
    Value::Stock(Stock::Population),
    Value::Stock(Stock::Food),
    Value::Stock(Stock::Water),
    Value::Stock(Stock::Power),
    Value::Stock(Stock::Safety),
    Value::Stock(Stock::Beds),
    Value::Stock(Stock::Happiness),
    Value::Owned,
    Value::MissingFood,
    Value::MissingWater,
    Value::MissingSafety,
    Value::FutureHappiness,
    Value::Robots,
    Value::Other,
];
/// What the game calls them.
const NAMES: [&str; 14] = [
    "People",
    "Food",
    "Water",
    "Power",
    "Defense",
    "Beds",
    "Happiness",
    "Owned",
    "No Food",
    "No Water",
    "No Safety",
    "Target",
    "Robots",
    "Other",
];

impl Value {
    fn place(self) -> usize {
        VALUES.iter().position(|value| *value == self).unwrap()
    }

    fn address(self) -> Address {
        thread_local!(static OBJECTS: Address = zeros(VALUES.len() * 16));
        OBJECTS.with(|objects| objects + self.place() * 16)
    }

    fn of(address: Address) -> Self {
        *VALUES.iter().find(|value| value.address() == address).expect("one of the values above")
    }
}

/// A workbench.
#[derive(Clone, Debug)]
struct Bench {
    id: FormId,
    /// The actor values now, and their bases.
    values: [[f32; 2]; VALUES.len()],
    /// What is left over of power, or nothing if nobody has counted it.
    power: Option<i32>,
    has_raiders: bool,
    name: Option<&'static str>,
    has_marker: bool,
}

#[derive(Clone, Debug, Default)]
struct World {
    benches: Vec<Bench>,
    /// Whether the game has the default objects for these two.
    has_population: bool,
    has_happiness: bool,
    news: Vec<News>,
}

thread_local! {
    /// What the stand-ins answer from.
    static WORLD: RefCell<World> = RefCell::default();
    /// The references of the workbenches, their markers, and their handles.
    static BENCHES: RefCell<Vec<Reference>> = RefCell::default();
}

/// Something in the world.
#[derive(Clone, Copy)]
struct Reference {
    address: Address,
    handle: u32,
    marker: u32,
}

const MARKERS: u32 = 0x1000;

impl World {
    fn bench(&self, id: FormId) -> &Bench {
        self.benches.iter().find(|bench| bench.id == id).expect("a workbench")
    }

    fn has(&self, value: Value) -> bool {
        match value {
            Value::Stock(Stock::Population) => self.has_population,
            Value::Stock(Stock::Happiness) => self.has_happiness,
            _ => true,
        }
    }
}

impl Bench {
    fn new(id: u32, random: &mut Random) -> Self {
        Self {
            id: FormId(id),
            values: [[0.0; 2]; VALUES.len()].map(|values| values.map(|_| some(random))),
            power: [None, Some(0), Some(-4), Some(12)][random.below(4) as usize],
            has_raiders: random.below(3) == 0,
            name: [None, Some(""), Some("Sanctuary"), Some("Zweihänder")][random.below(4) as usize],
            has_marker: random.below(4) != 0,
        }
    }

    fn now(&self, value: Value) -> f32 {
        self.values[value.place()][0]
    }

    fn base(&self, value: Value) -> f32 {
        self.values[value.place()][1]
    }
}

/// A number for an actor value: nothing, almost nothing, and what no whole number can be.
fn some(random: &mut Random) -> f32 {
    const NUMBERS: [f32; 12] = [0.0, 0.0, 1.0, 1.0, 7.9, 80.0, -2.5, 0.000_05, 0.000_2, 0.4, 3e9, f32::NAN];
    NUMBERS[random.below(12) as usize]
}

impl Settlements for World {
    fn workbenches(&self) -> Vec<FormId> {
        self.benches.iter().map(|bench| bench.id).collect()
    }

    fn stock_name(&self, stock: Stock) -> Option<&str> {
        let value = Value::Stock(stock);
        self.has(value).then_some(NAMES[value.place()])
    }

    fn stock(&self, workbench: FormId, stock: Stock) -> f32 {
        let (bench, value) = (self.bench(workbench), Value::Stock(stock));
        if matches!(stock, Stock::Population | Stock::Beds) { bench.base(value) } else { bench.now(value) }
    }

    fn needs(&self, workbench: FormId) -> Needs {
        let bench = self.bench(workbench);
        // As `f4_gameplay::settlement::resources::Supply::has_enough_beds`, without a population if the game has none.
        let humans = bench.base(Value::Stock(Stock::Population)) - bench.base(Value::Robots);
        let needs_beds = self.has_population && humans > 0.0;
        Needs {
            food: bench.now(Value::MissingFood),
            water: bench.now(Value::MissingWater),
            safety: bench.now(Value::MissingSafety),
            power: bench.power.unwrap_or(0),
            has_enough_beds: !needs_beds || bench.base(Value::Stock(Stock::Beds)) >= humans,
            future_happiness: bench.now(Value::FutureHappiness),
        }
    }

    fn ownership(&self, workbench: FormId) -> f32 {
        self.bench(workbench).now(Value::Owned)
    }

    fn has_raiders(&self, workbench: FormId) -> bool {
        self.bench(workbench).has_raiders
    }

    fn settlement_name(&self, workbench: FormId) -> Option<&str> {
        self.bench(workbench).name
    }

    fn map_marker(&self, workbench: FormId) -> Option<FormId> {
        self.bench(workbench).has_marker.then_some(FormId(workbench.0 + MARKERS))
    }

    fn settlement_news(&self) -> &[News] {
        &self.news
    }
}

// The game's side.

/// Where a reference has the parts that are asked here.
mod place {
    pub const ID: usize = 0x14;
    pub const KEYWORDS: usize = 0x50;
    pub const VALUES: usize = 0x58;
}

fn with_bench<R>(reference: Address, ask: impl FnOnce(&World, &Bench) -> R) -> R {
    WORLD.with_borrow(|world| ask(world, world.bench(FormId(read(reference, place::ID)))))
}

extern "win64" fn value_now(values: Address, value: Address) -> f32 {
    with_bench(values - place::VALUES, |_, bench| bench.now(Value::of(value)))
}

extern "win64" fn base_value(values: Address, value: Address) -> f32 {
    with_bench(values - place::VALUES, |_, bench| bench.base(Value::of(value)))
}

extern "win64" fn has_keyword(keywords: Address, keyword: Address, _: Address) -> bool {
    assert_eq!(keyword, RAIDERS);
    with_bench(keywords - place::KEYWORDS, |_, bench| bench.has_raiders)
}

/// What stands for the keyword of raiders, which is only compared.
const RAIDERS: Address = 0x77;

/// `ActorValueInfo::GetActorValueName`.
extern "win64" fn name_of_value(value: Address) -> Address {
    thread_local!(static TEXTS: [Address; 14] = NAMES.map(leaked_text));
    TEXTS.with(|texts| texts[Value::of(value).place()])
}

/// `BSTSingletonImplicit<ActorValue>::QInstance`: where the game has its most important values.
extern "win64" fn important_values() -> Address {
    thread_local!(static LIST: Address = {
        let list = zeros(0x400);
        let places = [
            (0x340, Value::Stock(Stock::Power)),
            (0x358, Value::Stock(Stock::Food)),
            (0x360, Value::Stock(Stock::Water)),
            (0x368, Value::Stock(Stock::Safety)),
            (0x370, Value::Stock(Stock::Beds)),
            (0x3a0, Value::Owned),
        ];
        places.into_iter().for_each(|(place, value)| write(list, place, value.address()));
        list
    });
    LIST.with(|list| *list)
}

/// `Workshop::GetPowerRating`.
extern "win64" fn power_rating(reference: Address) -> i32 {
    with_bench(reference, |_, bench| bench.power.unwrap_or(0))
}

/// `Workshop::QAllWorkshopsArray`, with a handle of nothing between the others.
extern "win64" fn all_workshops() -> Address {
    let count = WORLD.with_borrow(|world| world.benches.len());
    let mut handles: Vec<u32> = BENCHES.with_borrow(|benches| benches[..count].iter().map(|it| it.handle).collect());
    handles.insert(count / 2, 0);
    let list = zeros(0x18);
    write(list, 0x10, handles.len() as u32);
    write(list, 0, handles.leak().as_ptr());
    list
}

/// `Workshop::GetMapMarkerFromWorkshop`.
extern "win64" fn marker_of(handle: &mut u32, reference: Address) -> Address {
    let has_marker = with_bench(reference, |_, bench| bench.has_marker);
    let marker = BENCHES.with_borrow(|benches| benches.iter().find(|it| it.address == reference).unwrap().marker);
    *handle = if has_marker { marker } else { 0 };
    std::ptr::from_mut(handle).expose_provenance()
}

/// `TESObjectREFR::GetCurrentLocation`. The reference stands for its location, if it has one.
extern "win64" fn location(reference: Address) -> Address {
    with_bench(reference, |_, bench| if bench.name.is_some() { reference } else { 0 })
}

/// `TESFullName::GetFullName`.
extern "win64" fn name_of(location: Address) -> Address {
    leaked_text(if location == 0 { "" } else { with_bench(location, |_, bench| bench.name.unwrap()) })
}

fn stand_ins() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_4006_b1f0, important_values as *const c_void),
        (0x1_4069_f620, name_of_value as *const c_void),
        (0x1_401e_eab0, power_rating as *const c_void),
        (0x1_401f_65e0, all_workshops as *const c_void),
        (0x1_401f_5860, marker_of as *const c_void),
        (0x1_4040_eff0, location as *const c_void),
        (0x1_4015_99b0, name_of as *const c_void),
        // Listening to actor values and to the workshop.
        (0x1_40c1_ae50, nothing as *const c_void),
        (0x1_401f_4190, nothing as *const c_void),
    ]
}

/// Makes the workbenches once, as the game only has so many handles.
fn make_benches(game: &Game) {
    let table = |functions: &[(usize, *const c_void)]| {
        let table = zeros(0x100);
        functions.iter().for_each(|(place, function)| write(table, *place, *function));
        table
    };
    let keywords = table(&[(8, has_keyword as *const c_void)]);
    let values = table(&[(8, value_now as *const c_void), (0x18, base_value as *const c_void)]);
    let make = |id: u32| {
        let (reference, handle) = make_reference(game, id);
        write(reference, place::KEYWORDS, keywords);
        write(reference, place::VALUES, values);
        (reference, handle)
    };
    let benches = (1..=MOST).map(|id| {
        let (address, handle) = make(id);
        Reference { address, handle, marker: make(id + MARKERS).1 }
    });
    BENCHES.set(benches.collect());
}

const MOST: u32 = 6;

/// Lets the game have default objects, or not.
fn set_default_objects(game: &Game, world: &World) {
    let objects = [
        (0x1_459d_c670, Value::Stock(Stock::Population)),
        (0x1_459d_c6a8, Value::Robots),
        (0x1_459d_c6e0, Value::Stock(Stock::Happiness)),
        (0x1_459d_c750, Value::FutureHappiness),
        (0x1_458e_04b8, Value::MissingFood),
        (0x1_458e_04f0, Value::MissingWater),
        (0x1_458e_0528, Value::MissingSafety),
    ];
    for (place, value) in objects {
        set_global(game, place, if world.has(value) { value.address() } else { 0 });
    }
    set_global(game, 0x1_459d_d7f0, RAIDERS);
}

/// Changes something, and gives what the game and ours hear of it. Some changes nobody hears of.
fn change(world: &mut World, random: &mut Random) -> Option<(usize, Option<Value>, News)> {
    let place = random.below(world.benches.len() as u32) as usize;
    let bench = &mut world.benches[place];
    let id = bench.id;
    let value = VALUES[random.below(VALUES.len() as u32) as usize];
    bench.values[value.place()] = [0; 2].map(|_| some(random));
    match random.below(8) {
        0 => bench.has_raiders = !bench.has_raiders,
        1 => bench.power = Some(random.below(5).cast_signed() - 2),
        _ => {}
    }
    match (random.below(5), value) {
        (0, _) => None,
        (1, _) => Some((place, None, News::Built(id))),
        (_, Value::Owned) => Some((place, Some(value), News::Ownership(id))),
        (_, Value::Stock(stock)) if world.has(value) => Some((place, Some(value), News::Stock(id, stock))),
        // The page has no line for these, so ours never hears of them.
        _ => None,
    }
}

#[test]
#[ignore = "needs the game"]
fn settlements_have_the_same() {
    with_game(&stand_ins(), |game| {
        make_benches(game);
        let random = &mut Random::new(5);
        let (mut shown, mut bad, mut owners) = (0, 0, 0);
        for number in 0..series(150) {
            let mut world = World {
                benches: (1..=1 + random.below(MOST)).map(|id| Bench::new(id, random)).collect(),
                has_population: random.below(6) != 0,
                has_happiness: random.below(6) != 0,
                news: Vec::new(),
            };
            set_default_objects(game, &world);
            WORLD.set(world.clone());
            let mut both = Both::new(game, WORKSHOPS, Workshops::default());
            let mut movies = Movies::new("WorkshopsList");
            both.fill(&world);
            both.compare(&format!("at the start of series {number}"));
            for step in 0..25 {
                if random.below(3) == 0 {
                    both.take_changes();
                }
                let happened = change(&mut world, random);
                WORLD.set(world.clone());
                world.news = happened.iter().map(|(.., news)| *news).collect();
                both.update(&world);
                if let Some((place, value, news)) = happened {
                    let bench = BENCHES.with_borrow(|benches| benches[place].address);
                    match value {
                        // The value, who has it, and numbers that are not read.
                        Some(value) => both.tell(0x98, 0x1_40c4_8950, &[value.address(), bench, 0, 0]),
                        // The workbench, and that the player stops.
                        None => both.tell(0xa0, 0x1_40c4_8c50, &[bench, 0]),
                    }
                    owners += usize::from(matches!(news, News::Ownership(_)));
                }
                let when = format!("after {happened:?} in step {step} of series {number}");
                both.compare(&when);
                WorkshopsPage::write(&both.tree, &movies.info, &mut movies.ours);
                movies.show(game, 0x1_40ba_0450);
                for settlement in movies.compare(&when) {
                    shown += 1;
                    bad += usize::from(*member(&settlement, "rating") == Tree::Signed(-1));
                }
            }
        }
        let counts = [shown, bad, shown - bad, owners];
        assert!(counts.iter().all(|count| *count > 50), "too little happened: {counts:?}");
    });
}
