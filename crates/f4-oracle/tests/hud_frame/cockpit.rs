//! The instruments of power armor, against `PowerArmorGeometry::UpdatePowerArmorHUD`. The model and its graph are made
//! up, and only write down what they are told.

use std::{
    ffi::c_void,
    sync::{LazyLock, Mutex},
};

use f4_oracle::game::game;
use f4_ui::{
    hud::{
        meter::Amount,
        modes::Mode,
        power_armor::{Ammunition, Change, Cockpit, Dial, FLASH, FLASH_SOUND, Gauges, Host, Scales},
        values::{Fact, Knows},
        widgets::LightIsOn,
    },
    names::Named,
};
use proptest::{prelude::*, test_runner::TestRunner};

use super::{
    cases,
    player::Replaced,
    world::{Address, Given, World, call, get, lock, memory, set, stand_ins, take_sounds, text},
};

/// What the cockpit is told.
#[derive(Clone, Debug, PartialEq)]
enum Told {
    /// A variable of the graph, with the bits of its value.
    Dial(String, u32),
    Change(Change),
    /// The models have to be loaded.
    Load,
}

static TOLD: Mutex<Vec<Told>> = Mutex::new(Vec::new());

/// What the game asks for here and nowhere else.
#[derive(Clone, Copy, Debug, Default)]
struct Answers {
    wears: bool,
    is_first_person: bool,
    light: bool,
    batteries: u32,
}

static ANSWERS: Mutex<Answers> =
    Mutex::new(Answers { wears: false, is_first_person: false, light: false, batteries: 0 });

/// An object that only has to be there, by its number.
struct Things([Address; 8]);

// SAFETY: these are addresses of memory that is never freed.
unsafe impl Send for Things {}
// SAFETY: as above, and one test at a time has the game.
unsafe impl Sync for Things {}

/// The race of power armor, what renders, the `ActorValue`s, and five things of the model: dials, glass and rain, spot,
/// frame, and the plane behind it.
static THINGS: LazyLock<Things> = LazyLock::new(|| Things([(); 8].map(|()| memory(0x400))));
const RACE: usize = 0;
const RENDERER: usize = 1;
const VALUES: usize = 2;
const DIALS: usize = 3;
const GLASS: usize = 4;
const SPOT: usize = 5;
const FRAME: usize = 6;
const PLANE: usize = 7;

fn thing(number: usize) -> Address {
    THINGS.0[number]
}

/// `Actor::GetVisualsRace`
extern "win64" fn race_of(_: Address) -> Address {
    if lock(&ANSWERS).wears { thing(RACE) } else { std::ptr::null_mut() }
}

extern "win64" fn race() -> Address {
    thing(RACE)
}

extern "win64" fn renderer() -> Address {
    thing(RENDERER)
}

extern "win64" fn actor_values() -> Address {
    thing(VALUES)
}

extern "win64" fn is_first_person(_: Address, camera: u32) -> bool {
    assert_eq!(camera, 0);
    lock(&ANSWERS).is_first_person
}

extern "win64" fn is_light_on(_: Address) -> bool {
    lock(&ANSWERS).light
}

extern "win64" fn count_batteries(_: Address, _: Address) -> u32 {
    lock(&ANSWERS).batteries
}

extern "win64" fn hide(_: Address) {
    lock(&TOLD).push(Told::Change(Change::Hide));
}

extern "win64" fn load(_: Address) {
    lock(&TOLD).push(Told::Load);
}

extern "win64" fn nothing() -> usize {
    0
}

/// `IAnimationGraphManagerHolder::SetGraphVariable`
///
/// # Safety
///
/// Only for the game, as for the others here.
unsafe extern "win64" fn set_variable(_: Address, variable: *const usize, value: f32) -> bool {
    // SAFETY: the game gives a name.
    let variable = text(unsafe { *variable });
    lock(&TOLD).push(Told::Dial(variable, value.to_bits()));
    true
}

/// `NotifyAnimationGraphImpl`
///
/// # Safety
///
/// As above.
unsafe extern "win64" fn notify(_: Address, event: *const usize) -> bool {
    // SAFETY: as above.
    assert_eq!(text(unsafe { *event }), FLASH);
    lock(&TOLD).push(Told::Change(Change::Flash));
    true
}

