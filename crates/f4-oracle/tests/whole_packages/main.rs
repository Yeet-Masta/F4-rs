//! Whole packages of the game, from their first step to their last, against the game's.
//!
//! The game loads the packages of the owner, and somebody does them with its own steps and procedures, in a made-up
//! world. We do the same. Both have to do the same things in the same order, and remember the same.

mod answers;
mod events;
mod forms;
mod memory;
mod ours;
mod scene;
mod theirs;
mod ways;

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs,
    rc::Rc,
    sync::{MutexGuard, Once},
};

use f4_ai::packages::{
    inputs::Inputs,
    rules::flags::Manner,
    tree::{
        Outcome, Performer, Turn,
        behavior::{Person, Request},
        go_on,
        walk::order::OnWay,
        whole::{Doer, Duty, Settings, State},
    },
};
use f4_core::random::Random;
use f4_formats::plugin::{self, Field, Fields, GroupKind, Item, Items, Record, Tag};
use f4_forms::{
    Form, FormType,
    condition::Conditions,
    load_order::{Plugin, Slot},
    package::{Package, Procedure, ProcedureName, Step, StepKind},
    record::Origin,
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};

use self::{
    events::Event,
    memory::{get, put, room},
    ours::Us,
    scene::{ME, Scene, key},
    ways::Ways,
};

const PACKAGE: Tag = Package::TAG;
/// How long a frame takes, in seconds.
const SECONDS: f32 = 0.1;

thread_local! {
    /// What the test is at, for messages.
    static CONTEXT: RefCell<String> = const { RefCell::new(String::new()) };
    /// The numbers of steps, by the addresses of their conditions and procedures in the game.
    static THEIR_STEPS: RefCell<HashMap<usize, u32>> = RefCell::default();
}

/// What the test is at.
fn context() -> String {
    CONTEXT.with_borrow(Clone::clone)
}

/// The number of a step of the game, by the address of its conditions or its procedure.
fn their_step(address: usize) -> u32 {
    THEIR_STEPS.with_borrow(|steps| steps.get(&address).copied()).unwrap_or(u32::MAX)
}

/// Whether the conditions of a step are true now.
fn holds(step: u32) -> bool {
    scene::scene().ask_slowly("holds", &[step]).below(5) != 0
}

/// The game in the made-up world. Other functions stand there for the rest of the process.
fn made_up_world() -> MutexGuard<'static, Game> {
    static ONCE: Once = Once::new();
    let mut game = game();
    ONCE.call_once(|| theirs::prepare(&mut game));
    game
}

/// Our person, who notes when procedures begin and end.
struct Noted<'a, 'b> {
    doer: Doer<'a, Scene, Us>,
    steps: &'b HashMap<usize, u32>,
}

impl Person for Noted<'_, '_> {
    fn manner(&mut self) -> &mut Manner {
        self.doer.manner()
    }
    fn reconsider_combat(&mut self) {
        self.doer.reconsider_combat();
    }
    fn is_fighting(&mut self) -> bool {
        self.doer.is_fighting()
    }
    fn has_weapon_drawn(&self) -> bool {
        self.doer.has_weapon_drawn()
    }
    fn follows_player(&mut self) -> bool {
        self.doer.follows_player()
    }
    fn request(&mut self, request: Request) {
        self.doer.request(request);
    }
}

impl Performer for Noted<'_, '_> {
    /// Also the number of the step.
    type State = (u32, State);

    fn hold(&mut self, conditions: &Conditions) -> bool {
        self.doer.hold(conditions)
    }
    fn has_input(&mut self, input: u8) -> bool {
        self.doer.has_input(input)
    }
    fn begin(&mut self, procedure: &Procedure) -> Self::State {
        let step = self.steps[&address_of(procedure)];
        self.doer.person.events.push(Event::Begins(step));
        (step, self.doer.begin(procedure))
    }
    fn go_on(&mut self, procedure: &Procedure, (_, state): &mut Self::State, turn: &mut Turn) -> Outcome {
        self.doer.go_on(procedure, state, turn)
    }
    fn stop(&mut self, (step, state): Self::State) {
        self.doer.person.events.push(Event::Ends(step));
        self.doer.stop(state);
    }
    fn forget_sandbox_place(&mut self) {
        self.doer.forget_sandbox_place();
    }
    fn random(&mut self) -> &mut Random {
        self.doer.random()
    }
}

fn address_of<T>(value: &T) -> usize {
    std::ptr::from_ref(value).addr()
}

/// The functions of a procedure and of what is remembered of it that tell when it begins and ends.
mod noting {
    use std::cell::Cell;

    use super::{Event, THEIR_STEPS, events::note, get, put, room, their_step};

