//! Commands of the console whose code in the released game only says that it is done.
//!
//! There is no code of the original to compare with. Its table says which commands there are and what each takes, and the
//! owner's plugin says what is in a room.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    sync::{Arc, LazyLock, Mutex},
    time::Duration,
};

use f4_core::{
    debug::{Color, Line},
    name::Name,
};
use f4_formats::plugin;
use f4_forms::{
    FormId, Forms, Link,
    load_order::{Found, LoadOrder},
    navigation::Navigation,
    navmesh::NavMesh,
};
use f4_gameplay::{
    Engine,
    commands::{
        Files, Running,
        anew::{Fate, Node, PanelKind, PictureKind, Sights, Solid, Way, panels, picture},
    },
};
use f4_oracle::data;
use f4_physics::BodyKey;
use f4_script::console::{Answer, Command, Commands, Console, Group, Kind};
use f4_world::{
    Reference, ReferenceKey,
    cells::{CellRecords, Cells, Clock, Game, Place, PlacedThing},
};
use glam::Vec3;

const PLAYER: FormId = FormId(0x14);
/// Things that the tests put into the world.
const THING: FormId = FormId(0xff00_0001);
const MINE: FormId = FormId(0xff00_0002);
const MISSILE: FormId = FormId(0xff00_0003);
const ROBOT: FormId = FormId(0xff00_0004);

static COMMANDS: LazyLock<Commands> = LazyLock::new(|| {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/kit/game/Fallout4.exe");
    Commands::find(&fs::read(path).unwrap()).unwrap()
});

/// What `Fallout4.esm` has.
struct Plugin {
    forms: Arc<Forms>,
    records: Arc<CellRecords>,
}

static PLUGIN: LazyLock<Plugin> = LazyLock::new(|| {
    let path = data::folder().join("Fallout4.esm");
    let contents = fs::read(&path).unwrap();
    let (header, _) = plugin::read(&contents).unwrap();
    let written = path.metadata().unwrap().modified().unwrap();
    let order = LoadOrder::new(vec![Found { name: "Fallout4.esm".to_owned(), written, header }], &[], "").unwrap();
    let (mut forms, mut records) = (Forms::default(), CellRecords::default());
    for plugin in order.plugins() {
        forms.load(plugin, &contents, None).unwrap();
        records.add(plugin, &contents, Box::new(Mutex::new(fs::File::open(&path).unwrap())), &forms).unwrap();
    }
    Plugin { forms: Arc::new(forms), records: Arc::new(records) }
});

/// The commands that are empty.
fn empty() -> Vec<&'static Command> {
    COMMANDS.iter().filter(|command| command.group == Group::Silent).collect()
}

/// A folder that is only in memory, or none at all.
#[derive(Default)]
struct Folder {
    exists: bool,
    files: BTreeMap<String, String>,
}

impl Files for Folder {
    fn ini_setting(&self, _: &str) -> Answer {
        0.0.into()
    }

    fn set_ini_setting(&mut self, _: &str, _: &str) -> Vec<String> {
        Vec::new()
    }

    fn batch_file(&mut self, _: &str) -> Option<String> {
        None
    }

    fn add_to_file(&mut self, name: &str, lines: &str) -> bool {
        if self.exists {
            *self.files.entry(name.to_owned()).or_default() += lines;
        }
        self.exists
    }
}

/// Nothing that the engine does not have itself.
struct Nothing;

impl Sights for Nothing {
    fn solid(&self, _: BodyKey) -> Option<Solid> {
        None
    }

    fn nodes(&self, _: ReferenceKey) -> Vec<Node> {
        Vec::new()
    }

    fn navigation_mesh(&self, _: Link<Navigation>) -> Option<Arc<NavMesh>> {
        None
    }

    fn ways(&self) -> Vec<Way> {
        Vec::new()
    }

    fn way(&self, _: ReferenceKey, _: ReferenceKey) -> Option<Vec<Vec3>> {
        None
    }
}

/// A game with a console.
struct Stage {
    engine: Engine,
    folder: Folder,
    console: Console,
}

