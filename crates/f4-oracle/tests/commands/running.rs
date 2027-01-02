//! Types lines into the running game.

use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::{Arc, Mutex},
};

use f4_core::name::Name;
use f4_formats::plugin::{self, Fields, GroupKind, Item, Items, Record, Tag};
use f4_forms::{
    FormId, Forms, Link,
    load_order::{Found, LoadOrder},
};
use f4_game::{Game, Typing, Viewpoint, game::Sources};
use f4_gameplay::{
    Engine,
    commands::{Files, Running},
};
use f4_oracle::data;
use f4_platform::{
    input::{Input, Settings, tables::Tables},
    settings::{SettingsFiles, current::CurrentSettings},
};
use f4_script::console::{Answer, Console, Group, World};
use f4_world::{
    Reference, Scale,
    cells::{CellRecords, Place},
    extra::MapMarker,
    lock::Lock,
    ownership::Who,
};

use glam::Vec3;

use super::asking::COMMANDS;

/// What a console needs.
pub struct Stage {
    pub engine: Engine,
    files: NoFiles,
}

struct NoFiles;

impl Files for NoFiles {
    fn ini_setting(&self, name: &str) -> Answer {
        Answer { value: 0.0, line: Some(format!("INISetting {name} >> NOT FOUND")) }
    }

    fn set_ini_setting(&mut self, _: &str, _: &str) -> Vec<String> {
        Vec::new()
    }

    fn batch_file(&mut self, _: &str) -> Option<String> {
        None
    }
}

impl Stage {
    /// A world in which only the player is.
    pub fn new(forms: Forms) -> Self {
        let mut engine = Engine { forms: Arc::new(forms), ..Engine::default() };
        engine.begin_with_people(1);
        Self { engine, files: NoFiles }
    }

