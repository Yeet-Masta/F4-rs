//! One person who does any procedure, so that a whole package runs from its first step to its last.
//!
//! [`State`] is what is remembered of any procedure. [`Doer`] is a person with their package: it implements
//! [`Performer`] and [`Keeper`](super::saves::Keeper), so [`go_on`](super::go_on), saves and [the places](super::live::loading::Whereabouts) of those who are loaded work with it.
//!
//! The running game only has to implement two things: [`World`] for everything around the person, and [`Somebody`] for
//! the person, which is made of a few traits by what they are about. What a person does without an answer is one list of
//! [`Deed`]s. All procedures ask for ways in one form, the [`Journey`].
//!
//! The traits of the single procedures, such as [`Handler`](super::use_object::activation::Handler), say what each of
//! them needs. They are answered here, and nobody else has to implement them but tests.

mod deeds;
mod doing;
mod journey;
mod limbs;
mod person;
mod saves;

use f4_core::random::Random;
use f4_forms::{
    Link,
    condition::Conditions,
    keyword::Action as IdleAction,
    list::FormList,
    package::{Package, PackageTarget, Procedure, ProcedureName, TargetChoice},
    quest::Quest,
};
use f4_world::ReferenceKey;

pub use self::{
    deeds::{Deed, Warp},
    doing::Stay,
    journey::{Journey, Leads},
    person::{Errand, Facts, Found, Hands, Legs, Magic, Mind, Seats, Settings, Somebody, Speech, World},
    saves::{Archive, Saver},
};
use self::{
    doing::{Doing, NO_INPUTS, Patrolling},
    limbs::Limbs,
};
use super::{
    Outcome, Performer, Turn,
    behavior::{Person, Request},
    guard::{
        self,
        flee::{Flee, Runner},
        flight::{Flyer, Hover, Orbit},
        grab::Grab,
        stay_away::StayAway,
        watch::{self, Guard, KeepAnEyeOn},
    },
    live::{
        self,
        idle_marker::AtMarker,
        meal::{Food, Meal, Wanted},
        rest::Rest,
        sandbox::{self, Sandbox},
    },
    simple::{self, HoldPosition, Wait},
    use_object::{
        activation::{self, Activation, Goal},
        attention::Gaze,
        doors::{self, DoorRound},
        idles::Performance,
        magic::Casting,
        search::Search,
        taking::Taking,
        weapon::Armed,
    },
    walk::{
        escort::{self, Escort, Targets},
        follow::{self, Follow},
        order::{Curves, WayKey},
        patrol::{self, Patrol, Patroller},
        travel::{self, Travel},
        wander::{self, Wander},
    },
};
use crate::{
    conversation::steps::{SayStep, SeekTalk, TalkStep, orders::SayOrders},
    life::Weapon,
    packages::{
        choose::Closeness,
        inputs::{Inputs, Value},
        places::{Area, Finder},
        rules::flags::{Flags, Manner},
    },
};

/// What is remembered while somebody uses an object.
pub type Usage = Activation<WayKey>;

/// What is remembered of a procedure while somebody does it.
#[derive(Clone, Debug, PartialEq)]
#[expect(missing_docs, reason = "the names are those of the procedures")]
pub enum State {
    Acquire(Taking<WayKey>),
    Activate {
        /// The number of the input that says what they use. Saves have it.
        input: Option<u8>,
        /// How far they are with it.
        usage: Usage,
    },
    Dialogue(TalkStep),
    DialogueActivate(SeekTalk),
    Done,
    Eat(Meal),
    Escort(Escort),
    Find(Search),
    Flee(Flee<Travel>),
    FlightGrab(Grab),
    Follow(Box<Follow>),
    Guard(Guard),
    Headtrack(Gaze),
    HoldPosition(HoldPosition),
    Hover(Hover),
    KeepAnEyeOn(KeepAnEyeOn),
    LockUnlock(DoorRound),
    Orbit(Orbit),
    Patrol(Box<Patrol>, Box<Stay>),
    PlayIdle(Performance),
    Sandbox(Box<Sandbox<WayKey, Usage, Wander>>),
    Say(SayStep),
    SitSleep(Rest<WayKey, Usage>),
    StayAway(StayAway),
    Travel(Travel),
    UseIdleMarker(AtMarker<WayKey>),
    UseMagic(Casting<Travel>),
    UseWeapon(Armed<Travel>),
    Wait(Wait),
    Wander(Wander),
    /// People who range around a leader, or do something that the game does not know. They do nothing yet.
    Range,
}

