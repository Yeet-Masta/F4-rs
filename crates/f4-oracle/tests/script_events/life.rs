//! From the first property to the last event.

use f4_core::random::Random;
use f4_forms::{
    FormId,
    script::{Change, Property, Script, Value},
};
use f4_oracle::game::game;
use f4_script::Handle;

use super::{
    both::Argument,
    deeds::OURS,
    forms::{form, object, property, script},
    lamps,
    world::{ALIAS, BASE_FORM, PERSON, QUEST, REFERENCE, Said, World},
};

/// More milliseconds than anything needs.
const PLENTY: f32 = 1e6;

/// The references of a test.
fn things() -> Vec<FormId> {
    let number = |index: u32| 0x1000 + index * 0x100;
    (0..6).map(|index| form(number(index) | if index % 3 == 2 { PERSON } else { REFERENCE })).collect()
}

/// The form that a reference is one of.
fn base_of(thing: FormId) -> FormId {
    FormId(thing.0 & !0xff | 0x80_0000 | BASE_FORM)
}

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

/// Makes up games.
struct Play<'a, 'g> {
    world: &'a mut World<'g>,
    random: Random,
    things: Vec<FormId>,
    /// Those that get no more scripts. If their scripts have moved, they would get several at once, which has no fixed
    /// order in the original. If they begin anew, it would matter when the original looks at what forms say, which never
    /// changes in the game.
    complete: Vec<FormId>,
    /// The one whose lamp is the next of those that get something now. Every lamp is the next of only one, as the
    /// original tells those who listen to the same in the order of their places in memory.
    next: FormId,
    /// Those that somebody may listen to.
    sources: Vec<FormId>,
    /// Whether scripts have moved. Then nobody begins to listen, and the other way round, as several could listen to one.
    has_moved: bool,
    calls: u32,
}

impl Play<'_, '_> {
    fn below(&mut self, limit: usize) -> usize {
        self.random.below(limit as u32) as usize
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }

    fn change(&mut self) -> Change {
        self.pick(&[Change::New, Change::Edited, Change::Edited, Change::Inherited, Change::Removed])
    }

    /// A value, which fits the property most of the time.
    fn value(&mut self, name: &str) -> Value {
        let thing = object(self.things[self.random.below(6) as usize]);
        let number = self.below(50) as i32;
        let wrong = self.below(12) == 0;
        match name {
            _ if wrong => Value::Number(0.5),
            "Next" => object(self.next),
            "Owner" | "Target" => {
                if number == 0 {
                    Value::Object(None)
                } else {
                    thing
                }
            }
            "Steps" => Value::List((0..=number % 4).map(Value::Integer).collect()),
            "Friends" => Value::List(vec![thing, Value::Object(None)]),
            "Pair" => self.pair(),
            "Pairs" => Value::List(vec![self.pair(), self.pair()]),
            "Label" => Value::Text(["one", "two", ""][number as usize % 3].into()),
            "Size" => Value::Number(number as f32 / 4.0),
            "Lit" => Value::Bool(number % 2 == 0),
            _ => Value::Integer(number),
        }
    }

    fn pair(&mut self) -> Value {
        if self.below(10) == 0 {
            // Alone, as the original stops at such a member, and has no fixed order for them.
            return Value::Struct(vec![property("who", Change::New, Value::Integer(1))]);
        }
        let mut members = Vec::new();
        for name in ["x", "who", "f", "gone"] {
            if self.below(3) > 0 {
                let value = match name {
                    "who" => object(self.pick(&self.things.clone())),
                    "f" => Value::Number(2.5),
                    _ => Value::Integer(self.below(9) as i32),
                };
                members.push(property(name, Change::New, value));
            }
        }
        Value::Struct(members)
    }

    fn properties(&mut self) -> Vec<Property> {
        const NAMES: [&str; 18] = [
            "Level", "Owner", "Next", "Steps", "Friends", "Pair", "Pairs", "Label", "Size", "Lit", "Any", "Kind",
            "Visits", "Tuned", "Weight", "Metal", "Count", "Target",
        ];
        let mut properties = Vec::new();
        for name in NAMES {
            if self.below(3) == 0 || name == "Next" && self.below(4) > 0 {
                let (change, value) = (self.change(), self.value(name));
                properties.push(property(name, change, value));
            }
        }
        properties
    }

    fn some_script(&mut self, name: &str) -> Script {
        let (change, properties) = (self.change(), self.properties());
        script(name, change, properties)
    }

    /// Makes things up for this one from now on.
    fn look_at(&mut self, thing: FormId) {
        let index = self.things.iter().position(|&other| other == thing).unwrap();
        self.next = self.things[(index + 1) % self.things.len()];
    }

