//! Spending time in an area: people sit, sleep, eat, stroll and use what there is, by chance.
//!
//! Now and then a person [looks around](look_around) for what they can do there, and [chooses](choice) among it. What
//! they have not done for a while is more likely. At some hours they have an [appointment](appointment), such as to
//! sleep, and then they do that if there is furniture for it. Before they go to furniture they look for
//! [smooth ways into several pieces of it](ways_in), and take the first that is found.

pub mod appointment;
mod choice;
mod look_around;
mod ways_in;

use f4_core::{
    formulas::activities::{Pastime, Routine},
    settings::settings,
};
use f4_forms::package::{PackageTarget, Procedure};
use f4_world::{ReferenceKey, furniture::Entry};
use glam::Vec3;

use self::appointment::Appointments;
pub use self::ways_in::is_smooth;
use super::{
    Animation, Deed, Habits, PathKind, Posture, Resident, Stroll, Target, Walk, WalkManner,
    idle_marker::AtMarker,
    meal::{Food, Meal},
    rest::Rest,
};
use crate::{
    life::Flight,
    packages::{
        choose::Closeness,
        inputs::Inputs,
        places::{Area, Around, Space, Surroundings, Trigger},
        range::Moment,
        rules::flags::Behavior,
        tree::{Outcome, behavior::Request},
    },
};

settings! {
    /// What people do in a sandbox.
    pub struct Preferences {
        /// How far around a place without a radius they look for something to do.
        search_radius: f32 = Game("fSandBoxSearchRadius", 6000.0),
        /// How far outside of the area they can go before they come back.
        leeway: f32 = Game("fSandBoxRadiusHysteresis", 250.0),
        /// How many seconds pass until they look around again, at least.
        least_rescan: f32 = Game("fMinSandboxRescanSeconds", 3.0),
        /// The same at most.
        most_rescan: f32 = Game("fMaxSandboxRescanSeconds", 6.0),
        /// For how many seconds they do not think about packages once they have arrived, at most.
        pause: f32 = Game("fSandBoxDelayEvalSeconds", 5.0),
        /// How far the next idle marker is away, at least.
        marker_distance: f32 = Game("fSandBoxInterMarkerMinDist", 100.0),
        /// Nobody goes where it is nearer to the player than this.
        player_distance: f32 = Game("fSandboxGoalTooCloseToPlayer", 50.0),
        /// How far they stroll at least, if the package does not say it.
        stroll: f32 = Game("fAIWanderDefaultMinDist", 200.0),
        /// How much higher something can be, if the package does not say it.
        above: f32 = Game("fSandboxCylinderTop", 150.0),
        /// How much lower something can be, if the package does not say it.
        below: f32 = Game("fSandboxCylinderBottom", -50.0),
        /// Who fills a scene rather takes what is at least so far away from the player.
        scene_near: f32 = Game("fSceneFillerMinDistFromPlayer", 100.0),
        /// The same at most.
        scene_far: f32 = Game("fSceneFillerMaxDistFromPlayer", 1000.0),
        /// How much less likely furniture is that one can only get into from standing.
        standing_entry: f32 = Ini("fStandingEnterOnlyWeightMultiplier:AI", 0.5),
        /// How long a way is at least that leads into furniture without a stop.
        shortest_way: f32 = Ini("fFurnitureWalkingEntryMinAcceptableDistanceSq:Animation", 60.0),
        /// How much longer it is for somebody who stands at first.
        start_walking: f32 = Ini("fApproximateDistanceToWalkSpeedFromStanding:Animation", 25.0),
    }
}

