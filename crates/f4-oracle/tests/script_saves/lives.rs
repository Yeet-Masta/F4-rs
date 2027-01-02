//! Saves of games in which scripts get their properties, run `OnInit`, listen to each other and begin anew.

use std::{
    collections::{HashMap, HashSet},
    env, mem,
};

use f4_forms::{
    FormId,
    script::{Change, Script, Value},
};
use f4_oracle::game::{Game, game};
use f4_save::{
    LongList,
    scripts::{self, CustomEvents, EventTargets, Freezing, ObjectFlags, ObjectNumber, Scripts, StackKind, Unbinding},
};
use f4_script::{Handle, Loaded, Report};

use super::{
    both::{Argument, Twin, describe},
    deeds::OURS,
    forms::{form, object, property, script},
    keep_waiting, lamps, plain,
    play::{PLENTY, Play, base_of, things},
    saver::{Saver, Tickets, prepare, read_scripts, write_scripts},
    world::{REFERENCE, Said, World},
};

/// A number that no object has.
const NOBODY: ObjectNumber = ObjectNumber(0x1234_5678);

/// Takes what both logs say, but for what the original only says for information.
fn take_logs(world: &mut World<'_>) -> [Vec<String>; 2] {
    let ours = world.both.machine.take_log();
    let ours = ours.iter().map(|report: &Report| report.text(describe).to_lowercase()).collect();
    let theirs = world.both.original.log().into_iter().filter(|&(severity, _)| severity > 0);
    [ours, theirs.map(|(_, text)| text.to_lowercase()).collect()]
}

/// Saves both machines and compares what they say. Gives what the original says and what the port says.
fn save(world: &mut World<'_>, what: &str) -> [Scripts; 2] {
    let saver = Saver::new(&world.both.original, true);
    let theirs = saver.save(&world.both.original).unwrap_or_else(|| panic!("{what}: {:?}", world.both.original.log()));
    let both = &mut world.both;
    let ours = both.machine.save(&both.natives, &mut both.world, &Tickets::default());
    let (theirs, ours) = (read_scripts(&theirs), read_scripts(&write_scripts(&ours)));
    assert!(!has_ghosts(&ours), "the save of {what}");
    if !has_ghosts(&theirs) {
        plain::compare(&plain::describe(&ours), &plain::describe(&theirs), &format!("the save of {what}"));
    }
    assert_eq!(take_logs(world), [const { Vec::<String>::new() }; 2], "the log of saving {what}");
    [theirs, ours]
}

/// Loads a save into both machines, which have to say the same about it.
fn load(world: &mut World<'_>, saved: &Scripts, what: &str) -> Loaded {
    take_logs(world);
    let saver = Saver::new(&world.both.original, true);
    saver.load(&world.both.original, &write_scripts(saved));
    let mut keeper = Tickets { class: None, scripts: world.scripts.clone() };
    let both = &mut world.both;
    let loaded = both.machine.load(&both.natives, &mut both.world, &mut keeper, saved);
    let [mut ours, mut theirs] = take_logs(world);
    ours.extend(loaded.problems.iter().map(|problem| problem.to_string().to_lowercase()));
    // The original loses a result in this case, and the port does not.
    theirs.retain(|text| !text.starts_with("error: failed to load return value"));
    // It says this twice in other words.
    theirs.retain(|text| !text.starts_with("error: failed to read stack frame"));
    ours.sort();
    theirs.sort();
    assert_eq!(ours, theirs, "the log of loading {what}");
    loaded
}

/// New machines in the place of those of a game, which know the same forms. `gives` says whether things have their scripts
/// before the save is loaded, as in the game.
fn begin_again<'g>(game: &'g mut Game, forms: &[(FormId, Vec<Script>)], gives: bool) -> World<'g> {
    let mut world = World::new(game, lamps::files());
    world.hold();
    for (form, scripts) in forms {
        world.load(*form, scripts.clone());
    }
    if gives {
        // Otherwise the property that is set first decides which scripts of the game they get.
        for thing in things() {
            world.both.object("ObjectReference", Some(thing.0));
        }
        for &(form, _) in forms {
            if !has_several(&world.scripts, form) {
                world.attach(form);
            }
        }
    }
    world.fill();
    world
}

/// What the forms of a world say, in a fixed order.
fn forms(world: &World<'_>) -> Vec<(FormId, Vec<Script>)> {
    let mut forms: Vec<_> = world.scripts.iter().map(|(&form, scripts)| (form, scripts.clone())).collect();
    forms.sort_by_key(|(form, _)| form.0);
    forms
}

