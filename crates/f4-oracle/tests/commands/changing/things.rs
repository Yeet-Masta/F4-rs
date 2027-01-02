//! Commands that change things and cells leave the same behind.

use std::{collections::BTreeMap, sync::Arc};

use f4_core::random::Random;
use f4_forms::{
    Form, FormId, Forms, Link,
    cell::Cell,
    placed::{self, PlacedObject, PlacedPerson, Teleport},
};
use f4_gameplay::{
    Engine,
    commands::{Files, Running, world::carry_out},
};
use f4_save::{ObjectChanges, ReferenceChanges};
use f4_script::console::{Answer, Argument};
use f4_world::{
    Reference, ReferenceKey,
    cells::{self, Clock, Place},
    extra::MapMarker,
    lock::Lock,
};
use glam::Vec3;

use super::{
    super::asking::{Asked, Typed, bits},
    any,
    forms::{self, AT, CELLS, KINDS, MAP_MARKER, SQUARE, WORLD},
    original::{Now, Object, Original, SEEN_FLAGS, Start, find},
};

pub const PLAYER: u32 = 0x14;
const FIRST: u32 = 0x0100_0000;

pub struct NoFiles;

impl Files for NoFiles {
    fn ini_setting(&self, _: &str) -> Answer {
        0.0.into()
    }

    fn set_ini_setting(&mut self, _: &str, _: &str) -> Vec<String> {
        Vec::new()
    }

    fn batch_file(&mut self, _: &str) -> Option<String> {
        None
    }
}

pub fn place(cell: u32) -> Place {
    if cell == SQUARE { Place::Square(Link::new(FormId(WORLD)), AT) } else { Place::Room(Link::new(FormId(cell))) }
}

