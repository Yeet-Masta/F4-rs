//! People in a sandbox, and ways that are smooth enough to walk into furniture.

use std::{
    collections::BTreeMap,
    ffi::c_void,
    sync::{LazyLock, MutexGuard},
};

use f4_ai::packages::{
    inputs::{Inputs, Value},
    places::{Area, Around, Fixed, Nearness},
    range::Moment,
    rules::flags::Behavior,
    tree::{
        Outcome,
        live::{
            Animation, Deed, FoundPath, Habits, Target,
            idle_marker::AtMarker,
            meal::{Food, Meal},
            rest::Rest,
            sandbox::{
                Allowed, Chance as Pick, Doing, Options, PASTIMES, Preferences, Sandbox, Stage, WaysIn,
                appointment::Appointments, is_smooth, lets_chat,
            },
        },
    },
};
use f4_core::formulas::activities::Routine;
use f4_forms::{
    Any, FormId, Forms, Link,
    package::{PackageTarget, Procedure, TargetChoice},
};
use f4_oracle::game::Game;
use f4_world::{
    ReferenceKey,
    furniture::{Entry, Steps},
};
use glam::Vec3;

use super::{
    original::{self, Object, by_handle, get, put, room, usage},
    saving, tries,
    world::{Chance, Event, OTHER, World},
};

pub type OurSandbox = Sandbox<u32, Option<u32>, ()>;

/// The places of the fields of `BGSProcedureSandboxExecState`.
mod field {
    pub const STAGE: usize = 0x08;
    pub const CHANCES: usize = 0x10;
    pub const FURNITURE: usize = 0x28;
    pub const AREA: usize = 0x40;
    pub const USABLE: usize = 0x48;
    pub const PATH: usize = 0x50;
    pub const ANSWERS: usize = 0x58;
    pub const SEARCHES: usize = 0x60;
    pub const ALLOWED: usize = 0x64;
    pub const PASTIME: usize = 0x68;
    pub const DOING: usize = 0x70;
    pub const DURATION: usize = 0x98;
    pub const SINCE: usize = 0x9c;
    pub const NEXT_AREA_AT: usize = 0xa0;
    pub const LOOK_AT: usize = 0xa4;
    pub const ARRIVES_AT: usize = 0xa8;
    pub const LEVELS: usize = 0xb0;
    pub const OBJECT: usize = 0xb8;
    pub const PLACE: usize = 0xbc;
    pub const PREVIOUS: usize = 0xc0;
    pub const APPOINTMENT: usize = 0xc4;
    pub const ENERGY: usize = 0xd0;
    pub const ROUTINE: usize = 0xd8;
    pub const WEIGHTS: usize = 0xdc;
    pub const HAS_BEGUN: usize = 0xe3;
}

/// The form of a keyword, and a list with it and the first two things.
const LABEL: u32 = 0x13794;

thread_local! {
    pub static AREA: std::cell::RefCell<Option<Area>> = const { std::cell::RefCell::new(None) };
}

/// Stands for `BGSProcedureBase::AllocateLocation`.
extern "win64" fn find_area(_: Object, _: Object, place: u32, out: &mut Object) -> Object {
    assert_eq!(place, 0);
    *out = AREA.take().map_or(0, original::area_object);
    0
}

pub fn prepared() -> MutexGuard<'static, Game> {
    let mut game = original::made_up_world();
    // SAFETY: both have the same signature.
    unsafe { game.replace(0x1_406c_0780, find_area as *const c_void) };
    saving::prepare(&mut game);
    game
}

pub fn habits(game: &Game) -> Habits {
    Habits {
        arrival: game.settings(0),
        nearness: game.settings::<Nearness>(0),
        sandbox: game.settings::<Preferences>(0),
        routine: game.settings(0),
        pastimes: game.settings(0),
    }
}

/// What a context says at the end of a procedure.
pub fn outcome(context: Object) -> Outcome {
    match get::<[bool; 2]>(context, 0x10) {
        [false, _] => Outcome::Continues,
        [true, true] => Outcome::Succeeded,
        [true, false] => Outcome::Failed,
    }
}

