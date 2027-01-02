//! Lines about quests print the same as in the game, while the quests go on.

use std::{
    cell::Cell,
    collections::BTreeMap,
    ffi::{CString, c_void},
    sync::{Arc, OnceLock},
};

use f4_core::random::Random;
use f4_forms::{
    FormId, Forms,
    alias::{AliasKind, Fill},
};
use f4_gameplay::{
    Engine,
    commands::{Files, Running, state::LentQuests},
    quests::{
        AliasId, ObjectiveState, Quests, Request, Start, Surroundings,
        event::{Event, EventKind, KINDS, Told},
        world::{PLAYER, Status},
    },
};
use f4_oracle::game::Game;
use f4_script::console::{Answer, Argument, Call, World as _};
use f4_world::Reference;

use super::{
    asking::{Asked, Typed, replace_reader},
    printed::{replace_console, take_lines},
};
use crate::{
    facts::{Facts, Ours, Place, Thing, facts, once_in, pick},
    original::{
        self, ACTORS, FIRST_ACTOR, FIRST_THING, NOTHING_SPECIAL, Object, Originals, THINGS, call, made_up_places,
        object, originals, place, read,
    },
};

struct NoFiles;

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

/// Lets the commands of the game print into a list, and find the texts of entries without the files of plugins.
fn prepare(game: &mut Game) {
    /// The scripts of a quest, which another test compares, and the text of an entry.
    const PRINT_SCRIPTS: usize = 0x1_4054_53a0;
    const GET_LOG_ENTRY: usize = 0x1_405f_93b0;
    replace_reader(game);
    replace_console(game);
    // SAFETY: the stand-ins have the signatures of the originals, or do not look at anything.
    unsafe {
        game.replace(PRINT_SCRIPTS, nothing as *const c_void);
        game.replace(GET_LOG_ENTRY, text_of_entry as *const c_void);
    }
    // What has the machine for scripts, of which the commands only count who has it.
    original::write(KEEPER_OF_SCRIPTS, 0, made_up_machine());
}

/// Where the game has the address of its `GameVM`.
const KEEPER_OF_SCRIPTS: usize = 0x1_458d_3308;

/// A `GameVM` whose machine and all that one gets from it do nothing.
fn made_up_machine() -> Object {
    const MACHINE: usize = 0xb0;
    let functions = Box::leak(Box::new([myself as *const c_void; 0x60]));
    let object = Box::leak(Box::new([0_usize; 0x80]));
    object[0] = functions.as_ptr().expose_provenance();
    // Many have it, so nobody frees it.
    object[1] = 1000;
    let object = object.as_mut_ptr().expose_provenance();
    let keeper = Box::leak(Box::new([0_usize; 0x80])).as_mut_ptr().expose_provenance();
    original::write(keeper, MACHINE, object);
    keeper
}

extern "win64" fn myself(this: Object) -> Object {
    this
}

extern "win64" fn nothing() -> usize {
    0
}

/// What plugins say, for [`text_of_entry`].
static FORMS: OnceLock<&Forms> = OnceLock::new();

/// Stands in for `TESQuestStageItem::GetLogEntry`, which would look for the text in the files of plugins.
extern "win64" fn text_of_entry(entry: Object, quest: Object) -> *const u8 {
    const STAGE: usize = 0x20;
    let (number, place): (u16, u8) = (read(read(entry, STAGE), 0x18), read(entry, 0x15));
    let record = &FORMS.get().unwrap().quests.get(original::id_of(quest)).unwrap().data;
    let stage = record.stages.iter().find(|stage| stage.number == number).unwrap();
    let text = stage.entries[usize::from(place)].text.clone().unwrap_or_default();
    CString::new(text).unwrap().into_raw().cast()
}