    const BEGIN: usize = 8 * 8;
    const PROCESS: usize = 12 * 8;
    const STOP: usize = 8;
    const CLASS_SIZE: usize = 40;
    /// Where the copies of classes have the class that they are from, and the number of the step.
    const ORIGINAL: usize = CLASS_SIZE * 8;
    const STEP: usize = ORIGINAL + 8;

    /// Gives an object a class of its own, in which one function is another.
    fn change_class(object: usize, slot: usize, function: usize) -> usize {
        let (original, class): (usize, _) = (get(object, 0), room(STEP + 8));
        put(class, 0, get::<[usize; CLASS_SIZE]>(original, 0));
        put(class, slot, function);
        put(class, ORIGINAL, original);
        put(object, 0, class);
        class
    }

    thread_local! {
        /// Whether a procedure is done now.
        static IS_RUNNING: Cell<bool> = const { Cell::new(false) };
    }

    /// Lets a procedure say when it begins.
    pub fn listen(procedure: usize, step: u32) {
        let class = change_class(procedure, BEGIN, (begin as *const ()).expose_provenance());
        put(class, PROCESS, (process as *const ()).expose_provenance());
        THEIR_STEPS.with_borrow_mut(|steps| steps.insert(procedure, step));
    }

    unsafe extern "win64" fn process(procedure: usize, context: usize) {
        IS_RUNNING.set(true);
        // SAFETY: this is the function that stood there before.
        unsafe {
            let process: usize = get(get(get(procedure, 0), ORIGINAL), PROCESS);
            std::mem::transmute::<usize, unsafe extern "win64" fn(usize, usize)>(process)(procedure, context);
        }
        IS_RUNNING.set(false);
    }

    unsafe extern "win64" fn begin(procedure: usize) -> usize {
        let step = their_step(procedure);
        note(Event::Begins(step));
        // SAFETY: this is the function that stood there before.
        let state = unsafe {
            let begin: usize = get(get(get(procedure, 0), ORIGINAL), BEGIN);
            std::mem::transmute::<usize, unsafe extern "win64" fn(usize) -> usize>(begin)(procedure)
        };
        let class = change_class(state, STOP, (stop as *const ()).expose_provenance());
        put(class, STEP, step);
        state
    }

    unsafe extern "win64" fn stop(state: usize, context: usize) {
        let class: usize = get(state, 0);
        // Some clean up by themselves before they end.
        if !IS_RUNNING.get() {
            note(Event::Ends(get(class, STEP)));
        }
        // SAFETY: as above.
        unsafe {
            let stop: usize = get(get(class, ORIGINAL), STOP);
            std::mem::transmute::<usize, unsafe extern "win64" fn(usize, usize)>(stop)(state, context);
        }
    }
}

/// Gives the steps on both sides the same numbers.
fn number_steps(ours: &Step, theirs: usize, our_steps: &mut HashMap<usize, u32>) {
    let number = our_steps.len() as u32;
    our_steps.insert(address_of(&ours.conditions.list), number);
    THEIR_STEPS.with_borrow_mut(|steps| steps.insert(theirs + 8, number));
    match &ours.what {
        StepKind::Procedure(procedure) => {
            our_steps.insert(address_of(procedure), number);
            noting::listen(get(theirs, 0x10), number);
        }
        StepKind::Steps(steps) => {
            // SAFETY: the game has the list of steps there.
            let children = unsafe { GameForm { address: theirs }.array::<usize>(0x10) };
            assert_eq!(steps.steps.len(), children.len());
            for (ours, theirs) in steps.steps.iter().zip(children) {
                number_steps(ours, theirs, our_steps);
            }
        }
    }
}

/// Gives the packages in the owner's plugins to `use_record`.
fn each_package(mut use_record: impl FnMut(&Record<'_>)) {
    fn visit(items: Items<'_>, use_record: &mut impl FnMut(&Record<'_>)) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) if record.tag == PACKAGE => use_record(&record),
                Item::Record(_) => {}
                Item::Group(group) if matches!(group.kind, GroupKind::Type(tag) if tag != PACKAGE) => {}
                Item::Group(group) => visit(group.items, use_record),
            }
        }
    }
    for path in data::files("esm") {
        visit(plugin::read(&fs::read(path).unwrap()).unwrap().1, &mut use_record);
    }
}

/// Reads a package and leaves links as they are in it, as the game does at first.
fn read(version: u16, data: &[u8]) -> Package {
    let plugin = Plugin {
        name: String::new(),
        header: plugin::Header::default(),
        slot: Slot::Normal(0xff),
        masters: (0..=0xff).map(Slot::Normal).collect(),
    };
    let record = Record::new(PACKAGE, 0x800, version, data);
    Form::<Package>::read(&record, Origin { plugin: &plugin, texts: None }, None).unwrap().0.data
}