/// What somebody does now: a package, and what the game knows of it besides.
#[derive(Clone, Copy, Debug)]
pub struct Duty<'a> {
    /// The package.
    pub package: &'a Package,
    /// Whether it is one that the game made to let them flee.
    pub flees_for_game: bool,
    /// Whether it is one that the game made to let them follow somebody whom they protect.
    pub protects_leader: bool,
}

impl<'a> From<&'a Package> for Duty<'a> {
    /// A package of a plugin.
    fn from(package: &'a Package) -> Self {
        Self { package, flees_for_game: false, protects_leader: false }
    }
}

/// A person with their package, who does the steps of it.
pub struct Doer<'a, W, P> {
    /// The person.
    pub me: ReferenceKey,
    /// Everything around them.
    pub world: &'a W,
    /// What they know, do and have.
    pub person: &'a mut P,
    /// What they do.
    pub duty: Duty<'a>,
    /// The inputs of the package, as they are for this person.
    pub inputs: &'a mut Inputs,
    /// How many seconds the frame took.
    pub seconds: f32,
    /// All settings.
    pub settings: &'a Settings,
    /// Whether conditions of steps are true. They are about the person, who is also their target, in the scope of the
    /// package.
    pub conditions: &'a mut dyn FnMut(&Conditions) -> bool,
}

impl<'a, W: World, P: Somebody> Doer<'a, W, P> {
    fn quest(&self) -> Option<Link<Quest>> {
        self.duty.package.quest
    }

    /// The person without the inputs of a procedure.
    fn limbs(&mut self) -> Limbs<'_, W, P> {
        Limbs {
            me: self.me,
            world: self.world,
            person: self.person,
            settings: self.settings,
            record_flags: Flags::from_bits_retain(self.duty.package.flags),
        }
    }

    /// The person with the inputs of a procedure.
    fn doing<'b>(&'b mut self, procedure: &'b Procedure) -> Doing<'b, W, P> {
        let quest = self.quest();
        Doing {
            limbs: Limbs {
                me: self.me,
                world: self.world,
                person: self.person,
                settings: self.settings,
                record_flags: Flags::from_bits_retain(self.duty.package.flags),
            },
            inputs: self.inputs,
            procedure,
            quest,
            seconds: self.seconds,
        }
    }

    /// Does a procedure that guards, flees or flies: those are told their inputs in another form than what they do.
    fn with_given<R>(
        &mut self,
        procedure: &Procedure,
        action: impl FnOnce(&mut guard::Given<'_, W>, &mut Limbs<'_, W, P>) -> R,
    ) -> R {
        let finder = Finder {
            person: self.me,
            quest: self.quest(),
            inputs: NO_INPUTS,
            world: self.world,
            nearness: &self.settings.nearness,
        };
        let mut limbs = Limbs {
            me: self.me,
            world: self.world,
            person: self.person,
            settings: self.settings,
            record_flags: Flags::from_bits_retain(self.duty.package.flags),
        };
        action(&mut guard::Given { procedure, inputs: self.inputs, finder: &finder }, &mut limbs)
    }

    fn closeness(&self) -> Option<Closeness> {
        self.person.facts().closeness
    }

    fn flyer(&mut self) -> Flyer {
        let facts = self.person.facts();
        Flyer {
            closeness: facts.closeness.unwrap_or(Closeness::Low),
            flight: facts.flight,
            has_wings: facts.has_wings,
            can_fly: facts.can_fly,
            has_model: facts.has_model,
            is_busy: facts.is_busy,
            has_speed: self.person.manner().flags.contains(Flags::HAS_SPEED),
        }
    }

    fn runner(&self, closeness: Closeness) -> Runner {
        let facts = self.person.facts();
        Runner {
            closeness,
            seconds: self.seconds,
            interacting: facts.posture.interacting(),
            is_mounted: facts.is_mounted,
            is_overburdened: facts.is_overburdened,
            flees_for_game: self.duty.flees_for_game,
            is_persistent: facts.is_persistent,
            cannot_open_doors: facts.cannot_open_doors,
            body_radius: facts.body_radius,
        }
    }

    fn sentry(&self, closeness: Closeness) -> watch::Sentry {
        watch::Sentry { closeness, is_scene_busy: self.world.is_busy(), clock: self.person.facts().clock }
    }
}