/// A procedure with so many inputs, a place for what is remembered, and what the game passes around.
pub struct Frame {
    pub procedure: Object,
    pub inputs: Object,
    pub context: Object,
    pub package: Object,
    /// What the game passes around for all steps.
    pub shared: Object,
}

impl Frame {
    pub fn new(state: Object, begin: Object) -> Self {
        let (procedure, inputs, context) = (room(0x40), room(0x100), room(0x20));
        let (shared, package) = (room(0x40), room(0x40));
        let table = room(0x80);
        put(table, 0x48, begin);
        put(procedure, 0, table);
        put(procedure, 8, inputs);
        // The inputs are there and not their numbers.
        put(procedure, 0x20, true);
        put(shared, 0, original::thing(0));
        put(shared, 0x18, package);
        put(context, 0, [shared, state]);
        Self { procedure, inputs, context, package, shared }
    }

    pub fn go_on(&self, game: &Game, address: Object) -> Outcome {
        original::update();
        self.go_on_as_is(game, address)
    }

    /// The same without telling the game what has changed.
    pub fn go_on_as_is(&self, game: &Game, address: Object) -> Outcome {
        put(self.context, 0x10, [false, false, false]);
        // SAFETY: all `Process` have this signature.
        unsafe { game.function::<unsafe extern "win64" fn(Object, Object)>(address)(self.procedure, self.context) };
        outcome(self.context)
    }
}

/// The inputs of a package, on both sides.
pub struct Given {
    inputs: Inputs,
    procedure: Procedure,
}

impl Given {
    /// Changes one input in 20, or all of them at first.
    fn change(&mut self, chance: &mut Chance, all: bool, theirs: &Frame, world: &World) {
        for place in 1..16_u8 {
            if !all && !chance.one_in(150) {
                continue;
            }
            let is_missing = chance.one_in(6);
            let input = room(0x20);
            let value = match place {
                8 | 10 | 14 | 15 => {
                    let number = match place {
                        8 => chance.between(0.0, 100.0),
                        10 => chance.between(0.0, 500.0),
                        _ => chance.between(-400.0, 400.0),
                    };
                    put(input, 0x10, number);
                    Value::Float(number)
                }
                13 => {
                    let (target, object) = usable(chance, world);
                    put(input, 0x10, object);
                    Value::Target(target)
                }
                _ => {
                    let is_on = match place {
                        11 | 12 | 3 => chance.one_in(4),
                        _ => !chance.one_in(4),
                    };
                    put(input, 8, if is_on { 2_u8 } else { 0 });
                    Value::Bool(is_on)
                }
            };
            // Most packages let people use anything.
            let is_missing = is_missing || place == 13 && !chance.one_in(5);
            put(theirs.inputs, usize::from(place) * 8, if is_missing { 0 } else { input });
            self.procedure.inputs[usize::from(place)] = (!is_missing).then_some(place);
            self.inputs.set(place, value);
        }
    }

    pub fn options(&self) -> Options {
        Options::new(&self.procedure, &self.inputs, original::ENERGY, &Preferences::default())
    }
}

/// A target that says what people can use.
fn usable(chance: &mut Chance, world: &World) -> (PackageTarget, Object) {
    let object = room(0x18);
    let number = chance.below(world.things.len() as u32);
    let base = Link::<Any>::new(FormId(0x1000 + number));
    let form = |kind: u8, id: u32| original::form(kind, id, false);
    let who = match chance.below(8) {
        0 => {
            put(object, 8, original::base(number as usize));
            TargetChoice::Object(Some(base))
        }
        1 => {
            put(object, 8, form(4, LABEL));
            TargetChoice::Object(Some(Link::new(FormId(LABEL))))
        }
        2 => {
            let (list, entries) = (form(0x5e, LIST), room(8 * LISTED.len()));
            for (place, id) in LISTED.iter().enumerate() {
                let entry = match id.0.checked_sub(0x1000) {
                    Some(number) if (number as usize) < world.things.len() => original::base(number as usize),
                    _ => form(if *id == FormId(LABEL) { 4 } else { 0x24 }, id.0),
                };
                put(entries, place * 8, entry);
            }
            put(list, 0x20, entries);
            put(list, 0x30, LISTED.len() as u32);
            put(object, 8, list);
            TargetChoice::Object(Some(Link::new(FormId(LIST))))
        }
        3 => {
            let kind = chance.one_of(&[0, 10, 26, 27]);
            put(object, 8, kind);
            TargetChoice::Kind(kind)
        }
        4 => TargetChoice::Myself,
        5 => {
            put(object, 8, 100 + number);
            TargetChoice::Reference(Some(Link::new(FormId(number))))
        }
        6 => TargetChoice::Object(None),
        _ => TargetChoice::Keyword(None),
    };
    let kind = match who {
        TargetChoice::Reference(_) => 0_u8,
        TargetChoice::Object(_) => 1,
        TargetChoice::Kind(_) => 2,
        TargetChoice::Myself => 6,
        _ => 7,
    };
    put(object, 0, kind);
    (PackageTarget { who, value: 0 }, object)
}

