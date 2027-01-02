//! The menu that asks for a settlement.

use std::{
    ffi::{CString, c_char},
    sync::Mutex,
};

use f4_core::random::Random;
use f4_forms::{FormId, FormType, keyword::Keyword, world_location::WorldLocation};
use f4_ui::{
    buttons::Request as BarRequest,
    menus::{
        caravan::{self, Asker, Host, Limits, Purpose, Request, Rules, Settlement, Texts},
        lock::BarHost,
    },
    movie::screen::Fit,
    objects::color::GameColors,
};
use f4_world::{Message, Reference, References};
use glam::Vec3;

use super::{
    border::{
        Address, Changed, StandIn, WORLD, World, call, get, global, heard, lock, memory, say, set, set_colors, text_at,
        with_border,
    },
    original,
    ours::{Ours, note, surroundings},
    shown::{assert_same, choose_colors},
    theirs::{Theirs, message},
};

const MENU: &str = "Workshop_CaravanMenu";
const ROOT: &str = "root1";
/// The forms that the game knows by name: who is sent home, and who leads a caravan, outposts of raiders, their vassals,
/// and the keyword of workbenches.
const HOME: usize = 0x1_459d_73c0;
const CARAVAN: usize = 0x1_459d_7388;
const RAIDERS: usize = 0x1_459d_d7f0;
const VASSALS: usize = 0x1_459d_d828;
const WORKBENCH: usize = 0x1_458d_fde8;
/// The list of all workbenches, by their handles.
const WORKBENCHES: usize = 0x1_401f_65e0;

/// What the game finds of a settlement.
#[derive(Debug)]
struct Twin {
    workbench: Address,
    location: Address,
    name: CString,
}

/// What stands behind the functions of the game that the menu asks.
#[derive(Debug, Default)]
struct Places {
    settlements: Vec<Settlement>,
    theirs: Vec<Twin>,
    asker: Address,
    /// The name of whoever asks.
    asker_name: CString,
    home: Address,
    workbenches: Address,
    /// The worlds, each in the one behind it.
    worlds: Vec<Address>,
}

static PLACES: Mutex<Option<Places>> = Mutex::new(None);

fn with_places<R>(action: impl FnOnce(&Places) -> R) -> R {
    action(lock(&PLACES).as_ref().expect("the places are made"))
}

mod instead {
    use super::*;

    fn of_workbench<R: Default>(thing: Address, action: impl FnOnce(&Settlement, &Twin) -> R) -> R {
        with_places(|places| {
            let found = places.settlements.iter().zip(&places.theirs).find(|(_, theirs)| theirs.workbench == thing);
            found.map(|(ours, theirs)| action(ours, theirs)).unwrap_or_default()
        })
    }

