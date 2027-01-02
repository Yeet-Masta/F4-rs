//! From the first property to the last event.

use f4_forms::script::{Change, Value};
use f4_oracle::game::game;

use super::{
    both::Argument,
    deeds::OURS,
    forms::{form, object, property, script},
    lamps,
    play::{PLENTY, Play, base_of, things},
    world::{ALIAS, BASE_FORM, PERSON, QUEST, REFERENCE, Said, World},
};

/// Runs frames until nobody can go on, and ends all waits. Returns what happened.
fn settle(world: &mut World<'_>) -> Vec<String> {
    let mut events = Vec::new();
    for _ in 0..12 {
        events.extend(world.both.frame(PLENTY, PLENTY).events);
        for stack in OURS.with_borrow(|diary| diary.waiting.clone()) {
            world.both.end_wait(stack, Argument::Integer(5));
        }
    }
    events
}

#[test]
#[ignore = "needs the game's executable and scripts"]
fn a_lamp_gets_its_properties_and_is_lit() {
    let mut game = game();
    let mut world = World::new(&mut game, lamps::files());
    let [lamp, next, person] = [0x1000 | REFERENCE, 0x1100 | REFERENCE, 0x1200 | PERSON].map(form);
    // Otherwise the property that is set first decides which scripts of the game they get.
    for thing in [lamp, next, person] {
        world.both.object("ObjectReference", Some(thing.0));
    }
    world.load(next, vec![script("Lamp", Change::New, Vec::new())]);
    world.attach(next);
    let base = vec![
        property("Level", Change::New, Value::Integer(20)),
        property("Label", Change::New, Value::Text("base".into())),
        property("Tuned", Change::New, Value::Integer(6)),
    ];
    world.load(base_of(lamp), vec![script("Lamp", Change::New, base)]);
    let pair = Value::Struct(vec![
        property("x", Change::New, Value::Integer(1)),
        property("who", Change::New, object(person)),
        property("gone", Change::New, Value::Integer(1)),
    ]);
    let own = vec![
        property("Level", Change::Edited, Value::Integer(30)),
        property("Next", Change::New, object(next)),
        property("Owner", Change::New, object(person)),
        property("Friends", Change::New, Value::List(vec![object(next), Value::Object(None), object(lamp)])),
        property("Pair", Change::New, pair.clone()),
        property("Pairs", Change::New, Value::List(vec![pair])),
        property("Kind", Change::New, Value::Integer(8)),
        // None of these works.
        property("Size", Change::New, Value::Integer(8)),
        property("Any", Change::New, Value::Integer(8)),
        property("Steps", Change::New, Value::List(vec![Value::Number(1.0)])),
        property("Visits", Change::New, Value::Integer(8)),
        property("Nothing", Change::New, Value::Integer(8)),
    ];
    world.load(lamp, vec![script("Lamp", Change::Edited, own)]);
    world.attach(lamp);
    // It waits for both the function that sets a property and `OnInit`.
    world.send(lamp, "OnActivate", &[Said::Nothing, Said::Integer(1)], None);
    world.compare(&[lamp, next], &["Lamp"], "the start");
    let events = settle(&mut world);
    world.compare(&[lamp, next], &["Lamp"], "the end");
    let told: Vec<_> = events.iter().map(|event| event.split_once(": ").unwrap().1).collect();
    let about_the_lamp =
        ["Tell tuned 6", "Tell help 6", "Tell init 30", "Ask base 6", "Tell none 8", "Ask activated 1", "Tell after 8"];
    let mut told = told.into_iter();
    for wanted in about_the_lamp {
        assert!(told.any(|one| one == wanted), "{wanted} is missing in {events:#?}");
    }
}

#[test]
#[ignore = "needs the game's executable and scripts"]
fn what_cannot_be_there_is_in_the_log() {
    let mut game = game();
    let mut world = World::new(&mut game, lamps::files());
    let [lamp, quest, alias, plain] =
        [0x1000 | REFERENCE, 0x1100 | QUEST, 0x1200 | ALIAS, 0x1300 | BASE_FORM].map(form);
    let of = |name| vec![script(name, Change::New, Vec::new())];
    for (thing, name) in [(lamp, "Lost"), (lamp, "Guard"), (lamp, "Nowhere"), (quest, "Lamp"), (plain, "Lamp")] {
        world.load(thing, of(name));
        world.attach(thing);
        let log = world.both.logs(name);
        log.1.unwrap();
        assert!(world.script(thing, name).is_none());
    }
    world.load(alias, of("Guard"));
    settle(&mut world);
    assert!(world.script(alias, "Guard").is_some());

    // An alias that nobody knows enough about gets another try, and then the log says what is wrong.
    let unclear = form(0x1400 | 0b1_0000);
    world.hold();
    world.load(unclear, of("Guard"));
    world.fill();
    settle(&mut world);
}