/// `BSTEventSource<PowerArmorLightData>::Notify`
///
/// # Safety
///
/// As above.
unsafe extern "win64" fn tell_light(_: Address, is_on: *const bool) {
    // SAFETY: the event is a bool.
    lock(&TOLD).push(Told::Change(Change::LowBattery(unsafe { *is_on })));
}

/// `NiAVObject::SetAppCulled`
extern "win64" fn switch(part: Address, is_off: bool) {
    let told = if part == thing(FRAME) {
        Change::Show { has_frame: !is_off }
    } else if part == thing(SPOT) {
        Change::Spot(!is_off)
    } else {
        // The plane goes with the frame, and the dials are always on.
        assert!(part == thing(PLANE) || (part == thing(DIALS) && !is_off));
        return;
    };
    lock(&TOLD).push(Told::Change(told));
}

/// `UIMessageQueue::AddMessage`
///
/// # Safety
///
/// As above.
unsafe extern "win64" fn open_menu(_: Address, menu: *const usize, kind: u32) {
    // SAFETY: the game gives a name.
    assert_eq!((text(unsafe { *menu }).as_str(), kind), ("PowerArmorHUDMenu", 1));
}

/// Our game.
#[derive(Default)]
struct Engine {
    gauges: Gauges,
    scales: Scales,
    answers: Answers,
    has_models: bool,
    ammunition: Fact<Ammunition>,
    light: Fact<LightIsOn>,
    told: Vec<Told>,
}

impl Knows<Ammunition> for Engine {
    fn fact(&self) -> &Fact<Ammunition> {
        &self.ammunition
    }
}

impl Knows<LightIsOn> for Engine {
    fn fact(&self) -> &Fact<LightIsOn> {
        &self.light
    }
}

impl Host for Engine {
    fn gauges(&self) -> Gauges {
        self.gauges.clone()
    }

    fn scales(&self) -> &Scales {
        &self.scales
    }

    fn wears_power_armor(&self) -> bool {
        self.answers.wears
    }

    fn is_first_person(&self) -> bool {
        self.answers.is_first_person
    }

    fn load_cockpit(&mut self) -> bool {
        if !self.has_models {
            self.told.push(Told::Load);
        }
        self.has_models
    }

    fn turn(&mut self, dials: &[(Dial, f32)]) {
        let dials = dials.iter().map(|(dial, value)| Told::Dial(dial.text().to_owned(), value.to_bits()));
        self.told.extend(dials);
    }

    fn change_cockpit(&mut self, change: Change) {
        self.told.push(Told::Change(change));
    }
}

/// What is different in a frame.
#[derive(Clone, Debug)]
struct Frame {
    wears: bool,
    shows: bool,
    is_first_person: bool,
    has_models: bool,
    milliseconds: u64,
    light: Option<Option<bool>>,
    ammunition: Option<Option<[u32; 2]>>,
    batteries: u32,
    heading: f32,
    /// Health, action points, battery.
    worn: [(f32, f32); 3],
    radiation: f32,
    fatigue: f32,
    pieces: [f32; 6],
    exposure: Option<f32>,
    sources: u32,
}

