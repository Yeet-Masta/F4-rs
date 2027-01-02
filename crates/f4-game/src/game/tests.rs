//! Frames of a small game that is made here: a world with a house in it, and the room of that house.

use std::{
    collections::BTreeSet,
    convert::Infallible,
    sync::{Arc, Mutex},
};

use f4_core::maths::Transform;
use f4_formats::plugin::Header;
use f4_forms::{
    FormId, Forms, Link,
    cell::Cell,
    load_order::{Plugin, Slot},
};
use f4_gameplay::{
    Engine,
    debris::{Hit, Instances, Kind},
    furnishings::opening::{is_open, set_open},
};
use f4_physics::{
    BodyKey, BodyState, Bounds, Change as PhysicsChange, Character, CharacterKey, CharacterState, Drive, Event,
    Hit as RayHit, Near, Physics, Pose, Ray, Sought, Steering, Sweep, System, SystemKey,
};
use f4_platform::{
    files::Files,
    input::{
        Hardware, Input, Settings, buttons::Button, gamepad, keyboard::Keyboard, mouse::Mouse, rumble::Strength,
        tables::Tables,
    },
    settings::{SettingsFiles, current::CurrentSettings},
};
use f4_save::{
    ChangedForm, LongList, ObjectChanges, ReferenceChanges, SavedPlugins,
    cell::PlayerPlace,
    player::{Globals, Statistics},
    quest::GlobalValue,
    reference::{
        ChangedObject, ChangedPlace, ChangedReference, CreatedFlags, CreatedReference, FormFlags, Place as SavedPlace,
        Position,
    },
    sky::{Sky, Weather},
};
use f4_world::{
    Clock, Reference, References, TimeStamp,
    cells::{CellRecords, Change, Place, PlacedThing},
    saved::SavedReference,
    weather::Course,
};
use glam::Vec3;

use super::{Game, Sources};
use crate::{
    debris,
    hits::Flight,
    picture::{Picture, Screen},
    saved::{SaveError, SavedGame},
    stage::Pace,
    things::things_in,
    viewpoint::Viewpoint,
};

const WORLD: u32 = 0x900;
const OTHER_WORLD: u32 = 0x910;
const ROOM: u32 = 0xa00;
const DOOR: u32 = 0x802;
const CRATE: u32 = 0x803;
/// The doors of the house, outside and inside.
const DOORS: [u32; 2] = [0xc00, 0xc01];
/// The ground is as high as this everywhere. Files have heights in steps of 8.
const FLOOR: f32 = 504.0;
/// The house is in the square 1, 0, and the door of its room is somewhere else in the room.
const HOUSE: [f32; 3] = [6000.0, 2000.0, FLOOR];
const IN_ROOM: [f32; 3] = [100.0, 0.0, 0.0];
/// Where one comes out of each door, and the way that one looks then, which is away from it.
const EXITS: [[f32; 4]; 2] = [[5900.0, 2000.0, FLOOR, -FRAC_PI_2], [200.0, 0.0, 0.0, FRAC_PI_2]];
const FRAC_PI_2: f32 = std::f32::consts::FRAC_PI_2;
/// Doors that nobody takes who wants to go into the house: one that is switched off and one of another world, which are
/// before it, and one that is a little behind it. They lead to where one comes out of the house.
const WRONG_DOORS: [(u32, [f32; 3]); 3] =
    [(0xc02, [5900.0, 2000.0, FLOOR]), (0xc03, [5900.0, 2000.0, FLOOR]), (0xc04, [6040.0, 2000.0, FLOOR])];

/// The weather that the worlds have, and that of a region in the east of the first one.
const CLIMATE: u32 = 0x810;
const CALM: u32 = 0x811;
const STORM: u32 = 0x812;
const EAST: u32 = 0x813;
const EAST_BEGINS: f32 = 10_000.0;
/// An impact that leaves marks, with its textures, and one that leaves none.
const TEXTURES: u32 = 0x820;
const IMPACT: u32 = 0x821;
const SOFT_IMPACT: u32 = 0x822;

const W: i32 = 0x57;
const E: i32 = 0x45;
const T: i32 = 0x54;
const G: i32 = 0x47;
const SPACE: i32 = 0x20;
const LEFT_SHIFT: i32 = 0xa0;
const ESCAPE: i32 = 0x1b;

fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag, &(data.len() as u16).to_le_bytes()[..], data].concat()
}

fn record(tag: &[u8; 4], id: u32, fields: &[Vec<u8>]) -> Vec<u8> {
    let data = fields.concat();
    let numbers = [data.len() as u32, 0, id, 0, 131].map(u32::to_le_bytes);
    [tag, numbers.as_flattened(), &data].concat()
}