/// A world in which whoever looks for something finds it.
fn world(random: &mut Random, forms: &Forms) -> Facts {
    /// Types of forms in the game.
    const REFERENCE: u8 = 0x40;
    const ACTOR: u8 = 0x41;
    const PLACE: u8 = 0x6b;
    let actors: Vec<_> = (0..ACTORS).map(|number| FormId(FIRST_ACTOR + number)).collect();
    let things: Vec<_> = (0..THINGS).map(|number| FormId(FIRST_THING + number)).collect();
    let places: Vec<_> = made_up_places().collect();
    let mut world = Facts { seed: 1, one_fails_of: u32::MAX, ..Facts::default() };
    // All that the quests of the owner name is there too.
    let made: Vec<(FormId, u8)> =
        original::objects().forms.iter().map(|(&id, &form)| (id, read::<u8>(form, 0x1a))).collect();
    let of_kind = |kinds: &[u8]| {
        made.iter().filter(|(id, kind)| kinds.contains(kind) && *id != PLAYER).map(|(id, _)| *id).collect::<Vec<_>>()
    };
    for id in of_kind(&[REFERENCE, ACTOR]) {
        let status = if original::is_actor(id) { Status::ACTOR } else { Status::empty() };
        let thing = Thing { status, base: NOTHING_SPECIAL, place: Some(pick(random, &places)), ..Thing::default() };
        world.references.insert(id, thing);
    }
    for id in of_kind(&[PLACE]) {
        world.places.insert(id, Place { marker: Some(pick(random, &things)), ..Place::default() });
    }
    world.lists.insert("loaded", [&actors[..], &things].concat());
    world.lists.insert("loaded actors", actors.clone());
    world.lists.insert("actors", actors.clone());
    world.lists.insert("persistent", things);
    world.variables = forms.globals.iter().map(|global| (global.id, global.data.value)).collect();
    world
}

/// The quests of the game and ours.
struct Both<'a> {
    originals: &'a Originals,
    engine: Engine,
    ours: Quests,
    world: Ours,
    dice: Random,
    asked: BTreeMap<&'static str, Asked>,
}

macro_rules! with {
    ($both:expr) => {
        Surroundings { forms: $both.originals.forms, world: &mut $both.world, random: &mut $both.dice }
    };
}

