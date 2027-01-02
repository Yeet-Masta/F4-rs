//! Any procedure in a save.

use f4_formats::Result;
use f4_forms::{
    Link,
    cell::Cell,
    keyword::Keyword,
    package::{Procedure, Step, StepKind, StepOrder},
    quest::Quest,
    world::World as Land,
};
use f4_navigation::Path;
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    Doer, Patrolling, Somebody, State, Stay, Usage, World,
    limbs::{pass, surroundings},
};
use crate::{
    conversation::steps::{SayStep, SeekTalk, TalkStep},
    packages::{
        inputs::Inputs,
        places::{Presence, Space, Spot, Surroundings},
        tree::{
            Current, Progress,
            guard::{
                flee::Flee,
                flight::{Hover, Orbit},
                grab::Grab,
                saves::{TravelArchive, WayArchive},
                stay_away::StayAway,
                watch::{Guard, KeepAnEyeOn},
            },
            live::{self, idle_marker::AtMarker, meal::Meal, rest::Rest, sandbox::Sandbox, saves::Keepsakes},
            saves::{Keeper, Remembered},
            simple::{HoldPosition, Wait},
            use_object::{
                activation::{Activation, Goal, WayKeeper},
                aiming::TravelKeeper,
                attention::Gaze,
                doors::DoorRound,
                idles::Performance,
                magic::Casting,
                search::Search,
                taking::Taking,
                weapon::Armed,
            },
            walk::{
                escort::Escort,
                follow::Follow,
                order::{Order, WayKey},
                patrol::Patrol,
                saves::{SavedStays, SavedWays},
                travel::Travel,
                wander::Wander,
            },
        },
    },
};

/// Writes and reads ways. Each is in a save only once, and the form of it belongs to whoever finds them.
pub trait Archive {
    /// Writes a way, or that there is none.
    fn save_way(&self, way: Option<WayKey>, writer: &mut Writer<'_>);

    /// Reads what [`save_way`](Self::save_way) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_way(&self, reader: &mut Reader<'_>) -> Result<Option<WayKey>>;

    /// Whether a way is only a search for a place.
    fn is_search(&self, way: WayKey) -> bool;

    /// Writes what was asked for a way that somebody does not go yet, or that there is nothing.
    fn save_order(&self, order: Option<&Order>, writer: &mut Writer<'_>);

    /// Reads what [`save_order`](Self::save_order) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_order(&self, reader: &mut Reader<'_>) -> Result<Option<Order>>;

    /// Writes a way that was found, or that there is none.
    fn save_path(&self, path: Option<&Path>, writer: &mut Writer<'_>);

    /// Reads what [`save_path`](Self::save_path) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_path(&self, reader: &mut Reader<'_>) -> Result<Option<Path>>;
}

/// Writes and reads what is remembered of any procedure.
pub struct Saver<'a, W, A> {
    /// Everything around the person.
    pub world: &'a W,
    /// Writes and reads ways.
    pub archive: &'a A,
    /// The inputs of the package.
    pub inputs: &'a Inputs,
    /// The time on the clock of the AI, in seconds.
    pub now: f32,
}

/// The same while it writes or reads one procedure.
struct Part<'a, W, A> {
    saver: &'a Saver<'a, W, A>,
    /// The number of the input that says what somebody uses, if one does.
    input: Option<u8>,
}

surroundings!(Part, saver.world);

impl<'a, W, A> Part<'a, W, A> {
    fn new(saver: &'a Saver<'a, W, A>, input: Option<u8>) -> Self {
        Self { saver, input }
    }
}

impl<W: World, A: Archive> SavedWays for Part<'_, W, A> {
    fn save_way(&mut self, way: Option<WayKey>, writer: &mut Writer<'_>) {
        self.saver.archive.save_way(way, writer);
    }

    fn load_way(&mut self, reader: &mut Reader<'_>) -> Result<Option<WayKey>> {
        self.saver.archive.load_way(reader)
    }