/// What the inputs of the procedure say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// What people can do.
    pub pastimes: Allowed,
    /// Whether they stay on preferred paths while they stroll.
    pub only_preferred: bool,
    /// How active they are. The more energy they have, the sooner they do something else.
    pub energy: f32,
    /// How far they stroll at least.
    pub stroll: f32,
    /// Whether they only fill a scene around the player.
    pub fills_scene: bool,
    /// Whether they only use what belongs to them.
    pub only_owned: bool,
    /// What they can use. Nothing if that is anything.
    pub usable: Option<PackageTarget>,
    /// How much higher something can be.
    pub above: f32,
    /// How much lower something can be: a number below 0.
    pub below: f32,
}

/// What people can do in a sandbox.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say it")]
pub struct Allowed {
    pub eating: bool,
    pub sleeping: bool,
    pub idle_markers: bool,
    pub sitting: bool,
    pub strolling: bool,
    /// Furniture that is neither to sit on nor to sleep in.
    pub special_furniture: bool,
}

impl Options {
    /// Reads the inputs of a procedure. `energy` is that of the person, for packages that do not say it.
    pub fn new(procedure: &Procedure, inputs: &Inputs, energy: u8, preferences: &Preferences) -> Self {
        let input = |place: usize| procedure.inputs.get(place).copied().flatten();
        let switch = |place| input(place).and_then(|input| inputs.bool(input));
        let number = |place, usual| input(place).and_then(|input| inputs.float(input)).unwrap_or(usual);
        let is_on = |place| switch(place).unwrap_or(false);
        Self {
            pastimes: Allowed {
                eating: is_on(1),
                sleeping: is_on(2),
                idle_markers: is_on(4),
                sitting: is_on(5),
                strolling: is_on(6),
                special_furniture: switch(9).unwrap_or(is_on(5)),
            },
            only_preferred: is_on(7),
            energy: number(8, f32::from(energy)),
            stroll: number(10, preferences.stroll),
            fills_scene: is_on(11),
            only_owned: is_on(12),
            usable: input(13).and_then(|input| inputs.wanted(input)),
            above: number(14, preferences.above).abs(),
            below: -number(15, preferences.below).abs(),
        }
    }
}

/// Whether the package lets people chat while they spend time.
pub fn lets_chat(procedure: &Procedure, inputs: &Inputs) -> bool {
    procedure.inputs.get(3).copied().flatten().and_then(|input| inputs.bool(input)) == Some(true)
}

/// How far somebody is with what they chose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Stage {
    /// They go to the area.
    Arriving = 0,
    /// They end what they did before.
    #[default]
    Ending = 1,
    /// They go to what they chose.
    Approaching = 2,
    /// They do it.
    Busy = 3,
    /// They look for ways into furniture.
    SeekingWays = 4,
}

/// Something that somebody could do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chance {
    /// What it is about. Nothing for what needs no object.
    pub object: Option<ReferenceKey>,
    /// What it is.
    pub pastime: Option<Pastime>,
    /// How likely it is among others of its kind. 0 if it did not work.
    pub weight: i32,
    /// The place of the furniture in [`Sandbox::furniture`].
    pub furniture: Option<u32>,
    /// How likely it was when somebody chose the last time.
    pub score: i32,
}

/// What somebody knows of the ways into some furniture.
#[derive(Clone, Debug, PartialEq)]
pub struct WaysIn<P> {
    /// How many ways in they have tried, the nearest first. Nothing if there are no others.
    pub tried: Option<u32>,
    /// The path to a way in that is looked for now.
    pub path: Option<P>,
    /// The way in, and which place it leads to.
    pub entry: Option<(u32, Entry<Animation>)>,
    /// The place in [`Sandbox::chances`] for which they look.
    pub chance: u32,
    /// Whether one can get into it while walking.
    pub has_walking_entry: bool,
}

/// What somebody does in a sandbox, with what is remembered of it.
#[derive(Clone, Debug, PartialEq)]
pub enum Doing<P, U, S> {
    /// They use furniture.
    Rest(Rest<P, U>),
    /// They eat.
    Meal(Meal),
    /// They stroll.
    Stroll(S),
    /// They are at an idle marker.
    Marker(AtMarker<P>),
}