    /// Gives a thing one more script, or other values for one that it has.
    fn give(&mut self, thing: FormId) {
        self.look_at(thing);
        let name = self.pick(&["Lamp", "Lamp", "Heavy", "Switch", "Constant", "Lost"]);
        let new = self.some_script(name);
        let holds = self.below(4) == 0;
        if holds {
            self.world.hold();
        }
        self.world.load(thing, vec![new]);
        self.world.attach(thing);
        if holds {
            if self.below(2) == 0 {
                self.world.attach(thing);
            }
            self.world.fill();
        }
    }

    fn step(&mut self) {
        let is_heard = self.below(2) == 0 && !self.sources.is_empty();
        let thing = self.pick(&if is_heard { self.sources.clone() } else { self.things.clone() });
        match self.below(16) {
            0 | 1 if self.complete.contains(&thing) => {}
            0 | 1 => self.give(thing),
            2 | 3 => {
                let who = self.pick(&self.things.clone());
                // It can have moved to another thing.
                let is_there = self.below(2) == 0 && self.world.script(who, "ObjectReference").is_some();
                let thing_said = Said::Thing(Handle::Form(who), "ObjectReference");
                let who = if is_there { thing_said } else { Said::Nothing };
                let wanted = self.pick(&[None, None, Some("Lamp"), Some("Switch")]);
                let number = self.below(9) as i32;
                self.world.send(thing, "OnActivate", &[who, Said::Integer(number)], wanted);
            }
            4 => self.world.send(thing, "OnLoad", &[], None),
            5 => self.world.send(thing, "OnText", &[Said::Text("text")], None),
            // These have what the functions do not take.
            6 => self.world.send(thing, "OnText", &[Said::Integer(1)], None),
            7 => self.world.send(thing, "OnDeath", &[Said::Integer(1)], None),
            8 => {
                self.complete.push(thing);
                self.world.reset(thing);
            }
            9..=13 => {
                let class = if self.world.script(thing, "Lamp").is_some() { "Lamp" } else { "Heavy" };
                let function = if is_heard {
                    self.pick(&["Blink", "Blink", "Blink", "BlinkEmpty"])
                } else {
                    self.pick(&["Listen", "Listen", "ListenAgain", "ListenToNobody", "Forget", "ForgetAll", "Ring"])
                };
                // A call from outside finds the first script that fits, and the other one would listen as well.
                let Some(lamp) = self.world.script(thing, class) else { return };
                if self.world.both.machine.objects_on(Handle::Form(thing)).iter().any(|&other| {
                    other != lamp.ours
                        && self
                            .world
                            .both
                            .machine
                            .class_of(other)
                            .is_some_and(|name| ["Lamp", "Heavy"].iter().any(|one| name.eq_ignore_ascii_case(one)))
                }) {
                    return;
                }
                if self.has_moved && function.starts_with("Listen") {
                    return;
                }
                if function.starts_with("Listen") {
                    self.look_at(thing);
                    self.sources.push(self.next);
                }
                self.calls += 1;
                let arguments = [Argument::Text("someone"), Argument::Integer(self.below(9) as i32)];
                self.world.both.start(self.calls, class, Some(lamp), function, &arguments);
            }
            14 => {
                let to = self.pick(&self.things.clone());
                if to != thing && self.sources.is_empty() {
                    self.world.move_scripts(thing, to);
                    self.complete.extend([thing, to]);
                    self.has_moved = true;
                    // Otherwise the property that is set first decides which one it gets.
                    self.world.both.object("ObjectReference", Some(thing.0));
                }
            }
            _ => {
                if let Some(stack) = OURS.with_borrow(|diary| diary.waiting.first().copied()) {
                    self.world.both.end_wait(stack, Argument::Integer(4));
                }
            }
        }
    }
}

/// Plays one game for 60 frames. Returns what happened.
fn play(seed: u32) -> Vec<String> {
    let mut game = game();
    let mut world = World::new(&mut game, lamps::files());
    let things = things();
    for &thing in &things {
        world.both.object("ObjectReference", Some(thing.0));
    }
    let mut play = Play {
        world: &mut world,
        random: Random::new(seed),
        things: things.clone(),
        complete: Vec::new(),
        next: things[0],
        sources: Vec::new(),
        has_moved: false,
        calls: 0,
    };
    // The next of each is there first.
    for &thing in things.iter().rev() {
        play.look_at(thing);
        if play.below(4) > 0 {
            let name = play.pick(&["Lamp", "Lamp", "Heavy", "Switch"]);
            let script = play.some_script(name);
            play.world.load(base_of(thing), vec![script]);
        }
        play.world.attach(thing);
    }
    play.world.both.set_tick(1);
    let mut events = Vec::new();
    for frame in 0..60 {
        for _ in 0..play.below(6) {
            play.step();
        }
        // In between, it would matter that the original looks at the clock once more.
        let budget = play.pick(&[0.0, PLENTY]);
        events.extend(play.world.both.frame(budget, budget).events);
        play.world.compare(&things, &lamps::SCRIPTS, &format!("frame {frame} of {seed}"));
    }
    events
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