    fn save_order(&mut self, order: Option<&Order>, writer: &mut Writer<'_>) {
        self.saver.archive.save_order(order, writer);
    }

    fn load_order(&mut self, reader: &mut Reader<'_>) -> Result<Option<Order>> {
        self.saver.archive.load_order(reader)
    }

    fn save_path(&mut self, path: Option<&Path>, writer: &mut Writer<'_>) {
        self.saver.archive.save_path(path, writer);
    }

    fn load_path(&mut self, reader: &mut Reader<'_>) -> Result<Option<Path>> {
        self.saver.archive.load_path(reader)
    }

    fn is_search(&self, way: WayKey) -> bool {
        self.saver.archive.is_search(way)
    }
}

impl<W: World, A: Archive> WayArchive for Part<'_, W, A> {
    pass! { saver.archive =>
        fn save_way(&self, way: Option<WayKey>, writer: &mut Writer<'_>);
        fn load_way(&self, reader: &mut Reader<'_>) -> Result<Option<WayKey>>;
    }
}

impl<W: World, A: Archive> TravelArchive for Part<'_, W, A> {
    type Travel = Travel;

    fn save_travel(&self, travel: &Travel, writer: &mut Writer<'_>) {
        travel.save(self.saver.world, &mut Self::new(self.saver, None), writer);
    }

    fn load_travel(&self, reader: &mut Reader<'_>) -> Result<Travel> {
        Travel::load(self.saver.world, &mut Self::new(self.saver, None), reader)
    }
}

impl<W: World, A: Archive> TravelKeeper for Part<'_, W, A> {
    type Travel = Travel;

    fn save_travel(&self, travel: &Travel, writer: &mut Writer<'_>) {
        TravelArchive::save_travel(self, travel, writer);
    }

    fn load_travel(&self, reader: &mut Reader<'_>) -> Result<Travel> {
        TravelArchive::load_travel(self, reader)
    }
}

impl<W: World, A: Archive> WayKeeper for Part<'_, W, A> {
    type Way = WayKey;

    fn save_way(&self, way: Option<&WayKey>, writer: &mut Writer<'_>) {
        self.saver.archive.save_way(way.copied(), writer);
    }

    fn load_way(&self, reader: &mut Reader<'_>) -> Result<Option<WayKey>> {
        self.saver.archive.load_way(reader)
    }
}

impl<W: World, A: Archive> Keepsakes for Part<'_, W, A> {
    type Path = WayKey;
    type Use = Usage;
    type Stroll = Wander;

    fn now(&self) -> f32 {
        self.saver.now
    }

    fn has_input(&self, number: u8) -> bool {
        self.saver.inputs.get(number).is_some()
    }

    fn save_path(&self, path: Option<&WayKey>, writer: &mut Writer<'_>) {
        self.saver.archive.save_way(path.copied(), writer);
    }

    fn load_path(&self, reader: &mut Reader<'_>) -> Result<Option<WayKey>> {
        self.saver.archive.load_way(reader)
    }

    fn save_use(&self, usage: &Usage, writer: &mut Writer<'_>) {
        usage.save(self.input, self, writer);
    }

    fn load_use(&self, reader: &mut Reader<'_>) -> Result<Usage> {
        // Whoever uses it says later what it is.
        Activation::load(Goal::Only(None), self, reader)
    }

    fn save_stroll(&self, stroll: &Wander, writer: &mut Writer<'_>) {
        stroll.save(self.saver.now, self.saver.world, &mut Self::new(self.saver, None), writer);
    }

    fn load_stroll(&self, reader: &mut Reader<'_>) -> Result<Wander> {
        Wander::load(self.saver.now, self.saver.world, &mut Self::new(self.saver, None), reader)
    }
}

/// The ways of somebody on patrol, and what they do at their point.
struct Stays<'a, W, A> {
    part: Part<'a, W, A>,
    stay: Stay,
}