impl<W: World, P: Somebody> Person for Doer<'_, W, P> {
    fn manner(&mut self) -> &mut Manner {
        self.person.manner_mut()
    }

    fn reconsider_combat(&mut self) {
        self.limbs().reconsider_combat();
    }

    fn is_fighting(&mut self) -> bool {
        self.limbs().is_fighting()
    }

    fn has_weapon_drawn(&self) -> bool {
        self.person.facts().weapon == Weapon::Out
    }

    fn follows_player(&mut self) -> bool {
        self.limbs().follows_player()
    }

    fn request(&mut self, request: Request) {
        self.limbs().request(request);
    }
}

impl<W: World, P: Somebody> Performer for Doer<'_, W, P> {
    type State = State;

    fn hold(&mut self, conditions: &Conditions) -> bool {
        (self.conditions)(conditions)
    }

    fn has_input(&mut self, input: u8) -> bool {
        let finder = Finder {
            person: self.me,
            quest: self.quest(),
            inputs: NO_INPUTS,
            world: self.world,
            nearness: &self.settings.nearness,
        };
        self.inputs.stands_for_something(input, &finder)
    }

    fn begin(&mut self, procedure: &Procedure) -> State {
        State::new(procedure)
    }

    fn go_on(&mut self, procedure: &Procedure, state: &mut State, turn: &mut Turn) -> Outcome {
        match state {
            State::Done => simple::be_done(turn),
            State::Wait(wait) => self.wait(wait, procedure),
            State::HoldPosition(hold) => self.hold_position(hold, procedure),
            State::Range => Outcome::Continues,
            State::Travel(travel) => self.travel(travel, procedure),
            State::Follow(follow) => self.follow(follow, procedure, turn),
            State::Escort(escort) => self.escort(escort, procedure),
            State::Patrol(patrol, stay) => self.patrol(patrol, stay, procedure, turn),
            State::Wander(wander) => self.wander(wander, procedure),
            State::Flee(_)
            | State::StayAway(_)
            | State::Guard(_)
            | State::KeepAnEyeOn(_)
            | State::Hover(_)
            | State::Orbit(_)
            | State::FlightGrab(_) => self.keep_watch(procedure, state, turn),
            State::Eat(_) | State::SitSleep(_) | State::UseIdleMarker(_) | State::Sandbox(_) => {
                self.spend_time(procedure, state)
            }
            State::Dialogue(talk) => self.person.talk(talk),
            State::DialogueActivate(seek) => self.seek_talk(seek, procedure),
            State::Say(say) => {
                let orders = SayOrders::new(procedure, self.inputs, &self.finder());
                self.person.say(say, &orders)
            }
            State::Acquire(_)
            | State::Activate { .. }
            | State::Find(_)
            | State::Headtrack(_)
            | State::LockUnlock(_)
            | State::PlayIdle(_)
            | State::UseMagic(_)
            | State::UseWeapon(_) => self.use_things(procedure, state, turn),
        }
    }

    fn stop(&mut self, state: State) {
        // No procedure looks at its inputs when it ends.
        let none = Procedure::default();
        let flees = self.duty.flees_for_game;
        match state {
            State::Done
            | State::Wait(_)
            | State::HoldPosition(_)
            | State::Range
            | State::Travel(_)
            | State::Wander(_)
            | State::Activate { .. }
            | State::Find(_)
            | State::LockUnlock(_)
            | State::Hover(_)
            | State::KeepAnEyeOn(_)
            | State::SitSleep(_)
            | State::Dialogue(_)
            | State::Say(_) => {}
            State::Follow(follow) => follow.stop(&mut self.limbs()),
            State::Escort(mut escort) => escort.stop(&mut self.limbs()),
            State::Patrol(mut patrol, mut stay) => {
                patrol.stop(&mut Patrolling { doing: &mut self.doing(&none), stay: &mut stay });
                patrol.route.give_back(&mut self.limbs());
                let mut patrolling = Patrolling { doing: &mut self.doing(&none), stay: &mut stay };
                patrolling.leave_marker();
            }
            State::Flee(flee) => flee.stop(&mut self.limbs()),
            State::StayAway(stay_away) => stay_away.stop(flees, &mut self.limbs()),
            State::Guard(guard) => guard.stop(&mut self.limbs()),
            State::Orbit(orbit) => {
                let flyer = self.flyer();
                orbit.stop(&flyer, &mut self.limbs());
            }
            State::FlightGrab(grab) => {
                let flyer = self.flyer();
                grab.stop(&flyer, &mut self.limbs());
            }
            State::Eat(meal) => meal.stop(&mut self.doing(&none)),
            State::UseIdleMarker(marker) => marker.stop(&mut self.doing(&none)),
            State::Sandbox(sandbox) => sandbox.stop(&mut self.doing(&none)),
            State::DialogueActivate(seek) => self.person.end_talk(&seek),
            State::Acquire(taking) => taking.stop(&mut self.doing(&none)),
            State::Headtrack(gaze) => gaze.stop(&mut self.doing(&none)),
            State::PlayIdle(performance) => performance.stop(&mut self.doing(&none)),
            State::UseMagic(casting) => casting.stop(&mut self.doing(&none)),
            State::UseWeapon(armed) => armed.stop(&mut self.doing(&none)),
        }
    }

    fn forget_sandbox_place(&mut self) {
        self.person.act(Deed::StayIn(None));
    }

    fn random(&mut self) -> &mut Random {
        self.person.random()
    }
}