/// Somebody in a sandbox.
///
/// `P` is a way, `U` what is remembered while they use an object, and `S` while they stroll.
#[derive(Clone, Debug, PartialEq)]
pub struct Sandbox<P, U, S> {
    /// Where they are to be.
    pub area: Option<Area>,
    /// What the inputs of the procedure say.
    pub options: Options,
    /// How far they are.
    pub stage: Stage,
    /// What they could do.
    pub chances: Vec<Chance>,
    /// The ways into the furniture among that.
    pub furniture: Vec<WaysIn<P>>,
    /// How many of these ways they still wait for.
    pub searches: u32,
    /// Their way.
    pub path: Option<P>,
    /// What they do. Nothing if they have not chosen.
    pub pastime: Option<Pastime>,
    /// The same with what is remembered of it. This stays if they do not choose anything else.
    pub doing: Option<Doing<P, U, S>>,
    /// How many hours they do it.
    pub duration: f32,
    /// The hour of the day at which they began.
    pub since: f32,
    /// What it is about.
    pub object: Option<ReferenceKey>,
    /// Which place of that they have. Without one it is [`NO_PLACE`].
    pub place: u8,
    /// What they had before.
    pub previous: Option<ReferenceKey>,
    /// From when on they can go on to the next area.
    pub next_area_at: Moment,
    /// When they look around again.
    pub look_at: Moment,
    /// Until then, they still go further into the area.
    pub arrives_at: Moment,
    /// How likely each pastime is, in the order of [`PASTIMES`].
    pub weights: [u8; PASTIMES.len()],
    /// When they sleep and eat.
    pub appointments: Appointments,
    /// Whether they have chosen something before.
    pub has_begun: bool,
    /// Whether they have to choose again.
    pub chooses_again: bool,
    /// Whether there is something to sit on.
    pub knows_seat: bool,
    /// Whether there is something to sleep in.
    pub knows_bed: bool,
    /// Whether they may go on to another area.
    pub goes_on: bool,
    /// Whether somebody else has taken their place, or the player stands there.
    pub was_taken: bool,
}

/// The number of a place that there is not.
pub const NO_PLACE: u8 = u8::MAX;

/// All pastimes, by their numbers.
pub const PASTIMES: [Pastime; 7] = [
    Pastime::Sitting,
    Pastime::Sleeping,
    Pastime::EatStanding,
    Pastime::EatSitting,
    Pastime::Wandering,
    Pastime::IdleMarker,
    Pastime::Furniture,
];

/// Whether people need furniture for it.
pub(super) fn needs_furniture(pastime: Pastime) -> bool {
    match pastime {
        Pastime::Sitting | Pastime::Sleeping | Pastime::EatSitting | Pastime::Furniture => true,
        Pastime::EatStanding | Pastime::Wandering | Pastime::IdleMarker => false,
    }
}

impl<P: Clone + PartialEq, U, S> Sandbox<P, U, S> {
    /// Somebody who has not begun.
    pub fn new(options: Options) -> Self {
        /// At first, everything is as likely.
        const WEIGHT: u8 = 128;
        Self {
            area: None,
            options,
            stage: Stage::default(),
            chances: Vec::new(),
            furniture: Vec::new(),
            searches: 0,
            path: None,
            pastime: None,
            doing: None,
            duration: 0.0,
            since: 0.0,
            object: None,
            place: NO_PLACE,
            previous: None,
            next_area_at: Moment::LONG_AGO,
            look_at: Moment::LONG_AGO,
            arrives_at: Moment::LONG_AGO,
            weights: [WEIGHT; PASTIMES.len()],
            appointments: Appointments::default(),
            has_begun: false,
            chooses_again: true,
            knows_seat: false,
            knows_bed: false,
            goes_on: true,
            was_taken: false,
        }
    }