impl Stage {
    /// The player beside a thing without a base.
    fn new(forms: Arc<Forms>) -> Self {
        let mut engine = Engine { forms, ..Engine::default() };
        engine.references.add(Reference::actor(PLAYER)).unwrap();
        let mut thing = Reference::object(THING);
        thing.position = Vec3::new(10.0, 20.0, 30.0);
        engine.references.add(thing).unwrap();
        Self { engine, folder: Folder::default(), console: Console::new(COMMANDS.clone()) }
    }

    /// The same in a room of the game.
    fn in_room(name: &str) -> Self {
        let mut stage = Self::new(PLUGIN.forms.clone());
        let room = stage.engine.forms.named(Name::new(name)).unwrap();
        let Engine { cells, references, forms, .. } = &mut stage.engine;
        *cells = Cells::default();
        cells.start(PLUGIN.records.clone(), references, forms);
        let clock = Clock { hours: 0, is_cleared: &|_| false, factors: None };
        cells.enter_room(Link::new(room), &mut Game { references, forms, clock });
        stage
    }

    /// What the console prints for a line, without the line itself.
    fn enter(&mut self, line: &str) -> Vec<String> {
        let mut running = Running::new(&mut self.engine, &mut self.folder);
        self.console.enter(line, &mut running);
        // A command can empty the console, and then the line is gone as well.
        running.lines.into_iter().skip_while(|printed| printed == line).collect()
    }

    fn add(&mut self, id: FormId, base: &str) {
        let mut reference = Reference::object(id);
        reference.base = self.engine.forms.named(Name::new(base)).unwrap_or_else(|| panic!("no {base}")).link();
        self.engine.references.add(reference).unwrap();
    }

    fn lines(&self) -> Vec<Line> {
        picture(&self.engine, &Nothing).world.lines
    }
}

/// A word that fits a parameter.
fn fitting(kind: Kind) -> String {
    let forms = &PLUGIN.forms;
    match kind {
        Kind::Text => "cell".to_owned(),
        Kind::Whole => "1".to_owned(),
        Kind::Number => "1.5".to_owned(),
        Kind::Form(kind) => {
            let first = [
                forms.classes.iter().next().map(|form| (form.id, *b"CLAS")),
                forms.locations.iter().next().map(|form| (form.id, *b"LCTN")),
                forms.location_ref_types.iter().next().map(|form| (form.id, *b"LCRT")),
                forms.statics.iter().next().map(|form| (form.id, *b"STAT")),
                forms.keywords.iter().next().map(|form| (form.id, *b"KYWD")),
            ];
            let fits = |(_, tag): &(FormId, [u8; 4])| kind.takes(plugin::Tag(*tag));
            let (id, _) = first.into_iter().flatten().find(fits).expect("a form for each kind");
            format!("{:x}", id.0)
        }
        other => panic!("no empty command takes {other:?}"),
    }
}

/// A line with a command about the thing, and what it takes: only what it needs, or all.
fn line(command: &Command, with_optional: bool) -> String {
    let parameters = command.parameters.iter().filter(|parameter| with_optional || !parameter.is_optional);
    let words: Vec<_> = parameters.map(|parameter| fitting(parameter.kind)).collect();
    // Two commands have one name, and then only the short one finds the second.
    let is_first = COMMANDS.named(&command.name).is_some_and(|found| found.id == command.id);
    let name = if is_first { &command.name } else { &command.short_name };
    format!("{:x}.{name} {}", THING.0, words.join(" ")).trim_end().to_owned()
}

