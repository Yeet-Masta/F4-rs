//! Commands that leave the work to other parts of the game ask the same of them.

use std::sync::Arc;

use f4_core::random::Random;
use f4_forms::{FormId, Link};
use f4_gameplay::{
    Engine,
    commands::{
        Running,
        world::{Elsewhere, Parts, Wish, carry_out},
    },
    quests::{
        Quests,
        event::{Event, EventKind, Told},
    },
    scripts::form_list::AddedForms,
    statistics::Statistics,
};
use f4_script::console::{Argument, Call, World};
use f4_world::{
    Reference,
    cells::{self, Clock, Place, square_at},
    places::Places,
    weather::Course,
};
use glam::Vec3;

use super::{
    super::asking::{COMMANDS, Typed, bits},
    any, command,
    forms::{self, KEYWORD, LIST, LOCATIONS, MESSAGE, MESSAGE_TITLE, ROOMS, SQUARE, WEATHER, WORLD},
    original::{Original, Start, find},
    things::{NoFiles, PLAYER, place},
};

/// Writes down what is wanted, in the words of the game's stand-ins. Cells that somebody named are written as they are,
/// as the original only looks for them later.
#[derive(Default)]
struct Notes(Vec<String>, bool);

impl Elsewhere for Notes {
    fn take(&mut self, wish: Wish) -> Option<Wish> {
        match wish {
            Wish::Enter(place) if self.1 => self.0.push(format!("enter {place:?}")),
            Wish::Enter(Place::Square(world, [east, north])) => {
                self.0.push(format!("square {east} {north} of {:x}", world.id.0));
                self.0.push("visit '' 1".to_owned());
            }
            Wish::Rumble { strengths, seconds } => {
                self.0.extend([0, 1].map(|motor| format!("rumble {motor} {} {seconds}", strengths[motor])));
            }
            Wish::ShakeCamera { strength, seconds, from } => {
                self.0.push(format!("shake {strength} {:?} {seconds}", from.unwrap().to_array()));
            }
            Wish::Stand { place, position, angle } => {
                let [cell, world] = match place {
                    Place::Room(room) => [room.id.0, 0],
                    Place::Square(world, at) => {
                        // The original finds the square by the position, when they come there.
                        assert_eq!(at, square_at(position.truncate()));
                        [0, world.id.0]
                    }
                };
                let [position, angle] = [position, angle].map(|vector| vector.to_array());
                self.0.push(format!("player in {cell:x} of {world:x} at {position:?} turned {angle:?}"));
            }
            Wish::AllowFastTravel(is_allowed) => self.0.push(format!("feature 4 {is_allowed} 3")),
            Wish::PassTime(hours) => self.0.push(format!("rest {hours}")),
            Wish::SwitchRadio(is_on) => self.0.push(format!("radio {is_on} true")),
            Wish::TuneRadio(frequency) => self.0.push(format!("tune {frequency} false")),
            Wish::Wetness(wetness) => self.0.push(format!("wet {wetness}")),
            Wish::Rain(rain) => self.0.push(format!("rain {rain}")),
            Wish::Enter(Place::Room(_)) => return Some(wish),
        }
        None
    }
}

/// Both worlds with a single thing, which is the player.
struct Both {
    original: Original,
    engine: Engine,
    places: Places,
    lists: AddedForms,
    quests: Quests,
}

/// What came of a command here.
struct Ours {
    value: Option<f32>,
    lines: Vec<String>,
    wishes: Vec<String>,
}

const SPOT: Vec3 = Vec3::new(5000.5, -6000.0, 7.0);

impl Both {
    fn new() -> Self {
        let original = Original::new();
        let start = Start {
            id: PLAYER,
            base: 7,
            is_person: true,
            cell: SQUARE,
            position: SPOT,
            angle: Vec3::ZERO,
            scale: 100,
            flags: 0,
            is_open: false,
            lock: None,
            marker: None,
        };
        original.set_player(original.add(&start));
        for room in ROOMS {
            const IS_ROOM: u16 = 1;
            original.set_cell(room, IS_ROOM, 0);
        }
        let mut engine = Engine { forms: Arc::new(forms::read()), ..Engine::default() };
        let mut player = Reference::actor(FormId(PLAYER));
        player.position = SPOT;
        engine.references.add(player).unwrap();
        Self { original, engine, places: Places::default(), lists: AddedForms::default(), quests: Quests::default() }
    }