    pub fn running(&mut self) -> Running<'_> {
        Running::new(&mut self.engine, &mut self.files)
    }

    fn type_line(&mut self, console: &mut Console, line: &str) -> Vec<String> {
        let mut running = self.running();
        console.enter(line, &mut running);
        running.lines
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn no_command_says_nothing() {
    /// Commands that answer already, if one only has the player. There will be more.
    const ANSWERS: usize = 90;

    let mut stage = Stage::new(Forms::default());
    let mut answers = 0;
    for command in COMMANDS.iter().filter(|command| !matches!(command.group, Group::Silent | Group::Gone)) {
        let call = f4_script::console::Call { command, about: Some(FormId(0x14)), arguments: &[] };
        let mut running = stage.running();
        let value = match command.group {
            Group::Answers => running.answer(&call).map(|answer| answer.value),
            Group::People => running.change_people(&call),
            Group::World => running.change_world(&call),
            Group::Scripts => running.change_scripts(&call),
            Group::State => running.change_state(&call),
            Group::Display => running.change_display(&call),
            Group::Silent | Group::Gone => unreachable!("they are left out"),
        };
        answers += usize::from(command.group == Group::Answers && value.is_some());
        assert!(value.is_some() || !running.lines.is_empty(), "{} fails without a word", command.name);
    }
    println!("{answers} commands answer");
    assert!(answers >= ANSWERS, "{answers}");
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_change_the_time_and_globals() {
    let mut stage = Stage::new(Forms::default());
    let mut console = Console::new(COMMANDS.clone());
    stage.engine.calendar.hour = 7.5;
    for (line, expected) in [
        ("getcurrenttime", &["GetCurrentTime >> 7.50"][..]),
        ("istimespansunrise", &["IsTimeSpanSunrise >> 1.00"]),
        ("istimespannight", &["IsTimeSpanNight >> 0.00"]),
        ("player.getdead", &["GetDead is not there yet."]),
        ("player.setghost 1", &["SetGhost >> 1"]),
        ("sin 30", &["Sin >> 0.50"]),
        ("cos 0.5 1", &["Cos >> 60.00"]),
        ("player.getself", &["GetSelf >> (00000014)"]),
        ("getinisetting \"bNothing:Here\"", &["INISetting bNothing:Here >> NOT FOUND"]),
        ("getgamesetting fUnheardOf", &["GetGameSetting is not there yet."]),
        // What fails stops the lines behind it.
        ("player.getdead; getcurrenttime", &["GetDead is not there yet."]),
    ] {
        assert_eq!(stage.type_line(&mut console, line)[1..], *expected, "{line}");
    }
}

/// A thing in a room, as its record has it: what it is one of, and where it is.
struct Thing {
    base: u32,
    place: [f32; 6],
}

/// The objects that are in a room for a time, by their numbers.
fn things(items: Items<'_>, room: u32, found: &mut BTreeMap<u32, Thing>) {
    for item in items.map(Result::unwrap) {
        match item {
            Item::Group(group) => match group.kind {
                GroupKind::CellTemporary(cell) if cell == room => {
                    for item in group.items.map(Result::unwrap) {
                        let Item::Record(record) = item else { continue };
                        if record.tag == Tag(*b"REFR") && record.flags & Record::DELETED == 0 {
                            found.insert(record.id, thing(&record));
                        }
                    }
                }
                _ => things(group.items, room, found),
            },
            Item::Record(_) => {}
        }
    }
}

fn thing(record: &Record<'_>) -> Thing {
    let data = record.data().unwrap();
    let mut thing = Thing { base: 0, place: [0.0; 6] };
    for field in Fields::new(&data).map(Result::unwrap) {
        let numbers = || field.data.as_chunks().0.iter().copied();
        match &field.tag.0 {
            b"NAME" => thing.base = u32::from_le_bytes(numbers().next().unwrap()),
            b"DATA" => thing.place.iter_mut().zip(numbers()).for_each(|(to, from)| *to = f32::from_le_bytes(from)),
            _ => {}
        }
    }
    thing
}

const ROOM: &str = "Vault111Cryo";

/// The running game with the forms of `Fallout4.esm`, in which the player is nowhere yet, and what is in [`ROOM`] with the
/// number of that.
fn game_with_things() -> (Game, u32, BTreeMap<u32, Thing>) {
    let path = data::folder().join("Fallout4.esm");
    let contents = fs::read(&path).unwrap();
    let (header, items) = plugin::read(&contents).unwrap();

    let written = path.metadata().unwrap().modified().unwrap();
    let order = LoadOrder::new(vec![Found { name: "Fallout4.esm".to_owned(), written, header }], &[], "").unwrap();
    let mut forms = Forms::default();
    let mut records = CellRecords::default();
    for plugin in order.plugins() {
        forms.load(plugin, &contents, None).unwrap();
        records.add(plugin, &contents, Box::new(Mutex::new(fs::File::open(&path).unwrap())), &forms).unwrap();
    }
    let FormId(room) = forms.named(Name::new(ROOM)).unwrap();
    let mut expected = BTreeMap::new();
    things(items, room, &mut expected);
    assert!(expected.len() > 50, "{}", expected.len());

    let program = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/kit/game/Fallout4.exe");
    let program = fs::read(program).unwrap();
    let input = Input::new(&Tables::default(), None, Settings::default()).unwrap();
    let settings = CurrentSettings::new(SettingsFiles::default());
    let files = Arc::new(f4_platform::files::Files::new("nowhere"));
    let sources = Sources { forms: Arc::new(forms), records: Arc::new(records), files };
    let mut game = Game::new(sources, settings, input);
    game.typing = Some(Typing::new(&program, Path::new("nowhere")).unwrap());
    (game, room, expected)
}

/// Types lines about what is in a room of the game, whose records say what the answers are.
#[test]
#[ignore = "needs the game's files"]
fn lines_ask_the_running_game() {
    let (mut game, room, expected) = game_with_things();
    game.go_to(Place::Room(Link::new(FormId(room))), Viewpoint::default());
    game.engine.calendar.hour = 18.25;

    // Two people, of whom one is somebody for herself and the other one of many.
    for (id, name) in [(0xff00_0001, "CompanionPiper"), (0xff00_0002, "LvlRaider")] {
        let base = game.engine.forms.named(Name::new(name)).unwrap();
        let mut person = Reference::actor(FormId(id));
        person.base = base.link();
        let person = game.engine.references.add(person).unwrap();
        // Chance decides who a raider is, but all of them are human.
        game.engine.let_come(&[person]);
    }

    let mut type_line = |line: &str| game.type_line(line)[1..].to_vec();
    for (line, answer) in [
        ("ff000001.getissex female", "GetIsSex >> 1.00"),
        ("ff000001.getissex male", "GetIsSex >> 0.00"),
        ("ff000001.getisrace HumanRace", "GetIsRace >> 1.00"),
        ("ff000001.getisrace GhoulRace", "GetIsRace >> 0.00"),
        ("ff000002.getisrace HumanRace", "GetIsRace >> 1.00"),
    ] {
        assert_eq!(type_line(line), [answer], "{line}");
    }

    let mut is_there = |id: &u32| type_line(&format!("{id:x}.getdisabled")) == ["GetDisabled >> 0.00"];
    let there: Vec<u32> = expected.keys().copied().filter(|id| is_there(id)).collect();
    assert!(there.len() > 50, "{}", there.len());
    let position = |id: u32| Vec3::from_slice(&expected[&id].place);
    for &id in &there {
        let distance = position(id).distance(position(there[0]));
        let answer = format!("GetDistance >> {distance:.2}");
        assert_eq!(type_line(&format!("{id:x}.getdistance {:x}", there[0])), [answer], "{id:08X}");
    }

    for (id, Thing { base, place: [x, _, z, _, _, turned] }) in &expected {
        for (line, answer) in [
            (format!("prid {id:x}"), None),
            ("getpos x".to_owned(), Some(format!("GetPos >> {x:.2}"))),
            ("getpos z".to_owned(), Some(format!("GetPos >> {z:.2}"))),
            (format!("getisid {base:x}"), Some("GetIsID >> 1.00".to_owned())),
            ("getisid f".to_owned(), Some("GetIsID >> 0.00".to_owned())),
            (format!("getisreference {id:x}"), Some("GetIsReference >> 1.00".to_owned())),
            (format!("getincell {room:x}"), Some("GetInCell >> 1.00".to_owned())),
            (format!("getincell {:x}", room ^ 1), None),
        ] {
            let printed = type_line(&line);
            if let Some(answer) = answer {
                assert_eq!(printed, [answer], "{line} of {id:08X}");
            }
        }
        let angle: f32 = type_line("getangle z")[0].strip_prefix("GetAngle >> ").unwrap().parse().unwrap();
        let difference = (angle - turned.to_degrees()).rem_euclid(360.0);
        assert!(difference.min(360.0 - difference) < 0.02, "{angle} of {id:08X}, not {}", turned.to_degrees());
    }
    assert_eq!(type_line("getcurrenttime"), ["GetCurrentTime >> 18.25"]);
    assert_eq!(type_line("set gamehour to 6.5; getcurrenttime"), ["GetCurrentTime >> 6.50"]);
    assert_eq!(type_line("bat nothing"), ["Batch file could not be found/opened."]);
    assert_eq!(game.engine.calendar.hour, 6.5);
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_say_what_is_special_about_something() {
    const CHEST: FormId = FormId(0xff00_0001);
    const OWNER: FormId = FormId(0xff00_0002);

    let mut stage = Stage::new(Forms::default());
    let references = &mut stage.engine.references;
    let mut chest = Reference::object(CHEST);
    chest.set_scale(Scale::from_hundredths(150));
    let chest = references.add(chest).unwrap();
    references.add(Reference::actor(OWNER)).unwrap();
    references.set_linked(chest, None, OWNER.link());
    references.set_owner(chest, Some(Who::Actor(OWNER)));
    references.extra.locks.insert(chest, Lock { level: 50, key: None, flags: Lock::IS_LOCKED, failed_tries: 0 });
    references.extra.map_markers.insert(chest, MapMarker { flags: MapMarker::IS_VISIBLE | MapMarker::CAN_TRAVEL });
    let mut console = Console::new(COMMANDS.clone());
    let mut type_line = |line: &str| stage.type_line(&mut console, line)[1..].to_vec();
    for (line, expected) in [
        ("prid ff000001", &[][..]),
        ("getscale", &["GetScale >> 1.50"]),
        ("getlocked", &["GetLocked >> 1.00"]),
        ("getlocklevel", &["GetLockLevel >> 50.00"]),
        ("getmapmarkervisible", &["GetMapMarkerVisible >> 2.00"]),
        ("getlinkedref", &["GetLinkedRef >> (FF000002)"]),
        ("getactorrefowner", &[" (FF000002) is the owner."]),
        ("ff000002.getactorrefowner", &["Not owned by a ref."]),
        ("isactorrefowner ff000002", &[" (FF000002) is the owner."]),
        // The number of a form keeps its bits in a variable.
        ("ref r; set r to getlinkedref; r.getself", &["GetLinkedRef >> (FF000002)", "GetSelf >> (FF000002)"]),
    ] {
        assert_eq!(type_line(line), *expected, "{line}");
    }
}

#[test]
#[ignore = "needs the game's files"]
fn lines_bring_the_player_elsewhere() {
    let (mut game, room, things) = game_with_things();
    let world = |game: &Game| game.engine.cells.nearby().world().map(|world| world.id);
    assert!(game.type_line(&format!("coc {ROOM}"))[1..].is_empty());
    assert_eq!(game.engine.cells.nearby().room(), Some(Link::new(FormId(room))));
    let eyes = Vec3::Z * Viewpoint::HEIGHT;
    let is_here = |thing: &&Thing| Vec3::from_slice(&thing.place) + eyes == game.viewpoint.place;
    assert!(things.values().any(|thing| is_here(&thing)), "{}", game.viewpoint);

    // Out of a room, one gets into the first world.
    assert!(game.type_line("coe -3 2")[1..].is_empty());
    let commonwealth = game.engine.forms.named(Name::new("Commonwealth")).unwrap();
    let square = |game: &Game| game.viewpoint.place.truncate().to_array().map(|at| (at / 4096.0).floor());
    assert_eq!((world(&game), square(&game)), (Some(commonwealth), [-3.0, 2.0]));
    assert!(game.type_line("cow Commonwealth 5 -7")[1..].is_empty());
    assert_eq!((world(&game), square(&game)), (Some(commonwealth), [5.0, -7.0]));
    assert_eq!(game.type_line("coc NoSuchCell")[1..], ["There is no cell 'NoSuchCell'."]);

    let wetness = "bEnableWetnessMaterials:Display";
    assert_eq!(game.type_line(&format!("setini \"{wetness}\" 0"))[1..], [format!("INISetting {wetness} >> 0")]);
    assert_eq!(game.type_line(&format!("getinisetting \"{wetness}\""))[1..], [format!("INISetting {wetness} >> 0")]);
    assert!(game.hands.may_fast_travel());
    assert!(game.type_line("enablefast 0")[1..].is_empty() && !game.hands.may_fast_travel());
    assert!(game.type_line("enablefast 1")[1..].is_empty() && game.hands.may_fast_travel());
    (game.engine.calendar.hour, game.engine.calendar.time_scale) = (22.0, 20.0);
    let day = game.engine.calendar.day;
    assert!(game.type_line("passtime 5; passtime -3")[1..].is_empty());
    assert!((game.engine.calendar.hour - 3.0).abs() < 1e-3, "{}", game.engine.calendar.hour);
    assert_eq!(game.engine.calendar.day, day + 1.0);
    assert_eq!(game.type_line("camerashake 1 1")[1..], ["CameraShake is not there yet."]);
}