/// Somebody in a sandbox on both sides.
pub struct Pair {
    pub ours: OurSandbox,
    pub our_world: World,
    pub theirs: Object,
    pub stage: Frame,
    pub given: Given,
    pub area: Area,
    pub chance: Chance,
}

fn thing_key(number: Option<usize>) -> Option<ReferenceKey> {
    number.map(|number| original::with_world(|world| world.things[number].key))
}

fn their_chances(state: Object) -> Vec<Pick> {
    let [chances, _]: [Object; 2] = get(state, field::CHANCES);
    (0..get::<u32>(state, field::CHANCES + 0x10) as usize)
        .map(|number| {
            let chance = chances + 0x14 * number;
            Pick {
                object: thing_key(by_handle(get(chance, 0))),
                pastime: PASTIMES.get(get::<u32>(chance, 4) as usize).copied(),
                weight: get(chance, 8),
                furniture: Some(get::<u32>(chance, 0xc)).filter(|&place| place != u32::MAX),
                score: get(chance, 0x10),
            }
        })
        .collect()
}

fn their_furniture(state: Object, ours: &OurSandbox) -> Vec<WaysIn<u32>> {
    let furniture: Object = get(state, field::FURNITURE);
    (0..get::<u32>(state, field::FURNITURE + 0x10) as usize)
        .map(|number| {
            let it = furniture + 0x50 * number;
            let place: u32 = get(it, 0x40);
            let steps = get::<[f32; 2]>(it, 0x34).map(|time| (time != f32::MAX).then_some(time));
            let entry = Entry {
                idle: Animation { idle: Link::new(FormId(get(it, 0x20))), graph: get(it, 0x28) },
                position: Vec3::from(get::<[f32; 3]>(it, 0x10)),
                heading: get(it, 0x30),
                steps: Steps { left: steps[0], right: steps[1] },
            };
            let entry = (place != u32::MAX).then_some((place, entry));
            WaysIn {
                tried: Some(get::<u32>(it, 0)).filter(|&tried| tried != u32::MAX),
                path: original::path_number(get(it, 8)),
                entry,
                // Before the first search, this is nothing.
                chance: ours.furniture.get(number).filter(|it| it.path.is_none()).map_or(get(it, 0x44), |it| it.chance),
                has_walking_entry: get(it, 0x48),
            }
        })
        .collect()
}