    /// Goes on for a frame. `options` is what the inputs say now, and `area` finds the area of the first input, which is
    /// only asked for if there is none that one can go to.
    pub fn go_on<R: Resident<Path = P, Use = U, Stroll = S>>(
        &mut self,
        options: Options,
        lets_chat: bool,
        area: impl FnOnce() -> Option<Area>,
        food: Food<'_>,
        person: &mut R,
        habits: &Habits,
    ) -> Outcome {
        if lets_chat {
            person.manner().behavior |= Behavior::CHATS;
        }
        if self.area(person).is_some() {
            self.options = options;
        } else if !self.begin(options, area(), person) {
            return Outcome::Failed;
        }
        let Some(closeness) = person.closeness() else { return Outcome::Continues };
        person.act(Deed::Target(self.object));
        match closeness {
            Closeness::High => self.go_on_nearby(food, person, habits),
            Closeness::MiddleHigh | Closeness::MiddleLow | Closeness::Low => self.go_on_far_away(person, habits),
        }
        Outcome::Continues
    }

    /// Takes an area to spend time in. Returns whether one can go there.
    ///
    /// Somebody at a marker that is linked to another one goes on to that later, after the time of the patrol there.
    pub fn begin(&mut self, options: Options, area: Option<Area>, person: &impl Resident<Path = P>) -> bool {
        self.area = area;
        let Some(area) = self.area(person) else { return false };
        self.options = options;
        self.goes_on = false;
        if let Some(reference) = area.reference()
            && person.presence(reference).is_some()
            && person.linked(reference, None).is_some()
            && let Some(pause) = person.patrol_pause(reference)
        {
            self.goes_on = true;
            self.next_area_at = Moment::after(person.now(), pause);
        }
        true
    }

    /// Ends it.
    ///
    /// The place that they have stays reserved. The original wants to free it, but asks for that in the name of nobody,
    /// and only who has reserved a place can free it.
    pub fn stop(&self, person: &mut impl Resident<Path = P>) {
        person.act(Deed::StopFillingScene);
        self.stop_doing(person);
        if self.doing.is_some() {
            person.act(Deed::LeaveArea);
        }
    }

    fn stop_doing(&self, person: &mut impl Resident<Path = P>) {
        match &self.doing {
            Some(Doing::Marker(marker)) => marker.stop(person),
            Some(Doing::Meal(meal)) => meal.stop(person),
            Some(Doing::Rest(_) | Doing::Stroll(_)) | None => {}
        }
    }

    /// The area, if one can still go there.
    pub(super) fn area(&self, person: &impl Resident) -> Option<Area> {
        self.area.filter(|area| area.is_valid(person))
    }

    /// What the person chose, if it is still there. Otherwise they forget it.
    pub(super) fn object_there(&mut self, person: &impl Resident) -> Option<ReferenceKey> {
        self.object = self.object.filter(|&object| person.presence(object).is_some());
        self.object
    }

    /// Whether the person uses what they chose, in this posture.
    fn is_in_place(&self, posture: Posture, person: &impl Resident) -> bool {
        person.rest() == posture && self.object == person.occupied_furniture()
    }

    fn go_on_nearby<R: Resident<Path = P, Use = U, Stroll = S>>(
        &mut self,
        food: Food<'_>,
        person: &mut R,
        habits: &Habits,
    ) {
        self.forget_old_path(person);
        let Some(area) = self.area else { return };
        if !person.has_area() {
            person.act(Deed::StayIn(area));
        }
        let is_there = self.is_at_area(person);
        if self.has_to_come_back(is_there, person, habits) {
            if !person.waits_for_path() && person.allows_path(true) {
                self.go_to_area(person);
                self.stage = Stage::Arriving;
            }
            return;
        }

        let gives_up = match self.stage {
            Stage::Arriving => {
                if !person.is_walking() || self.arrives_at.seconds_left(person.now()) <= 0.0 {
                    self.stage = Stage::Ending;
                }
                false
            }
            Stage::Busy => self.do_it(is_there, food, person, habits),
            Stage::Approaching => {
                self.approach(person, habits);
                self.do_it(is_there, food, person, habits)
            }
            Stage::Ending => {
                self.end_last(person);
                self.approach(person, habits);
                self.do_it(is_there, food, person, habits)
            }
            Stage::SeekingWays => self.seek_ways(food, person, habits),
        };
        if gives_up {
            self.path = None;
            if person.is_resting() {
                person.act(Deed::StopIdle);
                person.act(Deed::GetUp);
            } else {
                person.act(Deed::GiveUpPath);
            }
        } else if person.is_walking() {
            person.request(Request::TakeSpeed);
        }
    }

