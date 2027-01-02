//! Stations, and the dial.

use std::{cell::RefCell, collections::BTreeMap, ffi::c_void, mem};

use f4_core::random::Random;
use f4_oracle::game::{Game, text};
use f4_ui::{
    Movie, Value,
    menu::Reach,
    pipboy::{
        arm::Gesture,
        data::Group,
        menu::{Event, Part},
        radio::{Dial, News, Radio, RadioPage, Settings, Stations, Tuner},
    },
};

use super::{
    Address, call,
    engine::Engine,
    leaked_text,
    movies::{Movies, member},
    nothing, read, series,
    trees::{Both, Filling, set_global},
    values::{Raw, Store, Tree},
    with_game, write, zeros,
};

const RADIO: Filling = Filling { group: Group::Radio, fill: 0x1_40c4_b900, empty: 0x1_40c4_ba10 };

/// What the radio can receive, and what it was told to do.
#[derive(Clone, Debug, Default)]
struct World {
    /// Names by the bits of their frequency. A station without one is not there any more.
    names: BTreeMap<u32, &'static str>,
    found: Vec<f32>,
    in_range: Vec<u32>,
    is_on: bool,
    frequency: f32,
    news: Vec<News>,
    log: Vec<String>,
}

impl Stations for World {
    fn found_stations(&self) -> Vec<f32> {
        self.found.clone()
    }
    fn station_name(&self, frequency: f32) -> Option<&str> {
        self.names.get(&frequency.to_bits()).copied()
    }
    fn is_in_range(&self, frequency: f32) -> bool {
        self.in_range.contains(&frequency.to_bits())
    }
    fn is_radio_on(&self) -> bool {
        self.is_on
    }
    fn radio_frequency(&self) -> f32 {
        self.frequency
    }
    fn radio_news(&self) -> &[News] {
        &self.news
    }
}

impl World {
    fn note(&mut self, what: impl Into<String>) {
        self.log.push(what.into());
    }
}

impl Dial for World {
    fn tune_radio(&mut self, frequency: f32, is_passing: bool) {
        self.frequency = frequency;
        self.note(format!("tune {frequency:?} {is_passing}"));
    }
    fn switch_radio(&mut self, is_on: bool) {
        self.is_on = is_on;
        self.note(format!("switch {is_on} true"));
    }
    fn show_needle(&mut self, place: f32) {
        self.note(format!("needle {place:?}"));
    }
    fn let_go_of_dial(&mut self) {
        self.note("gesture 134");
    }
    fn play_static(&mut self) {
        self.note("UIPipBoyRadioStaticBurst");
    }
    fn stop_holotape(&mut self) {
        self.note("no holotape");
    }
}

impl Stations for Engine<World> {
    fn found_stations(&self) -> Vec<f32> {
        self.world.found_stations()
    }
    fn station_name(&self, frequency: f32) -> Option<&str> {
        self.world.station_name(frequency)
    }
    fn is_in_range(&self, frequency: f32) -> bool {
        self.world.is_in_range(frequency)
    }
    fn is_radio_on(&self) -> bool {
        self.world.is_radio_on()
    }
    fn radio_frequency(&self) -> f32 {
        self.world.radio_frequency()
    }
    fn radio_news(&self) -> &[News] {
        self.world.radio_news()
    }
}

impl Engine<World> {
    /// Puts what the player did into the log, before anything else happens.
    fn flush(&mut self) {
        for gesture in mem::take(&mut self.gestures) {
            assert_eq!(gesture, Gesture::Radio);
            self.world.note("gesture 133");
        }
    }
}

impl Dial for Engine<World> {
    fn tune_radio(&mut self, frequency: f32, is_passing: bool) {
        self.flush();
        self.world.tune_radio(frequency, is_passing);
    }
    fn switch_radio(&mut self, is_on: bool) {
        self.flush();
        self.world.switch_radio(is_on);
    }
    fn show_needle(&mut self, place: f32) {
        self.world.show_needle(place);
    }
    fn let_go_of_dial(&mut self) {
        self.world.let_go_of_dial();
    }
    fn play_static(&mut self) {
        self.world.play_static();
    }
    fn stop_holotape(&mut self) {
        self.flush();
        self.world.stop_holotape();
    }
}

// The game's side.