impl State {
    /// Nothing of a procedure is done yet.
    fn new(procedure: &Procedure) -> Self {
        use ProcedureName as Name;

        let first = procedure.inputs.first().copied().flatten();
        let rest = |sleeps| {
            let target = first.map_or(live::Target::Chosen(None), live::Target::Input);
            Self::SitSleep(Rest::new(target, sleeps))
        };
        match procedure.name {
            None | Some(Name::Range) => Self::Range,
            Some(Name::Acquire) => Self::Acquire(Taking::default()),
            Some(Name::Activate) => Self::Activate { input: first, usage: Activation::new(Goal::Input(0)) },
            Some(Name::Dialogue) => Self::Dialogue(TalkStep::default()),
            Some(Name::DialogueActivate | Name::ForceGreet) => Self::DialogueActivate(SeekTalk::default()),
            Some(Name::Done) => Self::Done,
            Some(Name::Eat) => Self::Eat(Meal::default()),
            Some(Name::Escort) => Self::Escort(Escort::default()),
            Some(Name::Find) => Self::Find(Search::default()),
            Some(Name::Flee) => Self::Flee(Flee::default()),
            Some(Name::FlightGrab) => Self::FlightGrab(Grab::default()),
            Some(Name::Follow | Name::FollowTo | Name::Pursue) => Self::Follow(Box::default()),
            Some(Name::Guard | Name::GuardArea) => Self::Guard(Guard::default()),
            Some(Name::Headtrack) => Self::Headtrack(Gaze::default()),
            Some(Name::HoldPosition) => Self::HoldPosition(HoldPosition::default()),
            Some(Name::Hover) => Self::Hover(Hover::default()),
            Some(Name::KeepAnEyeOn) => Self::KeepAnEyeOn(KeepAnEyeOn::default()),
            Some(Name::LockDoors | Name::UnlockDoors) => Self::LockUnlock(DoorRound::default()),
            Some(Name::Orbit) => Self::Orbit(Orbit::default()),
            Some(Name::Patrol) => Self::Patrol(Box::default(), Box::default()),
            Some(Name::PlayIdle) => Self::PlayIdle(Performance::default()),
            Some(Name::Sandbox) => {
                // What the inputs say is looked up as soon as they begin.
                let options = sandbox::Options::new(procedure, &Inputs::default(), 0, &sandbox::Preferences::default());
                Self::Sandbox(Box::new(Sandbox::new(options)))
            }
            Some(Name::Say) => Self::Say(SayStep::default()),
            Some(Name::Sit) => rest(false),
            Some(Name::Sleep) => rest(true),
            Some(Name::StayAway) => Self::StayAway(StayAway::default()),
            Some(Name::Travel) => Self::Travel(Travel::default()),
            Some(Name::UseIdleMarker) => Self::UseIdleMarker(AtMarker::default()),
            Some(Name::UseMagic) => Self::UseMagic(Casting::default()),
            Some(Name::UseWeapon) => Self::UseWeapon(Armed::default()),
            Some(Name::Wait) => Self::Wait(Wait::default()),
            Some(Name::Wander) => Self::Wander(Wander::default()),
        }
    }
}