    /// Forgets the way if the person has got another one. Short ones and stops do not count as that.
    fn forget_old_path(&mut self, person: &impl Resident<Path = P>) {
        let current = person.path();
        if self.path.is_none() || self.path == current || person.waits_for_path() {
            return;
        }
        let is_interrupted =
            person.is_walking() && current.is_some_and(|path| person.path_kind(&path) != PathKind::Ordinary);
        if !is_interrupted {
            self.path = None;
        }
    }

    /// Whether the person, or the furniture that they use, is in the area.
    fn is_at_area(&mut self, person: &impl Resident) -> bool {
        let Some(area) = &mut self.area else { return false };
        let uses_furniture = person.is_entering_furniture() || person.is_resting();
        let furniture = person.furniture().filter(|&it| uses_furniture && area.contains(it, person));
        let me = Some(person.me()).filter(|&me| area.contains(me, person));
        let mut is_there = me.is_some() || furniture.is_some();
        let stands = matches!(person.flight(), Flight::None | Flight::Perching) && person.float_height() <= 0.0;
        if is_there && area.is_round() && stands {
            let middle = area.find_position(person).map_or(f32::MAX, |position| position.z);
            let is_level = |thing: ReferenceKey| {
                person.presence(thing).is_some_and(|it| self.options.has_level(it.position.z - middle))
            };
            is_there = is_level(person.me()) || furniture.is_some_and(is_level);
        }
        if !is_there {
            /// For how many seconds people go on into the area once they are in it.
            const SECONDS: f32 = 1.0;
            self.arrives_at = Moment::after(person.now(), SECONDS);
        }
        is_there
    }

    /// Whether the person has to go back to the area, or there in the first place.
    fn has_to_come_back(&mut self, is_there: bool, person: &impl Resident<Path = P>, habits: &Habits) -> bool {
        let Some(path) = &self.path else { return !is_there };
        let Some(area) = &mut self.area else { return false };
        let (goal, space) = person.path_goal(path);
        let radius = area.outer_radius(person);
        let reach = habits.sandbox.leeway + radius;
        space == space_of(area, person)
            && radius >= 0.0
            && area.find_position(person).is_none_or(|middle| goal.distance_squared(middle) > reach * reach)
    }

    /// Goes to the area.
    fn go_to_area(&mut self, person: &mut impl Resident<Path = P>) {
        let Some(area) = &self.area else { return };
        let radius = area.radius(person);
        self.walk_to_area(radius, person);
    }

    fn walk_to_area(&mut self, radius: f32, person: &mut impl Resident<Path = P>) {
        let Some(area) = &mut self.area else { return };
        self.path = Some(person.go(&Walk {
            position: area.find_position(person).unwrap_or(Vec3::MAX),
            space: space_of(area, person),
            radius: if radius > LEAST_RADIUS { radius } else { LEAST_RADIUS },
            is_area: true,
            facing: None,
            manner: WalkManner::Ordinary,
        }));
    }