/// What the game remembers of the seven pastimes, as we have it.
fn their_sandbox(state: Object, ours: &OurSandbox) -> OurSandbox {
    let reference = |offset: usize| {
        let number = by_handle(get(state, offset));
        // Both forget things that are gone at some time, but not always at the same one.
        thing_key(number.filter(|&number| original::with_world(|world| world.here(number).is_some())))
    };
    let moment = |offset: usize| match get::<f32>(state, offset) {
        f32::MIN => Moment::LONG_AGO,
        time => Moment::after(time, 0.0),
    };
    let pastime = PASTIMES.get(get::<u32>(state, field::PASTIME) as usize).copied();
    let bits: u32 = get(state, field::ALLOWED);
    let is_on = |bit: u32| bits & 1 << bit != 0;
    let flags: [bool; 9] = get(state, field::HAS_BEGUN);
    let [above, below]: [f32; 2] = get(state, field::LEVELS);
    let [energy, stroll]: [f32; 2] = get(state, field::ENERGY);
    let routines = [Routine::Sleep, Routine::Breakfast, Routine::Lunch, Routine::Dinner];
    Sandbox {
        area: original::area_of(get(state, field::AREA)),
        options: Options {
            pastimes: Allowed {
                eating: is_on(0),
                sleeping: is_on(1),
                idle_markers: is_on(3),
                sitting: is_on(4),
                strolling: is_on(5),
                special_furniture: is_on(6),
            },
            only_preferred: flags[4],
            energy,
            stroll,
            only_owned: flags[7],
            fills_scene: flags[8],
            usable: ours.options.usable.filter(|_| get::<Object>(state, field::USABLE) != 0),
            above,
            below,
        },
        stage: [Stage::Arriving, Stage::Ending, Stage::Approaching, Stage::Busy, Stage::SeekingWays]
            [get::<u32>(state, field::STAGE) as usize],
        chances: their_chances(state),
        furniture: their_furniture(state, ours),
        searches: get(state, field::SEARCHES),
        path: original::path_number(get(state, field::PATH)),
        pastime,
        doing: their_doing(get(state, field::DOING)),
        duration: get(state, field::DURATION),
        since: get(state, field::SINCE),
        object: reference(field::OBJECT),
        place: get(state, field::PLACE),
        previous: reference(field::PREVIOUS),
        next_area_at: moment(field::NEXT_AREA_AT),
        look_at: moment(field::LOOK_AT),
        arrives_at: moment(field::ARRIVES_AT),
        weights: get(state, field::WEIGHTS),
        appointments: Appointments {
            routine: routines.get(get::<u32>(state, field::ROUTINE) as usize).copied(),
            day: get(state, field::APPOINTMENT),
            start: get(state, field::APPOINTMENT + 4),
            duration: get(state, field::APPOINTMENT + 8),
        },
        has_begun: flags[0],
        chooses_again: flags[1],
        knows_seat: flags[2],
        knows_bed: flags[3],
        goes_on: flags[5],
        was_taken: flags[6],
    }
}

/// Forgets what somebody rests on or uses if it is gone.
fn forget_gone(doing: &mut Option<Doing<u32, Option<u32>, ()>>, is_here: impl Fn(&ReferenceKey) -> bool) {
    match doing {
        Some(Doing::Rest(Rest { target: Target::Chosen(object), .. })) => *object = object.filter(is_here),
        Some(Doing::Marker(marker)) => marker.marker = marker.marker.filter(is_here),
        _ => {}
    }
}

fn their_doing(state: Object) -> Option<Doing<u32, Option<u32>, ()>> {
    const REST: Object = 0x1_42cf_8fd8;
    const MARKER: Object = 0x1_42cf_9bf8;
    const MEAL: Object = 0x1_42cf_01f8;
    if state == 0 {
        return None;
    }
    Some(match get::<Object>(state, 0) {
        REST => Doing::Rest(their_rest(state)),
        MARKER => Doing::Marker(their_marker(state)),
        MEAL => Doing::Meal(their_meal(state)),
        _ => Doing::Stroll(()),
    })
}

pub fn their_rest(state: Object) -> Rest<u32, Option<u32>> {
    let usage: Object = get(state, 0x10);
    Rest {
        target: original::target_of(get(state, 8)),
        sleeps: get(state, 0x20),
        ignores_reservations: get(state, 0x21),
        usage: (usage != 0).then(|| original::path_number(get(usage, 0x48))),
        path: original::path_number(get(state, 0x18)),
    }
}

pub fn their_marker(state: Object) -> AtMarker<u32> {
    let time: f32 = get(state, 0x38);
    AtMarker {
        marker: by_handle(get(state, 0x18)).map(|number| original::with_world(|world| world.things[number].key)),
        is_new: get(state, 0x10),
        idle: FormId(get(state, 0x20)).link(),
        number: get(state, 0x28),
        next_at: if time == f32::MIN { Moment::LONG_AGO } else { Moment::after(time, 0.0) },
        path: original::path_number(get(state, 0x30)),
        failures: get(state, 0x3c),
        is_there: get(state, 0x40),
    }
}

