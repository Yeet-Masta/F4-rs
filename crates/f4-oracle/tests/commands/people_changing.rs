//! Types lines that change people into the running game, with what the port has for them: factions, relationships, crimes,
//! owners and quests. Nothing here comes from a plugin of the game.

use f4_core::random::Random;
use f4_formats::plugin::Header;
use f4_forms::{
    FormId, Forms, Link,
    condition::Conditions,
    load_order::{Plugin, Slot},
    message::Message,
};
use f4_gameplay::{
    commands::{
        Running,
        people::{Parts, QuestsNow, Society},
    },
    crime::law::{Consequence, Law},
    quests::{
        Quests, Request, World,
        event::{Event, EventKind, Told},
        world::{Asked, Creation, Search, Status},
    },
};
use f4_script::console::Console;
use f4_world::{Reference, ownership::Who};

use super::{asking::COMMANDS, running::Stage};

/// Somebody of whom there is only one, and one of many. Both are in [`GANG`] with the rank 2.
const ONLY_ONE: u32 = 0x900;
const ONE_OF_MANY: u32 = 0x901;
/// The player's base.
const PLAYERS_BASE: u32 = 0x7;
const CAPS: u32 = 0xf;
const GANG: u32 = 0x910;
const TOWN: u32 = 0x911;
const CELL: u32 = 0x920;
/// A quest with two stages and two objectives, and one that only an event begins.
const QUEST: u32 = 0x930;
const OF_EVENT: u32 = 0x931;
const VARIABLE: u32 = 0x940;
/// A spell, a perk, a class, and a leveled list with nothing in it.
const SPELL: u32 = 0x960;
const PERK: u32 = 0x961;
const CLASS: u32 = 0x962;
const LOOT: u32 = 0x963;
/// A value that nobody may change, and one that can only be a whole number.
const LOCKED: u32 = 0x950;
const CHOICE: u32 = 0x951;

type Field<'a> = (&'a [u8; 4], Vec<u8>);

fn record(tag: &[u8; 4], id: u32, name: &str, fields: &[Field<'_>]) -> Vec<u8> {
    let name: Field<'_> = (b"EDID", [name.as_bytes(), &[0]].concat());
    let all = [name];
    let fields = all.iter().chain(fields).flat_map(|(tag, data)| {
        let size = u16::try_from(data.len()).unwrap();
        [&tag[..], &size.to_le_bytes(), data].concat()
    });
    let fields: Vec<u8> = fields.collect();
    let head = [fields.len() as u32, 0, id, 0, 131].map(u32::to_le_bytes);
    [&tag[..], head.as_flattened(), &fields].concat()
}

fn forms() -> Forms {
    const IS_UNIQUE: u32 = 1 << 5;
    const TRACKS_CRIME: u32 = 1 << 6;
    let number = |number: u32| number.to_le_bytes().to_vec();
    let person = |id, name, flags: u32| {
        // All of them have level 1.
        let stats = [&number(flags)[..], &[0, 0, 1, 0], &[0; 12]].concat();
        record(b"NPC_", id, name, &[(b"ACBS", stats), (b"SNAM", [&number(GANG)[..], &[2, 0, 0, 0]].concat())])
    };
    let stage = |stage: u16| [(b"INDX", [&stage.to_le_bytes()[..], &[0, 0]].concat()), (b"QSDT", vec![0])];
    let objective = |objective: u16| {
        [(b"QOBJ", objective.to_le_bytes().to_vec()), (b"FNAM", number(0)), (b"NNAM", b"Do it\0".to_vec())]
    };
    let quest: Vec<Field<'_>> = [(b"DNAM", vec![0; 12])]
        .into_iter()
        .chain(stage(10))
        .chain(stage(20))
        .chain(objective(5))
        .chain(objective(6))
        .collect();
    let records = [
        record(b"TES4", 0, "", &[]),
        person(PLAYERS_BASE, "Player", IS_UNIQUE),
        person(ONLY_ONE, "OnlyOne", IS_UNIQUE),
        person(ONE_OF_MANY, "OneOfMany", 0),
        record(b"FACT", GANG, "Gang", &[(b"DATA", number(TRACKS_CRIME))]),
        record(b"FACT", TOWN, "Town", &[(b"DATA", number(TRACKS_CRIME))]),
        record(b"CELL", CELL, "Home", &[(b"DATA", vec![1, 0])]),
        record(b"QUST", QUEST, "Errand", &quest),
        record(b"QUST", OF_EVENT, "Surprise", &[(b"DNAM", vec![0; 12]), (b"ENAM", b"CHRR".to_vec())]),
        record(b"MISC", CAPS, "Caps", &[]),
        record(b"GLOB", VARIABLE, "Count", &[(b"FNAM", b"f".to_vec()), (b"FLTV", 2.5_f32.to_le_bytes().to_vec())]),
        record(b"SPEL", SPELL, "Spark", &[]),
        record(b"PERK", PERK, "Luckier", &[(b"DATA", vec![0, 0, 2, 1, 0])]),
        record(b"CLAS", CLASS, "Smith", &[]),
        record(b"LVLI", LOOT, "Loot", &[]),
        record(b"AVIF", LOCKED, "Fixed", &[(b"AVFL", number(1 << 3))]),
        record(b"AVIF", CHOICE, "Choice", &[(b"AVFL", number(1 << 2))]),
    ];
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &records.concat(), None).unwrap();
    forms
}