    /// Carries out a command on both sides, and compares the value. Gives what the game said, and what came of it here.
    fn carry_out(&mut self, name: &str, given: &[Typed]) -> (Vec<String>, Ours) {
        let asked = command(&self.original.game, name);
        let (value, said) = self.original.carry_out(&asked, find(PLAYER), given);
        let typed: Vec<Argument> = given.iter().map(|typed| typed.ours.clone()).collect();
        let (mut files, mut notes) = (NoFiles, Notes(Vec::new(), name == "CenterOnCell"));
        let mut running = Running::new(&mut self.engine, &mut files);
        running.world_parts = Parts {
            places: Some(&mut self.places),
            quests: Some(&mut self.quests),
            lists: Some(&mut self.lists),
            elsewhere: Some(&mut notes),
        };
        let ours = carry_out(&mut running, &asked.call(PLAYER, &typed));
        let lines = running.lines;
        assert_eq!(bits(ours), bits(value), "{name} {typed:?}");
        (said, Ours { value, lines, wishes: notes.0 })
    }
}

fn form(id: u32) -> Typed {
    if id == 0 { Typed::NOTHING } else { Typed::form(find(id), id) }
}

#[test]
#[ignore = "needs the game's executable"]
fn numbers_are_the_same() {
    let mut both = Both::new();
    let mut random = Random::new(3);
    let special = [0.0, 1.0, -1.0, 2.718_281_7, f32::INFINITY, f32::NAN, 1e-40];
    for _ in 0..2_000 {
        let number = |random: &mut Random| {
            let usual = random.between(-50.0, 900.0);
            Typed::number(if random.below(4) == 0 { any(random, &special) } else { usual })
        };
        for name in ["Sqrt", "Log", "Abs"] {
            let mut given = vec![number(&mut random)];
            if name == "Log" && random.below(2) == 0 {
                given.push(number(&mut random));
            }
            both.carry_out(name, &given);
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn commands_that_do_nothing_do_nothing() {
    let mut both = Both::new();
    for name in [
        "EnterTrigger",
        "SavePCFace",
        "SetAllReachable",
        "SetBroadcastState",
        "SetNoAvoidance",
        "ShowLockpickMenu",
        "ShowLockpickMenuDebug",
        "StartMisterSandMan",
    ] {
        let before = both.original.now(find(PLAYER));
        let (said, ours) = both.carry_out(name, &[]);
        assert_eq!((said, ours.value), (Vec::new(), Some(0.0)), "{name}");
        assert_eq!(both.original.now(find(PLAYER)), before, "{name}");
        assert_eq!(ours.lines, [format!("{name} does nothing in the released game.")]);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn places_change_the_same() {
    let mut both = Both::new();
    let [one, other] = LOCATIONS;
    let location = |id| Link::new(FormId(id));
    for (is_cleared, was_ever) in [(0, false), (1, true), (0, true), (-3, true)] {
        let (said, _) = both.carry_out("SetLocationCleared", &[form(one), Typed::whole(is_cleared)]);
        let state = both.places.locations.get(location(one)).unwrap();
        assert_eq!(said, [format!("cleared {one:x} {}", state.is_cleared())]);
        assert_eq!(state.was_ever_cleared(), was_ever);
    }
    let (said, _) = both.carry_out("SetLocationCleared", &[form(0), Typed::whole(1)]);
    assert!(said.is_empty());

    let (said, _) = both.carry_out("SetKeywordDataForLocation", &[form(one), form(KEYWORD), Typed::number(2.5)]);
    let value = both.places.locations.get(location(one)).unwrap().value(Link::new(FormId(KEYWORD)));
    assert_eq!(said, [format!("value {one:x} {KEYWORD:x} {:x}", value.to_bits())]);
    for given in [[form(0), form(KEYWORD)], [form(one), form(0)]] {
        let [location, keyword] = given;
        let (said, _) = both.carry_out("SetKeywordDataForLocation", &[location, keyword, Typed::number(9.0)]);
        assert!(said.is_empty());
    }
    assert_eq!(both.places.locations.get(location(one)).unwrap().values().len(), 1);

    let (said, _) = both.carry_out("LinkLocations", &[form(one), form(0), form(KEYWORD)]);
    assert!(said.is_empty() && both.places.links.pairs(Link::new(FormId(KEYWORD))).is_empty());
    let (said, _) = both.carry_out("LinkLocations", &[form(one), form(other), form(KEYWORD)]);
    assert_eq!(said, [format!("linked {one:x} {other:x} {KEYWORD:x}")]);
    assert!(both.places.links.are_linked(location(one), location(other), Link::new(FormId(KEYWORD))));

    for room in ROOMS {
        let (said, _) = both.carry_out("SetCellFullName", &[form(room), form(MESSAGE)]);
        let state = both.engine.cells.states.get(Link::new(FormId(room))).unwrap();
        assert_eq!(said, [format!("title of {room:x}: {}", state.title.as_deref().unwrap())]);
        assert_eq!(state.title.as_deref(), Some(MESSAGE_TITLE));
    }
    let (said, _) = both.carry_out("SetCellFullName", &[form(SQUARE), form(0)]);
    assert!(said.is_empty() && both.engine.cells.states.get(Link::new(FormId(SQUARE))).is_none());
}

#[test]
#[ignore = "needs the game's executable"]
fn weather_changes_the_same() {
    let weather = Link::new(FormId(WEATHER));
    let [now, old] = [0x861, 0x862].map(|id| Some(Link::new(FormId(id))));
    let before = Course { weather: now, before: old, progress: 0.25, ..Course::default() };
    let mut both = Both::new();
    both.engine.calendar.hour = 9.5;
    for given in [vec![], vec![Typed::whole(0)], vec![Typed::whole(1)], vec![Typed::whole(-1)]] {
        let given = [vec![form(WEATHER)], given].concat();
        for name in ["SetWeather", "ForceWeather"] {
            both.engine.weather = before;
            let (said, _) = both.carry_out(name, &given);
            let [said] = said.try_into().unwrap();
            let is_forced = said.contains("true") && !said.ends_with("true true");
            let mut expected = before;
            if name == "SetWeather" {
                assert_eq!(said, format!("weather becomes {WEATHER:x} {is_forced} false"));
                expected.change_to(weather, is_forced, false, 9.5);
            } else {
                assert_eq!(said, format!("weather is {WEATHER:x} {is_forced}"));
                expected.set(weather, is_forced, 9.5);
            }
            assert_eq!(both.engine.weather, expected, "{name}");
            assert_ne!(expected, before);
        }
    }
    both.engine.weather = Course { forced: Some(weather), ..before };
    let (said, _) = both.carry_out("ReleaseWeatherOverride", &[]);
    assert_eq!(said, ["weather is free"]);
    assert_eq!(both.engine.weather, Course { chooses_again: true, ..before });
}

#[test]
#[ignore = "needs the game's executable"]
fn lists_links_and_statistics_change_the_same() {
    let mut both = Both::new();
    let list = Link::new(FormId(LIST));
    let (said, ours) = both.carry_out("AddFormToFormList", &[form(LIST), form(KEYWORD)]);
    assert_eq!(said, [format!("list {LIST:x} gets {KEYWORD:x}"), ours.lines.concat()]);
    assert_eq!(both.lists.of(list).collect::<Vec<_>>(), [FormId(KEYWORD)]);
    let (said, ours) = both.carry_out("AddFormToFormList", &[form(WEATHER), form(KEYWORD)]);
    assert_eq!(said, ours.lines);
    assert_eq!(said.len(), 1);
    for given in [[form(LIST), form(0)], [form(0), form(KEYWORD)]] {
        let (said, ours) = both.carry_out("AddFormToFormList", &given);
        assert!(said.is_empty() && ours.lines.is_empty());
    }
    let (said, ours) = both.carry_out("RevertFormList", &[form(LIST)]);
    assert_eq!(said, [format!("list {LIST:x} is as it was"), ours.lines.concat()]);
    assert_eq!(both.lists.of(list).count(), 0);
    let (said, ours) = both.carry_out("RevertFormList", &[form(WEATHER)]);
    assert_eq!(said, ours.lines);
    assert_eq!(said.len(), 1);

    let player = both.engine.references.key(FormId(PLAYER)).unwrap();
    for (to, keyword) in [(PLAYER, KEYWORD), (PLAYER, 0), (0, KEYWORD)] {
        let keywords = [vec![form(keyword)], vec![]];
        for more in keywords.into_iter().filter(|more| keyword == 0 || !more.is_empty()) {
            let (said, _) = both.carry_out("SetLinkedRef", &[vec![form(to)], more].concat());
            let label = (keyword != 0).then(|| Link::new(FormId(keyword)));
            let linked = both.engine.references.linked(player, label).map_or(0, |link| link.id.0);
            assert_eq!(said, [format!("link {PLAYER:x} {linked:x} {keyword:x}")]);
            assert_eq!(linked, to);
        }
    }

    let number = |statistics: &Statistics, name| statistics.named(name).unwrap();
    for (name, amount) in [("Locks Picked", 3), ("locks picked", -1), ("Game Difficulty", 2), ("survival denied", 1)] {
        let before = number(&both.engine.statistics, name);
        let (said, ours) = both.carry_out("ModPCMiscStat", &[Typed::text(name), Typed::whole(amount)]);
        let change = number(&both.engine.statistics, name) - before;
        if change == 0 {
            assert_eq!(said, ours.lines);
            assert_eq!(said, ["Nice try."]);
        } else {
            assert_eq!(said, [format!("statistic {} {change}", name.to_ascii_lowercase())]);
        }
    }

    assert_eq!(both.original.plays_credits(), 0.0);
    both.carry_out("ExitGame", &[]);
    let credits = both.engine.globals.get(Link::new(FormId(0x63)), &both.engine.calendar, &both.engine.forms);
    assert_eq!(Some(both.original.plays_credits()), credits);
}

#[test]
#[ignore = "needs the game's executable"]
fn others_are_asked_for_the_same() {
    let mut both = Both::new();
    for (east, north) in [(3, -4), (0, 0), (-32_768, 32_767), (70_000, -70_000)] {
        // Nobody is in a world here, so it is the first one.
        both.original.set_in_world(false);
        let square = [Typed::whole(east), Typed::whole(north)];
        for (name, given) in
            [("CenterOnExterior", square.to_vec()), ("CenterOnWorld", [vec![form(WORLD)], square.to_vec()].concat())]
        {
            let (said, ours) = both.carry_out(name, &given);
            assert_eq!(said, ours.wishes, "{name}");
            assert_eq!(said.len(), 2);
        }
    }
    let number = Typed::number;
    for given in [[1.0, 0.25, 2.0], [0.0, 3.5, -1.0]] {
        let (said, ours) = both.carry_out("SetRumble", &given.map(number));
        assert_eq!(said, ours.wishes);
        assert_eq!(said.len(), 2);
    }
    for given in [vec![0.25, 3.0], vec![7.0], vec![-2.0, 1.0], vec![f32::NAN], vec![]] {
        let given: Vec<_> = given.into_iter().map(number).collect();
        let (said, ours) = both.carry_out("CameraShake", &given);
        assert_eq!(said, ours.wishes);
        assert_eq!(said.len(), 1);
    }
    for number in [1, 0, -1, 8, i32::MIN] {
        for name in ["EnableFastTravel", "PassTime"] {
            let (said, ours) = both.carry_out(name, &[Typed::whole(number)]);
            assert_eq!(said, ours.wishes);
            assert_eq!(said.len(), usize::from(name == "EnableFastTravel" || number > 0));
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn cells_are_found_by_name() {
    let mut both = Both::new();
    let room = Place::Room(Link::new(FormId(ROOMS[0])));
    let square = Place::Square(Link::new(FormId(WORLD)), forms::AT);
    for (name, place) in [("MadeUpRoom", Some(room)), ("madeupSQUARE", Some(square)), ("Nowhere", None)] {
        let (said, ours) = both.carry_out("CenterOnCell", &[Typed::text(name)]);
        assert_eq!(said, [format!("visit '{name}' 0")]);
        assert_eq!(ours.wishes.first(), place.map(|place| format!("enter {place:?}")).as_ref());
        assert_eq!(ours.lines.is_empty(), place.is_some());
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_player_goes_to_the_same_place() {
    const GOAL: u32 = 0x0100_0000;
    let position = Vec3::new(4100.0, -8000.0, 33.5);
    for cell in [ROOMS[1], SQUARE] {
        let mut both = Both::new();
        let angle = Vec3::new(0.25, 0.5, 3.0);
        let goal = Start {
            id: GOAL,
            base: 0x800,
            is_person: false,
            cell,
            position,
            angle,
            scale: 100,
            flags: 0,
            is_open: false,
            lock: None,
            marker: None,
        };
        both.original.add(&goal);
        let mut thing = Reference::object(FormId(GOAL));
        (thing.position, thing.angle) = (position, angle);
        thing.flags = 1 << 10;
        let Engine { references, cells, forms, .. } = &mut both.engine;
        let key = references.add(thing).unwrap();
        let clock = Clock { hours: 0, is_cleared: &|_| false, factors: None };
        _ = cells.move_to(key, place(cell), &mut cells::Game { references, forms, clock });
        for offset in [&[][..], &[1.0], &[-3.0, 2.0, 90.0], &[5000.0, -200.0]] {
            let given: Vec<_> = [form(GOAL)].into_iter().chain(offset.iter().copied().map(Typed::number)).collect();
            let (said, ours) = both.carry_out("MoveToMarker", &given);
            assert_eq!(said, ours.wishes);
            assert_eq!(said.len(), 1);
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn it_gets_as_wet() {
    let mut both = Both::new();
    for level in [0.5, 0.0, 1.0, -2.0, 30.0] {
        let given = [Typed::number(level)];
        let (_, ours) = both.carry_out("SetWetnessLevel", &given);
        let wet = ours.wishes;
        let (_, ours) = both.carry_out("SetRainLevel", &given);
        let [wetness, rain] = both.original.downpour();
        assert_eq!([wet, ours.wishes].concat(), [format!("wet {wetness}"), format!("rain {rain}")]);
        assert_eq!([wetness, rain], [level; 2]);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn blocks_for_the_game_wait_for_menus() {
    let mut both = Both::new();
    for count in [None, Some(0), Some(1), Some(7)] {
        let is_time = both.original.is_time_for_game(count);
        // Only its name counts, and nobody gets at the real one.
        let mut command = COMMANDS.named("GetSelf").unwrap().clone();
        command.name = "GameMode".to_owned();
        let call = Call { command: &command, about: None, arguments: &[] };
        let mut files = NoFiles;
        let mut running = Running::new(&mut both.engine, &mut files);
        running.is_in_menu = count.is_some_and(|count| count > 0);
        assert_eq!(World::is_time_for(&mut running, &call), is_time, "{count:?}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn stories_hear_the_same() {
    let mut both = Both::new();
    let mut expected = Quests::default();
    for (place, references, numbers) in [
        (LOCATIONS[0], [PLAYER, 0], vec![3, -4]),
        (0, [0, PLAYER], vec![]),
        (LOCATIONS[1], [PLAYER, PLAYER], vec![i32::MIN]),
    ] {
        let forms = [KEYWORD, place, references[0], references[1]];
        let given: Vec<_> = forms.map(form).into_iter().chain(numbers.into_iter().map(Typed::whole)).collect();
        let (said, _) = both.carry_out("CreateEvent", &given);
        // The game's stand-in says what is in the event, in the order of its members.
        let said: Vec<i64> = said.concat().split(' ').map(|number| number.parse().unwrap()).collect();
        let form = |number: i64| Told::Form((number != 0).then_some(FormId(number as u32)));
        let (forms, numbers) = said.split_at(4);
        let numbers = numbers.iter().map(|&number| Told::Number(number as i32));
        let told = forms.iter().map(|&number| form(number)).chain(numbers).collect();
        expected.tell(Event { kind: EventKind::named(*b"SCPT").unwrap(), told });
        assert_eq!(format!("{:?}", both.quests), format!("{expected:?}"));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_radio_is_set_the_same() {
    let mut both = Both::new();
    for typed in [
        "on",
        "ENABLE",
        "off",
        "Disable",
        "98.5",
        "  101.25 mhz",
        "7e1",
        "-5",
        "-5.9",
        "-1e3",
        "-0.5",
        "0",
        "",
        "one",
        ".5",
        "+3",
        "1.2.3",
        "5e",
        "--3",
    ] {
        let (said, ours) = both.carry_out("PipboyRadio", &[Typed::text(typed)]);
        assert_eq!(said, ours.wishes, "'{typed}'");
    }
}