/// A property does not get a script whose variables never change, unless it asks for exactly that class.
#[test]
#[ignore = "needs the game's executable and scripts"]
fn constant_scripts_are_not_taken_for_others() {
    let mut game = game();
    let mut world = World::new(&mut game, lamps::files());
    let [lamp, other] = [0x1000 | REFERENCE, 0x1100 | REFERENCE].map(form);
    world.load(other, vec![script("Constant", Change::New, Vec::new())]);
    world.attach(other);
    assert!(world.script(other, "Constant").is_some() && world.script(other, "ObjectReference").is_none());
    let friends = vec![property("Friends", Change::New, Value::List(vec![object(other)]))];
    world.load(lamp, vec![script("Lamp", Change::New, friends)]);
    world.attach(lamp);
    settle(&mut world);
    world.compare(&[lamp, other], &["Lamp", "Constant", "ObjectReference"], "the end");
    assert!(world.script(other, "ObjectReference").is_some());
}

#[test]
#[ignore = "needs the game's executable and scripts"]
fn all_properties_are_set_before_a_script_begins() {
    let mut game = game();
    let mut world = World::new(&mut game, lamps::files());
    let thing = form(0x1000 | REFERENCE);
    // The same value, as the original has no fixed order for them.
    let properties = ["First", "Second"].map(|name| property(name, Change::New, Value::Integer(3)));
    world.load(thing, vec![script("Slow", Change::New, properties.into())]);
    world.attach(thing);
    let mut events = Vec::new();
    for _ in 0..3 {
        // Only one ends its wait at a time, so the other one is late.
        for _ in 0..4 {
            events.extend(world.both.frame(PLENTY, PLENTY).events);
        }
        if let Some(stack) = OURS.with_borrow(|diary| diary.waiting.first().copied()) {
            world.both.end_wait(stack, Argument::Integer(5));
        }
    }
    world.compare(&[thing], &["Slow"], "the end");
    let begins: Vec<_> = events.iter().filter(|event| event.contains("begins")).collect();
    assert!(matches!(begins[..], [one] if one.ends_with("Tell begins 6")), "{events:?}");
}

#[test]
#[ignore = "needs the game's executable and scripts"]
fn a_script_that_waits_for_its_properties_is_not_given_others() {
    let mut game = game();
    let mut world = World::new(&mut game, lamps::files());
    let lamp = form(0x1000 | REFERENCE);
    world.hold();
    // What is wrong with a variable that never changes is said each time that somebody looks.
    let wrong = vec![property("Kind", Change::New, Value::Number(0.5))];
    world.load(lamp, vec![script("Lamp", Change::New, wrong)]);
    world.attach(lamp);
    world.attach(lamp);
    let (ours, same) = world.both.logs("while it waits");
    same.unwrap();
    assert!(ours.is_empty(), "{ours:?}");
    world.fill();
    settle(&mut world);
}

#[test]
#[ignore = "needs the game's executable and scripts"]
fn who_still_has_something_to_do_stays() {
    let mut game = game();
    let mut world = World::new(&mut game, lamps::files());
    let [lamp, next, late] = [0x1000 | REFERENCE, 0x1100 | REFERENCE, 0x1200 | REFERENCE].map(form);
    world.load(next, vec![script("Lamp", Change::New, Vec::new())]);
    world.attach(next);
    world.load(lamp, vec![script("Lamp", Change::New, vec![property("Next", Change::New, object(next))])]);
    world.attach(lamp);
    settle(&mut world);
    let listener = world.script(lamp, "Lamp");
    world.both.start(1, "Lamp", listener, "Listen", &[Argument::Text("x"), Argument::Integer(0)]);
    settle(&mut world);

    // Nothing has it any more but what it listens to.
    world.take_off(lamp);
    settle(&mut world);
    assert!(world.script(lamp, "Lamp").is_none());
    world.send(next, "OnLoad", &[], None);
    let events = settle(&mut world);
    assert_eq!(events.len(), 1, "{events:?}");

    // And here, nothing but that it waits for its properties.
    world.hold();
    world.load(late, vec![script("Lamp", Change::New, vec![property("Level", Change::New, Value::Integer(30))])]);
    world.attach(late);
    world.take_off(late);
    settle(&mut world);
    world.fill();
    let events = settle(&mut world);
    assert!(events.iter().any(|event| event.ends_with("Tell init 30")), "{events:?}");
}