    /// Goes on to the next area, if it is time. That is around the marker to which that of this one is linked.
    fn go_to_next_area(&mut self, person: &mut impl Resident<Path = P>, habits: &Habits) -> bool {
        let Some(area) = self.area.filter(|_| self.goes_on) else { return false };
        let Some(reference) = area.reference().filter(|&it| person.presence(it).is_some()) else { return false };
        if self.next_area_at.seconds_left(person.now()) > 0.0 {
            return false;
        }
        let next = person.linked(reference, None).filter(|&next| next != reference);
        let Some((next, presence)) = next.and_then(|next| Some((next, person.presence(next)?))) else {
            self.goes_on = false;
            return false;
        };
        let area = if presence.shape.is_some() {
            Area::Trigger(Trigger::new(next, person))
        } else {
            Area::Around(Around::new(next, presence.kind, area.radius(person), &habits.nearness))
        };
        self.area = Some(area);
        person.act(Deed::StayIn(area));
        true
    }

    /// Ends what the person did last. Who has eaten stays at the table.
    fn end_last(&mut self, person: &mut impl Resident<Path = P>) {
        self.since = person.hour();
        let eats = matches!(self.pastime, Some(Pastime::EatStanding | Pastime::EatSitting));
        if eats && self.is_in_place(Posture::Sitting, person) {
            self.stage = Stage::Busy;
        } else {
            if person.is_resting() {
                person.act(Deed::StopIdle);
            }
            self.stage = Stage::Approaching;
        }
    }

    /// Finds out whether the person has come to what they chose. Time only counts from then on.
    fn approach(&mut self, person: &mut impl Resident<Path = P>, habits: &Habits) {
        let is_there = match self.pastime {
            Some(Pastime::Sitting | Pastime::EatSitting | Pastime::Furniture) => {
                self.since = person.hour();
                self.is_in_place(Posture::Sitting, person)
            }
            Some(Pastime::Sleeping) => {
                self.since = person.hour();
                self.is_in_place(Posture::Sleeping, person)
            }
            Some(Pastime::EatStanding) => {
                let sits_down = [Posture::WantsToSit, Posture::WaitsToSit, Posture::Sitting];
                sits_down.into_iter().any(|posture| self.is_in_place(posture, person))
            }
            Some(Pastime::Wandering) => {
                self.stage = Stage::Busy;
                false
            }
            Some(Pastime::IdleMarker) => {
                self.since = person.hour();
                false
            }
            None => false,
        };
        if is_there {
            self.arrive(person, habits);
        }
    }

    fn arrive(&mut self, person: &mut impl Resident<Path = P>, habits: &Habits) {
        self.stage = Stage::Busy;
        let pause = habits.sandbox.pause;
        person.act(Deed::WaitToThink(if self.duration >= pause { pause } else { self.duration }));
    }

    /// Does what the person chose, or lets them choose something else. Returns whether they give up their way.
    fn do_it<R: Resident<Path = P, Use = U, Stroll = S>>(
        &mut self,
        is_there: bool,
        food: Food<'_>,
        person: &mut R,
        habits: &Habits,
    ) -> bool {
        if self.pastime == Some(Pastime::EatSitting) && self.is_in_place(Posture::Sitting, person) {
            // Now that they sit, they eat as anywhere else.
            self.begin_doing(Pastime::EatStanding, self.object, person, habits);
        } else if person.allows_path(false) && self.wants_something_else(person, habits) {
            if self.go_to_next_area(person, habits) {
                person.count_path();
                self.go_to_area(person);
                person.act(Deed::StopIdle);
                self.stage = Stage::Ending;
                self.look_at = Moment::LONG_AGO;
                return false;
            }
            self.choose(None, false, false, food, person, habits);
        }

        let needs_nothing = matches!(self.pastime, Some(Pastime::EatStanding | Pastime::Wandering));
        let has_object = self.object.is_some_and(|object| person.presence(object).is_some());
        let goes_on = (has_object || needs_nothing) && self.go_on_doing(is_there, food, person, habits);
        let has_failed = !goes_on || self.path.is_some() && person.has_path_failed();
        self.stage != Stage::SeekingWays && has_failed && !self.choose_anything_else(food, person, habits)
    }