#[test]
#[ignore = "needs the game's files"]
fn every_empty_command_has_an_answer() {
    let commands = empty();
    assert_eq!(commands.len(), 203);
    let [mut waits, mut without_meaning, mut works] = [0; 3];
    for command in commands {
        for with_optional in [false, true] {
            let line = line(command, with_optional);
            let printed = Stage::new(PLUGIN.forms.clone()).enter(&line);
            if command.name == "ClearConsole" {
                assert_eq!(printed, [""; 0]);
                continue;
            }
            assert!(!printed.is_empty(), "{line} says nothing");
            let name = &command.name;
            let first = &printed[0];
            match Fate::of(name) {
                Some(Fate::Waits(part)) => {
                    assert_eq!(printed, [format!("{name} is not there yet: it waits for {part}.")], "{line}");
                }
                Some(Fate::HasNoMeaning(why)) => {
                    assert_eq!(printed, [format!("{name} does nothing here: {why}")], "{line}");
                }
                // Nobody knows yet which class fits the player, and the condition says so.
                None if name == "GetIsClassDefault" => assert_eq!(first, "GetIsClassDefault is not there yet."),
                None => {
                    assert!(!first.contains("not there yet") && !first.contains("does nothing"), "{line}: {first}");
                    assert!(!first.contains("needs something else"), "{line}: {first}");
                }
            }
        }
        match Fate::of(&command.name) {
            Some(Fate::Waits(_)) => waits += 1,
            Some(Fate::HasNoMeaning(_)) => without_meaning += 1,
            None => works += 1,
        }
    }
    println!("{works} work, {waits} wait, {without_meaning} have no meaning");
}

/// What stands behind a command arrives there: texts, whole numbers, other numbers and forms.
#[test]
#[ignore = "needs the game's files"]
fn arguments_arrive() {
    let mut stage = Stage::new(PLUGIN.forms.clone());
    for (line, expected) in [
        // Texts and whole numbers.
        ("aco \"My thing\" ff000001", &["AddCustomOverlay >> 1"][..]),
        ("aco Player player", &["AddCustomOverlay >> 2"]),
        ("setcof 3", &["There is no overlay 3."]),
        ("setcof 2 NoSuchForm", &["There is no form NoSuchForm."]),
        ("setcof 2 ff000001", &["SetCustomOverlayForm >> On"]),
        ("closeco 2", &["CloseCustomOverlay >> Off"]),
        ("closeco 2", &["There is no overlay 2."]),
        ("mgo timing move 30 -40", &["ModifyGUIOverlay >> On"]),
        ("mgo timing move 30", &["Where to? It needs two numbers, from the left and from the top."]),
        ("mgo timing upwards", &["It can be on, off or move, but not upwards."]),
        ("sdt CELL", &["SetDebugText >> On"]),
        ("gdt", &["Open: cell, timing"]),
        ("sdt cell 0", &["SetDebugText >> Off"]),
        ("gdt cell", &["GetDebugText >> Off"]),
        ("setwarning cells", &["SetWarning >> Off"]),
        ("setwarning cells 1", &["SetWarning >> On"]),
        ("setwarning rain", &["There are no warnings rain. There are: cells, forms, typed."]),
        // A text with places for other numbers, which are variables.
        ("float a; float b; set a to 2.5; set b to 7; showwarning \"%.1f of %.0f\" a b", &["Warning: 2.5 of 7"]),
        // Text and a number.
        ("ff000001.shownodes Head 12.5", &["ShowNodes >> On"]),
    ] {
        assert_eq!(stage.enter(line), *expected, "{line}");
    }
    let tools = &stage.engine.tools;
    assert_eq!(tools.panels[&PanelKind::Timing], Some([30, -40]));
    assert_eq!((tools.custom[0].title.as_str(), tools.custom[0].form), ("My thing", Some(THING)));
    let nodes = &tools.nodes[&THING];
    assert_eq!((nodes.named.as_deref(), nodes.length, nodes.only_bones), (Some("Head"), 12.5, false));
    assert_eq!(tools.warnings(), ["2.5 of 7"]);
}