/// Whether a thing can get several scripts at once, its own and those of its base. The original gives them in the order
/// of their places in memory.
fn has_several(scripts: &HashMap<FormId, Vec<Script>>, thing: FormId) -> bool {
    let count = |form| scripts.get(&form).map_or(0, Vec::len);
    count(thing) + count(base_of(thing)) > 1
}

/// How many things in a save do not have all scripts that their forms and those of their bases give.
fn count_incomplete(
    scripts: &HashMap<FormId, Vec<Script>>,
    things: &[FormId],
    Scripts { machine, .. }: &Scripts,
) -> usize {
    let is_incomplete = |&&thing: &&FormId| {
        let bits = Handle::Form(thing).bits();
        let is_on = |object: &&scripts::Object| object.attached.as_ref().is_some_and(|one| one.thing.0 == bits);
        let there: Vec<_> =
            machine.objects.iter().filter(is_on).map(|object| machine.texts.get(object.class)).collect();
        let wanted = [thing, base_of(thing)].into_iter().filter_map(|form| scripts.get(&form)).flatten();
        wanted.into_iter().any(|script| !there.iter().any(|class| script.name.eq_ignore_ascii_case(class)))
    };
    things.iter().filter(is_incomplete).count()
}

/// Whether a save names objects that are not in it. The original does not write those whose things are gone, and the port
/// does.
fn has_ghosts(Scripts { machine, waiting }: &Scripts) -> bool {
    fn names(value: &scripts::Value, wanted: &impl Fn(ObjectNumber) -> bool) -> bool {
        match value {
            scripts::Value::Object { object, .. } => wanted(*object),
            scripts::Value::Any(value) => names(value, wanted),
            _ => false,
        }
    }
    let there: HashSet<_> = machine.objects.iter().map(|object| object.number).collect();
    let is_gone = |number| number != ObjectNumber::default() && !there.contains(&number);
    let objects = machine.objects.iter().flat_map(|object| &object.variables.0);
    let structs = machine.structs.iter().flat_map(|one| &one.members.0);
    let arrays = machine.arrays.iter().flat_map(|array| &array.items);
    let frames = machine.stacks.iter().flat_map(|stack| &stack.frames.0);
    let frames = frames.flat_map(|frame| frame.variables.iter().chain([&frame.receiver]));
    let calls = machine.errands.0.iter().filter_map(|errand| errand.call.as_ref());
    let suspended = machine.waiting.0.iter().chain(&machine.left_over.0);
    let calls = calls.chain(suspended.filter_map(|one| one.call.as_ref()));
    let calls = calls.flat_map(|call| call.arguments.0.iter().chain([&call.receiver]));
    let mut values = objects.chain(structs).chain(arrays).chain(frames).chain(calls);
    let custom_events = &waiting.custom_events.0;
    let events = machine.relays.0.iter().flat_map(|relay| &relay.events.0);
    let events = events.chain(custom_events.iter().flat_map(|one| &one.events.0));
    let listeners = events.flat_map(|one| &one.objects.0).chain(custom_events.iter().map(|one| &one.sender));
    let mut others = listeners.chain(&machine.resets.0);
    values.any(|value| names(value, &is_gone)) || others.any(|&number| is_gone(number))
}

/// How often saves had something that matters here.
#[derive(Debug, Default)]
struct Count {
    resets: usize,
    listeners: usize,
    custom_listeners: usize,
    setters: usize,
    inits: usize,
    /// Objects that are not ready.
    young: usize,
    properties_left: usize,
    from_plugins: usize,
}

impl Count {
    fn add(&mut self, Scripts { machine, waiting }: &Scripts) {
        let kinds = |kind| machine.stacks.iter().filter(|stack| stack.kind == kind).count();
        self.resets += machine.resets.0.len();
        self.listeners += machine.relays.0.len();
        self.custom_listeners += waiting.custom_events.0.len();
        self.setters += kinds(StackKind::Property);
        self.inits += kinds(StackKind::Init);
        let young = machine.objects.iter().filter(|object| !object.flags.contains(ObjectFlags::INITIALIZED));
        self.young += young.count();
        self.properties_left += machine.objects.iter().filter(|object| object.properties_left > 0).count();
        let attached = machine.objects.iter().filter_map(|object| object.attached.as_ref());
        self.from_plugins += attached.filter(|attached| attached.is_from_plugin).count();
    }