    /// `Workshop::QAllWorkshopsArray`
    pub extern "win64" fn workbenches() -> Address {
        with_places(|places| places.workbenches)
    }
    /// `Workshop::GetWorkshop`: the settlement of whoever asks has a workbench that is in no list.
    pub extern "win64" fn workbench_of(thing: Address) -> Address {
        with_places(|places| if thing == places.asker && places.home != 0 { thing } else { 0 })
    }
    /// `TESObjectREFR::GetCurrentLocation`
    pub extern "win64" fn location(thing: Address) -> Address {
        let home = with_places(|places| (thing == places.asker).then_some(places.home));
        match home {
            Some(home) if home != 0 => home,
            _ => of_workbench(thing, |_, theirs| theirs.location),
        }
    }
    /// `BGSLocation::FindLocationWithKeyword`
    pub extern "win64" fn with_keyword(location: Address, _: Address) -> Address {
        location
    }
    /// `BGSLocation::AreLocationsLinked`
    pub extern "win64" fn are_linked(_: Address, location: Address, _: Address) -> bool {
        with_places(|places| {
            let found = places.theirs.iter().position(|theirs| theirs.location == location);
            found.is_some_and(|place| places.settlements[place].is_supplied)
        })
    }
    /// `TESObjectREFR::GetWorldspace`
    pub extern "win64" fn world_of(thing: Address) -> Address {
        let depth = of_workbench(thing, |ours, _| ours.worlds.len());
        with_places(|places| if depth == 0 { 0 } else { places.worlds[places.worlds.len() - depth] })
    }
    /// `TESWorldSpace::GetParentWorldSimple`
    pub extern "win64" fn world_above(world: Address) -> Address {
        with_places(|places| {
            let place = places.worlds.iter().position(|other| *other == world).unwrap();
            places.worlds.get(place + 1).copied().unwrap_or(0)
        })
    }
    /// `Workshop::GetPopulation`
    pub extern "win64" fn people(thing: Address) -> u32 {
        of_workbench(thing, |ours, _| ours.people)
    }
    /// `TESQuest::IsFormReserved`
    pub extern "win64" fn is_reserved(number: u32) -> bool {
        with_places(|places| {
            let found = places.theirs.iter().position(|theirs| get::<u32>(theirs.workbench, 0x14) == number);
            found.is_some_and(|place| places.settlements[place].is_reserved)
        })
    }
    /// `TESFullName::GetFullName`
    pub extern "win64" fn name(form: Address) -> *const c_char {
        with_places(|places| {
            places.theirs.iter().find(|theirs| theirs.location == form).map_or(std::ptr::null(), |it| it.name.as_ptr())
        })
    }
    /// `TESObjectREFR::GetDisplayFullName`
    pub extern "win64" fn display_name(_: Address) -> *const c_char {
        with_places(|places| places.asker_name.as_ptr())
    }
    /// `TESObjectREFR_Events::SendWNPCTransferEvent`
    pub extern "win64" fn send_somebody(who: *const Address, location: Address, _: Address) {
        // SAFETY: the game gives a pointer to who is sent.
        let who = unsafe { *who };
        let number = if location == 0 { 0 } else { get::<u32>(location, 0x14) };
        say(format!("sends {} to {number:x}", if who == 0 { "nobody" } else { "somebody" }));
    }
}

/// Our game.
struct Engine {
    messages: Vec<Message>,
    request: Request,
    settlements: Vec<Settlement>,
    limits: Limits,
    colors: GameColors,
}
surroundings!(Engine);

impl BarHost for Engine {
    fn colors(&self) -> GameColors {
        self.colors
    }
    fn ask_bar(&mut self, _: BarRequest) {}
}

impl Host for Engine {
    fn request(&mut self) -> Request {
        self.request.clone()
    }
    fn settlements(&self) -> Vec<Settlement> {
        self.settlements.clone()
    }
    fn rules(&self) -> Rules {
        Rules::default()
    }
    fn limits(&self) -> Limits {
        self.limits.clone()
    }
    fn texts(&self) -> Texts {
        Texts::default()
    }
    fn answer(&mut self, location: Option<FormId>) {
        if let Some(location) = location {
            let who = if self.request.asker.is_some() { "somebody" } else { "nobody" };
            // A form that is not there is nothing for the game.
            let is_known = self.settlements.iter().any(|settlement| settlement.location == Some(location));
            say(format!("sends {who} to {:x}", if is_known { location.0 } else { 0 }));
        }
    }
    fn send(&mut self, message: Message) {
        note(&message);
    }
}

fn stand_ins() -> Vec<StandIn> {
    vec![
        (WORKBENCHES, instead::workbenches as _),
        (0x1_401f_5800, instead::workbench_of as _),
        (0x1_4040_eff0, instead::location as _),
        (0x1_4037_f0b0, instead::with_keyword as _),
        (0x1_4038_1530, instead::are_linked as _),
        (0x1_4040_f290, instead::world_of as _),
        (0x1_4049_35e0, instead::world_above as _),
        (0x1_401e_e910, instead::people as _),
        (0x1_405d_bd90, instead::is_reserved as _),
        (0x1_4015_99b0, instead::name as _),
        (0x1_4040_b760, instead::display_name as _),
        (0x1_4043_6520, instead::send_somebody as _),
    ]
}

/// A `BGSListForm` with these forms.
fn form_list(forms: &[Address]) -> Address {
    let list = memory(0x100);
    set(list, 0x20, forms.to_vec().leak().as_ptr());
    set(list, 0x30, forms.len() as u32);
    list
}