pub fn their_meal(state: Object) -> Meal {
    Meal {
        food: original::food(get(state, 8)),
        kind: get(state, 0x10),
        has_eaten: get(state, 0x14),
        pretends: get(state, 0x15),
    }
}

/// A list of forms with a label and things, from the made-up forms.
const LIST: u32 = 0x13;
const LISTED: [FormId; 4] = [FormId(LABEL), FormId(0x1003), FormId(0x1005), FormId(0x1007)];

/// The made-up forms: a label, a list, and food.
pub static FORMS: LazyLock<Forms> = LazyLock::new(super::eating::forms);

/// An empty `BGSProcedureSandboxExecState`.
fn construct(game: &Game) -> Object {
    const CONSTRUCT: Object = 0x1_406f_41e0;
    let state = room(0xf0);
    // SAFETY: the constructor, and room for what it makes.
    unsafe { game.function::<unsafe extern "win64" fn(Object) -> Object>(CONSTRUCT)(state) };
    state
}

impl Pair {
    pub fn new(game: &Game, seed: u32) -> Self {
        const BEGIN: Object = 0x1_406f_3470;

        let mut chance = Chance::new(u64::from(seed) ^ 0x5555_0000);
        let mut world = World::new(seed, game.random(seed));
        for thing in &mut world.things {
            thing.label = chance.one_in(3).then(|| Link::new(FormId(LABEL)));
        }
        let area = area(&world, &mut chance);
        original::enter(world.clone());
        let theirs = construct(game);
        original::set_usual_food(super::eating::food_object(super::eating::FOOD_LIST));
        let stage = Frame::new(theirs, BEGIN);
        let mut procedure = Procedure::default();
        procedure.inputs = vec![None; 16];
        let mut given = Given { inputs: Inputs::default(), procedure };
        given.change(&mut chance, true, &stage, &world);
        let ours = Sandbox::new(given.options());
        Self { ours, our_world: world, theirs, stage, given, area, chance }
    }

    /// Saves it on both sides, which has to be the same, and lets both load it again and go on with that.
    fn save_and_load(&mut self, game: &mut Game) {
        const SAVE: Object = 0x1_406f_8ad0;
        const LOAD: Object = 0x1_406f_9120;
        const FINISH: Object = 0x1_406f_96a0;

        original::update();
        let world = &self.our_world;
        let bytes = saving::our_bytes(|writer| self.ours.save(world, writer));
        assert_eq!(bytes, saving::their_bytes(game, SAVE, self.theirs));

        // Something may be gone by then, and others may have taken a place.
        if self.chance.one_in(2) {
            let number = 2 + self.chance.below(self.our_world.things.len() as u32 - 2) as usize;
            saving::lose(&mut self.our_world, number);
        }
        if let Some(object) = self.ours.object.filter(|_| self.chance.one_in(2)) {
            let (number, place) = (self.our_world.number(object), self.ours.place);
            let all = self.chance.one_in(2);
            let take = |world: &mut World| {
                let users = world.things[number].users.iter_mut().enumerate();
                users
                    .filter(|(other, _)| all || *other == usize::from(place))
                    .for_each(|(_, user)| *user = Some(OTHER));
            };
            take(&mut self.our_world);
            original::with_world(take);
        }
        let is_restored = self.chance.one_in(4);

        let loaded = construct(game);
        let buffer = saving::their_load(game, LOAD, loaded, &bytes, saving::VERSION, is_restored);
        let world = &self.our_world;
        self.ours = saving::our_load(&bytes, saving::VERSION, |reader| Sandbox::load(world, reader));
        let again = saving::our_bytes(|writer| self.ours.save(world, writer));
        assert_eq!(again, saving::their_bytes(game, SAVE, loaded));

        // The game has a real area now. Areas of this test answer it from the made-up world.
        put(loaded, field::AREA, self.ours.area.map_or(0, original::area_object));
        self.theirs = loaded;
        put(self.stage.context, 8, loaded);
        self.compare("loaded");

        saving::finish(game, FINISH, loaded, buffer);
        self.our_world.aimed = None;
        self.ours.finish_loading(is_restored, &mut self.our_world);
        assert_eq!(original::comparable(&mut self.our_world), original::take_events());
        self.compare("finished");
        if let Some(aimed) = self.our_world.aimed {
            assert_eq!(aimed, original::target_of(get(get(get(loaded, field::DOING), 0x10), usage::TARGET)));
        }
        // Nobody finds ways for a game that is over.
        self.our_world.act_out(Deed::ForgetSearches);
        self.our_world.events.clear();
        original::forget_old_answers(get(loaded, field::ANSWERS));
    }