    fn check(&self) {
        println!("{self:?}");
        let Self { resets, listeners, custom_listeners, setters, inits, young, properties_left, from_plugins } = self;
        for count in [resets, listeners, custom_listeners, setters, inits, young, properties_left, from_plugins] {
            assert!(*count > 10, "{self:?}");
        }
    }
}

/// How many lives a test plays. There are more with `F4_GAMES`.
fn lives() -> u32 {
    env::var("F4_GAMES").map_or(80, |number| number.parse().unwrap())
}

/// Both machines say the same about themselves at any time of any life, and go on the same after that.
#[test]
#[ignore = "needs the game's executable and scripts"]
fn any_life_is_saved_as_by_the_game() {
    let mut count = Count::default();
    for seed in 0..lives() {
        let mut game = game();
        prepare(&mut game);
        let mut play = Play::begin(&mut game, 2000 + seed);
        for frame in 0..30 {
            let what = format!("frame {frame} of life {seed}");
            if play.below(3) == 0 {
                // In the middle of a frame, so that something new is there too.
                (0..3).for_each(|_| play.step());
                count.add(&save(&mut play.world, &what)[0]);
            }
            play.frame(&what);
        }
    }
    count.check();
}

/// Both machines load the same save, which is the original's in one game and the port's in the next, and go on the same.
#[test]
#[ignore = "needs the game's executable and scripts"]
fn any_life_goes_on_after_loading() {
    let (mut count, mut ghosts) = (Count::default(), 0);
    'lives: for seed in 0..lives() {
        let mut game = game();
        prepare(&mut game);
        let mut play = Play::begin(&mut game, 3000 + seed);
        for load_number in 0..3 {
            for frame in 0..8 {
                play.frame(&format!("frame {frame} before load {load_number} of life {seed}"));
            }
            (0..3).for_each(|_| play.step());
            let what = format!("load {load_number} of life {seed}");
            let [theirs, ours] = save(&mut play.world, &what);
            if count_incomplete(&play.world.scripts, &play.plan.things, &theirs) > 1 {
                // Loading gives them the others, in the order of a hash table in the original.
                continue 'lives;
            }
            // The original refuses to load what it has written in the second case.
            let has_ghosts = has_ghosts(&theirs);
            ghosts += usize::from(has_ghosts);
            let saved = if seed % 2 == 0 && !has_ghosts { theirs } else { ours };
            count.add(&saved);

            if play.plan.has_moved && play.plan.things.iter().any(|&thing| has_several(&play.world.scripts, thing)) {
                // They have lost scripts, which would all come back at once.
                break;
            }
            let gives = play.below(2) == 0;
            let (waiting, forms) = (OURS.with_borrow(|diary| diary.waiting.clone()), forms(&play.world));
            let Play { world, plan } = play;
            drop(world);
            let mut world = begin_again(&mut game, &forms, gives);
            world.both.set_tick(1);
            keep_waiting(&waiting);
            let loaded = load(&mut world, &saved, &what);
            assert!(loaded.problems.is_empty(), "{what}: {:?}", loaded.problems);
            world.compare(&plan.things, &lamps::SCRIPTS, &what);
            save(&mut world, &what);
            play = Play { world, plan };
        }
        for frame in 0..10 {
            play.frame(&format!("frame {frame} after the last load of life {seed}"));
        }
    }
    count.check();
    assert!(ghosts > 0, "no script has lost its thing");
}

/// Runs frames until nobody can go on, and ends all waits. Returns what happened.
fn settle(world: &mut World<'_>) -> Vec<String> {
    let mut events = Vec::new();
    for _ in 0..8 {
        events.extend(world.both.frame(PLENTY, PLENTY).events);
        for stack in OURS.with_borrow(|diary| diary.waiting.clone()) {
            world.both.end_wait(stack, Argument::Integer(5));
        }
    }
    events
}

const LAMP: FormId = form(0x1000 | REFERENCE);
const NEXT: FormId = form(0x1100 | REFERENCE);

/// Two lamps, of which the first knows the second.
fn lamps<'g>(game: &'g mut Game) -> World<'g> {
    prepare(game);
    let mut world = World::new(game, lamps::files());
    for thing in [LAMP, NEXT] {
        world.both.object("ObjectReference", Some(thing.0));
    }
    world.load(NEXT, vec![script("Lamp", Change::New, Vec::new())]);
    world.attach(NEXT);
    let next = property("Next", Change::New, object(NEXT));
    let tuned = property("Tuned", Change::New, Value::Integer(6));
    world.load(LAMP, vec![script("Lamp", Change::New, vec![next, tuned])]);
    world.attach(LAMP);
    settle(&mut world);
    world
}