/// The inputs of a procedure, as the procedures need them that only have plain ones.
struct Told<'a, W> {
    procedure: &'a Procedure,
    inputs: &'a Inputs,
    finder: Finder<'a, W>,
}

impl<W: World> Told<'_, W> {
    fn number(&self, place: usize) -> Option<u8> {
        self.procedure.inputs.get(place).copied().flatten()
    }

    fn switch(&self, place: usize) -> Option<bool> {
        self.inputs.bool(self.number(place)?)
    }

    fn is_on(&self, place: usize) -> bool {
        self.switch(place).unwrap_or(false)
    }

    fn float(&self, place: usize) -> Option<f32> {
        self.inputs.float(self.number(place)?)
    }

    fn area(&self, place: usize) -> Option<Area> {
        self.inputs.area(self.number(place)?, &self.finder)
    }

    /// Everybody whom an input stands for, one after the other. Nothing if there is no such input.
    fn everybody(&self, place: usize) -> Option<Vec<Option<ReferenceKey>>> {
        Some(match self.inputs.get(self.number(place)?)? {
            Value::Objects(objects) => {
                let is_there = |reference: &ReferenceKey| self.finder.world.presence(*reference).is_some();
                objects.objects().iter().map(|object| Some(object.reference).filter(is_there)).collect()
            }
            Value::Reference(target) => vec![self.finder.target(target)],
            _ => return None,
        })
    }
}