/// What was made up for both sides.
struct Situation {
    request: Request,
    limits: Limits,
    /// The address of the handle of who asks.
    asker: Address,
    purpose: Address,
    lists: [Address; 2],
    highlighted: Address,
}

/// The worlds of a settlement that is so deep in them.
fn world_ids(depth: usize) -> Vec<FormId> {
    (3 - depth..3).map(|place| FormId(place as u32 + 1)).collect()
}

fn known(place: usize) -> Address {
    get(place, 0)
}

fn id(form: Address) -> FormId {
    FormId(get(form, 0x14))
}

/// Makes up a settlement with some of these keywords, and gives the handle of its workbench too.
fn make_settlement(
    number: u32,
    keywords: &[Address],
    references: &mut References,
    random: &mut Random,
    game: &f4_oracle::game::Game,
) -> (Settlement, Twin, u32) {
    const NAMES: [&str; 6] = ["Sanctuary", "Red Rocket", "Ünïcode", "", "The Castle", "Spectacle Island"];
    let workbench = original::make_thing(game, FormId(0xff00_0100 + number), 0);
    let location = if random.below(8) == 0 { 0 } else { game.create_form(WorldLocation::TAG).unwrap().address };
    if location != 0 {
        set(location, 0x14, 0xff00_0200 + number);
        original::world().forms.insert(0xff00_0200 + number, location);
    }
    let position = Vec3::from_array(std::array::from_fn(|_| (random.below(7) as f32 - 3.0) * 12_500.0));
    set(workbench, original::POSITION, [position.x, position.y, position.z, 0.0]);
    let owned: Vec<Address> = keywords.iter().copied().filter(|_| random.below(4) == 0).collect();
    let is_owned = random.below(3) != 0;
    {
        let mut world = original::world();
        world.keywords.extend(owned.iter().map(|keyword| (workbench, *keyword)));
        world.keywords.insert((workbench, known(WORKBENCH)));
    }
    let ownership = original::actor_value(game, 0x3a0);
    original::world()
        .values
        .insert((workbench, ownership), original::Value { base: f32::from(u8::from(is_owned)), ..Default::default() });
    let mut handle = 0_u32;
    call!(0x1_4041_1410, (Address, *mut u32) -> Address, workbench, &mut handle);
    let name = NAMES[random.below(NAMES.len() as u32) as usize];
    let settlement = Settlement {
        workbench: references.add(Reference::object(FormId(0xff00_0100 + number))).unwrap(),
        location: (location != 0).then(|| id(location)),
        name: name.into(),
        keywords: owned.iter().map(|keyword| id(*keyword)).collect(),
        is_owned,
        is_supplied: random.below(4) == 0,
        is_reserved: random.below(3) == 0,
        people: random.below(4) * 7,
        worlds: world_ids(random.below(4) as usize),
        position,
    };
    (settlement, Twin { workbench, location, name: CString::new(name).unwrap() }, handle)
}