    /// Goes on with what the person chose. Returns false if they are done or cannot do it.
    fn go_on_doing<R: Resident<Path = P, Use = U, Stroll = S>>(
        &mut self,
        is_there: bool,
        food: Food<'_>,
        person: &mut R,
        habits: &Habits,
    ) -> bool {
        let can_eat = self.is_in_place(Posture::Sitting, person) || !person.is_walking();
        match &mut self.doing {
            _ if self.pastime.is_none() => false,
            Some(Doing::Rest(rest)) => {
                if self.path != person.path() || !person.has_path_failed() {
                    rest.go_on(person, habits);
                    self.path = person.path();
                }
                true
            }
            Some(Doing::Meal(meal)) => {
                if !can_eat {
                    return true;
                }
                // Nobody eats of their own food here.
                let outcome = meal.eat(food, person, Vec::new);
                self.path = person.path();
                outcome == Outcome::Continues
            }
            Some(Doing::Stroll(stroll)) => {
                if is_there {
                    let outcome = person.go_on_stroll(stroll);
                    let is_close = |path: &P| person.path_kind(path) == PathKind::ClosePoint;
                    if let Some(path) = person.path().filter(|path| !is_close(path)) {
                        self.path = Some(path);
                    }
                    return outcome == Outcome::Continues;
                }
                if person.has_path_failed() {
                    self.path = None;
                    person.end_pause(stroll);
                    self.stage = Stage::Ending;
                    person.act(Deed::GiveUpPath);
                }
                false
            }
            Some(Doing::Marker(marker)) => {
                let outcome = marker.spend_time(person, habits);
                self.path = person.path();
                if self.stage == Stage::Approaching && person.has_arrived() {
                    self.arrive(person, habits);
                }
                outcome != Outcome::Failed
            }
            None => false,
        }
    }

    /// Whether the person has to choose something else now.
    fn wants_something_else(&mut self, person: &mut impl Resident<Path = P>, habits: &Habits) -> bool {
        let allowed = self.options.pastimes;
        let mut has_lost_furniture = false;
        if self.knows_bed && !allowed.sleeping {
            self.knows_bed = false;
            has_lost_furniture = true;
        }
        if self.knows_seat && !allowed.sitting && !allowed.eating {
            self.knows_seat = false;
            has_lost_furniture = true;
        }
        if !self.was_taken
            && let Some(object) = self.object_there(person)
            && let Some(user) = person.user(object, self.place.into(), true)
            && user != person.me()
        {
            self.was_taken = true;
            if person.does_rest(user) {
                person.act(Deed::StandAtOnce);
            }
        }
        if person.is_walking()
            && let Some(goal) = person.destination()
            && let Some(player) = person.presence(person.player())
        {
            let distance = habits.sandbox.player_distance;
            self.was_taken |= player.position.distance_squared(goal) < distance * distance;
        }
        if has_lost_furniture || self.was_taken {
            (self.previous, self.object, self.place) = (None, None, NO_PLACE);
            self.look_at = Moment::LONG_AGO;
            return true;
        }

        let (day, hour) = (person.day(), person.hour());
        let Some(pastime) = self.pastime.filter(|_| !self.chooses_again && self.has_begun) else { return true };
        if self.duration <= 0.0 || self.appointments.is_over(day, hour) {
            return true;
        }
        if let Some(wanted) = self.wanted_now(day, hour) {
            return !fits(pastime, wanted);
        }
        let passed = hour - self.since;
        (if passed < 0.0 { passed + 24.0 } else { passed }) > self.duration
    }