impl<W: World, P: Somebody> Doer<'_, W, P> {
    fn finder(&self) -> Finder<'_, W> {
        Finder {
            person: self.me,
            quest: self.quest(),
            inputs: NO_INPUTS,
            world: self.world,
            nearness: &self.settings.nearness,
        }
    }

    fn told<'b>(&'b self, procedure: &'b Procedure) -> Told<'b, W> {
        Told { procedure, inputs: self.inputs, finder: self.finder() }
    }

    fn wait(&mut self, wait: &mut Wait, procedure: &Procedure) -> Outcome {
        let told = self.told(procedure);
        let (seconds, stands) = (told.float(0), told.switch(1));
        let facts = self.person.facts();
        // Others are not looked after in every frame.
        let passed = if facts.closeness == Some(Closeness::High) { self.seconds } else { facts.seconds_since };
        wait.go_on(seconds, stands, facts.is_moving, passed, self)
    }

    fn hold_position(&mut self, hold: &mut HoldPosition, procedure: &Procedure) -> Outcome {
        let areas = {
            let told = self.told(procedure);
            [0, 1, 2].map(|place| told.area(place))
        };
        let (world, person) = (self.world, &mut *self.person);
        hold.go_on(world, |place| areas[place], |hold| person.act(Deed::HoldPosition(hold.clone())))
    }

    fn travel(&mut self, travel: &mut Travel, procedure: &Procedure) -> Outcome {
        let (inputs, area) = {
            let told = self.told(procedure);
            (travel_inputs(&told), told.number(0).and_then(|number| Some((number, told.area(0)?))))
        };
        self.limbs().travel_as(travel, inputs, || area)
    }

    fn follow(&mut self, follow: &mut Follow, procedure: &Procedure, turn: &mut Turn) -> Outcome {
        let (targets, inputs) = {
            let told = self.told(procedure);
            (told.everybody(0), follow_inputs(&told, self.duty.protects_leader))
        };
        let scene = follow::Scene {
            person: self.me,
            world: self.world,
            seconds: self.seconds,
            is_near_player: self.closeness().is_some_and(Closeness::is_near),
            settings: &self.settings.follow,
        };
        let mut random = self.person.random().clone();
        let outcome = follow.go_on(&scene, || targets, &inputs, turn, &mut self.limbs(), &mut random);
        *self.person.random() = random;
        outcome
    }

    fn escort(&mut self, escort: &mut Escort, procedure: &Procedure) -> Outcome {
        let (inputs, goal, targets) = {
            let told = self.told(procedure);
            (escort_inputs(&told), told.area(2), escorted(&told))
        };
        let facts = self.person.facts();
        let (world, settings) = (self.world, self.settings);
        let scene = escort::Scene {
            person: self.me,
            inputs: &inputs,
            world,
            seconds: self.seconds,
            is_near_player: facts.closeness == Some(Closeness::High),
            now: facts.now,
            nearness: &settings.nearness,
            settings: &settings.escort,
        };
        let mut random = self.person.random().clone();
        let outcome = escort.go_on(&scene, || goal, || targets, &mut self.limbs(), &mut random);
        *self.person.random() = random;
        outcome
    }

    fn patrol(&mut self, patrol: &mut Patrol, stay: &mut Stay, procedure: &Procedure, turn: &mut Turn) -> Outcome {
        let (inputs, first) = {
            let told = self.told(procedure);
            (patrol_inputs(&told), told.everybody(0).and_then(|first| first.first().copied().flatten()))
        };
        let facts = self.person.facts();
        let (world, settings) = (self.world, self.settings);
        let scene = patrol::Scene {
            person: self.me,
            inputs: &inputs,
            world,
            seconds: self.seconds,
            seconds_since: facts.seconds_since,
            player_sleeps: facts.player_sleeps,
            is_near_player: facts.closeness.is_some_and(Closeness::is_near),
            nearness: &settings.nearness,
            settings: &settings.patrol,
        };
        patrol.go_on(&scene, || first, turn, &mut Patrolling { doing: &mut self.doing(procedure), stay })
    }

    fn wander(&mut self, wander: &mut Wander, procedure: &Procedure) -> Outcome {
        let (inputs, area) = {
            let told = self.told(procedure);
            (wander_inputs(&told), told.area(0))
        };
        self.doing(procedure).wander(wander, inputs, || area);
        Outcome::Continues
    }

    fn keep_watch(&mut self, procedure: &Procedure, state: &mut State, turn: &mut Turn) -> Outcome {
        // The original does nothing for somebody for whom it does not think.
        let Some(closeness) = self.closeness() else { return Outcome::Continues };
        let (runner, flyer, sentry) = (self.runner(closeness), self.flyer(), self.sentry(closeness));
        let (settings, forms) = (self.settings, self.world.forms());
        self.with_given(procedure, |given, limbs| match state {
            State::Flee(flee) => flee.go_on(given, &runner, &settings.panic, limbs, turn),
            State::StayAway(stay_away) => stay_away.go_on(given, closeness, &settings.margin, limbs),
            State::Guard(guard) if procedure.name == Some(ProcedureName::GuardArea) => {
                guard.go_on_in_areas(given, &sentry, &settings.vigilance, forms, limbs)
            }
            State::Guard(guard) => guard.go_on(given, &sentry, &settings.vigilance, forms, limbs),
            State::KeepAnEyeOn(keep) => keep.go_on(given, closeness, limbs),
            State::Hover(hover) => hover.go_on(given, &flyer, limbs),
            State::Orbit(orbit) => orbit.go_on(given, &flyer, limbs),
            State::FlightGrab(grab) => grab.go_on(given, &flyer, limbs),
            _ => Outcome::Continues,
        })
    }

    fn spend_time(&mut self, procedure: &Procedure, state: &mut State) -> Outcome {
        let (world, habits) = (self.world, self.settings.pastimes);
        let food = Food { forms: world.forms(), usual: world.usual_food() };
        let first = procedure.inputs.first().copied().flatten();
        match state {
            State::Eat(meal) => {
                let wanted = self.wanted_food(procedure);
                let pretends = self.told(procedure).switch(1);
                let me = self.me;
                let carried = || world.items(me).into_iter().map(|item| item.object.id).collect();
                meal.go_on(|| wanted, pretends, food, &mut self.doing(procedure), carried)
            }
            State::SitSleep(rest) => rest.go_on(&mut self.doing(procedure), &habits),
            State::UseIdleMarker(marker) => marker.go_on(first, &mut self.doing(procedure), &habits),
            State::Sandbox(sandbox) => {
                let energy = self.person.facts().energy;
                let options = sandbox::Options::new(procedure, self.inputs, energy, &habits.sandbox);
                let lets_chat = sandbox::lets_chat(procedure, self.inputs);
                let area = self.told(procedure).area(0);
                sandbox.go_on(options, lets_chat, || area, food, &mut self.doing(procedure), &habits)
            }
            _ => Outcome::Continues,
        }
    }

    /// What the first input says about food.
    fn wanted_food(&self, procedure: &Procedure) -> Wanted {
        let told = self.told(procedure);
        let value = told.number(0).and_then(|number| self.inputs.get(number));
        let target = match value {
            Some(Value::Target(target) | Value::Reference(target)) => Some(target.who),
            _ => None,
        };
        let reference = match value {
            Some(Value::Target(target) | Value::Reference(target)) => told.finder.target(target),
            _ => None,
        };
        Wanted {
            target,
            base: reference.and_then(|reference| self.world.presence(reference)?.base),
            best: self.person.best_food(),
        }
    }

    fn seek_talk(&mut self, seek: &mut SeekTalk, procedure: &Procedure) -> Outcome {
        if seek.with.is_none_or(|with| self.world.presence(with).is_none()) {
            let (world, finder) = (self.world, self.finder());
            let fresh = if procedure.name == Some(ProcedureName::ForceGreet) {
                SeekTalk::with_player(procedure, self.inputs, &finder, world.player())
            } else {
                let is_actor = |reference| {
                    world.presence(reference).is_some_and(|it| it.kind == crate::packages::places::Kind::Actor)
                };
                SeekTalk::with_somebody(procedure, self.inputs, &finder, is_actor)
            };
            *seek = fresh;
        }
        self.person.seek_talk(seek)
    }

    fn use_things(&mut self, procedure: &Procedure, state: &mut State, turn: &mut Turn) -> Outcome {
        let (settings, seconds) = (self.settings, self.seconds);
        let actions = self.actions(procedure);
        let mut doing = self.doing(procedure);
        match state {
            State::Acquire(taking) => {
                let order = doing.given().into();
                taking.go_on(&order, &settings.using, seconds, &mut doing)
            }
            State::Activate { usage, .. } => {
                let count = activation::count(doing.given());
                usage.go_on(count, &settings.using, seconds, &mut doing)
            }
            State::Find(search) => {
                let order = doing.given().into();
                search.go_on(&order, &settings.nearness, seconds, &mut doing, turn)
            }
            State::Headtrack(gaze) => {
                let order = doing.given().into();
                gaze.go_on(&order, &settings.facing, &mut doing)
            }
            State::LockUnlock(round) => {
                let order = door_order(procedure, doing.given());
                round.go_on(order, &settings.last_look, &mut doing)
            }
            State::PlayIdle(performance) => performance.go_on(&actions, &settings.facing, &mut doing),
            State::UseMagic(casting) => {
                let order = doing.given().into();
                casting.go_on(&order, &settings.aim, seconds, &mut doing)
            }
            State::UseWeapon(armed) => {
                let order = doing.given().into();
                armed.go_on(&order, (&settings.aim, &settings.handling), seconds, &mut doing)
            }
            _ => Outcome::Continues,
        }
    }

    /// The actions on the list of a procedure to play idles. What is no action is nothing.
    fn actions(&self, procedure: &Procedure) -> Vec<Option<Link<IdleAction>>> {
        if procedure.name != Some(ProcedureName::PlayIdle) {
            return Vec::new();
        }
        let forms = self.world.forms();
        let first = procedure.inputs.first().copied().flatten();
        let Some(PackageTarget { who: TargetChoice::Object(Some(list)), .. }) =
            first.and_then(|number| self.inputs.wanted(number))
        else {
            return Vec::new();
        };
        let list = list.id.link::<FormList>().and_then(|list| forms.get(list));
        let action = |form: f4_forms::FormId| form.link::<IdleAction>().filter(|&action| forms.get(action).is_some());
        list.map_or_else(Vec::new, |list| {
            list.data.forms.iter().map(|item| item.and_then(|item| action(item.id))).collect()
        })
    }
}