/// The original does not mind what is typed wrong, and goes on. So do commands that never work. Others say what is wrong.
#[test]
#[ignore = "needs the game's files"]
fn wrong_arguments_are_named() {
    let mut stage = Stage::new(Arc::default());
    let printed = stage.enter("ref r; r.isinv; getplayername");
    assert_eq!(printed, [""; 0], "without a reference, a command that needs one fails as all do");
    let printed = stage.enter("ref r; asd; link; getplayername");
    assert_eq!(printed.len(), 1, "what waits stops the lines behind it: {printed:?}");
    let printed = stage.enter("link; getplayername");
    assert_eq!(printed[1], "The player has no name yet.", "what has no meaning does not: {printed:?}");
    // A variable without a form is no location.
    let printed = stage.enter("ref r; ff000001.setpersistlocation r");
    assert_eq!(printed, ["SetPersistLocation needs something else for Location."]);
    assert_eq!(stage.enter("tpl nobody"), ["There is no form nobody."]);
    assert!(stage.engine.tools.pictures.is_empty());
}

#[test]
#[ignore = "needs the game's files"]
fn switches_go_on_and_off() {
    let mut stage = Stage::new(Arc::default());
    for (line, kind) in [
        ("tsz", PictureKind::SafeZone),
        ("tcg", PictureKind::Collision),
        ("tmg", PictureKind::Materials),
        ("tsg", PictureKind::Stairs),
        ("thrhg", PictureKind::Ground),
        ("tpr", PictureKind::Primitives),
        ("tmk", PictureKind::Markers),
        ("tbvg", PictureKind::Bounds),
        ("tnm", PictureKind::NavigationMeshes),
        ("tni", PictureKind::MeshInfo),
        ("tpl", PictureKind::Paths),
    ] {
        assert!(stage.enter(line)[0].ends_with(">> On"), "{line}");
        assert_eq!(stage.engine.tools.pictures, BTreeSet::from([kind]), "{line}");
        assert!(stage.enter(line)[0].ends_with(">> Off"), "{line}");
        assert!(stage.engine.tools.pictures.is_empty(), "{line}");
    }
    for (line, kind) in [
        ("cellinfo", PanelKind::Cell),
        ("actors", PanelKind::Actors),
        ("fps", PanelKind::Timing),
        ("warnings", PanelKind::Warnings),
        ("colmesh", PanelKind::Collision),
        ("hkstep", PanelKind::PhysicsSteps),
        ("tpi", PanelKind::Paths),
        ("ssg", PanelKind::Tree),
    ] {
        assert!(stage.enter(line)[0].ends_with(">> On"), "{line}");
        assert!(stage.engine.tools.panels.keys().eq([&kind]), "{line}");
        assert!(stage.enter(line)[0].ends_with(">> Off"), "{line}");
    }
    // Something else than before stays on.
    assert_eq!(stage.enter("tnm; tnm 1"), ["ToggleNavMesh >> On", "ToggleNavMesh >> On"]);
    assert_eq!(stage.enter("tpl; tpl player; tpl player")[1..], ["TogglePathLine >> On", "TogglePathLine >> Off"]);
    // So does the tree of something else.
    assert_eq!(stage.enter("ssg; ff000001.ssg; ff000001.ssg")[1..], ["ShowScenegraph >> On", "ShowScenegraph >> Off"]);
    stage.enter("fps; tgo");
    assert_eq!(panels(&stage.engine, &Nothing), []);
    stage.enter("tdt");
    assert_eq!(panels(&stage.engine, &Nothing).len(), 1);
}

#[test]
#[ignore = "needs the game's files"]
fn things_are_marked_one_by_one() {
    let mut stage = Stage::new(Arc::default());
    for (command, lines) in [("vrp", 15), ("sp", 3), ("p2p", 4)] {
        let line = format!("ff000001.{command}");
        stage.enter(&line);
        assert_eq!(stage.lines().len(), lines, "{line}");
        stage.enter(&line);
        assert_eq!(stage.lines(), [], "{line}");
    }
    assert_eq!(stage.enter("tp ff000001"), ["TestPath >> On"]);
    let ends = stage.lines()[0].ends;
    assert_eq!(ends, [Vec3::ZERO, Vec3::new(10.0, 20.0, 30.0)]);
    stage.enter("tp");
    assert_eq!(stage.lines(), []);
}