fn lamp(world: &World<'_>, thing: FormId) -> Twin {
    world.script(thing, "Lamp").unwrap()
}

/// Lets the lamp listen to the next one.
fn listen(world: &mut World<'_>) {
    let listener = lamp(world, LAMP);
    world.both.start(1, "Lamp", Some(listener), "Listen", &[Argument::Text("x"), Argument::Integer(0)]);
    settle(world);
}

/// More stacks wait for an object than fit into the queue, and it is to begin anew. The original then changes their order
/// while it loads them.
#[test]
#[ignore = "needs the game's executable and scripts"]
fn a_crowd_waits_for_an_object_that_begins_anew() {
    for (number, others) in [(0, 0), (1, 3), (2, 3), (1, 150), (140, 3), (141, 20), (200, 160)] {
        let mut game = game();
        let mut world = lamps(&mut game);
        let what = format!("{number} who wait for the lamp and {others} who wait for the next one");
        // Whoever comes first is in the lamp, and all others wait for that.
        for (thing, count) in [(NEXT, others), (LAMP, number)] {
            for index in 0..count {
                world.send(thing, "OnActivate", &[Said::Nothing, Said::Integer(index)], None);
            }
        }
        world.both.frame(PLENTY, PLENTY);
        world.both.frame(PLENTY, 0.0);
        world.reset(LAMP);
        let [theirs, _] = save(&mut world, &what);
        let inside = theirs.machine.objects.iter().filter(|object| object.flags.contains(ObjectFlags::RESETTING));
        assert_eq!(inside.filter(|object| object.inside.is_some()).count(), usize::from(number > 0), "{what}");

        let forms = forms(&world);
        drop(world);
        let mut world = begin_again(&mut game, &forms, false);
        let loaded = load(&mut world, &theirs, &what);
        assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);
        let [theirs, ours] = [save(&mut world, &what), save(&mut world, &what)].map(|[theirs, _]| theirs);
        assert_eq!(theirs.machine.waiting.0.len(), ours.machine.waiting.0.len());
        let events = settle(&mut world);
        world.compare(&[LAMP, NEXT], &["Lamp"], &what);
        // It gets the same properties as on the first day.
        assert!(events.iter().any(|event| event.ends_with("Tell tuned 6")), "{what}: {events:?}");
    }
}

/// Stacks can be in the way that came when a queue was full, also in both queues at once. Here the save is changed to say
/// so: the numbers are the places in both queues of stacks that are in objects which are to begin anew.
#[test]
#[ignore = "needs the game's executable and scripts"]
fn who_is_in_an_object_that_begins_anew_comes_first() {
    const CASES: [(usize, &[usize], &[usize]); 9] = [
        (135, &[130], &[]),
        (135, &[134], &[]),
        (129, &[128], &[]),
        (200, &[150], &[]),
        (3, &[1], &[]),
        (200, &[], &[140]),
        (200, &[131], &[140]),
        (200, &[150], &[199, 128]),
        (160, &[159, 129], &[3]),
    ];
    for (room, waiting, left_over) in CASES {
        let mut game = game();
        let mut world = lamps(&mut game);
        let what = format!("{waiting:?} and {left_over:?} of {room}");
        for index in 0..=2 * room {
            world.send(LAMP, "OnActivate", &[Said::Nothing, Said::Integer(index as i32)], None);
        }
        world.both.frame(PLENTY, PLENTY);
        let [mut saved, _] = save(&mut world, &what);
        let machine = &mut saved.machine;
        let mut all: Vec<_> = machine.waiting.0.drain(..).chain(machine.left_over.0.drain(..)).collect();
        let behind = all.split_off(room);
        let inside = waiting.iter().map(|&place| all[place].stack);
        let inside: Vec<_> = inside.chain(left_over.iter().map(|&place| behind[place].stack)).collect();
        (machine.waiting, machine.left_over) = (LongList(all), LongList(behind));
        let mut empty = machine.objects.iter_mut().filter(|object| object.inside.is_none());
        for stack in inside {
            let object = empty.next().unwrap();
            object.inside = Some(stack);
            object.flags |= ObjectFlags::RESETTING;
            machine.resets.0.push(object.number);
        }

        let forms = forms(&world);
        drop(world);
        let mut world = begin_again(&mut game, &forms, false);
        load(&mut world, &saved, &what);
        save(&mut world, &what);
        for frame in 0..4 {
            world.both.frame(PLENTY, PLENTY);
            world.compare(&[LAMP, NEXT], &["Lamp"], &format!("frame {frame} after {what}"));
        }
    }
}