/// A world for quests with nothing in it.
struct Nothing;

impl World for Nothing {
    fn holds(&self, _: &Conditions, _: &Asked<'_>) -> bool {
        true
    }
    fn days_passed(&self) -> f32 {
        0.0
    }
    fn global(&self, _: FormId) -> f32 {
        2.5
    }
    fn status(&self, _: FormId) -> Option<Status> {
        None
    }
    fn search(&self, _: Search) -> Vec<FormId> {
        Vec::new()
    }
    fn loaded_person(&self, _: FormId) -> Option<FormId> {
        None
    }
    fn unloaded_people(&self) -> Vec<(FormId, FormId)> {
        Vec::new()
    }
    fn special_references(&self, _: FormId, _: FormId) -> Vec<FormId> {
        Vec::new()
    }
    fn links(&self, _: FormId) -> Vec<FormId> {
        Vec::new()
    }
    fn linked_to(&self, _: FormId) -> Vec<FormId> {
        Vec::new()
    }
    fn distance_squared(&self, _: FormId, _: FormId) -> f32 {
        f32::MAX
    }
    fn place_of(&self, _: FormId) -> Option<FormId> {
        None
    }
    fn places(&self) -> Vec<FormId> {
        Vec::new()
    }
    fn has_keyword(&self, _: FormId, _: FormId) -> bool {
        false
    }
    fn place_around(&self, _: FormId) -> Option<FormId> {
        None
    }
    fn is_cleared(&self, _: FormId) -> bool {
        false
    }
    fn marker(&self, _: FormId) -> Option<FormId> {
        None
    }
    fn create(&mut self, _: &Creation) -> Option<FormId> {
        None
    }
    fn discard(&mut self, _: FormId) {}
    fn is_talked_about(&self, _: FormId) -> bool {
        false
    }
    fn named_form(&self, _: FormId) -> Option<FormId> {
        None
    }
    fn text_of(&self, _: FormId, _: &str) -> Option<String> {
        None
    }
    fn name_now(&self, _: FormId) -> Option<String> {
        None
    }
    fn name_from(&self, _: &Message, _: Option<FormId>) -> String {
        String::new()
    }
    fn date(&self, _: &str, _: f32) -> Option<String> {
        None
    }
    fn relationship(&self, _: FormId, _: FormId) -> Option<String> {
        None
    }
}

/// The parts of the game that are not in its state yet.
struct Kept {
    law: Law,
    quests: Quests,
    random: Random,
}

/// The game with two people and a chest.
struct Town {
    stage: Stage,
    kept: Kept,
    console: Console,
}

const ALICE: FormId = FormId(0xff00_0001);
const BOB: FormId = FormId(0xff00_0002);
const CHEST: FormId = FormId(0xff00_0003);

impl Town {
    fn new() -> Self {
        let forms = forms();
        let kept = Kept { law: Law::default(), quests: Quests::new(&forms), random: Random::new(1) };
        let mut stage = Stage::new(forms);
        let references = &mut stage.engine.references;
        let player = references.key(FormId(0x14)).unwrap();
        references.get_mut(player).unwrap().base = FormId(PLAYERS_BASE).link();
        let mut come = Vec::new();
        for (id, base) in [(ALICE, ONLY_ONE), (BOB, ONE_OF_MANY)] {
            let mut person = Reference::actor(id);
            person.base = FormId(base).link();
            come.push(references.add(person).unwrap());
        }
        references.add(Reference::object(CHEST)).unwrap();
        stage.engine.let_come(&come);
        Self { stage, kept, console: Console::new(COMMANDS.clone()) }
    }