impl<W: World, A: Archive> SavedWays for Stays<'_, W, A> {
    pass! { part =>
        fn save_order(&mut self, order: Option<&Order>, writer: &mut Writer<'_>);
        fn load_order(&mut self, reader: &mut Reader<'_>) -> Result<Option<Order>>;
        fn is_search(&self, way: WayKey) -> bool;
    }

    fn save_way(&mut self, way: Option<WayKey>, writer: &mut Writer<'_>) {
        self.part.saver.archive.save_way(way, writer);
    }

    fn load_way(&mut self, reader: &mut Reader<'_>) -> Result<Option<WayKey>> {
        self.part.saver.archive.load_way(reader)
    }

    fn save_path(&mut self, path: Option<&Path>, writer: &mut Writer<'_>) {
        self.part.saver.archive.save_path(path, writer);
    }

    fn load_path(&mut self, reader: &mut Reader<'_>) -> Result<Option<Path>> {
        self.part.saver.archive.load_path(reader)
    }
}

impl<W: World, A: Archive> SavedStays for Stays<'_, W, A> {
    fn save_marker(&mut self, writer: &mut Writer<'_>) {
        self.stay.marker.get_or_insert_default().save(&self.part, writer);
    }

    fn load_marker(&mut self, reader: &mut Reader<'_>) -> Result<()> {
        self.stay.marker = Some(AtMarker::load(&self.part, reader)?);
        Ok(())
    }

    fn save_sitting(&mut self, writer: &mut Writer<'_>) {
        let nowhere = || Rest::new(live::Target::Chosen(None), false);
        self.stay.seat.get_or_insert_with(nowhere).save(&self.part, writer);
    }

    fn load_sitting(&mut self, reader: &mut Reader<'_>) -> Result<()> {
        self.stay.seat = Some(Rest::load(&self.part, reader)?);
        Ok(())
    }
}