/// Makes up some settlements, and what somebody wants of them.
fn make_up(random: &mut Random, game: &f4_oracle::game::Game) -> Situation {
    let worlds: Vec<Address> = (0..3).map(|_| memory(0x400)).collect();
    let other = game.create_form(Keyword::TAG).unwrap().address;
    set(other, 0x14, 0xff00_0c01_u32);
    let keywords = [known(RAIDERS), known(VASSALS), other];

    let mut references = References::default();
    let has_lists = [random.below(4) == 0, random.below(4) == 0];
    let flags: [bool; 5] = std::array::from_fn(|_| random.below(3) == 0);
    let asker_is_workbench = random.below(4) == 0;
    let (has_home, is_home_known) = (random.below(3) != 0, random.below(3) != 0);
    let purpose = random.below(3);
    let question = ["", "Send %s?", "Move"][random.below(3) as usize];
    let count = random.below(12) as usize;
    let (mut settlements, mut theirs, mut handles) = (Vec::new(), Vec::new(), Vec::new());
    for number in 0..count as u32 {
        let (settlement, twin, handle) = make_settlement(number, &keywords, &mut references, random, game);
        settlements.push(settlement);
        theirs.push(twin);
        handles.push(handle);
    }

    let asker_place = (asker_is_workbench && count > 0).then(|| random.below(count as u32) as usize);
    let asker = match asker_place {
        Some(place) => theirs[place].workbench,
        None => original::make_thing(game, FormId(0xff00_0900), 0),
    };
    let located: Vec<usize> = (0..count).filter(|place| theirs[*place].location != 0).collect();
    let home = match (has_home, is_home_known, located.as_slice()) {
        _ if asker_place.is_some() => asker_place.map_or(0, |place| theirs[place].location),
        (true, true, [_, ..]) => theirs[located[random.below(located.len() as u32) as usize]].location,
        (true, ..) => game.create_form(WorldLocation::TAG).unwrap().address,
        (false, ..) => 0,
    };
    let key = match asker_place {
        Some(place) => settlements[place].workbench,
        None => references.add(Reference::object(FormId(0xff00_0900))).unwrap(),
    };
    let highlighted = located
        .first()
        .filter(|_| random.below(2) == 0)
        .map_or(0, |_| theirs[located[random.below(located.len() as u32) as usize]].location);
    let charisma = random.below(6) as f32 * 1.5;
    let player = get::<Address>(global::PLAYER, 0);
    original::prepare_thing(player, FormId(0x14), 0);
    let value = original::actor_value(game, 0x88);
    original::world().values.insert((player, value), original::Value { base: charisma, ..Default::default() });
    set(player, 0x8b0, worlds[1]);

    let workbenches = memory(0x20);
    set(workbenches, 0x10, handles.len() as u32);
    set(workbenches, 0, handles.leak().as_ptr());
    let asker_name = ["Sturges", "Ünïcode", ""][random.below(3) as usize];
    let lists = [[known(RAIDERS), other], [known(VASSALS), other]];
    let request = Request {
        // Without one the game crashes.
        asker: Some(Asker {
            key,
            name: asker_name.into(),
            home: (home != 0).then(|| id(home)),
            is_workbench: asker_place.is_some(),
        }),
        purpose: [Purpose::Home, Purpose::Caravan, Purpose::Other][purpose as usize],
        question: question.into(),
        highlighted: (highlighted != 0).then(|| id(highlighted)),
        included: has_lists[0].then(|| lists[0].map(id).to_vec()),
        excluded: has_lists[1].then(|| lists[1].map(id).to_vec()),
        only_with_people: flags[0],
        only_owned: flags[1],
        has_heading: flags[2],
        only_for_raiders: flags[3],
        disables_reserved: flags[4],
    };
    let limits = Limits {
        charisma,
        worlds_of_player: world_ids(2),
        raiders: Some(id(known(RAIDERS))),
        vassals: Some(id(known(VASSALS))),
    };
    let mut handle = 0_u32;
    call!(0x1_4041_1410, (Address, *mut u32) -> Address, asker, &mut handle);
    let asker_handle = memory(4);
    set(asker_handle, 0, handle);
    *lock(&PLACES) = Some(Places {
        settlements,
        theirs,
        asker,
        asker_name: CString::new(asker_name).unwrap(),
        home,
        workbenches,
        worlds,
    });
    Situation {
        request,
        limits,
        asker: asker_handle,
        purpose: [known(HOME), known(CARAVAN), other][purpose as usize],
        lists: [0, 1].map(|place| if has_lists[place] { form_list(&lists[place]) } else { 0 }),
        highlighted,
    }
}

impl Situation {
    /// Asks the game how many settlements there are.
    fn count(&self) -> u32 {
        self.ask(0x1_40c0_1630)
    }

    /// Calls a function of the game with the request.
    fn ask<R>(&self, address: usize) -> R {
        type Ask<R> = unsafe extern "win64" fn(
            Address,
            Address,
            *const Address,
            Address,
            Address,
            Address,
            bool,
            bool,
            bool,
            bool,
            bool,
            Address,
            u32,
        ) -> R;
        let question = self.question();
        // SAFETY: the signature of `nsWS_Caravan::CanShowMenu` and `ShowMenu`, by what they read from the stack.
        let ask: Ask<R> = unsafe { super::player::original(address) };
        let Request { only_with_people, only_owned, has_heading, only_for_raiders, disables_reserved, .. } =
            self.request;
        // SAFETY: all of these live on.
        unsafe {
            ask(
                self.asker,
                self.purpose,
                &question,
                self.highlighted,
                self.lists[0],
                self.lists[1],
                only_with_people,
                only_owned,
                !has_heading,
                only_for_raiders,
                disables_reserved,
                0,
                0,
            )
        }
    }