/// The fields of a package that are about its flags, inputs and steps. Others would be looked up.
fn steps_only(data: &[u8]) -> Vec<u8> {
    let mut is_about_steps = false;
    let mut kept = Vec::new();
    for read in Fields::new(data) {
        let Field { tag, data: value } = read.unwrap();
        match &tag.0 {
            b"PKCU" => is_about_steps = true,
            b"POBA" | b"POEA" | b"POCA" => is_about_steps = false,
            _ => {}
        }
        if is_about_steps || &tag.0 == b"PKDT" {
            kept.extend_from_slice(&tag.0);
            kept.extend((value.len() as u16).to_le_bytes());
            kept.extend(value);
        }
    }
    kept
}

/// The procedures in a step and all below it.
fn procedures(step: &Step, found: &mut BTreeSet<String>) {
    match &step.what {
        StepKind::Procedure(procedure) => {
            found.insert(format!("{:?}", procedure.name.unwrap()));
        }
        StepKind::Steps(group) => group.steps.iter().for_each(|step| procedures(step, found)),
    }
}

/// Lets somebody do a package on both sides for so many frames.
fn compare(
    game: &Game,
    id: u32,
    (ours, theirs): (&Package, &GameForm),
    seed: u32,
    frames: u32,
    seen: &mut BTreeMap<String, u32>,
) {
    memory::forget();
    theirs::areas::forget();
    theirs::requests::forget();
    THEIR_STEPS.take();
    let step = ours.procedures.as_ref().unwrap();
    let (mut our_steps, mut names) = (HashMap::new(), BTreeSet::new());
    procedures(step, &mut names);
    let mut scene = Rc::new(Scene::new(seed));
    scene::enter(&scene);
    theirs::build(&scene);
    theirs::inputs::set(Inputs::from(ours), ours.quest);
    // SAFETY: the package has data, and that the steps.
    let their_first = unsafe { GameForm { address: theirs.get(0x30) }.get(0x20) };
    number_steps(step, their_first, &mut our_steps);

    let their_package = theirs::Package::new(game, theirs.address);
    theirs::RANDOM.set(Random::new(seed));
    let mut us = Us {
        scene: Rc::clone(&scene),
        manner: Manner::from(ours),
        random: Random::new(seed),
        events: Vec::new(),
        ways: Ways::default(),
        turns_to_look: scene.facts.turns_to_look,
        flight: None,
        door_timer: 0.0,
        counts_as_escort: false,
        is_complete: false,
        searches: Vec::new(),
        measures: [0; 2],
    };
    let (mut inputs, settings) = (Inputs::from(ours), Settings::default());
    let mut progress = None;
    their_package.set_manner(&us.manner);
    let mut keeps_speed = false;
    for frame in 0..frames {
        if frame > 0 {
            let goal = us.ways.journeys.last().cloned().flatten().map(|journey| journey.order.goal.position);
            scene = Rc::new(scene.next(goal));
            scene::enter(&scene);
        }
        theirs::ways(Ways::begin_frame);
        theirs::update(game, &scene);
        us.scene = Rc::clone(&scene);
        us.ways.begin_frame();
        us.flight = None;
        let rechecks = frame == 0 || scene.is("rechecks", &[], 4);
        CONTEXT.set(format!("package {id:08x}, seed {seed}, frame {frame}, with {names:?}"));

        events::take();
        let [their_end, their_speed] = their_package.go_on(game, SECONDS, rechecks, keeps_speed);
        let mut their_events = events::take();
        theirs::requests::finish(&mut their_events);

        let mut conditions = |conditions: &Conditions| holds(our_steps[&address_of(conditions)]);
        let doer = Doer {
            me: key(ME),
            world: &*scene,
            person: &mut us,
            duty: Duty::from(ours),
            inputs: &mut inputs,
            seconds: SECONDS,
            settings: &settings,
            conditions: &mut conditions,
        };
        let turn = Turn { rechecks, keeps_speed_at_goal: keeps_speed, ..Turn::default() };
        let mut noted = Noted { doer, steps: &our_steps };
        let turn = go_on(ours, step, &mut progress, &mut noted, turn);
        us.finish();
        let our_events = std::mem::take(&mut us.events);

        if let Ok(one) = std::env::var("F4_TRACE")
            && context().contains(&one)
        {
            eprintln!("TRACE {} ours {our_events:?} theirs {their_events:?} {progress:?}", context());
        }
        let what = || {
            let facts = format!("{:?}", scene.facts);
            let is_known = |fact: &&str| !fact.ends_with("false") && !fact.ends_with("0]") && !fact.ends_with("0.0");
            let facts: Vec<_> = facts.split(", ").filter(is_known).collect();
            format!("{}, {step:?},\n {},\n {progress:?}", context(), facts.join(", "))
        };
        events::compare(&our_events, &their_events, &what);
        assert_eq!(turn.is_done, their_end, "{}", what());
        assert_eq!(turn.keeps_speed_at_goal, their_speed, "{}", what());
        assert_eq!(us.manner, their_package.manner(), "{}", what());
        assert_eq!(us.ways.current, theirs::ways(|ways| ways.current), "{}", what());
        assert_eq!(us.turns_to_look, theirs::turns_to_look(), "{}", what());
        let notes = [us.counts_as_escort, std::mem::take(&mut us.is_complete)];
        assert_eq!(notes, theirs::take_notes(), "{}", what());
        assert_eq!(us.door_timer, theirs::watching::seconds_until_door(), "{}", what());
        let request = theirs::requests::request(us.ways.current);
        if let Some(Some(journey)) = us.ways.journeys.get((us.ways.current as usize).wrapping_sub(1)) {
            let theirs = theirs::requests::read(request);
            assert_eq!(journey.order.goes_on, theirs.order.goes_on, "{}", what());
            assert!((journey.order.end_pace - theirs.order.end_pace).abs() < 1e-3, "{}", what());
            let paces = [us.ways.paces.get(&us.ways.current).copied(), theirs::requests::pace(request)];
            assert!(events::is_close(paces[0].unwrap_or(-1.0), paces[1].unwrap_or(-1.0)), "{paces:?}, {}", what());
        }
        keeps_speed = turn.keeps_speed_at_goal;
        for event in our_events {
            let text = format!("{event:?}");
            let name = text.split_inclusive(['(', ' ', '{', ')']).take(2).collect::<String>();
            *seen.entry(name).or_default() += 1;
        }
    }
}