    /// What the person has to do now for an appointment, if there is furniture for it.
    fn wanted_now(&self, day: u32, hour: f32) -> Option<Pastime> {
        let (pastime, has_furniture) = match self.appointments.current(day, hour)? {
            Routine::Sleep => (Pastime::Sleeping, self.knows_bed),
            Routine::Breakfast | Routine::Lunch | Routine::Dinner => (Pastime::EatSitting, self.knows_seat),
        };
        has_furniture.then_some(pastime)
    }

    /// Ends what the person did, and begins something else.
    pub(super) fn begin_doing<R: Resident<Path = P, Use = U, Stroll = S>>(
        &mut self,
        pastime: Pastime,
        object: Option<ReferenceKey>,
        person: &mut R,
        habits: &Habits,
    ) {
        self.stop_doing(person);
        (self.pastime, self.object) = (Some(pastime), object);
        self.since = person.hour();
        self.duration = habits.pastimes.duration(pastime, self.options.energy, person.random());
        self.doing = match pastime {
            Pastime::Sitting | Pastime::EatSitting | Pastime::Furniture => {
                Some(Doing::Rest(Rest::new(Target::Chosen(object), false)))
            }
            Pastime::Sleeping => Some(Doing::Rest(Rest::new(Target::Chosen(object), true))),
            Pastime::EatStanding => Some(Doing::Meal(Meal::pretended())),
            Pastime::Wandering => self.area.map(|area| {
                let Options { only_preferred, stroll: least_distance, .. } = self.options;
                Doing::Stroll(person.begin_stroll(Stroll { area, only_preferred, least_distance }))
            }),
            Pastime::IdleMarker => Some(Doing::Marker(AtMarker::new(object))),
        };
    }

    /// Goes on while nobody is near: the person only goes to the area.
    fn go_on_far_away(&mut self, person: &mut impl Resident<Path = P>, habits: &Habits) {
        let has_path = self.path == person.path() && person.is_walking() || person.waits_for_path();
        if !has_path {
            self.path = None;
        }
        match self.stage {
            Stage::Arriving => {
                if !person.is_walking() {
                    self.stage = Stage::Ending;
                }
                return;
            }
            Stage::SeekingWays => {
                person.act(Deed::ForgetSearches);
                self.searches = 0;
                self.stage = Stage::Approaching;
                return;
            }
            Stage::Ending | Stage::Approaching | Stage::Busy => self.stage = Stage::Busy,
        }
        let Some(radius) = self.area.filter(|_| self.path.is_none()).map(|area| area.outer_radius(person)) else {
            return;
        };
        if self.is_at_area(person) {
            return;
        }
        if person.rest() != Posture::Up {
            person.act(Deed::StandAtOnce);
        }
        (self.object, self.place) = (None, NO_PLACE);
        self.go_to_next_area(person, habits);
        let (Some(area), Some(me)) = (&mut self.area, person.presence(person.me())) else { return };
        if me.cell.is_some() && me.cell == area.cell(person) && !me.is_cell_loaded {
            let heading = if area.turns_at_end(person) { area.heading(person) } else { me.angle.z };
            let position = area.find_position(person).unwrap_or(Vec3::MAX);
            person.act(Deed::Warp { position, heading, space: space_of(area, person) });
        } else {
            self.walk_to_area(radius, person);
        }
    }
}

impl Options {
    /// Whether something that is so much higher than the area is still in it.
    fn has_level(&self, height: f32) -> bool {
        height <= self.above && height >= self.below
    }
}

/// A radius below this becomes this one. It is the usual radius of somebody who walks.
const LEAST_RADIUS: f32 = 35.0;

/// Whether what somebody does is what they want. Who wants to sit and eat can stand as well.
fn fits(pastime: Pastime, wanted: Pastime) -> bool {
    pastime == wanted || (pastime, wanted) == (Pastime::EatStanding, Pastime::EatSitting)
}

/// The room or the world that an area is in.
fn space_of(area: &Area, world: &impl Surroundings) -> Option<Space> {
    area.spot(world)?.space
}