/// The original puts some objects on things only while stacks run, for fragments. They go when the last of these ends.
#[test]
#[ignore = "needs the game's executable and scripts"]
fn objects_go_when_their_stacks_end() {
    // How many stacks are in the list, and how many take the object off.
    for (listed, ending) in [(None, 1), (Some(1), 1), (Some(2), 2), (Some(2), 1), (Some(1), 2), (Some(3), 2)] {
        let mut game = game();
        let mut world = lamps(&mut game);
        let what = format!("an object for {listed:?} stacks, {ending} of which end");
        listen(&mut world);
        for index in 0..3 {
            world.send(LAMP, "OnText", &[Said::Text("text")], None);
            world.send(NEXT, "OnActivate", &[Said::Nothing, Said::Integer(index)], None);
        }
        world.both.frame(PLENTY, PLENTY);
        let [mut saved, _] = save(&mut world, &what);
        let machine = &mut saved.machine;
        let lamp_thing = Handle::Form(LAMP).bits();
        let is_lamp = |object: &&f4_save::scripts::Object| {
            object.attached.as_ref().is_some_and(|attached| attached.thing.0 == lamp_thing)
                && machine.texts.get(object.class).eq_ignore_ascii_case("Lamp")
        };
        let lamp = machine.objects.iter().find(is_lamp).unwrap().number;
        assert!(machine.stacks.len() > 2);
        machine.stacks.iter_mut().take(ending).for_each(|stack| stack.unbinds = lamp);
        machine.unbindings.0.extend(listed.map(|stacks| Unbinding { object: lamp, stacks }));

        let (waiting, forms) = (OURS.with_borrow(|diary| diary.waiting.clone()), forms(&world));
        drop(world);
        let mut world = begin_again(&mut game, &forms, false);
        keep_waiting(&waiting);
        load(&mut world, &saved, &what);
        save(&mut world, &what);
        assert!(world.script(LAMP, "Lamp").is_some());
        // Nobody gets any further if the game is saved in each frame.
        for _ in 0..6 {
            settle(&mut world);
            save(&mut world, &what);
        }
        assert!(save(&mut world, &what)[0].machine.stacks.is_empty());
        assert!(OURS.with_borrow(|diary| diary.waiting.is_empty()));
        let is_there = world.script(LAMP, "Lamp").is_some();
        assert_eq!(is_there, listed.is_some_and(|stacks| stacks as usize > ending), "{what}");
    }
}

