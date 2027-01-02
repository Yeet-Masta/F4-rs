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
    load_order::{Plugin, Slot},
};
use f4_physics::{
    BodyKey, BodyState, Bounds, Change as PhysicsChange, Character, CharacterKey, CharacterState, Drive, Event, Hit,
    Near, Physics, Pose, Ray, Sought, Steering, Sweep, System, SystemKey,
};
use f4_platform::{
    input::{
        Hardware, Input, Settings, buttons::Button, gamepad, keyboard::Keyboard, mouse::Mouse, rumble::Strength,
        tables::Tables,
    },
    settings::{SettingsFiles, current::CurrentSettings},
};
use f4_world::{
    Clock, TimeStamp,
    cells::{CellRecords, Change, Place},
};
use glam::Vec3;

use super::Game;
use crate::{
    picture::{Picture, Screen},
    stage::Pace,
    viewpoint::Viewpoint,
};

const WORLD: u32 = 0x900;
const OTHER_WORLD: u32 = 0x910;
const ROOM: u32 = 0xa00;
const DOOR: u32 = 0x802;
const CRATE: u32 = 0x803;
/// The doors of the house, outside and inside.
const DOORS: [u32; 2] = [0xc00, 0xc01];
/// The house is in the square 1, 0, and the door of its room is somewhere else in the room.
const HOUSE: [f32; 3] = [6000.0, 2000.0, 500.0];
const IN_ROOM: [f32; 3] = [100.0, 0.0, 0.0];
/// Where one comes out of each door, and the way that one looks then, which is away from it.
const EXITS: [[f32; 4]; 2] = [[5900.0, 2000.0, 500.0, -FRAC_PI_2], [200.0, 0.0, 0.0, FRAC_PI_2]];
const FRAC_PI_2: f32 = std::f32::consts::FRAC_PI_2;
/// Doors that nobody takes who wants to go into the house: one that is switched off and one of another world, which are
/// before it, and one that is a little behind it. They lead to where one comes out of the house.
const WRONG_DOORS: [(u32, [f32; 3]); 3] =
    [(0xc02, [5900.0, 2000.0, 500.0]), (0xc03, [5900.0, 2000.0, 500.0]), (0xc04, [6040.0, 2000.0, 500.0])];

const W: i32 = 0x57;
const E: i32 = 0x45;
const T: i32 = 0x54;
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

/// The same record of something that is not there at first.
fn switched_off(mut record: Vec<u8>) -> Vec<u8> {
    const FLAGS: usize = 8;
    record[FLAGS..][..4].copy_from_slice(&0x800_u32.to_le_bytes());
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
    cell(id, &[field(b"DATA", &[0, 0]), field(b"XCLC", &[x, y, [0; 4]].concat())], always, others)
}

/// The number of the crate in a square of the world. There is one in each of 12 by 5.
fn crate_at(x: i32, y: i32) -> u32 {
    0xd00 + ((x + 2) * 5 + y + 2) as u32
}

fn plugin() -> Vec<u8> {
    let squares = (-2..10).flat_map(|x| (-2..3).map(move |y| (x, y))).map(|(x, y)| {
        let place = [x, y].map(|place| place as f32 * 4096.0 + 10.0);
        let number = crate_at(x, y);
        square(number + 0x100, [x, y], &[], &[thing(number, CRATE, [place[0], place[1], 0.0], &[])])
    });
    let squares: Vec<_> = squares.collect();
    let [off, elsewhere, behind] = WRONG_DOORS.map(|(id, place)| door(id, place, DOORS[0], EXITS[0]));
    let house = door(DOORS[0], HOUSE, DOORS[1], EXITS[0]);
    let persistent = square(WORLD + 1, [0, 0], &[switched_off(off), house, behind], &[]);
    let other_persistent = square(OTHER_WORLD + 1, [0, 0], &[elsewhere], &[]);
    let world = |id| record(b"WRLD", id, &[field(b"DATA", &[0])]);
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
    log: Log,
}

impl Screen for Seen {
    type Error = Infallible;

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
    fn ray(&self, _: &Ray) -> Option<Hit> {
        None
    }
    fn ray_all(&self, _: &Ray, _: &mut Vec<Hit>) {}
    fn sweep(&self, _: &Sweep<'_>) -> Option<Hit> {
        None
    }
    fn sweep_all(&self, _: &Sweep<'_>, _: &mut Vec<Hit>) {}
    fn closest(&self, _: &Near<'_>, _: &mut Vec<Hit>) {}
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
    /// Begins outside, at this distance to the east.
    fn at(x: f32) -> Self {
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
        let mut game = Game::new(Arc::new(forms), Arc::new(records), settings, input);
        let viewpoint = Viewpoint { place: Vec3::new(x, 2000.0, 620.0), heading: FRAC_PI_2, pitch: 0.0 };
        game.go_to(Place::Square(Link::new(FormId(WORLD)), [0, 0]), viewpoint);
        let log = Log::default();
        Self { game, keys: Keys { log: log.clone(), ..Keys::default() }, seen: Seen { log, ..Seen::default() } }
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
    assert!((play.game.calendar.hour - 12.0 - hours(0.1)).abs() < 1e-5);
    play.frame(&[T]);
    assert!((play.game.calendar.hour - 12.0 - hours(0.2 + 0.1 * 99.0)).abs() < 1e-5);
    let (clock, calendar) = (play.game.engine.clock, play.game.calendar);

    play.game.pace = Pace::Paused;
    play.frame(&[W, T, E, ESCAPE]);
    assert_eq!((play.seen.viewpoint.place.x, play.seen.seconds), (2040.0, 0.0));
    assert_eq!((play.game.engine.clock, play.game.calendar), (clock, calendar));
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
fn a_door_leads_into_a_room_and_out_again() {
    // The house is a little to the east, and at first too far away.
    let mut play = Play::at(HOUSE[0] - 300.0);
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
    assert_eq!(play.seen.viewpoint.place, Vec3::new(5900.0, 2000.0, 500.0 + Viewpoint::HEIGHT));
    assert_eq!(play.around(), outside);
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