impl<W: World, A: Archive> Keeper for Saver<'_, W, A> {
    type State = State;

    fn kind(&self, state: &State) -> Remembered {
        match state {
            State::Acquire(_) => Remembered::Acquire,
            State::Activate { .. } => Remembered::Activate,
            State::Dialogue(_) => Remembered::Dialogue,
            State::DialogueActivate(_) => Remembered::DialogueActivate,
            State::Done => Remembered::Done,
            State::Eat(_) => Remembered::Eat,
            State::Escort(_) => Remembered::Escort,
            State::Find(_) => Remembered::Find,
            State::Flee(_) => Remembered::Flee,
            State::FlightGrab(_) => Remembered::FlightGrab,
            State::Follow(_) => Remembered::Follow,
            State::Guard(_) => Remembered::Guard,
            State::Headtrack(_) => Remembered::Headtrack,
            State::HoldPosition(_) => Remembered::HoldPosition,
            State::Hover(_) => Remembered::Hover,
            State::KeepAnEyeOn(_) => Remembered::KeepAnEyeOn,
            State::LockUnlock(_) => Remembered::LockUnlock,
            State::Orbit(_) => Remembered::Orbit,
            State::Patrol(..) => Remembered::Patrol,
            State::PlayIdle(_) => Remembered::PlayIdle,
            State::Sandbox(_) => Remembered::Sandbox,
            State::Say(_) => Remembered::Say,
            State::SitSleep(_) => Remembered::SitSleep,
            State::StayAway(_) => Remembered::StayAway,
            State::Travel(_) => Remembered::Travel,
            State::UseIdleMarker(_) => Remembered::UseIdleMarker,
            State::UseMagic(_) => Remembered::UseMagic,
            State::UseWeapon(_) => Remembered::UseWeapon,
            State::Wait(_) => Remembered::Wait,
            State::Wander(_) => Remembered::Wander,
            State::Range => Remembered::Range,
        }
    }

    fn save(&self, state: &State, writer: &mut Writer<'_>) {
        let (world, now) = (self.world, self.now);
        let input = match state {
            State::Activate { input, .. } => *input,
            State::SitSleep(Rest { target: live::Target::Input(input), .. }) => Some(*input),
            _ => None,
        };
        let part = &mut Part::new(self, input);
        match state {
            State::Done | State::Range => {}
            State::Acquire(taking) => taking.save(part, writer),
            State::Activate { usage, .. } => usage.save(input, part, writer),
            State::Dialogue(talk) => talk.save(world, writer),
            State::DialogueActivate(seek) => {
                seek.save(world, writer);
                // The step says what it needs of the way, and looks for a new one after loading.
                self.archive.save_way(None, writer);
            }
            State::Eat(meal) => meal.save(writer),
            State::Escort(escort) => escort.save(now, world, part, writer),
            State::Find(search) => search.save(world, writer),
            State::Flee(flee) => flee.save(world, part, writer),
            State::FlightGrab(grab) => grab.save(world, part, writer),
            State::Follow(follow) => follow.save(world, part, writer),
            State::Guard(guard) => guard.save(world, writer),
            State::Headtrack(gaze) => gaze.save(now, writer),
            State::HoldPosition(hold) => hold.save(world, writer),
            State::Hover(hover) => hover.save(world, writer),
            State::KeepAnEyeOn(keep) => keep.save(world, writer),
            State::LockUnlock(round) => round.save(world, writer),
            State::Orbit(orbit) => orbit.save(world, writer),
            State::Patrol(patrol, stay) => {
                let mut stays = Stays { part: Part::new(self, None), stay: (**stay).clone() };
                patrol.save(world, &mut stays, writer);
            }
            State::PlayIdle(performance) => performance.save(world, writer),
            State::Sandbox(sandbox) => sandbox.save(part, writer),
            State::Say(say) => say.save(writer),
            State::SitSleep(rest) => rest.save(part, writer),
            State::StayAway(stay_away) => stay_away.save(world, part, writer),
            State::Travel(travel) => travel.save(world, part, writer),
            State::UseIdleMarker(marker) => marker.save(part, writer),
            State::UseMagic(casting) => casting.save(part, writer),
            State::UseWeapon(armed) => armed.save(part, writer),
            State::Wait(wait) => wait.save(writer),
            State::Wander(wander) => wander.save(now, world, part, writer),
        }
    }

    fn load(&self, kind: Remembered, reader: &mut Reader<'_>) -> Result<State> {
        let (world, now) = (self.world, self.now);
        let part = &mut Part::new(self, None);
        Ok(match kind {
            Remembered::Done => State::Done,
            Remembered::Range => State::Range,
            Remembered::Acquire => State::Acquire(Taking::load(part, reader)?),
            Remembered::Activate => {
                let usage = Activation::load(Goal::Input(0), part, reader)?;
                State::Activate { input: None, usage }
            }
            Remembered::Dialogue => State::Dialogue(TalkStep::load(world, reader)?),
            Remembered::DialogueActivate => {
                let seek = SeekTalk::load(world, reader)?;
                self.archive.load_way(reader)?;
                State::DialogueActivate(seek)
            }
            Remembered::Eat => State::Eat(Meal::load(reader)?),
            Remembered::Escort => State::Escort(Escort::load(now, world, part, reader)?),
            Remembered::Find => State::Find(Search::load(world, reader)?),
            Remembered::Flee => State::Flee(Flee::load(world, part, reader)?),
            Remembered::FlightGrab => State::FlightGrab(Grab::load(world, part, reader)?),
            Remembered::Follow => State::Follow(Box::new(Follow::load(world, part, reader)?)),
            Remembered::Guard => State::Guard(Guard::load(world, reader)?),
            Remembered::Headtrack => State::Headtrack(Gaze::load(now, reader)?),
            Remembered::HoldPosition => State::HoldPosition(HoldPosition::load(world, reader)?),
            Remembered::Hover => State::Hover(Hover::load(world, reader)?),
            Remembered::KeepAnEyeOn => State::KeepAnEyeOn(KeepAnEyeOn::load(world, reader)?),
            Remembered::LockUnlock => State::LockUnlock(DoorRound::load(world, reader)?),
            Remembered::Orbit => State::Orbit(Orbit::load(world, reader)?),
            Remembered::Patrol => {
                let mut stays = Stays { part: Part::new(self, None), stay: Stay::default() };
                let patrol = Patrol::load(world, &mut stays, reader)?;
                State::Patrol(Box::new(patrol), Box::new(stays.stay))
            }
            Remembered::PlayIdle => State::PlayIdle(Performance::load(world, reader)?),
            Remembered::Sandbox => State::Sandbox(Box::new(Sandbox::load(part, reader)?)),
            Remembered::Say => State::Say(SayStep::load(reader)?),
            Remembered::SitSleep => State::SitSleep(Rest::load(part, reader)?),
            Remembered::StayAway => State::StayAway(StayAway::load(world, part, reader)?),
            Remembered::Travel => State::Travel(Travel::load(world, part, reader)?),
            Remembered::UseIdleMarker => State::UseIdleMarker(AtMarker::load(part, reader)?),
            Remembered::UseMagic => State::UseMagic(Casting::load(part, reader)?),
            Remembered::UseWeapon => State::UseWeapon(Armed::load(part, reader)?),
            Remembered::Wait => State::Wait(Wait::load(reader)?),
            Remembered::Wander => State::Wander(Wander::load(now, world, part, reader)?),
        })
    }
}