/// The procedures that the made-up world knows enough for.
const KNOWN: &[ProcedureName] = &[
    ProcedureName::Travel,
    ProcedureName::Wait,
    ProcedureName::Hover,
    ProcedureName::Orbit,
    ProcedureName::Guard,
    ProcedureName::GuardArea,
    ProcedureName::Headtrack,
    ProcedureName::HoldPosition,
    ProcedureName::Flee,
    ProcedureName::KeepAnEyeOn,
    ProcedureName::Follow,
    ProcedureName::FollowTo,
    ProcedureName::Escort,
    ProcedureName::Wander,
];

#[test]
#[ignore = "needs private/kit, private/pdb and the game's plugins"]
fn people_do_the_same_packages() {
    let game = made_up_world();
    let (mut packages, mut seen, mut count) = (HashSet::new(), BTreeMap::new(), 0);
    let known: BTreeSet<String> = KNOWN.iter().map(|name| format!("{name:?}")).collect();
    each_package(|record| {
        let data = record.data().unwrap();
        let package = read(record.version, &data);
        let Some(step) = &package.procedures else { return };
        if !packages.insert(format!("{step:?}")) {
            return;
        }
        let mut all = BTreeSet::new();
        procedures(step, &mut all);
        if !all.is_subset(&known) {
            return;
        }
        count += 1;
        for seed in 0..4 {
            let steps = steps_only(&data);
            let theirs = game.load_form(PACKAGE, record.version, &steps);
            // SAFETY: the quest is there, which would be looked up.
            unsafe { *std::ptr::with_exposed_provenance_mut::<usize>(theirs.address + 0x70) = 0 };
            compare(&game, record.id, (&package, &theirs), record.id ^ seed << 24, 120, &mut seen);
        }
    });
    println!("{count} of {} different packages, and people {seen:?}", packages.len());
    assert!(count > 20);
}

/// How far somebody is with a way, by the number that the game has for it.
#[test]
#[ignore = "needs private/kit"]
fn ways_have_these_stages() {
    const IS_VALID: usize = 0x1_40da_f7a0;
    const QUESTIONS: [usize; 4] = [0x1_40da_f7e0, 0x1_40da_f800, 0x1_40da_f7c0, 0x1_40da_f860];
    let game = made_up_world();
    let scene = Rc::new(Scene::new(1));
    scene::enter(&scene);
    theirs::build(&scene);
    theirs::update(&game, &scene);
    for (number, stage) in scene::STAGES.into_iter().enumerate() {
        theirs::requests::set_stage(number as u32, room(0x200));
        let OnWay { waits, walks, is_done, has_failed } = stage;
        // SAFETY: the signature is that of the originals.
        let theirs = QUESTIONS.map(|question| unsafe {
            game.function::<unsafe extern "win64" fn(usize) -> bool>(question)(theirs::thing(ME))
        });
        assert_eq!([waits, walks, is_done, has_failed], theirs, "{number}");
        // SAFETY: as above.
        let is_valid = unsafe { game.function::<unsafe extern "win64" fn(usize) -> bool>(IS_VALID)(theirs::thing(ME)) };
        assert_eq!(is_valid, stage.is_found(), "{number}");
    }
}