/// Something that no game writes, about who listens and who begins anew. The number says how many events the lamp hears
/// afterwards, of one that happens to the next lamp and one that this one makes up.
type Damage = (&'static str, usize, fn(&mut Scripts));

fn targets(saved: &mut Scripts) -> impl Iterator<Item = &mut EventTargets> {
    let relays = saved.machine.relays.0.iter_mut().flat_map(|relay| &mut relay.events.0);
    relays.chain(saved.waiting.custom_events.0.iter_mut().flat_map(|one| &mut one.events.0))
}

const DAMAGES: [Damage; 10] = [
    ("nothing", 2, |_| {}),
    ("nobody who listens", 0, |saved| targets(saved).for_each(|one| one.objects.0[0] = NOBODY)),
    ("somebody else who listens", 2, |saved| targets(saved).for_each(|one| one.objects.0.insert(0, NOBODY))),
    ("one who listens twice", 2, |saved| targets(saved).for_each(|one| one.objects.0.push(one.objects.0[0]))),
    ("events without anybody", 0, |saved| targets(saved).for_each(|one| one.objects.0.clear())),
    ("nobody who makes events up", 1, |saved| saved.waiting.custom_events.0[0].sender = NOBODY),
    ("the same one who makes events up twice", 1, |saved| {
        // The second one counts.
        let CustomEvents { sender, mut events } = saved.waiting.custom_events.0[0].clone();
        events.0[0].event = saved.machine.texts.add("Lamp_Other");
        saved.waiting.custom_events.0.push(CustomEvents { sender, events });
    }),
    ("nobody who begins anew", 2, |saved| {
        saved.machine.resets.0.insert(0, NOBODY);
        saved.machine.resets.0.push(ObjectNumber(0));
    }),
    ("two who are on nothing and are taken off", 2, |saved| {
        // Nothing else has them any more.
        let machine = &mut saved.machine;
        let first = machine.objects.iter().find(|object| object.variables.0.is_empty()).unwrap().clone();
        let alone = [NOBODY, ObjectNumber(NOBODY.0 + 1)];
        machine.objects.extend(alone.map(|number| scripts::Object { number, attached: None, ..first.clone() }));
        machine.unbindings.0.push(Unbinding { object: alone[0], stacks: 2 });
        machine.stacks[0].unbinds = alone[1];
    }),
    ("nobody who is taken off", 2, |saved| {
        saved.machine.unbindings.0.push(Unbinding { object: NOBODY, stacks: 1 });
        // One that does not stand still: what the original does without such a one is another matter.
        let stack = saved.machine.stacks.iter_mut().find(|stack| stack.freezing != Freezing::Done).unwrap();
        stack.unbinds = NOBODY;
    }),
];

#[test]
#[ignore = "needs the game's executable and scripts"]
fn damaged_wishes_do_the_same() {
    for (what, hears, damage) in DAMAGES {
        let mut game = game();
        let mut world = lamps(&mut game);
        listen(&mut world);
        world.send(NEXT, "OnText", &[Said::Text("text")], None);
        world.send(LAMP, "OnActivate", &[Said::Nothing, Said::Integer(1)], None);
        (0..2).for_each(|_| _ = world.both.frame(PLENTY, PLENTY));
        world.reset(LAMP);
        let [mut saved, _] = save(&mut world, what);
        assert!(!saved.machine.relays.0.is_empty() && !saved.waiting.custom_events.0.is_empty());
        damage(&mut saved);

        let (waiting, forms) = (OURS.with_borrow(|diary| diary.waiting.clone()), forms(&world));
        drop(world);
        let mut world = begin_again(&mut game, &forms, true);
        keep_waiting(&waiting);
        load(&mut world, &saved, what);
        save(&mut world, what);
        settle(&mut world);
        world.send(NEXT, "OnLoad", &[], None);
        let next = lamp(&world, NEXT);
        world.both.start(9, "Lamp", Some(next), "Blink", &[Argument::Text("x"), Argument::Integer(3)]);
        let events = settle(&mut world);
        world.compare(&[LAMP, NEXT], &["Lamp"], what);
        // The function for both tells who it is from.
        let heard = events.iter().filter(|event| event.contains("Tell [") && event.contains('<')).count();
        assert_eq!(heard, hears, "{what}: {events:#?}");
    }
}

/// A plugin has one more script for a thing than when the game was saved. It begins before all that waits in the save.
#[test]
#[ignore = "needs the game's executable and scripts"]
fn a_new_script_begins_first() {
    let what = "one more script";
    let mut game = game();
    let mut world = lamps(&mut game);
    world.send(LAMP, "OnActivate", &[Said::Nothing, Said::Integer(1)], None);
    let [saved, _] = save(&mut world, what);
    assert_eq!(saved.machine.errands.0.len(), 1);
    let mut forms = forms(&world);
    let (_, scripts) = forms.iter_mut().find(|(form, _)| *form == NEXT).unwrap();
    scripts.push(script("Switch", Change::New, vec![property("Count", Change::New, Value::Integer(3))]));

    drop(world);
    let mut world = begin_again(&mut game, &forms, false);
    load(&mut world, &saved, what);
    save(&mut world, what);
    let events = settle(&mut world);
    world.compare(&[LAMP, NEXT], &lamps::SCRIPTS, what);
    let place = |text| events.iter().position(|event| event.contains(text)).unwrap();
    assert!(place("Tell switch 3") < place("Ask activated"), "{events:?}");
}

/// Who listened before loading still does, if the save says nothing about the same things.
#[test]
#[ignore = "needs the game's executable and scripts"]
fn who_listened_before_loading_still_does() {
    let mut game = game();
    let mut world = lamps(&mut game);
    listen(&mut world);
    let [mut saved, _] = save(&mut world, "two lamps");
    let relays = mem::take(&mut saved.machine.relays);
    load(&mut world, &saved, "a save without listeners of events");
    let [_, ours] = save(&mut world, "listeners from before");
    assert_eq!(ours.machine.relays.0.len(), relays.0.len());
    assert_eq!(ours.waiting.custom_events.0.len(), 1);
}