    /// What a line prints, without the line itself.
    fn type_line(&mut self, line: &str) -> Vec<String> {
        let Self { stage, kept: Kept { law, quests, random }, console } = self;
        let mut running: Running<'_> = stage.running();
        let mut nothing = Nothing;
        running.people_parts =
            Parts { law: Some(law), quests: Some(QuestsNow { quests, world: &mut nothing, random }) };
        console.enter(line, &mut running);
        running.lines.split_off(1)
    }

    fn type_silent(&mut self, line: &str) {
        let printed = self.type_line(line);
        assert!(printed.is_empty(), "{line}: {printed:?}");
    }

    /// Types a line that may print something, but not that it is not there yet.
    fn type_done(&mut self, line: &str) {
        let printed = self.type_line(line);
        let has_failed =
            printed.iter().any(|line| ["not there yet", "failed", "Error"].iter().any(|word| line.contains(word)));
        assert!(!has_failed, "{line}: {printed:?}");
    }

    /// The rank of somebody in a faction.
    fn rank(&self, who: FormId, faction: u32) -> Option<i8> {
        let engine = &self.stage.engine;
        let references = &engine.references;
        let who = references.actor(references.key(who).unwrap()).unwrap();
        engine.member(who).unwrap().rank(Link::new(FormId(faction)))
    }