impl Both<'_> {
    /// Carries out a command with both, and gives back what both print.
    fn carry_out(&mut self, name: &str, about: Option<FormId>, typed: &[Typed]) -> Vec<String> {
        let asked = &self.asked[name];
        let theirs = asked.carry_out(&self.originals.game, about.map_or(0, object), typed);
        let arguments: Vec<Argument> = typed.iter().map(|typed| typed.ours.clone()).collect();
        let mut files = NoFiles;
        let mut running = Running::new(&mut self.engine, &mut files);
        running.lent.quests =
            Some(LentQuests { quests: &mut self.ours, world: &mut self.world, random: &mut self.dice });
        let ours = running.change_state(&asked.call(about.unwrap_or_default().0, &arguments));
        assert_eq!(ours.is_some(), theirs.is_some(), "{name}");
        let printed = take_lines();
        // Another test compares what is said about scripts.
        running.lines.retain(|line| line != "Scripts are not there yet.");
        let what = format!("{name} {arguments:?} about {about:?}");
        assert_eq!(running.lines.len(), printed.len(), "{what}: {:#?} {printed:#?}", running.lines);
        for (ours, theirs) in running.lines.iter().zip(&printed) {
            assert_eq!(comparable(ours), comparable(theirs), "{what}");
        }
        printed
    }

    /// Lets something happen to a quest in both.
    fn change(&mut self, random: &mut Random, quest: FormId) {
        let game = &self.originals.game;
        let record = &self.originals.forms.quests.get(quest).unwrap().data;
        if once_in(random, 2)
            && let Some(stage) = record.stages.get(random.below(record.stages.len().max(1) as u32) as usize)
        {
            self.ours.set_stage(quest, stage.number, &mut with!(self));
            call!(game, 0x1_405d_71e0, fn(Object, u16) -> bool, object(quest), stage.number);
            return;
        }
        if record.aliases.is_empty() {
            return;
        }
        let place = random.below(record.aliases.len() as u32) as usize;
        let id = AliasId { quest, number: record.aliases[place].number };
        let alias = original::array::<Object>(object(quest), 0x70)[place];
        let reference = FormId(FIRST_THING + random.below(THINGS));
        let places: Vec<_> = made_up_places().collect();
        match record.aliases[place].kind {
            AliasKind::Reference => {
                self.ours.force_reference(id, reference, &mut with!(self));
                call!(game, 0x1_405d_b0b0, fn(Object, u32, Object), object(quest), id.number, object(reference));
            }
            AliasKind::References(_) => {
                self.ours.add_reference(id, reference, &mut with!(self));
                call!(game, 0x1_405d_b3c0, fn(Object, Object, Object), object(quest), alias, object(reference));
            }
            AliasKind::Location => {
                let place = pick(random, &places);
                self.ours.force_place(id, place, &mut with!(self));
                call!(game, 0x1_405d_b890, fn(Object, u32, Object), object(quest), id.number, object(place));
            }
        }
    }

    /// Lets markers lead to all that these quests are about, and lists that. The game also says how one gets there.
    fn show_targets(&mut self, quests: &[FormId]) {
        let mut targets = 0;
        for &quest in quests {
            for objective in &self.originals.forms.quests.get(quest).unwrap().data.objectives {
                self.ours.set_objective(quest, objective.number, ObjectiveState::Displayed, &with!(self));
            }
            self.ours.update_targets(quest, &with!(self));
            targets += self.ours.journal.targets(quest).len();
        }
        let mut files = NoFiles;
        let mut running = Running::new(&mut self.engine, &mut files);
        running.lent.quests =
            Some(LentQuests { quests: &mut self.ours, world: &mut self.world, random: &mut self.dice });
        let command = super::asking::COMMANDS.named("ShowQuestTargets").unwrap();
        running.change_state(&Call { command, about: None, arguments: &[] }).unwrap();
        let count = |line: &String| line.strip_suffix(" current targets")?.parse::<usize>().ok();
        assert_eq!(running.lines.iter().filter_map(count).sum::<usize>(), targets);
        let references = running.lines.iter().filter(|line| line.starts_with("Target ")).count();
        println!("{targets} targets, {references} references");
        assert!(targets > 0 && references >= targets);
    }

    /// A frame for the quests of both.
    fn update(&mut self) {
        self.ours.update(|| true, &mut with!(self));
        self.originals.update();
    }

    /// Lets the quests go on whose references are loaded, and the scripts of all entries end.
    fn answer_requests(&mut self, random: &mut Random) {
        for request in std::mem::take(&mut self.ours.requests) {
            match request {
                // Some are still being loaded.
                Request::Load(quest) if !once_in(random, 5) => {
                    self.ours.loaded(quest, &mut with!(self));
                    call!(self.originals.game, 0x1_405d_e950, fn(Object), object(quest));
                }
                Request::Entry { quest, stage, entry } if !once_in(random, 5) => {
                    self.ours.entry_done(quest, stage, entry);
                    call!(
                        self.originals.game,
                        0x1_407f_afd0,
                        fn(Object, u32, u32, u32),
                        read(place::TELLER, 0),
                        quest.0,
                        stage.into(),
                        entry.into()
                    );
                }
                _ => {}
            }
        }
    }
}