    /// The game's list of answers.
    pub fn their_answers(&self) -> Object {
        get(self.theirs, field::ANSWERS)
    }

    /// What both remember, without things that are gone: the game forgets them at some time, but not always at the same
    /// one.
    fn both(&self) -> [OurSandbox; 2] {
        let mut ours = self.ours.clone();
        let world = &self.our_world;
        let is_here = |key: &ReferenceKey| world.here(world.number(*key)).is_some();
        (ours.object, ours.previous) = (ours.object.filter(is_here), ours.previous.filter(is_here));
        forget_gone(&mut ours.doing, is_here);
        let mut theirs = their_sandbox(self.theirs, &ours);
        forget_gone(&mut theirs.doing, is_here);
        [ours, theirs]
    }

    pub fn compare(&self, when: &str) {
        let [ours, theirs] = self.both().map(|sandbox| format!("{sandbox:#?}"));
        let differs = ours.lines().zip(theirs.lines()).find(|(one, other)| one != other);
        assert!(ours == theirs, "{when}: here and in the game {differs:?} of {ours}");
    }

    /// Ends it on both sides.
    fn stop(&mut self, game: &Game) -> Vec<Event> {
        const STOP: Object = 0x1_406f_4490;

        let context = original::thing(0);
        // SAFETY: the signature is that of the original. What it gets begins with the actor.
        unsafe { game.function::<unsafe extern "win64" fn(Object, &Object)>(STOP)(self.theirs, &context) };
        self.ours.stop(&mut self.our_world);
        let events = original::comparable(&mut self.our_world);
        assert_eq!(events, original::take_events());
        events
    }

    /// Goes on for a frame on both sides, and compares.
    pub fn go_on(&mut self, game: &Game, habits: &Habits) -> Result<Vec<Event>, String> {
        const PROCESS: Object = 0x1_406f_3d40;

        // If the way to furniture gets so short that it does not count any more, the game can have no way in left, and
        // takes one whose number it reads from memory that it never wrote.
        let stands_still = self.ours.stage == Stage::SeekingWays;
        self.our_world.stands_still = stands_still;
        original::with_world(|world| world.stands_still = stands_still);
        self.our_world.pass_time();
        original::with_world(World::pass_time);
        if self.chance.one_in(20) {
            let closeness = self.chance.one_of(&super::resting::LEVELS);
            self.our_world.closeness = closeness;
            original::with_world(|world| world.closeness = closeness);
        }
        self.given.change(&mut self.chance, false, &self.stage, &self.our_world);
        let found = (!self.chance.one_in(20)).then_some(self.area);
        AREA.set(found);
        put(self.stage.package, 0x28, self.our_world.manner.behavior.bits());

        let their_outcome = self.stage.go_on(game, PROCESS);
        let their_events = original::take_events();
        original::forget_old_answers(get(self.theirs, field::ANSWERS));
        let food = Food { forms: &FORMS, usual: Some(Link::new(FormId(super::eating::FOOD_LIST))) };
        let chats = lets_chat(&self.given.procedure, &self.given.inputs);
        let outcome = self.ours.go_on(self.given.options(), chats, || found, food, &mut self.our_world, habits);
        let events = original::comparable(&mut self.our_world);

        if events != their_events {
            let first = events.iter().zip(&their_events).position(|(one, other)| one != other);
            let first = first.unwrap_or(events.len().min(their_events.len()));
            return Err(format!(
                "the same until {:?}\nthen here {:?}\nin the game {:?}\n{:?}",
                &events[..first],
                events.get(first..(first + 3).min(events.len())),
                their_events.get(first..(first + 3).min(their_events.len())),
                self.ours
            ));
        }
        if outcome != their_outcome {
            return Err(format!("{outcome:?} here, {their_outcome:?} in the game"));
        }
        let behavior = Behavior::from_bits_retain(get(self.stage.package, 0x28));
        if behavior != self.our_world.manner.behavior {
            return Err(format!("{behavior:?} in the game"));
        }
        let [ours, mut theirs] = self.both();
        if outcome == Outcome::Failed {
            // The game only reads the inputs once there is an area.
            theirs.options = ours.options;
        }
        let (ours, theirs) = (format!("{ours:#?}"), format!("{theirs:#?}"));
        let differs: Vec<_> = ours.lines().zip(theirs.lines()).filter(|(one, other)| one != other).collect();
        if differs.is_empty() && ours == theirs {
            Ok(events)
        } else {
            Err(format!("here and in the game: {differs:?}\nafter {events:?}"))
        }
    }
}