#[test]
#[ignore = "needs the game's files"]
fn comments_go_into_files_if_there_is_a_folder() {
    let mut stage = Stage::new(Arc::default());
    let about = "(FF000001), at 10, 20, 30: This rock is too high.";
    let line = "ff000001.bc \"This rock is too high.\"";
    assert_eq!(stage.enter(line), ["BetaComments.txt cannot be written. This would be in it:", about]);
    stage.folder.exists = true;
    assert_eq!(stage.enter(line), ["Written into BetaComments.txt."]);
    assert_eq!(stage.folder.files["BetaComments.txt"], about);
    assert_eq!(stage.enter("bc \"About nothing\""), ["Select something first."]);
    stage.enter("gc \"Too hard\"; eptd");
    assert_eq!(stage.folder.files["GameComments.txt"], "Too hard");
    assert_eq!(stage.folder.files["Times.txt"], "No frame was counted yet.");
    stage.enter("getplayername; clear");
    assert!(stage.engine.tools.wants_empty_console);
}

#[test]
#[ignore = "needs the game's files"]
fn doors_and_times_are_noted_while_somebody_wants_it() {
    let room = |id| Some((Place::Room(Link::new(FormId(id))), Vec3::new(1.0, 2.0, 3.0)));
    let mut stage = Stage::new(Arc::default());
    assert_eq!(stage.enter("checkpd"), ["No place was noted."]);
    for (line, rooms) in [("starttpd", [1, 2, 3]), ("stoptpd", [4, 5, 6])] {
        stage.enter(line);
        rooms.into_iter().for_each(|id| stage.engine.tools.watch(Duration::from_millis(20), room(id)));
    }
    let all = ["1: (00000001) at 1, 2, 3", "2: (00000002) at 1, 2, 3", "3: (00000003) at 1, 2, 3"];
    assert_eq!(stage.enter("checkpd"), all);
    assert_eq!(stage.enter("checkpd 1"), all[2..]);

    assert_eq!(stage.engine.tools.times.frames, 6);
    stage.enter("rpt");
    assert_eq!(stage.engine.tools.times.frames, 0);
}

#[test]
#[ignore = "needs the game's files"]
fn mines_and_projectiles_go_away() {
    let mut stage = Stage::new(PLUGIN.forms.clone());
    stage.add(MINE, "FragMineProjectile");
    stage.add(MISSILE, "MissileProjectile");
    assert_eq!(stage.enter("disableallmines; disableallmines"), ["Mines disabled: 1", "Mines disabled: 0"]);
    let is_disabled = |stage: &Stage, id| {
        let references = &stage.engine.references;
        references.get(references.key(id)?).map(Reference::is_disabled)
    };
    assert_eq!([MINE, MISSILE, THING].map(|id| is_disabled(&stage, id)), [Some(true), Some(false), Some(false)]);
    assert_eq!(stage.enter("kap"), ["Projectiles taken away: 2"]);
    assert_eq!([MINE, MISSILE, THING].map(|id| is_disabled(&stage, id)), [None, None, Some(false)]);
}

#[test]
#[ignore = "needs the game's files"]
fn people_can_be_invulnerable() {
    let mut stage = Stage::new(PLUGIN.forms.clone());
    assert_eq!(stage.enter("player.isinv"), ["IsInvulnerable >> 0.00"]);
    let references = &mut stage.engine.references;
    let player = references.actor(references.key(PLAYER).unwrap()).unwrap();
    references.extra.actors.entry(player).unwrap().or_default().is_ghost = true;
    assert_eq!(stage.enter("player.isinv"), ["IsInvulnerable >> 1.00"]);
    // Nothing hurts Liberty Prime, as their base says.
    stage.add(ROBOT, "BoSLibertyPrime");
    assert_eq!(stage.enter("ff000004.isinv"), ["IsInvulnerable >> 1.00"]);
    assert_eq!(stage.enter("pai")[0], "1 people are in the world, 1 of them near.");
}

