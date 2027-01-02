//! Games that are made up at random: things get scripts, listen to each other, begin anew and move.

use f4_core::random::Random;
use f4_forms::{
    FormId,
    script::{Change, Property, Script, Value},
};
use f4_oracle::game::Game;
use f4_script::Handle;

use super::{
    both::Argument,
    deeds::OURS,
    forms::{form, object, property, script},
    lamps,
    world::{BASE_FORM, PERSON, REFERENCE, Said, World},
};

/// More milliseconds than anything needs.
pub const PLENTY: f32 = 1e6;

/// The references of a test.
pub fn things() -> Vec<FormId> {
    let number = |index: u32| 0x1000 + index * 0x100;
    (0..6).map(|index| form(number(index) | if index % 3 == 2 { PERSON } else { REFERENCE })).collect()
}

/// The form that a reference is one of.
pub fn base_of(thing: FormId) -> FormId {
    FormId(thing.0 & !0xff | 0x80_0000 | BASE_FORM)
}

/// A game that is made up while it is played.
pub struct Play<'g> {
    pub world: World<'g>,
    pub plan: Plan,
}

/// What a made-up game remembers. It stays the same if the game goes on in other machines.
pub struct Plan {
    pub random: Random,
    pub things: Vec<FormId>,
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
    pub has_moved: bool,
    calls: u32,
}

impl<'g> Play<'g> {
    /// A game with a few things. Most have scripts.
    pub fn begin(game: &'g mut Game, seed: u32) -> Self {
        let mut world = World::new(game, lamps::files());
        let things = things();
        for &thing in &things {
            world.both.object("ObjectReference", Some(thing.0));
        }
        let plan = Plan {
            random: Random::new(seed),
            things: things.clone(),
            complete: Vec::new(),
            next: things[0],
            sources: Vec::new(),
            has_moved: false,
            calls: 0,
        };
        let mut play = Self { world, plan };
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
        play
    }

    /// Lets something happen, and then a frame go by. Returns what the scripts did, which is the same in both machines.
    pub fn frame(&mut self, what: &str) -> Vec<String> {
        for _ in 0..self.below(6) {
            self.step();
        }
        // In between, it would matter that the original looks at the clock once more.
        let budget = self.pick(&[0.0, PLENTY]);
        let events = self.world.both.frame(budget, budget).events;
        self.world.compare(&self.plan.things, &lamps::SCRIPTS, what);
        events
    }

    pub fn below(&mut self, limit: usize) -> usize {
        self.plan.random.below(limit as u32) as usize
    }

    pub fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }

    fn change(&mut self) -> Change {
        self.pick(&[Change::New, Change::Edited, Change::Edited, Change::Inherited, Change::Removed])
    }

    /// A value, which fits the property most of the time.
    fn value(&mut self, name: &str) -> Value {
        let thing = object(self.plan.things[self.plan.random.below(6) as usize]);
        let number = self.below(50) as i32;
        let wrong = self.below(12) == 0;
        match name {
            _ if wrong => Value::Number(0.5),
            "Next" => object(self.plan.next),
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
                    "who" => object(self.pick(&self.plan.things.clone())),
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
        let index = self.plan.things.iter().position(|&other| other == thing).unwrap();
        self.plan.next = self.plan.things[(index + 1) % self.plan.things.len()];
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

    /// Lets one thing happen.
    pub fn step(&mut self) {
        let is_heard = self.below(2) == 0 && !self.plan.sources.is_empty();
        let thing = self.pick(&if is_heard { self.plan.sources.clone() } else { self.plan.things.clone() });
        match self.below(16) {
            0 | 1 if self.plan.complete.contains(&thing) => {}
            0 | 1 => self.give(thing),
            2 | 3 => {
                let who = self.pick(&self.plan.things.clone());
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
                self.plan.complete.push(thing);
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
                if self.plan.has_moved && function.starts_with("Listen") {
                    return;
                }
                if function.starts_with("Listen") {
                    self.look_at(thing);
                    self.plan.sources.push(self.plan.next);
                }
                self.plan.calls += 1;
                let arguments = [Argument::Text("someone"), Argument::Integer(self.below(9) as i32)];
                self.world.both.start(self.plan.calls, class, Some(lamp), function, &arguments);
            }
            14 => {
                let to = self.pick(&self.plan.things.clone());
                if to != thing && self.plan.sources.is_empty() {
                    self.world.move_scripts(thing, to);
                    self.plan.complete.extend([thing, to]);
                    self.plan.has_moved = true;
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