thread_local!(static WORLD: RefCell<World> = RefCell::default());

fn theirs<R>(ask: impl FnOnce(&mut World) -> R) -> R {
    WORLD.with_borrow_mut(ask)
}

/// `RadioManager::EnumeratePlayerDiscoveredStations`: a table with gaps, in our order.
extern "win64" fn all_found(set: Address) {
    type Allocate = unsafe extern "win64" fn(Address, usize, usize, bool) -> Address;
    const SIZE: usize = 0xc;
    const ENTRIES: usize = 0x28;
    let found = theirs(|world| world.found.clone());
    let slots = found.len() * 2 + 1;
    // SAFETY: the game frees the table with the other half of this function, and it is loaded, as it calls this.
    let entries = unsafe { mem::transmute::<usize, Allocate>(0x1_41b0_efd0)(0x1_438c_c980, slots * 16, 0, false) };
    for slot in 0..slots {
        let frequency = if slot % 2 == 1 { Some(found[slot / 2]) } else { None };
        write(entries, slot * 16, frequency.unwrap_or(f32::NAN));
        write(entries, slot * 16 + 8, u64::from(frequency.is_some()));
    }
    write(set, SIZE, slots as u32);
    write(set, ENTRIES, entries);
}

extern "win64" fn name(frequency: f32) -> Address {
    theirs(|world| world.station_name(frequency).map_or(0, leaked_text))
}
extern "win64" fn is_in_range(frequency: f32) -> bool {
    theirs(|world| world.is_in_range(frequency))
}
extern "win64" fn is_on() -> bool {
    theirs(|world| world.is_on)
}
extern "win64" fn frequency() -> f32 {
    theirs(|world| world.frequency)
}
extern "win64" fn tune(frequency: f32, is_passing: bool) {
    theirs(|world| world.tune_radio(frequency, is_passing));
}
extern "win64" fn switch(is_on: bool, is_heard: bool) {
    theirs(|world| {
        world.is_on = is_on;
        world.note(format!("switch {is_on} {is_heard}"));
    });
}
/// `IAnimationGraphManagerHolder::SetGraphVariable`, for the player and for what is seen through their eyes.
unsafe extern "win64" fn set_variable(holder: Address, name: Address, value: f32) -> bool {
    type Read = unsafe extern "win64" fn(Address) -> *const u8;
    // SAFETY: the game gives a name, and has this function for it.
    let name = unsafe { text(mem::transmute::<usize, Read>(0x1_41b4_1fe0)(name)) };
    assert_eq!(name, "fRadioTune");
    let line = format!("needle {value:?}");
    if holder == SECOND_MODEL {
        theirs(|world| assert_eq!(world.log.last(), Some(&line), "both models show the same"));
    } else {
        theirs(|world| world.note(line));
    }
    true
}
unsafe extern "win64" fn sound(name: *const u8) {
    // SAFETY: the game gives a name from its image.
    let name = unsafe { text(name) };
    theirs(|world| world.note(name));
}
extern "win64" fn act(_: Address, action: u32, _: u32) -> bool {
    theirs(|world| world.note(format!("gesture {action}")));
    true
}
extern "win64" fn stop_holotape(_: Address, _: Address) {
    theirs(|world| world.note("no holotape"));
}
extern "win64" fn models(_: Address, _: bool) -> Address {
    /// Where an entry has the animation.
    const ANIMATION: usize = 0x10 + 0x40;
    thread_local!(static MODELS: Address = {
        let (models, entries) = (zeros(0x10), zeros(0x100));
        write(entries, ANIMATION, SECOND_MODEL);
        write(models, 0, entries);
        models
    });
    MODELS.with(|models| *models)
}
/// What stands for the model that is seen through the player's eyes.
const SECOND_MODEL: Address = 0x99;

fn stand_ins() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_40cc_1870, all_found as *const c_void),
        (0x1_40cc_1950, name as *const c_void),
        (0x1_40cc_1ab0, is_in_range as *const c_void),
        (0x1_40cc_1cf0, is_on as *const c_void),
        (0x1_40cc_1a60, frequency as *const c_void),
        (0x1_40cc_19d0, tune as *const c_void),
        (0x1_40cc_1b90, switch as *const c_void),
        (0x1_4081_d410, set_variable as *const c_void),
        (0x1_412b_e2b0, sound as *const c_void),
        (0x1_40f4_2fe0, act as *const c_void),
        (0x1_40eb_9cd0, stop_holotape as *const c_void),
        // Which biped the player has.
        (0x1_403f_5f30, nothing as *const c_void),
        // Listening to the radio.
        (0x1_40cc_3580, nothing as *const c_void),
        (0x1_40cc_3600, nothing as *const c_void),
    ]
}