#[test]
#[ignore = "needs the game's files"]
fn locations_are_told_and_changed() {
    let mut stage = Stage::new(PLUGIN.forms.clone());
    assert_eq!(stage.enter("ff000001.sld"), ["There is no location here."]);
    for _ in 0..2 {
        let printed = stage.enter("ff000001.setlocationreftype ConcordLocation Boss");
        assert!(printed[0].starts_with("SetLocationRefType >> Boss ("), "{printed:?}");
    }
    let key = stage.engine.references.key(THING).unwrap();
    let role = &stage.engine.references.extra.roles[key];
    let id = |name| PLUGIN.forms.named(Name::new(name)).unwrap();
    assert_eq!(role.location.unwrap().id, id("ConcordLocation"));
    assert_eq!(role.kinds.iter().map(|kind| kind.id).collect::<Vec<_>>(), [id("Boss")]);

    let printed = stage.enter("ff000001.sld");
    assert_eq!(printed[0], format!("ConcordLocation ({})", id("ConcordLocation")));
    assert!(printed.contains(&"Part of: CommonwealthLocation (00002CF0)".to_owned()), "{printed:?}");
    assert_eq!(printed.last().unwrap(), "In the world now: 1");

    stage.enter("ff000001.setpersistlocation SanctuaryHillsLocation");
    assert!(stage.enter("ff000001.sld")[0].starts_with("SanctuaryHillsLocation "));
}

#[test]
#[ignore = "needs the game's files"]
fn questions_of_conditions_are_listed() {
    let printed = Stage::new(Arc::default()).enter("dcf");
    assert!(printed.iter().any(|line| line == " 44 SameSex (reference) about something"), "{printed:?}");
    // The table of the game says which commands are also conditions. The port has one of them under another name.
    let names: BTreeSet<_> = printed.iter().map(|line| line[4..].split(' ').next().unwrap()).collect();
    let missing = COMMANDS.iter().filter(|command| command.group == Group::Answers && command.id.0 >= 0x1000);
    let missing: Vec<_> = missing.filter(|command| !names.contains(&*command.name)).map(|it| &it.name).collect();
    println!("{} are listed, and no condition is {missing:?}", printed.len());
    assert!(printed.len() > 400, "{}", printed.len());
}

/// The number of the layer for ramps over stairs, which the picture of them asks for.
#[test]
#[ignore = "needs the game's files"]
fn the_layer_of_stairs_is_31() {
    let stairs = PLUGIN.forms.collision_layers.iter().find(|layer| layer.data.name.contains("STAIR"));
    assert_eq!(stairs.unwrap().data.index, 31);
}

/// What the records of a room have is in its pictures.
#[test]
#[ignore = "needs the game's files"]
fn a_room_shows_its_triggers_and_markers() {
    let mut stage = Stage::in_room("Vault111Cryo");
    let forms = PLUGIN.forms.clone();
    let references = &stage.engine.references;
    let there = references.iter().filter(|&(key, thing)| {
        let place = stage.engine.cells.place(key);
        !thing.is_disabled() && place.is_none_or(|place| stage.engine.cells.nearby().is_loaded(place))
    });
    let (mut triggers, mut markers) = (0, 0);
    for (key, thing) in there {
        if let Some(record) = stage.engine.cells.record(key)
            && let PlacedThing::Object(record) = &**record
        {
            triggers += usize::from(record.data.shape.is_some());
        }
        markers += usize::from(thing.base.is_some_and(|base| forms.is_marker(base.id)));
    }
    assert!(triggers > 0 && markers > 0, "{triggers} {markers}");

    stage.enter("tpr");
    let drawn = stage.lines();
    // Each has twelve edges, or three rings of 24 lines.
    assert!(drawn.len() >= triggers * 12 && drawn.len() <= triggers * 72, "{} for {triggers}", drawn.len());
    stage.enter("tpr; tmk");
    let drawn = stage.lines();
    assert_eq!(drawn.len(), markers * 8);
    assert!(drawn.iter().all(|line| line.color == Color { red: 0.0, green: 1.0, blue: 0.0, opacity: 1.0 }));

    stage.enter("tmk; tni");
    let meshes = stage.lines().len();
    assert!(meshes >= 12, "a room that one can walk in has a mesh with a box: {meshes}");
    println!("{triggers} triggers, {markers} markers, {meshes} lines of meshes");
}