/// Some area near the things of a world.
fn area(world: &World, chance: &mut Chance) -> Area {
    let nearness = Nearness::default();
    let thing = &world.things[2 + chance.below(world.things.len() as u32 - 2) as usize];
    let radius = chance.one_of(&[0.0, 100.0, 500.0, 500.0, 2000.0]);
    let presence = thing.presence;
    match chance.below(6) {
        0..3 => Area::Around(Around::new(thing.key, presence.kind, radius, &nearness)),
        3 | 4 => {
            let heading = chance.one_in(2).then_some(1.5);
            Area::Fixed(Fixed::new(presence.position, presence.space, heading, radius, &nearness))
        }
        _ => match presence.space {
            Some(f4_ai::packages::places::Space::Room(cell)) => Area::Cell { cell, entrance: presence.position },
            _ => Area::Fixed(Fixed::new(presence.position, presence.space, None, radius, &nearness)),
        },
    }
}

/// The name of something that happened, for counting.
pub fn name(event: &Event) -> String {
    let text = format!("{event:?}");
    let text = text.strip_prefix("Deed(").unwrap_or(&text);
    text.chars().take_while(|letter| letter.is_alphanumeric()).collect()
}

/// What somebody does, for counting.
fn kind(doing: Option<&Doing<u32, Option<u32>, ()>>) -> &'static str {
    match doing {
        Some(Doing::Rest(Rest { usage: Some(_), .. })) => "use",
        Some(Doing::Rest(_)) => "rest",
        Some(Doing::Meal(_)) => "eating",
        Some(Doing::Marker(_)) => "a marker",
        Some(Doing::Stroll(())) => "a stroll",
        None => "nothing",
    }
}

#[test]
#[ignore = "needs private/kit"]
fn people_spend_their_time_alike() {
    const FRAMES: u32 = 150;

    let mut game = prepared();
    let habits = habits(&game);
    let mut counts = BTreeMap::<String, u32>::new();
    for seed in 1..=tries(600) {
        let mut pair = Pair::new(&game, seed);
        for frame in 0..FRAMES {
            let before = pair.ours.stage;
            match pair.go_on(&game, &habits) {
                Ok(events) => events.iter().for_each(|event| *counts.entry(name(event)).or_default() += 1),
                Err(problem) => panic!("person {seed}, frame {frame}, was {before:?}: {problem}"),
            }
            // Before there is an area, the game has not read the inputs, and ours has.
            if pair.ours.area.is_some_and(|area| area.is_valid(&pair.our_world)) && pair.chance.one_in(20) {
                pair.save_and_load(&mut game);
                *counts.entry("Load".into()).or_default() += 1;
                *counts.entry(format!("Load of {}", kind(pair.ours.doing.as_ref()))).or_default() += 1;
            }
            *counts.entry(format!("{:?}", pair.ours.pastime)).or_default() += 1;
            *counts.entry(format!("{before:?} to {:?}", pair.ours.stage)).or_default() += 1;
        }
        let events = pair.stop(&game);
        events.iter().for_each(|event| *counts.entry(name(event)).or_default() += 1);
    }
    for needed in [
        "AimIdle",
        "BeginAnew",
        "BeginStroll",
        "BeginUse",
        "ChooseFurniture",
        "ChoosePlace",
        "ChooseWayIn",
        "CloseEyes",
        "CountLook",
        "CountPath",
        "EndPause",
        "FinishAction",
        "ForgetFurniture",
        "ForgetPath",
        "GetUp",
        "GiveUpPath",
        "Go",
        "GoOnStroll",
        "GoOnUse",
        "LeaveArea",
        "LookAhead",
        "PlayEating",
        "Remember",
        "Reserve",
        "ReserveFree",
        "Search",
        "SetEating",
        "StandAtOnce",
        "StayIn",
        "StopIdle",
        "TakePath",
        "TakeSpeed",
        "Target",
        "Turn",
        "WaitToThink",
        "Warp",
    ] {
        assert!(counts.get(needed).is_some_and(|&count| count >= 20), "{needed} happened too rarely: {counts:#?}");
    }
}