/// A line in small letters and without the names of things. The game keeps names in the case in which it has seen them
/// first. The port gives those of the editor, which the released game does not know.
fn comparable(line: &str) -> String {
    if line.starts_with(|letter: char| letter.is_control()) {
        // The number of a text in the files of texts, which neither has here.
        return String::new();
    }
    let Some((start, rest)) = line.split_once("-> '") else { return line.to_lowercase() };
    let number = rest.rsplit_once("' ").unwrap().1;
    format!("{start}-> {number}").to_lowercase()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn lines_show_the_same_quests() {
    const STEPS: usize = 3000;
    let mut originals = originals();
    prepare(&mut originals.game);
    let forms = FORMS.get_or_init(|| originals.forms);
    let random = &mut Random::new(48);
    let world = world(random, forms);
    original::enter(&world);
    *facts() = world;

    let names =
        ["ShowQuests", "ShowQuestVars", "ShowQuestAliases", "ClearQuestAliases", "ShowQuestLog", "ShowFullQuestLog"];
    let asked = names.map(|name| (name, Asked::named(&originals.game, name))).into_iter().collect();
    // The engine wants the forms for itself, and the other ones stay as they are for all tests.
    let mut shown = Forms::default();
    shown.quests = forms.quests.clone();
    let mut engine = Engine { forms: Arc::new(shown), ..Engine::default() };
    engine.references.add(Reference::actor(PLAYER)).unwrap();
    let mut both = Both {
        engine,
        ours: Quests::new(forms),
        world: Ours::default(),
        dice: originals.game.random(1),
        asked,
        originals: &originals,
    };
    both.carry_out("ShowQuests", None, &[]);
    both.ours.start_all(&mut with!(both));
    call!(originals.game, 0x1_407f_a780, fn(Object), read(place::TELLER, 0));

    // Only those that need nothing but what is in this world, and for which nothing would have to be made.
    let is_simple = |quest: &&f4_forms::Form<f4_forms::quest::Quest>| {
        let is_known = |fill: &Fill| matches!(fill, Fill::Conditions { .. } | Fill::Forced(None));
        quest.data.aliases.iter().all(|alias| is_known(&alias.fill))
    };
    let all: Vec<_> = forms.quests.iter().filter(is_simple).map(|quest| quest.id).collect();
    let going: Vec<_> = all.iter().copied().filter(|&quest| both.ours.get(quest).unwrap().is_enabled()).collect();
    let has_entries = |quest: &FormId| {
        let stages = &forms.quests.get(*quest).unwrap().data.stages;
        stages.iter().flat_map(|stage| &stage.entries).any(|entry| entry.text.is_some())
    };
    let told: Vec<_> = all.iter().copied().filter(has_entries).collect();
    both.ours.requests.retain(|request| !matches!(request, Request::Load(quest) if !all.contains(quest)));
    println!("{} quests, of which {} begin with the game and {} have entries", all.len(), going.len(), told.len());
    let mut printed = BTreeMap::<String, usize>::new();
    for _ in 0..STEPS {
        let among = pick(random, &[&all, &going, &told, &told]);
        let quest = pick(random, among);
        match random.below(8) {
            0 => both.update(),
            6 | 7 if !both.ours.get(quest).unwrap().is_enabled() => {
                both.ours.start(quest);
                let mut is_delayed = false;
                call!(
                    originals.game,
                    0x1_405d_70c0,
                    fn(Object, &mut bool, bool) -> bool,
                    object(quest),
                    &mut is_delayed,
                    false
                );
            }
            1 => both.answer_requests(random),
            // A quest that ends while it is still loaded says so here, and in the game that it is loaded.
            2 if both.ours.get(quest).unwrap().is_enabled() && both.ours.start(quest) == Start::GoesOn => {
                both.ours.stop(quest);
                original::write(object(quest), 0xf4, originals.flags(object(quest)) & !1);
            }
            _ => both.change(random, quest),
        }
        let typed = Typed::form(object(quest), quest.0);
        // There are many quests, so they are not all listed each time.
        let among = if once_in(random, 50) { &names[..] } else { &names[1..] };
        let name = pick(random, among);
        let typed = match name {
            "ShowQuests" => vec![],
            "ShowQuestLog" => vec![Typed::whole(random.below(2) as i32)],
            _ if once_in(random, 30) => vec![Typed::NOTHING],
            _ => vec![typed],
        };
        for line in both.carry_out(name, None, &typed) {
            let start = if line.starts_with(['R', 'L']) && line.contains('\'') {
                format!("{} {}", &line[..4], line.ends_with("NONE"))
            } else if line.contains("State:") || line.contains("Enabled?") {
                line
            } else {
                name.to_owned()
            };
            *printed.entry(start).or_default() += 1;
        }
    }

    both.show_targets(&all);
    println!("{printed:#?}");
    for needed in [
        "State:\t\t\tRunning",
        "State:\t\t\tStopped",
        "State:\t\t\tWaiting For Stage",
        "State:\t\t\tWaiting For Promotion",
        "ShowQuestLog",
        "ShowFullQuestLog",
    ] {
        assert!(printed.contains_key(needed), "{needed}");
    }
}

thread_local! {
    /// The last event: its kind, the place, and the handles of who speaks and who listens.
    static TOLD: Cell<Option<(u32, FormId, [u32; 2])>> = const { Cell::new(None) };
}

/// Stands in for `BGSStoryEventManager::AddEvent`, for somebody who talks.
extern "win64" fn add_event(_: Object, kind: u32, data: Object) -> u32 {
    let place: Object = read(data, 0);
    let place = if place == 0 { FormId(0) } else { original::id_of(place) };
    TOLD.set(Some((kind, place, read(data, 8))));
    1
}

#[test]
#[ignore = "needs the game's executable and files"]
fn lines_tell_the_same_about_talk() {
    /// `BGSStoryEventManager::AddEvent`, and where the game has the number of this kind of event.
    const ADD_EVENT: usize = 0x1_407e_d840;
    const KIND: usize = 0x1_4374_ab74;
    let mut originals = originals();
    prepare(&mut originals.game);
    let forms = originals.forms;
    let random = &mut Random::new(49);
    let world = world(random, forms);
    original::enter(&world);
    *facts() = world;
    let kind = KINDS.iter().position(|kind| kind.letters == *b"ADIA").unwrap() as u32;
    original::write(KIND, 0, kind);

    let asked = Asked::named(&originals.game, "SendDialogueEvent");
    let mut engine = Engine::default();
    for number in 0..ACTORS {
        engine.references.add(Reference::actor(FormId(FIRST_ACTOR + number))).unwrap();
    }
    for number in 0..THINGS {
        engine.references.add(Reference::object(FormId(FIRST_THING + number))).unwrap();
    }
    for _ in 0..100 {
        let [actor, other] = [0; 2].map(|_| FormId(FIRST_ACTOR + random.below(ACTORS)));
        let about = pick(random, &[actor, actor, FormId(FIRST_THING)]);
        let typed = [Typed::form(object(other), other.0)];
        // SAFETY: the stand-in has the signature of the original.
        let worked = unsafe {
            originals.game.with_replaced(ADD_EVENT, add_event as *const c_void, |game| {
                asked.carry_out(game, object(about), &typed)
            })
        };
        let theirs = TOLD.take();

        let (mut quests, mut asking, mut dice) = (Quests::default(), Ours::default(), Random::new(1));
        let mut files = NoFiles;
        let mut running = Running::new(&mut engine, &mut files);
        running.lent.quests = Some(LentQuests { quests: &mut quests, world: &mut asking, random: &mut dice });
        let ours = running.change_state(&asked.call(about.0, &[typed[0].ours.clone()]));
        assert_eq!(ours.is_some(), worked.is_some());
        assert_eq!(running.lines.len(), take_lines().len());

        let place = facts().references[&about].place;
        let is_told = about != FormId(FIRST_THING);
        let handles = [about, other].map(|who| original::handle_of(object(who)));
        assert_eq!(theirs, is_told.then_some((kind, place.unwrap_or_default(), handles)));
        let mut expected = Quests::default();
        if is_told {
            let told = [place, Some(about), Some(other)].map(Told::Form).to_vec();
            expected.tell(Event { kind: EventKind::named(*b"ADIA").unwrap(), told });
        }
        assert_eq!(format!("{quests:?}"), format!("{expected:?}"));
    }
}