/// Lets somebody do something with the cells of our world.
fn with_cells<R>(engine: &mut Engine, action: impl FnOnce(&mut cells::Cells, &mut cells::Game<'_>) -> R) -> R {
    let Engine { cells, references, forms, .. } = engine;
    let clock = Clock { hours: 0, is_cleared: &|_| false, factors: None };
    action(cells, &mut cells::Game { references, forms, clock })
}

/// The same things here and in the game.
struct Both {
    original: Original,
    engine: Engine,
    things: Vec<(u32, ReferenceKey, Object)>,
}

const IS_ALWAYS_THERE: u32 = 1 << 10;

/// Something in any state.
fn start(random: &mut Random, id: u32, kind: usize) -> Start {
    let flags = [0, 0, 0, 1 << 11, 1 << 20, 1 << 23];
    let (tag, base, ..) = KINDS[kind];
    let is_marker = kind == 2 && random.below(2) == 0;
    Start {
        id,
        base: if is_marker { MAP_MARKER } else { base },
        is_person: tag == b"NPC_",
        cell: any(random, &CELLS).0,
        position: Vec3::from_array([0; 3].map(|_| random.between(-5000.0, 5000.0))),
        angle: Vec3::from_array([0; 3].map(|_| random.between(0.0, 6.2))),
        scale: any(random, &[100, 100, 50, 173, 1000, 1]),
        flags: any(random, &flags),
        is_open: random.below(3) == 0,
        lock: (random.below(3) == 0).then(|| (random.below(256) as u8, random.below(8) as u8, random.below(3))),
        marker: (is_marker || random.below(6) == 0).then(|| any(random, &[0, 1, 3, 4, 5, 7])),
    }
}

/// The record that makes something be like this.
fn record<const TAG: u32>(start: &Start, door: Option<u32>, parent: Option<u32>) -> Form<placed::Placed<TAG>>
where
    Form<placed::Placed<TAG>>: Default,
{
    let mut form =
        Form::<placed::Placed<TAG>> { id: FormId(start.id), flags: start.flags | IS_ALWAYS_THERE, ..Form::default() };
    form.data.base = Some(Link::new(FormId(start.base)));
    form.data.position = start.position;
    form.data.angle = start.angle;
    form.data.scale = start.scale;
    form.data.teleport =
        door.map(|door| Box::new(Teleport { door: Some(Link::new(FormId(door))), ..Teleport::default() }));
    form.data.enable_parent = parent.map(|parent| placed::EnableParent { object: Link::new(FormId(parent)), flags: 0 });
    form
}

impl Both {
    fn new(forms: &Arc<Forms>, random: &mut Random) -> Self {
        const COUNT: u32 = 9;
        let original = Original::new();
        let mut engine = Engine { forms: Arc::clone(forms), ..Engine::default() };
        engine.cells.start(Arc::default(), &mut engine.references, forms);
        let mut things: Vec<(u32, ReferenceKey, Object)> = Vec::new();
        // One of each kind. The last one is the player.
        let doors = [(1, 2), (2, 1)];
        for number in 0..COUNT {
            let id = if number == COUNT - 1 { PLAYER } else { FIRST + number };
            let start = start(random, id, number as usize);
            let theirs = original.add(&start);
            let door = doors.iter().find(|(from, _)| *from == number).map(|(_, to)| FIRST + to);
            // Two are there only with others, which come first.
            let parent = [3, 6].contains(&number).then(|| FIRST + number - 3);
            if let Some(parent) = parent {
                original.depend(theirs, find(parent));
            }
            let (cell, records) = (Some(Link::new(FormId(start.cell))), &mut engine.references);
            let key = if start.is_person {
                records.place(
                    &record::<{ u32::from_le_bytes(*b"ACHR") }>(&start, door, parent) as &Form<PlacedPerson>,
                    cell,
                    forms,
                )
            } else {
                records.place(
                    &record::<{ u32::from_le_bytes(*b"REFR") }>(&start, door, parent) as &Form<PlacedObject>,
                    cell,
                    forms,
                )
            };
            let key = key.unwrap();
            _ = with_cells(&mut engine, |cells, game| cells.move_to(key, place(start.cell), game));
            let references = &mut engine.references;
            if let Some((level, flags, failed_tries)) = start.lock {
                references.extra.locks.insert(key, Lock { level, flags, failed_tries, key: None });
            }
            if let Some(flags) = start.marker {
                references.extra.map_markers.insert(key, MapMarker { flags });
            }
            let thing = references.get_mut(key).unwrap();
            thing.angle = start.angle;
            thing.flags = start.flags | IS_ALWAYS_THERE;
            thing.changes = ReferenceChanges::empty();
            if start.is_open {
                thing.actions |= 1 << 2;
            }
            things.push((id, key, theirs));
        }
        for (from, to) in doors {
            original.lead(things[from as usize].2, things[to as usize].2);
        }
        original.set_player(things[COUNT as usize - 1].2);
        for (id, ..) in CELLS {
            let record = forms.get::<Cell>(Link::new(FormId(id))).unwrap();
            let (more, left_at) = (any(random, &[0, 1 << 5, 1 << 6, 1 << 9, 0x260]), any(random, &[0, 7]));
            let state = engine.cells.states.get_or_add(record);
            state.flags |= more;
            state.left_at = left_at;
            original.set_cell(id, state.flags, left_at);
        }
        Self { original, engine, things }
    }

    fn ours(&self, key: ReferenceKey) -> Now {
        let references = &self.engine.references;
        let thing: &Reference = references.get(key).unwrap();
        // Whether it is open is noted elsewhere in the original, and its cell in a stand-in.
        let unseen = ReferenceChanges::from_bits_retain(ObjectChanges::OPEN.bits()) | ReferenceChanges::CELL;
        Now {
            position: thing.position.to_array().map(f32::to_bits),
            angle: thing.angle.to_array().map(f32::to_bits),
            scale: thing.scale.hundredths(),
            flags: thing.flags & SEEN_FLAGS,
            changes: (thing.changes - unseen).bits(),
            cell: match self.engine.cells.place(key).unwrap() {
                Place::Room(room) => room.id.0,
                Place::Square(..) => SQUARE,
            },
            is_open: thing.actions & 1 << 2 != 0,
            lock: references.extra.locks.get(key).map(|lock| (lock.level, lock.flags, lock.failed_tries)),
            marker: references.extra.map_markers.get(key).map(|marker| marker.flags),
        }
    }

    /// Carries out a command on both sides, and compares what came of it. Gives back what was printed.
    fn carry_out(&mut self, command: &Asked, about: usize, given: &[Typed]) -> Vec<String> {
        let (id, key, thing) = self.things[about];
        let typed: Vec<Argument> = given.iter().map(|typed| typed.ours.clone()).collect();
        let context = format!("{} about {id:x} with {typed:?}", command.command.name);
        let before: Vec<Now> = self.things.iter().map(|thing| self.ours(thing.1)).collect();
        let (value, said) = self.original.carry_out(command, thing, given);
        let mut files = NoFiles;
        let mut running = Running::new(&mut self.engine, &mut files);
        let ours = carry_out(&mut running, &command.call(id, &typed));
        let mut lines = running.lines;
        lines.extend(self.engine.messages.drain(..).map(|message| format!("tell {} 0", message.menu)));
        assert_eq!(bits(ours), bits(value), "{context}");
        let sorted = |mut lines: Vec<String>| {
            lines.sort();
            lines
        };
        if &*command.command.name == "MarkForDelete" && id != PLAYER {
            // Here it is out of the world at once, and only remembered.
            assert!(self.engine.references.get(key).is_none(), "{context}");
            assert!(self.engine.cells.kept().any(|kept| kept.is_deleted()), "{context}");
            let theirs = self.original.now(thing);
            assert_eq!((theirs.flags & 1 << 5, theirs.changes & 1), (1 << 5, 1), "{context}");
            self.things.remove(about);
            return said;
        }
        assert_eq!(sorted(lines), sorted(said.clone()), "{context}");
        for (place, &(other, key, thing)) in self.things.iter().enumerate() {
            let (ours, theirs) = (self.ours(key), self.original.now(thing));
            assert_eq!(ours, theirs, "{other:x} after {context}, before {:?}", before.get(place));
        }
        for (id, ..) in CELLS {
            let state = self.engine.cells.states.get(Link::new(FormId(id))).unwrap();
            let theirs = (self.original.cell_flags(id), self.original.left_at(id));
            assert_eq!((state.flags, state.left_at), theirs, "{id:x} after {context}");
        }
        said
    }
}

/// What somebody could type for a command.
fn arguments(name: &str, both: &Both, random: &mut Random) -> Vec<Typed> {
    let whole = |random: &mut Random| Typed::whole(any(random, &[0, 1, 1, 2, -1, 50, 255, 300]));
    let number = |random: &mut Random| {
        let usual = random.between(-400.0, 400.0);
        Typed::number(any(random, &[usual, usual, usual, 0.0, 1.0, 1.5, 0.3, -0.5, 1e9, f32::NAN]))
    };
    let some = |random: &mut Random, most: u32| (0..random.below(most + 1)).map(|_| ()).collect::<Vec<_>>();
    match name {
        "SetPos" | "ModPos" | "SetAngle" | "ModAngle" => vec![Typed::axis(random), number(random)],
        "SetScale" | "ModScale" => vec![number(random)],
        "SetDestroyed" | "SetIgnoreFriendlyHits" => vec![whole(random)],
        "Enable" | "Disable" | "UnLock" => some(random, 1).iter().map(|()| whole(random)).collect(),
        "Lock" => some(random, 2).iter().map(|()| whole(random)).collect(),
        "MoveToMarker" => {
            let (id, _, thing) = both.things[random.below(both.things.len() as u32) as usize];
            let mut given = vec![if random.below(8) == 0 { Typed::NOTHING } else { Typed::form(thing, id) }];
            // Nobody gets out of the square with these.
            given.extend(some(random, 3).iter().map(|()| Typed::number(random.between(-9.0, 9.0))));
            given
        }
        "AddToMap" => {
            let (id, _, thing) = both.things[random.below(both.things.len() as u32) as usize];
            let mut given = vec![if random.below(8) == 0 { Typed::NOTHING } else { Typed::form(thing, id) }];
            given.extend(some(random, 1).iter().map(|()| whole(random)));
            given
        }
        "ShowAllMapMarkers" => {
            let mut given = vec![whole(random)];
            given.extend(some(random, 2).iter().map(|()| whole(random)));
            given
        }
        "SetCellPublicFlag" | "ResetInterior" => {
            let cell = any(random, &CELLS).0;
            let form = if random.below(8) == 0 { Typed::NOTHING } else { Typed::form(find(cell), cell) };
            if name == "ResetInterior" { vec![form] } else { vec![form, whole(random)] }
        }
        "MarkForDelete" => Vec::new(),
        _ => panic!("nobody says what one types for {name}"),
    }
}

const COMMANDS: [&str; 17] = [
    "SetPos",
    "ModPos",
    "SetAngle",
    "ModAngle",
    "SetScale",
    "ModScale",
    "Enable",
    "Disable",
    "MoveToMarker",
    "SetDestroyed",
    "SetIgnoreFriendlyHits",
    "Lock",
    "UnLock",
    "AddToMap",
    "ShowAllMapMarkers",
    "SetCellPublicFlag",
    "ResetInterior",
];

#[test]
#[ignore = "needs the game's executable"]
fn commands_change_the_same() {
    const WORLDS: u32 = 400;
    const LINES: u32 = 60;

    let forms = Arc::new(forms::read());
    let mut random = Random::new(17);
    let mut said = BTreeMap::<&str, usize>::new();
    for _ in 0..WORLDS {
        let mut both = Both::new(&forms, &mut random);
        let commands = COMMANDS.map(|name| Asked::named(&both.original.game, name));
        for _ in 0..LINES {
            let command = &commands[random.below(commands.len() as u32) as usize];
            let name = &*command.command.name;
            let given = arguments(name, &both, &mut random);
            // The player goes elsewhere in another way, which `asks.rs` compares.
            let count = both.things.len() as u32 - u32::from(name == "MoveToMarker");
            let about = random.below(count) as usize;
            *said.entry(name).or_default() += both.carry_out(command, about, &given).len();
        }
        let delete = Asked::named(&both.original.game, "MarkForDelete");
        let player = both.things.len() - 1;
        both.carry_out(&delete, player, &[]);
        both.carry_out(&delete, random.below(player as u32) as usize, &[]);
    }
    for name in ["Enable", "Disable", "Lock", "UnLock", "AddToMap", "ShowAllMapMarkers"] {
        assert!(said[name] > 50, "{name} said {} lines", said[name]);
    }
}