const FREQUENCIES: [f32; 8] = [0.0, 80.0, 89.5, 90.3, 95.0, 98.1, 110.0, 120.0];

fn pick<T: Copy>(random: &mut Random, all: &[T]) -> T {
    all[random.below(all.len() as u32) as usize]
}

impl World {
    fn new(random: &mut Random) -> Self {
        let mut world = Self { is_on: random.below(2) == 0, frequency: pick(random, &FREQUENCIES), ..Self::default() };
        for frequency in FREQUENCIES {
            world.change(frequency, random);
            if random.below(2) == 0 {
                world.found.insert(random.below(world.found.len() as u32 + 1) as usize, frequency);
            }
        }
        world
    }

    fn change(&mut self, frequency: f32, random: &mut Random) {
        let bits = frequency.to_bits();
        self.in_range.retain(|other| *other != bits);
        if random.below(2) == 0 {
            self.in_range.push(bits);
        }
        match pick(random, &[None, Some("Diamond City Radio"), Some("Classical Radio"), Some("Küste")]) {
            Some(name) => self.names.insert(bits, name),
            None => self.names.remove(&bits),
        };
    }
}

#[test]
#[ignore = "needs the game"]
fn stations_are_listed_the_same() {
    with_game(&stand_ins(), |game| {
        let random = &mut Random::new(7);
        let (mut shown, mut active) = (0, 0);
        for number in 0..series(200) {
            let mut world = World::new(random);
            WORLD.set(world.clone());
            let mut both = Both::new(game, RADIO, Radio);
            let mut movies = Movies::new("RadioList");
            both.fill(&world);
            both.compare(&format!("at the start of series {number}"));
            for step in 0..25 {
                if random.below(3) == 0 {
                    both.take_changes();
                }
                let (frequency, flag) = (pick(random, &FREQUENCIES), random.below(3) == 0);
                world.is_on = random.below(4) != 0;
                world.frequency = pick(random, &FREQUENCIES);
                world.change(frequency, random);
                WORLD.set(world.clone());
                let (news, place, function) = if random.below(2) == 0 {
                    (News::Station { frequency, is_in_range: flag }, 0x98, 0x1_40c4_bb20)
                } else {
                    (News::Tuned { frequency, is_passing: flag }, 0xa0, 0x1_40c4_bd50)
                };
                world.news = vec![news];
                both.update(&world);
                both.tell(place, function, &(frequency, flag));
                let when = format!("after {news:?} in step {step} of series {number}");
                both.compare(&when);
                RadioPage::write(&both.tree, &movies.info, &mut movies.ours);
                movies.show(game, 0x1_40b9_b180);
                for station in movies.compare(&when) {
                    shown += 1;
                    active += usize::from(*member(&station, "active") == Tree::Bool(true));
                }
            }
        }
        assert!(shown > 5_000 && active > 500, "only {shown} stations, {active} of them active");
    });
}

/// The game's menu, which has little more than the part for the radio, and its dial.
struct Theirs<'a> {
    game: &'a Game,
    menu: Address,
    arm: Address,
}

impl<'a> Theirs<'a> {
    const PAGE: usize = 0x220;
    const IS_AT_DIAL: usize = Self::PAGE + 0x18;
    const DIAL: usize = 0x1ac;

    fn new(game: &'a Game) -> Self {
        const MODELS: usize = 0x508;
        let (menu, arm, player, functions) = (zeros(0x400), zeros(0x400), zeros(0x1000), zeros(0x1000));
        write(functions, MODELS, models as *const c_void);
        write(player, 0, functions);
        set_global(game, 0x1_45aa_4388, player);
        set_global(game, 0x1_459d_9dd0, arm);
        call!(game, 0x1_40c3_f2b0, fn(Address) -> Address, arm + Self::DIAL);
        Self { game, menu, arm }
    }