    /// The question as a `BSString`, whose first field is its text.
    fn question(&self) -> Address {
        CString::new(&*self.request.question).unwrap().into_raw().expose_provenance()
    }

    /// The data of the message that opens the menu, a `MessageData`.
    fn data(&self) -> Address {
        let data = memory(0x70);
        set(data, 0x18, get::<u32>(self.asker, 0));
        set(data, 0x20, self.purpose);
        set(data, 0x28, self.lists[0]);
        set(data, 0x30, self.lists[1]);
        set(data, 0x38, self.highlighted);
        set(data, 0x50, self.question());
        let request = &self.request;
        let flags = [
            request.only_with_people,
            request.only_owned,
            !request.has_heading,
            request.only_for_raiders,
            request.disables_reserved,
        ];
        set(data, 0x60, flags);
        data
    }
}

fn with_caravans(action: impl FnOnce(&f4_oracle::game::Game)) {
    with_caravans_and(&[], action);
}

/// The same with more functions that stand for those of the game.
fn with_caravans_and(functions: &[StandIn], action: impl FnOnce(&f4_oracle::game::Game)) {
    let mut game = crate::stage::alone();
    for (number, place) in (0xff00_0c10_u32..).zip([HOME, CARAVAN, RAIDERS, VASSALS]) {
        let keyword = game.create_form(Keyword::TAG).unwrap().address;
        set(keyword, 0x14, number);
        set(place, 0, keyword);
    }
    let player = original::make_thing(&game, FormId(0x14), 0);
    let _player = Changed::new(global::PLAYER, player);
    let address: *const f4_oracle::game::Game = &*game;
    with_border(&mut game, &[&stand_ins(), functions].concat(), || {
        // SAFETY: nobody changes the game while this runs, as all stand-ins are there already.
        action(unsafe { &*address });
    });
}

/// The data of the message that opened the menu last.
static OPENED_WITH: Mutex<Address> = Mutex::new(0);