/// Persons have an event that all references have, too. Those who listen have the function for references.
#[test]
#[ignore = "needs the game's executable and scripts"]
fn events_belong_to_the_first_class_that_has_them() {
    let mut game = game();
    let mut world = World::new(&mut game, lamps::files());
    let [lamp, person] = [0x1000 | REFERENCE, 0x1100 | PERSON].map(form);
    world.load(person, vec![script("Lamp", Change::New, Vec::new())]);
    world.attach(person);
    let next = vec![property("Next", Change::New, object(person))];
    world.load(lamp, vec![script("Lamp", Change::New, next)]);
    world.attach(lamp);
    settle(&mut world);
    let listener = world.script(lamp, "Lamp");
    world.both.start(1, "Lamp", listener, "Listen", &[Argument::Text("x"), Argument::Integer(0)]);
    settle(&mut world);
    world.send(person, "OnLoad", &[], None);
    let events = settle(&mut world);
    assert_eq!(events.len(), 1, "{events:?}");
}

#[test]
#[ignore = "needs the game's executable and scripts"]
fn who_listens_to_an_item_listens_to_it_elsewhere() {
    let mut game = game();
    let mut world = World::new(&mut game, lamps::files());
    let [lamp, next, elsewhere] = [0x1000 | REFERENCE, 0x1100 | REFERENCE, 0x1200 | REFERENCE].map(form);
    for (thing, next) in [(next, Value::Object(None)), (elsewhere, Value::Object(None)), (lamp, object(next))] {
        world.load(thing, vec![script("Lamp", Change::New, vec![property("Next", Change::New, next)])]);
        world.attach(thing);
    }
    settle(&mut world);
    let listener = world.script(lamp, "Lamp");
    world.both.start(1, "Lamp", listener, "Listen", &[Argument::Text("x"), Argument::Integer(0)]);
    settle(&mut world);
    world.move_scripts(next, elsewhere);
    world.compare(&[lamp, next, elsewhere], &["Lamp"], "the move");
    for (thing, wanted) in [(next, 0), (elsewhere, 1)] {
        world.send(thing, "OnLoad", &[], None);
        let events = settle(&mut world);
        // The lamp itself does nothing then.
        assert_eq!(events.len(), wanted, "{events:?}");
    }
    let moved = world.script(elsewhere, "Lamp");
    world.both.start(2, "Lamp", moved, "Blink", &[Argument::Text("x"), Argument::Integer(3)]);
    let events = settle(&mut world);
    assert!(events.iter().any(|event| event.to_lowercase().ends_with("tell [3, \"x\"] 2")), "{events:?}");
}

#[test]
#[ignore = "needs the game's executable and scripts"]
fn many_listen_to_one() {
    let mut game = game();
    let mut world = World::new(&mut game, lamps::files());
    let things = things();
    for &thing in &things {
        let next = vec![property("Next", Change::New, object(things[0]))];
        world.load(thing, vec![script("Lamp", Change::New, next)]);
    }
    // The first one is the next of all, so it has to be there.
    things.iter().for_each(|&thing| world.attach(thing));
    settle(&mut world);
    for (index, &thing) in things.iter().enumerate() {
        let lamp = world.script(thing, "Lamp");
        world.both.start(index as u32, "Lamp", lamp, "Listen", &[Argument::Text("x"), Argument::Integer(0)]);
    }
    settle(&mut world);
    for event in ["OnLoad", "OnActivate"] {
        let said = [Said::Nothing, Said::Integer(3)];
        world.send(things[0], event, &said[..if event == "OnLoad" { 0 } else { 2 }], None);
        // The original tells those who listen in the order of their places in memory.
        let events = (0..4).flat_map(|_| world.frame_in_any_order(PLENTY, PLENTY));
        let heard = events.filter(|event| event.starts_with("Tell [")).count();
        assert!(heard >= things.len(), "only {heard} have heard of {event}");
        world.compare(&things, &["Lamp"], event);
    }
}

/// Plays one game for 60 frames. Returns what happened.
fn play(seed: u32) -> Vec<String> {
    let mut game = game();
    let mut play = Play::begin(&mut game, seed);
    (0..60).flat_map(|frame| play.frame(&format!("frame {frame} of {seed}"))).collect()
}

#[test]
#[ignore = "needs the game's executable and scripts"]
fn any_life_is_the_same() {
    // For more of them, and for others.
    let number = |name, usual| std::env::var(name).map_or(usual, |number| number.parse().unwrap());
    let (first, games) = (number("F4_FIRST_GAME", 1), number("F4_GAMES", 60));
    let events: Vec<_> = (first..first + games).flat_map(play).collect();
    // Something of each kind happens, and not just once.
    let told = [
        "tell init",
        "tell tuned",
        "tell heavy",
        "ask activated",
        "wait text",
        "tell broken now",
        "tell on now",
        "wait switch",
        "tell constant",
        "tell [lamp",
        "tell [objectreference",
        "tell heavy blink",
        "tell someone",
    ];
    for start in told {
        let count = events.iter().filter(|event| event.to_lowercase().contains(start)).count();
        println!("{start}: {count}");
        assert!(count > 3, "{start} happened {count} times");
    }
}