#[test]
#[ignore = "needs private/kit"]
fn the_same_ways_are_smooth() {
    const SMOOTH: Object = 0x1_406f_b0b0;
    type Smooth = unsafe extern "win64" fn(Object, &Object, &Object, f32) -> bool;

    let game = prepared();
    let preferences = habits(&game).sandbox;
    let mut counts = [0; 2];
    for seed in 1..=tries(20_000) {
        let mut chance = Chance::new(u64::from(seed));
        if seed % 500 == 1 {
            original::enter(World::new(seed, game.random(seed)));
        }
        let mut position = Vec3::new(chance.between(-900.0, 900.0), 100.0, 5.0);
        let mut heading = chance.between(-3.1, 3.1);
        let bend = chance.one_of(&[0.0, 0.1, 0.5, 2.0]);
        let point = |position, tangent| f4_navigation::PathPoint {
            footing: f4_navigation::Footing::Unknown,
            position,
            tangent,
            is_in_water: false,
            action: None,
            is_not_loaded: false,
        };
        let points: Vec<_> = (0..chance.below(6))
            .map(|_| {
                let way = Vec3::new(heading.sin(), heading.cos(), chance.between(-0.2, 0.2));
                let length = if chance.one_in(10) { 0.0 } else { chance.between(1.0, 60.0) };
                let here = point(position, way * length);
                position += way * length;
                heading += chance.between(-bend, bend);
                here
            })
            .collect();
        let first = points.first().map_or(Vec3::ZERO, |point| point.position);
        let along = points.first().map_or(0.0, |point| point.tangent.x.atan2(point.tangent.y));
        let starts = (0..=chance.below(11))
            .map(|_| {
                let offset = Vec3::new(chance.between(-1.5, 1.5), chance.between(-1.2, 1.2), 40.0);
                let heading = (!chance.one_in(3)).then(|| along + chance.one_of(&[0.0, 0.69, -0.71, 3.0]));
                (first + offset * chance.one_of(&[0.0, 1.0]), heading)
            })
            .collect();
        let end = heading + chance.one_of(&[0.0, 0.17, -0.19, 6.3, 2.0]);
        let found = FoundPath { points, starts };
        let is_seated = chance.one_in(2);

        original::with_world(|world| world.occupied = is_seated.then_some(2));
        let request = original::some_request();
        original::set_starts(request, &found.starts);
        // SAFETY: the signature is that of the original. It may free its copies of both pointers, but not the objects.
        let theirs = unsafe {
            let solution = original::solution(&found);
            game.function::<Smooth>(SMOOTH)(original::thing(0), &request, &solution, end)
        };
        assert_eq!(is_smooth(&found, end, is_seated, &preferences), theirs, "{seed}: {found:?} {end} {is_seated}");
        counts[usize::from(theirs)] += 1;
    }
    assert!(counts.iter().all(|&count| count > 1000), "{counts:?}");
}

/// Keeps what the inputs of a target mean in one place.
pub const INPUT: Target = Target::Input(0);