    fn update(&self) {
        call!(self.game, 0x1_40c3_f4b0, fn(Address), self.arm + Self::DIAL);
    }

    fn toggle(&self) {
        call!(self.game, 0x1_40b9_b250, fn(Address), self.menu + Self::PAGE);
    }

    /// What `PipboyMenu::Call` does for the movie.
    fn choose(&self, frequency: f32) {
        const CHOOSE: u64 = 38;
        let argument = Raw::of(&Tree::Number(frequency.into()));
        let mut result = [0_u64; 4];
        let mut parameters = [0_u64; 7];
        parameters[0] = result.as_mut_ptr() as u64;
        parameters[4] = (&raw const argument) as u64;
        parameters[5] = 1;
        parameters[6] = CHOOSE;
        call!(self.game, 0x1_40b9_4080, fn(Address, *mut u64), self.menu, parameters.as_mut_ptr());
    }
}

/// A page of ours with everything behind it.
struct Ours {
    page: RadioPage,
    engine: Engine<World>,
    movie: Store,
}

impl Ours {
    fn page(&mut self, work: impl FnOnce(&mut RadioPage, &mut Reach<'_, Engine<World>>)) {
        let movie: &mut dyn Movie = &mut self.movie;
        self.engine.reach(movie, |reach| work(&mut self.page, reach));
        self.engine.flush();
    }

    fn update(&mut self) {
        let mut tuner: Tuner = self.engine.pipboy.tuner;
        tuner.update(&mut self.engine);
        self.engine.pipboy.tuner = tuner;
    }
}

#[test]
#[ignore = "needs the game"]
fn the_dial_moves_the_same() {
    with_game(&stand_ins(), |game| {
        let random = &mut Random::new(9);
        let mut heard = BTreeMap::<String, usize>::new();
        for number in 0..series(300) {
            let world = World { frequency: pick(random, &FREQUENCIES), ..World::default() };
            WORLD.set(world.clone());
            let theirs_side = Theirs::new(game);
            let mut ours = Ours { page: RadioPage::default(), engine: Engine::new(world), movie: Store::new() };
            let settings = game.settings::<Settings>(if number % 3 == 0 { number } else { 0 });
            ours.engine.pipboy.tuner.settings = settings;
            for step in 0..60 {
                let what = random.below(12);
                match what {
                    0 | 1 => {
                        let is_at_dial: bool = read(theirs_side.menu, Theirs::IS_AT_DIAL);
                        let event = pick(random, &[Event::Entered, Event::Left, Event::Opened, Event::Closed]);
                        ours.page(|page, reach| page.hear(event, reach));
                        // What the menu asks before it does this.
                        if (event == Event::Entered && !is_at_dial) || (event == Event::Left && is_at_dial) {
                            theirs_side.toggle();
                        }
                    }
                    2 => {
                        let frequency = pick(random, &[FREQUENCIES[3], ours.engine.world.frequency]);
                        let arguments = [Value::Number(frequency.into())];
                        ours.page(|page, reach| {
                            page.call("ToggleRadioStationActiveStatus", &arguments, reach);
                        });
                        theirs_side.choose(frequency);
                    }
                    3 if random.below(4) == 0 => {
                        // Somebody else sets the radio, such as a script.
                        let frequency = pick(random, &FREQUENCIES);
                        ours.engine.world.frequency = frequency;
                        theirs(|world| world.frequency = frequency);
                    }
                    _ => {
                        ours.update();
                        theirs_side.update();
                    }
                }
                let (our_log, their_log) =
                    (mem::take(&mut ours.engine.world.log), theirs(|world| mem::take(&mut world.log)));
                assert_eq!(our_log, their_log, "after {what} in step {step} of series {number} with {settings:?}");
                for line in our_log {
                    *heard.entry(line.split(' ').next().unwrap().to_owned()).or_default() += 1;
                }
                let state = |world: &World| (world.is_on, world.frequency.to_bits());
                assert_eq!(state(&ours.engine.world), theirs(|world| state(world)));
            }
        }
        for what in ["tune", "needle", "switch", "gesture", "no", "UIPipBoyRadioStaticBurst"] {
            assert!(heard.get(what).is_some_and(|count| *count > 100), "{what} is rare: {heard:?}");
        }
        game.settings::<Settings>(0);
    });
}