fn group(label: u32, kind: u32, contents: &[Vec<u8>]) -> Vec<u8> {
    let contents = contents.concat();
    let numbers = [contents.len() as u32 + 24, label, kind, 0, 0].map(u32::to_le_bytes);
    [b"GRUP", numbers.as_flattened(), &contents].concat()
}

fn top_group(tag: &[u8; 4], contents: &[Vec<u8>]) -> Vec<u8> {
    group(u32::from_le_bytes(*tag), 0, contents)
}

fn numbers(numbers: &[f32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
}

/// Something in a cell, at this place.
fn thing(id: u32, base: u32, [x, y, z]: [f32; 3], others: &[Vec<u8>]) -> Vec<u8> {
    let place = field(b"DATA", &numbers(&[x, y, z, 0.0, 0.0, 0.0]));
    record(b"REFR", id, &[&[field(b"NAME", &base.to_le_bytes())], others, &[place]].concat())
}

/// A door that leads to another one, and where one comes out of it.
fn door(id: u32, place: [f32; 3], other: u32, [x, y, z, heading]: [f32; 4]) -> Vec<u8> {
    let exit = numbers(&[x, y, z, 0.0, 0.0, heading]);
    let leads = field(b"XTEL", &[&other.to_le_bytes()[..], &exit, &[0; 8]].concat());
    thing(id, DOOR, place, &[leads])
}

/// The same record with other flags.
fn flagged(mut record: Vec<u8>, flags: u32) -> Vec<u8> {
    const PLACE: usize = 8;
    record[PLACE..][..4].copy_from_slice(&flags.to_le_bytes());
    record
}

/// A cell with what is always there, and with the rest.
fn cell(id: u32, fields: &[Vec<u8>], always: &[Vec<u8>], others: &[Vec<u8>]) -> Vec<u8> {
    let [cell, always_there, temporary] = [6, 8, 9];
    let groups = [group(id, always_there, always), group(id, temporary, others)];
    [record(b"CELL", id, fields), group(id, cell, &groups)].concat()
}

fn square(id: u32, at: [i32; 2], always: &[Vec<u8>], others: &[Vec<u8>]) -> Vec<u8> {
    let [x, y] = at.map(i32::to_le_bytes);
    let fields =
        [field(b"DATA", &[0, 0]), field(b"XCLC", &[x, y, [0; 4]].concat()), field(b"XCLR", &EAST.to_le_bytes())];
    cell(id, &fields, always, others)
}

/// The ground of a square, which is flat.
fn land(id: u32) -> Vec<u8> {
    const HAS_HEIGHTS: u32 = 1;
    const POINTS: usize = 33 * 33;
    let first = (FLOOR / 8.0).to_le_bytes();
    // Then how much higher each point is than the one before, and three bytes that nobody knows.
    let heights = field(b"VHGT", &[&first[..], &[0; POINTS + 3]].concat());
    record(b"LAND", id, &[field(b"DATA", &HAS_HEIGHTS.to_le_bytes()), heights])
}

/// A weather with wind of this speed, which always blows to the east. It takes an hour to come.
fn weather(id: u32, wind_speed: u8) -> Vec<u8> {
    let mut numbers = [0; 20];
    (numbers[0], numbers[3]) = (wind_speed, 255);
    record(b"WTHR", id, &[field(b"DATA", &numbers)])
}

/// A list with one weather that always comes.
fn only(weather: u32) -> Vec<u8> {
    [weather, 100, 0].map(u32::to_le_bytes).as_flattened().to_vec()
}

/// A region with a weather of its own, which has everything that is this far in the east.
fn region(id: u32, weather: u32, west: f32) -> Vec<u8> {
    const HAS_WEATHER: u32 = 3;
    const FAR: f32 = 1e6;
    let corners = numbers(&[west, -FAR, FAR, -FAR, FAR, FAR, west, FAR]);
    let entry = [HAS_WEATHER, 0].map(u32::to_le_bytes);
    let fields = [
        field(b"WNAM", &WORLD.to_le_bytes()),
        field(b"RPLI", &[0; 4]),
        field(b"RPLD", &corners),
        field(b"RDAT", entry.as_flattened()),
        field(b"RDWT", &only(weather)),
    ];
    record(b"REGN", id, &fields)
}

/// The number of the crate in a square of the world. There is one in each of 12 by 5.
fn crate_at(x: i32, y: i32) -> u32 {
    0xd00 + ((x + 2) * 5 + y + 2) as u32
}

fn plugin() -> Vec<u8> {
    let squares = (-2..10).flat_map(|x| (-2..3).map(move |y| (x, y))).map(|(x, y)| {
        let place = [x, y].map(|place| place as f32 * 4096.0 + 10.0);
        let number = crate_at(x, y);
        let others = [land(number + 0x200), thing(number, CRATE, [place[0], place[1], 0.0], &[])];
        square(number + 0x100, [x, y], &[], &others)
    });
    let squares: Vec<_> = squares.collect();
    let [off, elsewhere, behind] = WRONG_DOORS.map(|(id, place)| door(id, place, DOORS[0], EXITS[0]));
    let house = door(DOORS[0], HOUSE, DOORS[1], EXITS[0]);
    let of_world = |id, always: &[Vec<u8>]| flagged(square(id, [0, 0], always, &[]), Cell::IS_PERSISTENT);
    let persistent = of_world(WORLD + 1, &[flagged(off, Reference::DISABLED), house, behind]);
    let other_persistent = of_world(OTHER_WORLD + 1, &[elsewhere]);
    let world = |id| record(b"WRLD", id, &[field(b"DATA", &[0]), field(b"CNAM", &CLIMATE.to_le_bytes())]);
    let worlds = [
        world(WORLD),
        group(WORLD, 1, &[persistent, group(0, 4, &[group(0, 5, &squares)])]),
        world(OTHER_WORLD),
        group(OTHER_WORLD, 1, &[other_persistent]),
    ];
    let inside = thing(0xe00, CRATE, [0.0; 3], &[]);
    let room = cell(ROOM, &[field(b"DATA", &[1, 0])], &[door(DOORS[1], IN_ROOM, DOORS[0], EXITS[1])], &[inside]);
    [
        record(b"TES4", 0, &[]),
        top_group(b"DOOR", &[record(b"DOOR", DOOR, &[])]),
        top_group(b"MISC", &[record(b"MISC", CRATE, &[])]),
        top_group(b"TXST", &[record(b"TXST", TEXTURES, &[])]),
        top_group(
            b"IPCT",
            &[record(b"IPCT", IMPACT, &[field(b"DNAM", &TEXTURES.to_le_bytes())]), record(b"IPCT", SOFT_IMPACT, &[])],
        ),
        top_group(b"WTHR", &[weather(CALM, 0), weather(STORM, 255)]),
        top_group(b"CLMT", &[record(b"CLMT", CLIMATE, &[field(b"WLST", &only(CALM))])]),
        top_group(b"REGN", &[region(EAST, STORM, EAST_BEGINS)]),
        top_group(b"CELL", &[group(0, 2, &[group(0, 3, &[room])])]),
        top_group(b"WRLD", &worlds),
    ]
    .concat()
}

/// Notes what happens, in its order.
type Log = Arc<Mutex<Vec<String>>>;

fn note(log: &Log, what: impl Into<String>) {
    log.lock().unwrap().push(what.into());
}

/// Keys that a test presses.
#[derive(Default)]
struct Keys {
    down: Vec<i32>,
    log: Log,
}

impl Hardware for Keys {
    fn read(&mut self, keyboard: &mut Keyboard, _: &mut Mouse) -> Option<gamepad::State> {
        note(&self.log, "keys");
        (0..256).for_each(|key| keyboard.set(Button(key), self.down.contains(&key)));
        None
    }

    fn shake(&mut self, _: Strength) {}

    fn shine(&mut self, _: Option<[u32; 3]>) {}
}

/// Remembers the last picture.
#[derive(Default)]
struct Seen {
    viewpoint: Viewpoint,
    changes: Vec<Change>,
    has_arrived: bool,
    seconds: f32,
    /// How many pieces of debris there are.
    debris: usize,
    log: Log,
}

impl Screen for Seen {
    type Error = Infallible;

    fn take_debris(&mut self, debris: &[Instances<'_>]) {
        self.debris = debris.iter().map(|instances| instances.places.len()).sum();
    }

    fn show(&mut self, picture: &Picture<'_>) -> Result<(), Infallible> {
        note(&self.log, "picture");
        let &Picture { changes, has_arrived, viewpoint, seconds, .. } = picture;
        (self.changes, self.has_arrived) = (changes.to_vec(), has_arrived);
        (self.viewpoint, self.seconds) = (viewpoint, seconds);
        Ok(())
    }
}

/// Physics in which nothing happens but steps.
struct Steps(Log);

impl Physics for Steps {
    fn add(&mut self, _: &System, _: &Transform) -> SystemKey {
        SystemKey::default()
    }
    fn remove(&mut self, _: SystemKey) {}
    fn bodies(&self, _: SystemKey) -> &[BodyKey] {
        &[]
    }
    fn body(&self, _: BodyKey) -> Option<BodyState> {
        None
    }
    fn change(&mut self, _: BodyKey, _: PhysicsChange) {}
    fn sever(&mut self, _: BodyKey) {}
    fn drive(&mut self, _: SystemKey, _: Option<&Drive>) {}
    fn ray(&self, _: &Ray) -> Option<RayHit> {
        None
    }
    fn ray_all(&self, _: &Ray, _: &mut Vec<RayHit>) {}
    fn sweep(&self, _: &Sweep<'_>) -> Option<RayHit> {
        None
    }
    fn sweep_all(&self, _: &Sweep<'_>, _: &mut Vec<RayHit>) {}
    fn closest(&self, _: &Near<'_>, _: &mut Vec<RayHit>) {}
    fn bodies_in(&self, _: Bounds, _: Sought, _: &mut Vec<BodyKey>) {}
    fn add_character(&mut self, _: &Character, _: Pose) -> CharacterKey {
        CharacterKey::default()
    }
    fn remove_character(&mut self, _: CharacterKey) {}
    fn character(&self, _: CharacterKey) -> Option<CharacterState> {
        None
    }
    fn steer(&mut self, _: CharacterKey, _: &Steering) {}
    fn replace_character(&mut self, _: CharacterKey, _: &Character, _: Pose) {}
    fn step(&mut self, seconds: f32, events: &mut Vec<Event>) {
        note(&self.0, format!("step of {seconds}"));
        events.push(Event::Broke { body: BodyKey::default() });
    }
}

/// A game with a player who looks to the east, and what they press and see.
struct Play {
    game: Game,
    keys: Keys,
    seen: Seen,
}

impl Play {
    /// Nothing has happened yet, and the player is nowhere.
    fn new() -> Self {
        let plugin = {
            let header = Header { master: true, ..Header::default() };
            Plugin { name: "Made.esm".to_owned(), header, slot: Slot::Normal(0), masters: Vec::new() }
        };
        let contents = self::plugin();
        let (mut forms, mut records) = (Forms::default(), CellRecords::default());
        forms.load(&plugin, &contents, None).unwrap();
        records.add(&plugin, &contents, Box::new(contents.clone()), &forms).unwrap();
        let input = Input::new(&Tables::default(), None, Settings::default()).unwrap();
        let settings = CurrentSettings::new(SettingsFiles::default());
        // There are no meshes, so only the ground is solid.
        let files = Arc::new(Files::new("nowhere"));
        let sources = Sources { forms: Arc::new(forms), records: Arc::new(records), files };
        let (game, log) = (Game::new(sources, settings, input), Log::default());
        Self { game, keys: Keys { log: log.clone(), ..Keys::default() }, seen: Seen { log, ..Seen::default() } }
    }

    /// Begins outside, at this distance to the east.
    fn at(x: f32) -> Self {
        let mut play = Self::new();
        let viewpoint =
            Viewpoint { place: Vec3::new(x, 2000.0, FLOOR + Viewpoint::HEIGHT), heading: FRAC_PI_2, pitch: 0.0 };
        play.game.go_to(Place::Square(Link::new(FormId(WORLD)), [0, 0]), viewpoint);
        play
    }

    /// Lets a frame pass in which these keys are down.
    fn frame(&mut self, keys: &[i32]) {
        self.keys.down = keys.to_vec();
        self.game.frame(0.1, &mut self.keys, &mut self.seen).unwrap();
    }

    fn take_log(&self) -> Vec<String> {
        std::mem::take(&mut *self.keys.log.lock().unwrap())
    }

    /// The numbers of what is in the cells that one can see.
    fn around(&self) -> BTreeSet<u32> {
        let cells = &self.game.engine.cells;
        let references = self.game.engine.references.iter();
        let seen =
            references.filter(|(key, _)| cells.place(*key).is_some_and(|place| cells.nearby().is_attached(place)));
        seen.map(|(_, reference)| reference.id().0).collect()
    }
}

/// The squares that came into the world.
fn loaded(changes: &[Change]) -> Vec<[i16; 2]> {
    let places = changes.iter().filter_map(|change| match change {
        Change::Loaded { place: Place::Square(_, at), .. } => Some(*at),
        _ => None,
    });
    places.collect()
}

#[test]
fn a_frame_goes_through_its_stages_in_their_order() {
    let mut play = Play::at(2000.0);
    play.game.engine.physics = Some(Box::new(Steps(play.keys.log.clone())));
    play.frame(&[]);
    assert_eq!(play.take_log(), ["keys", "step of 0.1", "picture"]);
    play.frame(&[]);
    // Each frame forgets what happened in the last one.
    assert_eq!(play.game.engine.physics_events.len(), 1);

    play.game.pace = Pace::Paused;
    play.take_log();
    play.frame(&[]);
    assert_eq!(play.take_log(), ["keys", "picture"]);
    assert!(play.game.engine.physics_events.is_empty());
}

#[test]
fn a_menu_stops_time_and_the_player_but_not_the_keys() {
    let mut play = Play::at(2000.0);
    play.frame(&[W]);
    assert_eq!((play.seen.viewpoint.place.x, play.seen.seconds), (2040.0, 0.1));
    let begun = TimeStamp::from_now(-0.1, Clock::default());
    assert_eq!(begun.elapsed(play.game.engine.clock), 0.2);
    // A minute is 20 in the game, and 2,000 with T.
    let hours = |seconds: f32| seconds * 20.0 / 3600.0;
    assert!((play.game.engine.calendar.hour - 12.0 - hours(0.1)).abs() < 1e-5);
    play.frame(&[T]);
    assert!((play.game.engine.calendar.hour - 12.0 - hours(0.2 + 0.1 * 99.0)).abs() < 1e-5);
    let (clock, calendar) = (play.game.engine.clock, play.game.engine.calendar);

    play.game.pace = Pace::Paused;
    play.frame(&[W, T, E, ESCAPE]);
    assert_eq!((play.seen.viewpoint.place.x, play.seen.seconds), (2040.0, 0.0));
    assert_eq!((play.game.engine.clock, play.game.engine.calendar), (clock, calendar));
    assert!(play.game.wants_to_leave);
}

#[test]
fn cells_come_in_the_frame_after_the_player_moved() {
    let mut play = Play::at(2000.0);
    play.frame(&[]);
    assert_eq!((loaded(&play.seen.changes).len(), play.seen.has_arrived), (25, true));
    // The grid around the square 0 moves as soon as one is 4,096 from its middle, at 2,048.
    play.game.viewpoint.place.x = 6143.0;
    play.frame(&[]);
    assert_eq!(loaded(&play.seen.changes), [[0; 2]; 0]);
    play.frame(&[W, LEFT_SHIFT]);
    // Running is 3,200 in a second, and a frame has a tenth of one.
    assert_eq!(play.seen.viewpoint.place.x, 6143.0 + 320.0);
    assert_eq!((loaded(&play.seen.changes), play.seen.has_arrived), (Vec::new(), false));
    play.frame(&[]);
    assert_eq!(loaded(&play.seen.changes), [-2, -1, 0, 1, 2].map(|y| [3, y]));
    play.frame(&[]);
    assert_eq!(loaded(&play.seen.changes), [[0; 2]; 0], "the picture hears of everything once");
}

#[test]
fn the_ground_of_cells_carries_the_player_until_they_fly() {
    const STANDING: f32 = FLOOR + Viewpoint::HEIGHT;
    let mut play = Play::at(2000.0);
    play.game.viewpoint.place.z = STANDING + 300.0;
    play.frame(&[]);
    let height = play.seen.viewpoint.place.z;
    assert!(height < STANDING + 300.0 && height > STANDING, "{height}");
    // Who comes to another place in the middle of a fall begins it anew there.
    let way = STANDING + 300.0 - height;
    play.frame(&[]);
    let place = Viewpoint { place: play.seen.viewpoint.place.with_z(STANDING + 300.0), ..play.seen.viewpoint };
    play.game.go_to(Place::Square(Link::new(FormId(WORLD)), [0, 0]), place);
    play.frame(&[]);
    assert_eq!(STANDING + 300.0 - play.seen.viewpoint.place.z, way);
    (0..20).for_each(|_| play.frame(&[]));
    assert!((play.seen.viewpoint.place.z - STANDING).abs() < 0.1, "{}", play.seen.viewpoint.place);
    // Running as far as the cells of the beginning do not reach any more. Another thread reads their ground, and frames
    // take nearly no time here.
    (0..60).for_each(|_| {
        play.game.solids.wait();
        play.frame(&[W, LEFT_SHIFT]);
    });
    let place = play.seen.viewpoint.place;
    assert!(place.x > 20_000.0 && (place.z - STANDING).abs() < 0.1, "{place}");
    play.frame(&[G]);
    play.frame(&[SPACE]);
    play.frame(&[]);
    assert!((play.seen.viewpoint.place.z - STANDING - 40.0).abs() < 0.1, "{}", play.seen.viewpoint.place);

    // Each square has four quarters of ground, and a room has none.
    let bodies = |play: &Play| {
        let all = Bounds { min: Vec3::splat(-1e6), max: Vec3::splat(1e6) };
        let mut bodies = Vec::new();
        play.game.solids.world.bodies_in(all, Sought { layers: Some(u64::MAX), ..Sought::default() }, &mut bodies);
        bodies.len()
    };
    // Each frame can ask for more.
    (0..60).for_each(|_| {
        play.game.solids.wait();
        play.frame(&[]);
    });
    assert_eq!(bodies(&play), 25 * 4);
    play.game.go_to(Place::Room(Link::new(FormId(ROOM))), Viewpoint::default());
    assert_eq!(bodies(&play), 0);
}

#[test]
fn a_door_leads_into_a_room_and_out_again() {
    // The house is a little to the east, and at first too far away.
    let mut play = Play::at(HOUSE[0] - 300.0);
    // Who flies is moved by nothing but the door. The ground would carry them to a slightly different height.
    play.frame(&[G]);
    play.frame(&[E]);
    play.frame(&[]);
    play.game.viewpoint.place.x = HOUSE[0] - 200.0;
    play.frame(&[]);
    assert!(!play.seen.has_arrived);
    for (wrong, _) in WRONG_DOORS {
        assert!(play.game.engine.references.key(FormId(wrong)).is_some(), "{wrong:x} is not in the world");
    }
    let outside = play.around();
    play.frame(&[E]);
    assert!(!play.seen.has_arrived, "one is behind the door when the next frame begins");
    play.frame(&[E]);
    assert!(play.seen.has_arrived);
    let Viewpoint { place, heading, .. } = play.seen.viewpoint;
    assert_eq!((place, heading), (Vec3::new(200.0, 0.0, Viewpoint::HEIGHT), FRAC_PI_2));
    assert_eq!(play.around(), BTreeSet::from([DOORS[1], 0xe00]));

    // The door is behind them now, so they have to turn around.
    play.frame(&[]);
    play.frame(&[E]);
    play.frame(&[]);
    assert!(!play.seen.has_arrived);
    play.game.viewpoint.heading = -FRAC_PI_2;
    play.frame(&[E]);
    play.frame(&[]);
    assert!(play.seen.has_arrived);
    assert_eq!(play.seen.viewpoint.place, Vec3::new(5900.0, 2000.0, FLOOR + Viewpoint::HEIGHT));
    assert_eq!(play.around(), outside);
}

#[test]
fn weather_follows_the_player_and_waits_in_rooms() {
    let weather = |play: &Play| {
        let Course { weather, before, .. } = play.game.engine.weather;
        [weather, before].map(|weather| weather.map(|weather| weather.id.0))
    };
    let has_sky = |play: &Play| play.game.day.sky(&play.game.engine).is_some();
    let mut play = Play::at(EAST_BEGINS - 600.0);
    play.frame(&[]);
    assert_eq!(weather(&play), [Some(CALM), None]);
    assert!(has_sky(&play));
    // Two frames further, the region begins. The storm takes its time.
    while play.game.viewpoint.place.x < EAST_BEGINS {
        play.frame(&[W, LEFT_SHIFT]);
    }
    play.frame(&[]);
    assert_eq!(weather(&play), [Some(CALM), None], "only the next square can have another weather");
    while play.game.viewpoint.place.x < 3.0 * 4096.0 {
        play.frame(&[W, LEFT_SHIFT]);
    }
    play.frame(&[]);
    assert_eq!(weather(&play), [Some(STORM), Some(CALM)]);
    let early = play.game.day.wind.speed;
    play.frame(&[T]);
    play.frame(&[]);
    let later = play.game.day.wind.speed;
    assert!(early < later && later < 1.0, "{early} {later}");

    play.game.go_to(Place::Room(Link::new(FormId(ROOM))), Viewpoint::default());
    let hour = play.game.engine.calendar.hour;
    (0..40).for_each(|_| play.frame(&[T]));
    assert!(!has_sky(&play));
    assert_eq!(weather(&play), [Some(STORM), Some(CALM)]);
    assert!(play.game.engine.calendar.hour > hour + 2.0);

    // Outside, the storm has come meanwhile.
    let east = Viewpoint { place: Vec3::new(3.5 * 4096.0, 2000.0, FLOOR), ..Viewpoint::default() };
    play.game.go_to(Place::Square(Link::new(FormId(WORLD)), [3, 0]), east);
    play.frame(&[]);
    assert_eq!(weather(&play), [Some(STORM), None]);
    assert_eq!(play.game.day.wind.speed, 1.0);
    play.game.begin_with_usual_weather();
    assert_eq!(weather(&play), [Some(CALM), None]);
}

/// A save in which the player stands outside at this distance to the east, in a storm at six in the morning, and these
/// things are gone.
fn save(x: f32, gone: &[u32]) -> SavedGame {
    const HOUR: FormId = FormId(0x38);
    let nothing = FormId(0);
    let sky = Sky {
        climate: FormId(CLIMATE),
        weather: FormId(STORM),
        last_weather: nothing,
        default_weather: FormId(STORM),
        forced_weather: nothing,
        region: nothing,
        hour: 6.0,
        last_update: 6.0,
        transition: 1.0,
        flags: 0,
        acceleration_start: 0.0,
        water_fog: [0.0; 3],
        fog_height: 0.0,
        fog_power: 0.0,
        mode: 3,
    };
    let references = gone.iter().map(|&id| {
        let form_flags = Some(FormFlags { record: Reference::DISABLED, game: 0 });
        let reference = ChangedReference { form_flags, ..ChangedReference::default() };
        let object = ChangedObject { place: ChangedPlace { place: None, physics: None }, reference };
        let (changes, contents) = (ReferenceChanges::FORM_FLAGS, ChangedForm::Object(Box::new(object)));
        SavedReference { id: FormId(id), changes, contents }
    });
    SavedGame {
        plugins: SavedPlugins::default(),
        statistics: Statistics { statistics: LongList::default() },
        globals: Globals { values: vec![GlobalValue { global: HOUR, value: 6.0 }] },
        place: PlayerPlace {
            next_form: 0xff00_0800,
            world: FormId(WORLD),
            middle: [0, 0],
            location: FormId(WORLD),
            position: [x, 2000.0, FLOOR],
        },
        weather: Weather { sky, effect: None, last_effect: None },
        sky: Vec::new(),
        references: references.collect(),
        cells: Vec::new(),
        zones: Vec::new(),
        people: Vec::new(),
    }
}

#[test]
fn a_game_goes_on_from_a_save() {
    let [near, far] = [crate_at(0, 0), crate_at(5, 0)];
    let mut play = Play::new();
    play.game.go_on_from(save(2000.0, &[near, far])).unwrap();
    assert_eq!(play.game.viewpoint.place, Vec3::new(2000.0, 2000.0, FLOOR + Viewpoint::HEIGHT));
    play.frame(&[]);
    assert!(play.seen.has_arrived);
    let Engine { calendar, weather, references, .. } = &play.game.engine;
    assert!((6.0..6.01).contains(&calendar.hour));
    assert_eq!(weather.weather, Some(Link::new(FormId(STORM))));
    let is_gone = |references: &References, id| {
        references.key(FormId(id)).and_then(|key| references.get(key)).map(Reference::is_disabled)
    };
    assert_eq!([near, crate_at(1, 0), far].map(|id| is_gone(references, id)), [Some(true), Some(false), None]);
    let here = Place::Square(Link::new(FormId(WORLD)), [0, 0]);
    assert!(things_in(here, &play.game.engine).all(|thing| thing.reference.id() != FormId(near)));
    // What was far away is as in the save too, once it comes.
    play.game.viewpoint.heading = FRAC_PI_2;
    while is_gone(&play.game.engine.references, far).is_none() {
        play.frame(&[W, LEFT_SHIFT]);
        assert!(play.game.viewpoint.place.x < 1e5, "the cell never came");
    }
    assert_eq!(is_gone(&play.game.engine.references, far), Some(true));

    let mut save = save(2000.0, &[]);
    // A crate that somebody has put there, which no plugin knows.
    let (id, position, here) = (FormId(0xff00_0801), [300.0, 400.0, FLOOR], FormId(WORLD));
    let place = Position { location: here, position, angles: [0.0; 3] };
    let made = CreatedReference { position: place, flags: CreatedFlags::empty(), base: FormId(CRATE) };
    let place = ChangedPlace { place: Some(SavedPlace::Created(made)), physics: None };
    let object = ChangedObject { place, reference: ChangedReference::default() };
    let (changes, contents) = (ReferenceChanges::empty(), ChangedForm::Object(Box::new(object)));
    save.references.push(SavedReference { id, changes, contents });
    let mut play = Play::new();
    play.game.go_on_from(save.clone()).unwrap();
    let around = Place::Square(Link::new(here), [0, 0]);
    let things = things_in(around, &play.game.engine).filter(|thing| thing.reference.id() == id);
    let made: Vec<_> = things.map(|thing| thing.record).collect();
    let [PlacedThing::Object(made)] = &made.iter().map(Arc::as_ref).collect::<Vec<_>>()[..] else { panic!("{made:?}") };
    assert_eq!((made.data.base, made.data.position), (Some(Link::new(FormId(CRATE))), position.into()));

    save.place.location = FormId(0x0200_0800);
    assert!(matches!(Play::new().game.go_on_from(save), Err(SaveError::NoPlace)));
}

#[test]
fn a_thing_is_open_as_its_record_and_what_has_changed_say() {
    const OPEN_AT_FIRST: u8 = 8;
    let forms = Play::new().game.engine.forms;
    let thing = |base, actions, changes: ObjectChanges| {
        let mut thing = Reference::object(FormId(DOORS[0]));
        thing.base = Some(Link::new(FormId(base)));
        thing.actions = actions;
        thing.changes = ReferenceChanges::from_bits_retain(changes.bits());
        thing
    };
    for (actions, change, expected) in [
        (0, ObjectChanges::empty(), false),
        (0, ObjectChanges::OPEN, true),
        (0, ObjectChanges::DEFAULT_OPEN, true),
        (0, ObjectChanges::OPEN | ObjectChanges::DEFAULT_OPEN, false),
        (OPEN_AT_FIRST, ObjectChanges::empty(), true),
        (OPEN_AT_FIRST, ObjectChanges::OPEN, false),
    ] {
        let mut door = thing(DOOR, actions, change);
        assert_eq!(is_open(&door, &forms), expected, "{actions} {change:?}");
        // Whoever opens or closes it changes that.
        for opens in [true, false] {
            set_open(&mut door, opens);
            assert_eq!(is_open(&door, &forms), opens);
        }
    }
    assert!(!is_open(&thing(CRATE, OPEN_AT_FIRST, ObjectChanges::empty()), &forms));
}

#[test]
fn hits_leave_marks_as_long_as_their_cell_is_there() {
    let mut play = Play::at(2000.0);
    let hit = |play: &mut Play, impact, way| {
        play.game.hit(Link::new(FormId(impact)), Flight { from: play.game.viewpoint.place, way })
    };
    assert!(!hit(&mut play, IMPACT, Vec3::Z), "there is nothing in the sky");
    assert!(!hit(&mut play, SOFT_IMPACT, Vec3::NEG_Z));
    assert!(hit(&mut play, IMPACT, Vec3::NEG_Z));
    play.frame(&[]);
    let marks: Vec<_> = play.game.hits.marks.iter().map(|(mark, _)| (mark.decal.place, mark.cell)).collect();
    let [(place, cell)] = marks[..] else { panic!("{marks:?}") };
    assert!(place.abs_diff_eq(Vec3::new(2000.0, 2000.0, FLOOR), 0.1), "{place}");
    assert_eq!(cell, Some(FormId(crate_at(0, 0) + 0x100)));
    while play.game.hits.marks.iter().next().is_some() {
        play.frame(&[W, LEFT_SHIFT]);
        assert!(play.game.viewpoint.place.x < 1e5, "the mark is still there");
    }
    let gone = Place::Square(Link::new(FormId(WORLD)), [0, 0]);
    assert!(!play.game.engine.cells.nearby().is_loaded(gone));
}

#[test]
fn debris_lives_with_the_game_and_stays_behind() {
    let mut play = Play::at(2000.0);
    play.game.debris = debris::tests::debris(&play.game.engine.forms);
    let place = play.game.viewpoint.place;
    play.game.debris.blow(Hit { kind: Kind::Stone, count: 3, mark: 0.0, place, direction: Vec3::Z });
    assert_eq!(debris::tests::count(&play.game.debris), 0);
    play.frame(&[]);
    assert_eq!(play.seen.debris, 3);

    // A menu stops it, and one goes on seeing it.
    let places = |play: &Play| play.game.debris.instances()[0].places.clone();
    let before = places(&play);
    play.game.pace = Pace::Paused;
    play.frame(&[]);
    assert_eq!((play.seen.debris, places(&play)), (3, before.clone()));
    play.game.pace = Pace::Running;
    play.frame(&[]);
    assert_ne!(places(&play), before);

    // Who goes somewhere else leaves it there.
    let viewpoint = play.game.viewpoint;
    play.game.go_to(Place::Room(Link::new(FormId(ROOM))), viewpoint);
    play.frame(&[]);
    assert_eq!(play.seen.debris, 0);
}

#[test]
fn who_walks_far_has_the_same_around_them_as_who_begins_there() {
    let mut play = Play::at(2000.0);
    // Beyond the middle of the square 6. Before that, the cells would still be those around the square 5.
    while play.game.viewpoint.place.x < 26_700.0 {
        play.frame(&[W, LEFT_SHIFT]);
    }
    // One cell comes and one goes in each frame, and there may be some left.
    (0..60).for_each(|_| play.frame(&[]));
    let mut other = Play::at(play.game.viewpoint.place.x);
    other.frame(&[]);
    let expected: BTreeSet<u32> = (4..9).flat_map(|x| (-2..3).map(move |y| crate_at(x, y))).collect();
    assert_eq!(play.around(), expected);
    assert_eq!(other.around(), expected);
    // What was left is out of the world too, but for some cells in case one comes back.
    let count = play.game.engine.references.iter().count();
    assert!(count <= 47 + DOORS.len() + WRONG_DOORS.len(), "{count} things are still there");
}