fn any_frame() -> impl Strategy<Value = Frame> {
    let often = |weight| prop::bool::weighted(weight);
    // The red light blinks each second.
    let milliseconds = prop_oneof![3 => 0..700_u64, 1 => prop::sample::select(vec![500, 1000])];
    let situation = (often(0.95), often(0.95), often(0.8), often(0.9), milliseconds);
    let count = || prop_oneof![0..30_u32, 90..110_u32, 990..1010_u32, Just(u32::MAX)];
    let news = (
        prop::option::weighted(0.2, prop::option::weighted(0.8, any::<bool>())),
        prop::option::weighted(0.3, prop::option::weighted(0.8, [count(), count()])),
        prop_oneof![0..120_u32, Just(99), Just(100)],
    );
    let worn = || (-10.0..120.0_f32, prop_oneof![-100.0..=0.0_f32, Just(0.0)]);
    let high = || prop_oneof![-100.0..1300.0_f32, prop::sample::select(vec![0.0, 1000.0, f32::NAN])];
    let piece = prop_oneof![-5.0..110.0_f32, prop::sample::select(vec![0.0, 25.0, 100.0])];
    let heading = prop_oneof![-20.0..20.0_f32, prop::sample::select(vec![0.0, std::f32::consts::TAU])];
    let gauges = (
        heading,
        [worn(), worn(), worn()],
        high(),
        high(),
        prop::array::uniform6(piece),
        prop::option::weighted(0.3, prop_oneof![-1.0..20.0_f32, Just(10.0)]),
        0..2_u32,
    );
    (situation, news, gauges).prop_map(
        |(
            (wears, shows, is_first_person, has_models, milliseconds),
            (light, ammunition, batteries),
            (heading, worn, radiation, fatigue, pieces, exposure, sources),
        )| Frame {
            wears,
            shows,
            is_first_person,
            has_models,
            milliseconds,
            light,
            ammunition,
            batteries,
            heading,
            worn,
            radiation,
            fatigue,
            pieces,
            exposure,
            sources,
        },
    )
}

/// The places in `ActorValue` of health, action points, the battery, radiation, fatigue, and the pieces in our order.
const PLACES: [usize; 11] = [0xd8, 0x8, 0x190, 0x1d0, 0x1e0, 0x198, 0x1a0, 0x1a8, 0x1b0, 0x1b8, 0x1c0];

/// The game's `PowerArmorGeometry`, in memory.
struct Theirs {
    geometry: Address,
    camera: Address,
    world: World,
}

impl Theirs {
    fn new() -> Self {
        let mut world = World::new(Given::default());
        let table: Address = get(world.player, 0);
        set(table, 0x488, race_of as *const c_void);
        for place in PLACES {
            set(thing(VALUES), place, place);
        }
        // `InitPAHUDActorValuePointers`, which puts the values for the pieces into a table.
        call!(0x1_4127_d9a0, (),);

        let (geometry, table) = (memory(0x180), memory(0x200));
        set(table, 0x8, notify as *const c_void);
        set(table, 0x98, nothing as *const c_void);
        set(geometry, 0, table);
        let table = memory(0x200);
        set(table, 0x168, switch as *const c_void);
        for part in [DIALS, GLASS, SPOT, FRAME, PLANE] {
            set(thing(part), 0, table);
        }
        for (offset, part) in [(0xf0, GLASS), (0xf8, SPOT), (0x110, FRAME), (0x118, PLANE), (0x168, GLASS)] {
            set(geometry, offset, thing(part));
        }
        // There is news about the light, namely that nobody knows it, and the counters have never been set.
        set(geometry, 0x3a, true);
        set(geometry, 0x175, true);
        // Whether the models were asked for decides what loads them.
        set(geometry, 0x176, true);

        let camera = memory(0x1b0);
        world.set_global(0x1_458c_eb28, camera as u64);
        world.set_global(0x1_45a6_01b0, geometry as u64);
        // When the light flashed last.
        world.set_global(0x1_45ad_b7c0, 0);
        Self { geometry, camera, world }
    }

    fn update(&self, frame: &Frame, now: u64) -> Vec<Told> {
        let Self { geometry, camera, world } = self;
        set(*geometry, 0x15c, frame.shows);
        set(*geometry, 0xe8, if frame.has_models { thing(DIALS) } else { std::ptr::null_mut() });
        set(*camera, 0x194, frame.heading);
        if let Some(light) = frame.light {
            set(*geometry, 0x38, [light == Some(true), light.is_some(), true]);
        }
        if let Some(ammunition) = frame.ammunition {
            set(*geometry, 0x50, ammunition.unwrap_or_default());
            set(*geometry, 0x58, ammunition.is_some());
            set(*geometry, 0x5c, true);
        }
        set(*geometry, 0x88, frame.exposure.unwrap_or_default());
        set(*geometry, 0x8c, frame.exposure.is_some());
        set(*geometry, 0xc8, frame.sources);
        set(*geometry, 0xcc, true);

        let [health, action_points, battery] = frame.worn;
        let others = [frame.radiation, frame.fatigue].into_iter().chain(frame.pieces).map(|value| (value, 0.0));
        let values = [health, action_points, battery].into_iter().chain(others);
        world.change(|given| given.values = PLACES.into_iter().zip(values).collect());
        world.set_time(now, 0.0);
        lock(&TOLD).clear();
        call!(0x1_4127_a3e0, (Address), *geometry);
        std::mem::take(&mut *lock(&TOLD))
    }
}