impl<W: World, P: Somebody> Doer<'_, W, P> {
    /// Goes on with what a save had, once everything is loaded. It has to [fit](Progress::fits) the step.
    pub fn after_loading(&mut self, step: &Step, progress: &mut Progress<State>) {
        let steps = match &step.what {
            StepKind::Procedure(procedure) => {
                if let Progress::Procedure(state) = progress {
                    self.resume(procedure, state);
                }
                return;
            }
            StepKind::Steps(steps) => steps,
        };
        let mut go_on = |place: u32, progress: &mut Progress<State>| {
            if let Some(step) = steps.steps.get(place as usize) {
                self.after_loading(step, progress);
            }
        };
        match progress {
            Progress::Procedure(_) => {}
            Progress::Sequence(Current { place, progress }) | Progress::Stacked(Current { place, progress }) => {
                if let Some(progress) = progress {
                    go_on(*place, progress);
                }
            }
            Progress::Random { current, order } => {
                debug_assert_eq!(steps.order, StepOrder::Random, "it fits the step");
                if let (Some(&place), Some(progress)) = (order.get(current.place as usize), &mut current.progress) {
                    go_on(place, progress);
                }
            }
            Progress::Simultaneous(running) => {
                running.iter_mut().for_each(|(place, progress)| go_on(*place, progress));
            }
        }
    }

    fn resume(&mut self, procedure: &Procedure, state: &mut State) {
        let first = procedure.inputs.first().copied().flatten();
        match state {
            State::Activate { input, .. } => *input = first,
            State::Follow(follow) => {
                let settings = &self.settings.follow;
                follow.after_loading(settings, &mut self.limbs());
            }
            State::Escort(escort) => escort.after_loading(&mut self.limbs()),
            State::Patrol(patrol, stay) => {
                patrol.after_loading(&mut Patrolling { doing: &mut self.doing(procedure), stay });
            }
            State::SitSleep(rest) => {
                if let Some(first) = first {
                    rest.finish_loading(first, &mut self.doing(procedure));
                }
            }
            State::Sandbox(sandbox) => {
                let is_restored = self.person.is_restored();
                sandbox.finish_loading(is_restored, &mut self.doing(procedure));
            }
            State::Hover(hover) => hover.trip.resume(self.person.way()),
            State::Orbit(orbit) => orbit.trip.resume(self.person.way()),
            _ => {}
        }
    }
}