fn door_order(procedure: &Procedure, given: super::use_object::Given<'_>) -> doors::Order {
    if procedure.name == Some(ProcedureName::LockDoors) { doors::Order::lock(given) } else { doors::Order::Unlock }
}

fn travel_inputs(told: &Told<'_, impl World>) -> travel::Inputs {
    travel::Inputs {
        rides: told.is_on(1),
        prefers_roads: told.switch(2).unwrap_or(true),
        goes_inside: told.is_on(3),
        ignores_heading: told.is_on(4),
        searches_landing: told.is_on(5),
        stops_at_edge: told.is_on(6),
        warps_in_dialogue: told.is_on(7),
    }
}

/// The inputs of `Follow`, `FollowTo` and `Pursue`. Each has them at other places.
fn follow_inputs(told: &Told<'_, impl World>, protects: bool) -> follow::Inputs {
    let following = |first: usize| follow::Inputs {
        range: [told.float(first), told.float(first + 1)],
        accompanies: told.is_on(first + 2),
        rides: told.is_on(first + 3),
        needs_sight: told.is_on(first + 4),
        ..follow::Inputs::default()
    };
    match told.procedure.name {
        Some(ProcedureName::Pursue) => follow::Inputs::pursuit(told.is_on(3), told.area(2), told.area(1)),
        Some(ProcedureName::FollowTo) => {
            let ends = follow::Ends { follower_at: told.area(1), ..follow::Ends::default() };
            follow::Inputs { protects, ends, ..following(2) }
        }
        _ => following(1),
    }
}