fn worn((value, damage): (f32, f32)) -> Amount {
    Amount { value, damage }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_instruments_show_the_same() {
    let mut game = game();
    let scales: Scales = game.settings(0);
    let _stand_ins = stand_ins(&mut game);
    // SAFETY: the signatures of the functions, but for arguments and results that nobody looks at.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                (0x1_4006_b1f0, actor_values as *const c_void),
                (0x1_401e_2c10, race as *const _),
                (0x1_401e_2cd0, nothing as *const _),
                (0x1_403f_b480, count_batteries as *const _),
                (0x1_4081_d410, set_variable as *const _),
                (0x1_40eb_93f0, is_light_on as *const _),
                (0x1_4124_e7f0, is_first_person as *const _),
                (0x1_4127_ae00, load as *const _),
                (0x1_4127_b480, hide as *const _),
                // `PowerArmorGeometry::Update` and `GetRenderer`, and `Renderer::Enable`
                (0x1_4127_b590, nothing as *const _),
                (0x1_4127_bfe0, renderer as *const _),
                (0x1_40ae_5bc0, nothing as *const _),
                (0x1_4128_6140, tell_light as *const _),
                (0x1_4204_cb90, open_menu as *const _),
            ],
        )
    };
    let frames = prop::collection::vec(any_frame(), 1..40);
    let result = TestRunner::new(cases(600)).run(&frames, |frames| {
        let (theirs, mut ours) = (Theirs::new(), Cockpit::default());
        let mut engine = Engine { scales, ..Engine::default() };
        let mut now = 0;
        for frame in &frames {
            now += frame.milliseconds;
            if let Some(light) = frame.light {
                match light {
                    Some(is_on) => engine.light.tell(LightIsOn(is_on)),
                    None => engine.light.clear(),
                }
            }
            if let Some(ammunition) = frame.ammunition {
                match ammunition {
                    Some([loaded, reserve]) => engine.ammunition.tell(Ammunition { loaded, reserve }),
                    None => engine.ammunition.clear(),
                }
            }
            let [health, action_points, battery] = frame.worn.map(worn);
            engine.has_models = frame.has_models;
            engine.gauges = Gauges {
                heading: frame.heading,
                health,
                action_points,
                radiation: frame.radiation,
                fatigue: frame.fatigue,
                battery,
                batteries: frame.batteries,
                pieces: frame.pieces,
                exposure: frame.exposure,
                radiation_sources: frame.sources,
            };
            let light = engine.light.get() == Some(&LightIsOn(true));
            let Frame { wears, is_first_person, batteries, .. } = *frame;
            engine.answers = Answers { wears, is_first_person, light, batteries };
            *lock(&ANSWERS) = engine.answers;

            let modes: &[Mode] = if frame.shows { &[Mode::PowerArmor] } else { &[] };
            ours.update(modes, now, &mut engine);
            // Ours tells all dials at once, behind the rest.
            let dials_last = |mut told: Vec<Told>| {
                told.sort_by_key(|told| matches!(told, Told::Dial(..)));
                told
            };
            let [ours, theirs] = [std::mem::take(&mut engine.told), theirs.update(frame, now)].map(dials_last);
            prop_assert_eq!(&ours, &theirs, "{:?}", frame);
            let flashes = theirs.iter().filter(|told| **told == Told::Change(Change::Flash)).count();
            prop_assert_eq!(take_sounds(), vec![FLASH_SOUND; flashes]);
        }
        Ok(())
    });
    result.unwrap_or_else(|failure| panic!("{failure}"));
}