    fn owner(&self, what: FormId) -> Option<Who> {
        let references = &self.stage.engine.references;
        references.extra.ownerships.get(references.key(what).unwrap())?.owner.map(|owner| owner.who)
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_change_factions() {
    let mut town = Town::new();
    for who in [ALICE, BOB] {
        let person = who.to_string();
        let person = person.trim_matches(|letter: char| !letter.is_ascii_hexdigit());
        assert_eq!(town.rank(who, GANG), Some(2));
        town.type_silent(&format!("{person}.modfactionrank Gang 3"));
        assert_eq!(town.rank(who, GANG), Some(5));
        town.type_silent(&format!("{person}.addfac Town 1"));
        assert_eq!(town.rank(who, TOWN), Some(1));
        town.type_silent(&format!("{person}.setfactionrank Town 4"));
        assert_eq!(town.rank(who, TOWN), Some(4));
        town.type_silent(&format!("{person}.removefac Gang"));
        assert!(matches!(town.rank(who, GANG), None | Some(-1)), "{:?}", town.rank(who, GANG));
        assert_eq!(town.rank(who, TOWN), Some(4));
        town.type_silent(&format!("{person}.removefromallfactions"));
        assert!(matches!(town.rank(who, TOWN), None | Some(-1)), "{:?}", town.rank(who, TOWN));
    }
    // Whoever hears of crimes against somebody takes them in with the rank 1.
    town.type_silent("ff000002.setcrimefaction Town");
    assert_eq!(town.rank(BOB, TOWN), Some(1));
    assert_eq!(town.type_line("ff000002.setcrimegold 40"), ["Actor Crime Gold for faction Town has been set to 40 "]);
    assert_eq!(
        town.type_line("ff000002.modcrimegold -15 0"),
        ["Actor Crime Gold for faction Town has been modified to 25 "]
    );
    // Nobody hears of crimes against Alice, so there is nobody to owe anything to.
    town.type_silent("ff000001.setcrimegold 40");
    let bounty = |faction| town.kept.law.bounties.bounty(Link::new(FormId(faction))).total();
    assert_eq!([TOWN, GANG].map(bounty), [25, 0]);
    // Scripts and quests hear of both changes.
    let heard = town.kept.law.consequences.iter().filter(|change| matches!(change, Consequence::Bounty(_)));
    assert_eq!(heard.count(), 2);
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_change_relationships_and_owners() {
    let mut town = Town::new();
    town.type_silent("ff000001.setrelationshiprank ff000002 3");
    let people = [ONE_OF_MANY, ONLY_ONE].map(FormId);
    assert_eq!(town.stage.engine.people.relationships.level(people).rank(), 3);
    // Quests hear who it was, and both ranks. They only show in the debug output which events wait.
    let told = vec![Told::Form(Some(ALICE)), Told::Form(Some(BOB)), Told::Number(0), Told::Number(3)];
    let event = Event { kind: EventKind::named(*b"CHRR").unwrap(), told };
    assert!(format!("{:?}", town.kept.quests).contains(&format!("{event:?}")));

    town.type_silent("prid ff000003");
    town.type_silent("setownership Town");
    assert_eq!(town.owner(CHEST), Some(Who::Base(Link::new(FormId(TOWN)))));
    town.type_silent("setownership");
    assert_eq!(town.owner(CHEST), Some(Who::Base(Link::new(FormId(PLAYERS_BASE)))));
    town.type_silent("setactorrefowner ff000002");
    assert_eq!(town.owner(CHEST), Some(Who::Actor(BOB)));
    town.type_silent("clearownership");
    assert_eq!(town.owner(CHEST), None);
    town.type_silent("setcellownership Home Gang");
    let owner = |town: &Town| {
        let states = &town.stage.engine.cells.states;
        states.get(Link::new(FormId(CELL))).and_then(|cell| cell.ownership.owner).map(|owner| owner.who)
    };
    assert_eq!(owner(&town), Some(Who::Base(Link::new(FormId(GANG)))));
    town.type_silent("setcellownership Home");
    assert_eq!(owner(&town), Some(Who::Base(Link::new(FormId(PLAYERS_BASE)))));

    assert_eq!(town.type_line("ff000001.setghost 1"), ["SetGhost >> 1"]);
    let references = &town.stage.engine.references;
    let alice = references.actor(references.key(ALICE).unwrap()).unwrap();
    assert!(references.extra.actors[alice].is_ghost);
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_change_quests() {
    let mut town = Town::new();
    assert_eq!(town.type_line("sqs Errand"), ["Quest: Errand - Stopped", "(not set)\t10", "(not set)\t20"]);
    town.type_silent("startquest Errand");
    assert_eq!(town.kept.quests.requests.pop(), Some(Request::Load(FormId(QUEST))));
    town.type_silent("setstage Errand 10");
    assert_eq!(
        town.type_line("sqs Errand"),
        ["Quest: Errand - Running - Current Stage: 10", "(done)\t10", "(not set)\t20"]
    );
    town.type_silent("setobjectivedisplayed Errand 5 1");
    assert_eq!(town.type_line("sqo Errand"), ["5 Do it DISPLAYED", "6 Do it DORMANT"]);
    town.type_silent("setobjectivecompleted Errand 5 1");
    town.type_silent("setobjectivefailed Errand 6 1");
    // A failed objective counts as if it was still to be done.
    assert_eq!(town.type_line("sqo Errand"), ["5 Do it COMPLETED", "6 Do it DORMANT"]);
    town.type_silent("setobjectivecompleted Errand 5 0");
    town.type_silent("failallobjectives Errand");
    assert_eq!(town.type_line("sqo Errand"), ["5 Do it DISPLAYED", "6 Do it DORMANT"]);
    town.type_silent("completeallobjectives Errand");
    assert_eq!(town.type_line("sqo Errand"), ["5 Do it COMPLETED", "6 Do it COMPLETED"]);
    town.type_silent("completequest Errand");
    assert!(town.kept.quests.requests.contains(&Request::Completed(FormId(QUEST))));
    assert_eq!(town.type_line("updatequestinstanceglobal Errand Count"), ["UpdateQuestInstanceGlobal >> FAILED"]);
    town.type_silent("stopquest Errand");
    assert_eq!(town.type_line("sqs Errand")[0], "Quest: Errand - Stopped");

    // Only what happens can begin this one.
    town.kept.quests.requests.clear();
    town.type_silent("startquest Surprise");
    town.type_silent("setstage Surprise 10");
    assert_eq!(town.kept.quests.requests, []);
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_say_what_cannot_be_done() {
    let mut town = Town::new();
    for (line, expected) in [
        ("ff000001.modav Fixed 5", "Actor Value 'Fixed' cannot be modified in scripts or the console."),
        // Only the game itself knows how many choices a value has, and this one is from a plugin.
        ("ff000001.setav Choice 5", "Choice - attempt made to set illegal value (5.00)."),
        ("ff000001.startcombat player", "StartCombat is not there yet."),
        ("resetquest Errand", "ResetQuest is not there yet."),
        ("player.drop f 1", "Drop is not there yet."),
        ("ff000001.afan x", "Add Face Anim Note no longer supported"),
    ] {
        let printed = town.type_line(line);
        assert!(printed.first().is_some_and(|first| first.contains(expected)), "{line}: {printed:?}");
    }
    let running = town.stage.running();
    assert!(running.rule(Link::new(FormId(CHOICE))).is_ok_and(|rule| rule.choices == Some(0)));
    assert!(running.rule(Link::new(FormId(LOCKED))).is_ok_and(|rule| rule.is_locked));
    // Without the parts that somebody has to lend, their commands are not there either.
    let mut running = town.stage.running();
    town.console.enter("startquest Errand", &mut running);
    assert_eq!(running.lines[1..], ["StartQuest is not there yet."]);
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_change_values_things_and_life() {
    let mut town = Town::new();
    town.type_silent("ff000002.setav Strength 7");
    assert_eq!(town.type_line("ff000002.getav Strength"), ["GetValue >> 7.00"]);
    town.type_silent("ff000002.modav Strength 2");
    town.type_silent("ff000002.damageav Strength 4");
    assert_eq!(town.type_line("ff000002.getav Strength"), ["GetValue >> 5.00"]);
    town.type_silent("ff000002.restoreav Strength 1");
    assert_eq!(town.type_line("ff000002.getav Strength"), ["GetValue >> 6.00"]);

    town.type_silent("player.additem f 10");
    town.type_silent("player.removeitem f 3");
    assert_eq!(town.type_line("player.getitemcount f"), ["GetItemCount >> 7.00"]);

    town.type_silent("player.setlevel 3");
    assert_eq!(town.type_line("player.getlevel"), ["GetLevel >> 3.00"]);

    assert_eq!(town.type_line("ff000002.getdead"), ["GetDead >> 0.00"]);
    town.type_silent("ff000002.kill");
    assert_eq!(town.type_line("ff000002.getdead"), ["GetDead >> 1.00"]);
    town.type_silent("ff000002.resurrect");
    assert_eq!(town.type_line("ff000002.getdead"), ["GetDead >> 0.00"]);
    // The other one cannot die any more.
    town.type_silent("setessential OnlyOne 1");
    town.type_silent("ff000001.kill");
    let engine = &town.stage.engine;
    let alice = engine.references.actor(engine.references.key(ALICE).unwrap()).unwrap();
    assert!(engine.life(alice).is_down());
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_change_records_lists_and_magic() {
    let mut town = Town::new();
    let who = |town: &Town, id| {
        let references = &town.stage.engine.references;
        references.actor(references.key(id).unwrap()).unwrap()
    };
    assert_eq!(town.type_line("ff000002.addspell Spark"), ["Spell 'Spark' added to OneOfMany"]);
    assert!(town.stage.engine.knows_spell(who(&town, BOB), Link::new(FormId(SPELL))));
    town.type_done("ff000002.removespell Spark");
    assert!(!town.stage.engine.knows_spell(who(&town, BOB), Link::new(FormId(SPELL))));
    town.type_done("ff000002.addperk Luckier");
    assert_eq!(town.stage.engine.perk_rank(who(&town, BOB), Link::new(FormId(PERK))), 1);
    town.type_done("ff000002.addperk Luckier");
    assert_eq!(town.stage.engine.perk_rank(who(&town, BOB), Link::new(FormId(PERK))), 2);
    town.type_done("ff000002.removeperk Luckier");
    assert_eq!(town.stage.engine.perk_rank(who(&town, BOB), Link::new(FormId(PERK))), 0);

    town.type_done("ff000002.setclass Smith");
    assert_eq!(town.type_line("ff000002.getisclass Smith"), ["GetIsClass >> 1.00"]);
    assert_eq!(town.type_line("ff000001.getisclass Smith"), ["GetIsClass >> 0.00"]);
    town.type_done("ff000001.duplicatenpcstats ff000002");
    assert_eq!(town.type_line("ff000001.getisclass Smith"), ["GetIsClass >> 1.00"]);

    // What a script puts into a list comes out of it.
    town.type_done("addformtoleveledlist Loot Caps 1 4");
    town.type_silent("ff000002.additem Loot 2");
    assert_eq!(town.type_line("ff000002.getitemcount f"), ["GetItemCount >> 8.00"]);
    town.type_done("revertleveledlist Loot");
    town.type_silent("ff000002.additem Loot 2");
    assert_eq!(town.type_line("ff000002.getitemcount f"), ["GetItemCount >> 8.00"]);
    town.type_silent("ff000002.removeallitems player");
    assert_eq!(town.type_line("ff000002.getitemcount f"), ["GetItemCount >> 0.00"]);
    assert_eq!(town.type_line("player.getitemcount f"), ["GetItemCount >> 8.00"]);

    town.type_done("player.advancepclevel");
    assert_eq!(town.type_line("player.getlevel"), ["GetLevel >> 2.00"]);
    town.type_silent("player.forceav Strength 9");
    assert_eq!(town.type_line("player.getav Strength"), ["GetValue >> 9.00"]);
    town.type_silent("player.setav Experience 100000");
    // Level 37 takes 1000 points for each of 36 levels and 100 more for each one than for the one before, which are
    // 99,000. Level 38 would take 103,600.
    assert_eq!(town.stage.engine.people.player_level(), 37);
}