#[test]
#[ignore = "needs the game's executable and files"]
fn the_menu_opens_for_the_same_reasons() {
    /// `nsWS_Caravan::ShowMenu`, with what the other function for the same question takes too.
    const SHOW: usize = 0x1_40c0_1480;
    /// Where somebody has their state, and where the life is in that.
    const STATE: usize = 0x130;
    const LIFE: u32 = 17;
    const STATES: u32 = 10;
    /// The queue for messages to menus.
    const QUEUE: usize = 0x1_458d_0ac8;
    extern "win64" fn open(_: Address, menu: Address, number: u32, data: *const Address) {
        // SAFETY: the game gives a pointer to what holds on to the data.
        *lock(&OPENED_WITH) = unsafe { *data };
        crate::border::instead::send(0, menu, number);
    }
    with_caravans_and(&[(0x1_40c0_32a0, open as _)], |game| {
        let _queue = Changed::new(QUEUE, memory(0x10));
        let _menus = Changed::new(global::MENUS, memory(0x1000));
        let situation = make_up(&mut Random::new(7), game);
        let player: Address = get(global::PLAYER, 0);
        for (life, is_open) in (0..STATES).flat_map(|life| [(life, false), (life, true)]) {
            set(player, STATE, life << LIFE);
            lock(&WORLD).open = if is_open { vec![MENU.to_owned()] } else { Vec::new() };
            heard();
            let is_shown = situation.ask::<bool>(SHOW);
            let their_log = heard();
            // They are dying, or dead.
            let ours = caravan::opening(matches!(life, 1 | 2), is_open);
            assert_eq!(ours.is_some(), is_shown);
            ours.iter().for_each(note);
            assert_eq!(heard(), their_log, "{life} {is_open}");
            if is_shown {
                let [theirs, here] = [*lock(&OPENED_WITH), situation.data()];
                // Who asks and for what, then the flags. The question is a text elsewhere.
                assert_eq!(get::<u32>(theirs, 0x18), get::<u32>(here, 0x18));
                assert_eq!(get::<[u64; 4]>(theirs, 0x20), get::<[u64; 4]>(here, 0x20));
                assert_eq!(get::<[u8; 5]>(theirs, 0x60), get::<[u8; 5]>(here, 0x60));
                assert_eq!(text_at(get(theirs, 0x50)), &*situation.request.question);
            }
        }
        set(player, STATE, 0_u32);
        lock(&WORLD).open = Vec::new();
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn settlements_are_offered_the_same() {
    with_caravans(|game| {
        let (mut offered, mut most) = (0, 0);
        for seed in super::rounds(1_500) {
            let mut random = Random::new(seed);
            let situation = make_up(&mut random, game);
            let settlements = with_places(|places| places.settlements.clone());
            let ours = situation.request.count(&settlements, &Rules::default(), &situation.limits) as u32;
            assert_eq!(ours, situation.count(), "{seed}: {:#?} {settlements:#?}", situation.request);
            offered += u32::from(ours > 0);
            most = most.max(ours);
        }
        assert!(offered > 300 && most > 5, "{offered} {most}");
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_menu_for_settlements_shows_and_answers_the_same() {
    const CONSTRUCTOR: usize = 0x1_40c0_0ab0;
    with_caravans(|game| {
        let (mut entries, mut answers) = (0, 0);
        for seed in super::rounds(60) {
            let mut random = Random::new(seed);
            let situation = make_up(&mut random, game);
            let colors = choose_colors(&mut random);
            set_colors(&colors);
            *lock(&WORLD) = World { open: Vec::new(), uses_gamepad: random.below(2) == 0 };
            let mut theirs = Theirs::made_by(CONSTRUCTOR, ROOT);
            assert_eq!(theirs.receive(message::SHOW, MENU, situation.data()), 0);
            let their_log = heard();
            let engine = Engine {
                messages: Vec::new(),
                request: situation.request.clone(),
                settlements: with_places(|places| places.settlements.clone()),
                limits: situation.limits.clone(),
                colors,
            };
            let show = caravan::opening(false, false).unwrap();
            let mut ours = Ours::open(caravan::kind::<Engine>(), Fit::Stretch, show, engine);
            assert_eq!(heard(), their_log, "{seed}");
            assert_eq!(
                f4_ui::menu::Behavior { surface: f4_ui::menu::Surface::Screen, ..ours.behavior() },
                theirs.behavior()
            );

            let list = [&mut *ours.movie.borrow_mut(), &mut theirs.movie]
                .map(|movie| super::shown::list_length(movie, "root1.CaravanList_mc.entryList"));
            assert_eq!(list[0], list[1]);
            entries += list[0];
            for step in 0..12 {
                // Arrows, enter, and what closes the menu.
                let code = [13, 27, 38, 38, 40, 40, 40][random.below(7) as usize];
                for is_down in [true, false] {
                    let input = f4_ui::movie::Input::Key { code, is_down };
                    theirs.input(input);
                    theirs.advance(0.04);
                    let their_log = heard();
                    ours.input(input);
                    ours.frame(0.04);
                    assert_eq!(heard(), their_log, "{seed} {step}: key {code}");
                    assert_same(&mut ours.movie.borrow_mut(), &mut theirs.movie, &format!("{seed} {step}: key {code}"));
                }
                let action = ["Accept", "Cancel", "Up", "Down"][random.below(4) as usize];
                for value in [1.0, 0.0] {
                    let is_taken = theirs.offer(action, value, 0.0);
                    let their_log = heard();
                    answers += usize::from(their_log.iter().any(|line| line.starts_with("sends")));
                    assert_eq!(ours.act(action, value, 0.0), is_taken, "{seed} {step}: {action}");
                    assert_eq!(heard(), their_log, "{seed} {step}: {action}");
                }
            }
            theirs.receive(message::HIDE, MENU, 0);
            theirs.close();
            let their_log = heard();
            ours.close();
            assert_eq!(heard(), their_log, "{seed}: closing");
        }
        assert!(entries > 50 && answers > 10, "{entries} {answers}");
    });
}