fn escort_inputs(told: &Told<'_, impl World>) -> escort::Inputs {
    /// Where the switch for curves is. The four numbers for them are behind it.
    const CURVES: usize = 9;
    let curve = |index| told.float(CURVES + 1 + index);
    let curves = || {
        let curves = Curves { width: [curve(0)?, curve(1)?], length: [curve(2)?, curve(3)?] };
        told.is_on(CURVES).then_some(curves)
    };
    escort::Inputs {
        count: told.number(1).and_then(|number| told.inputs.int(number)).map(|count| count as u32),
        wait_distance: told.float(3),
        range: [told.float(4), told.float(5)],
        rides: told.is_on(6),
        prefers_roads: told.switch(7),
        run_distance: told.float(8),
        walk_distance: told.float(14),
        curves: curves(),
        waves: [told.float(15), told.float(16)],
    }
}

/// Whom the first input of a procedure to escort means.
fn escorted(told: &Told<'_, impl World>) -> Targets {
    let is_list = told.number(0).is_some_and(|number| matches!(told.inputs.get(number), Some(Value::Objects(_))));
    let everybody = told.everybody(0).unwrap_or_default();
    if is_list { Targets::List(everybody) } else { Targets::One(everybody.first().copied().flatten()) }
}

fn patrol_inputs(told: &Told<'_, impl World>) -> patrol::Inputs {
    patrol::Inputs {
        radius: told.float(1),
        repeats: told.is_on(2),
        starts_near: told.is_on(3),
        rides: told.is_on(4),
        goes_straight: told.is_on(5),
        seconds_at_points: told.float(6),
    }
}

fn wander_inputs(told: &Told<'_, impl World>) -> wander::Inputs {
    wander::Inputs { prefers_roads: told.is_on(1), rides: told.is_on(2), least_distance: told.float(3) }
}
