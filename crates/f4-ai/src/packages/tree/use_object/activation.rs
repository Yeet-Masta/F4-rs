//! To use an object: to go there, and to take it, open it, or get into it if it is furniture.

mod far;
mod furniture;
mod near;
mod saves;

use f4_core::settings::settings;
use f4_forms::{Any, Link};
use f4_navigation::PathPoint;
use f4_world::ReferenceKey;
use glam::Vec3;

pub use self::saves::WayKeeper;
use super::{Given, Target, User};
use crate::{
    life::Flight,
    packages::{
        choose::Closeness,
        places::{Area, Around, Kind, Nearness, Presence, Space},
        targets::found::Access,
        tree::Outcome,
    },
};

settings! {
    /// How near people have to come to use something.
    pub struct Reach {
        /// How far away what they use can be, besides its own size.
        distance: f32 = Game("fAIActivateReach", 300.0),
        /// How far above or below it can be.
        height: f32 = Game("fAIActivateHeight", 200.0),
        /// How far something may move before they look for another way to it, if it is not nearer than that.
        moved: f32 = Game("fAIMoveDistanceToRecalcFollowPath", 300.0),
        /// By how much the end of their way may differ from the direction into furniture, in radians, if they are to
        /// get into it without slowing down.
        approach_angle: f32 = Game("fMaxFurnitureApproachAngleToMaintainSpeed", 0.18),
    }
}

/// All settings that decide how people use objects.
#[derive(Clone, Copy, Debug, Default)]
pub struct Habits {
    /// How near they have to come.
    pub reach: Reach,
    /// How near is near, for places.
    pub nearness: Nearness,
}

/// Somebody who can use objects.
pub trait Handler: User {
    /// A way that was asked for. Two are equal if they come from the same request.
    type Way: Clone + PartialEq;

    /// Whether their package has to be completed, by its record. Then nothing that is in the way ends it.
    fn must_complete(&self) -> bool;
    /// The player.
    fn player(&self) -> ReferenceKey;
    /// How they fly.
    fn flight(&self) -> Flight;
    /// Whether they can fly.
    fn can_fly(&self) -> bool;
    /// Whether they fly or land now.
    fn is_flying(&self) -> bool;
    /// Whether they always run.
    fn is_forced_to_run(&self) -> bool;
    /// Whether they are a dog, or somebody else who fetches things with the mouth.
    fn fetches(&self) -> bool;
    /// Whether they wear power armor.
    fn wears_power_armor(&self) -> bool;
    /// Whether something that they wear does not let them out of power armor.
    fn is_locked_in_armor(&self) -> bool;
    /// Whether there is room to get out of power armor.
    fn has_room_to_leave_armor(&self) -> bool;
    /// Whether they could use some furniture if they wore no power armor: there is an animation for that.
    fn could_use_without_armor(&self, furniture: Option<ReferenceKey>) -> bool;

    /// What is known of something that they want to use, if it is still there.
    fn thing(&self, reference: ReferenceKey) -> Option<Thing>;
    /// How many of an object are inside of a reference.
    fn count_items(&self, reference: ReferenceKey, object: Link<Any>) -> i32;
    /// Whether an object is a container, or something that can be inside of one.
    fn is_portable(&self, object: Link<Any>) -> bool;
    /// Whether an object is the record of a person.
    fn is_person(&self, object: Link<Any>) -> bool;
    /// Whether somebody has a free place for the person on their back, if they are a mount.
    fn can_mount(&self, mount: ReferenceKey) -> bool;
    /// How far somebody else is in sitting or lying down.
    fn rest_of(&self, other: ReferenceKey) -> Rest;
    /// Whether somebody else is about to use furniture.
    fn is_entering_furniture(&self, other: ReferenceKey) -> bool;
    /// Whether the player can be greeted by the person now.
    fn can_greet_player(&self) -> bool;
    /// Whether the player sleeps or waits, and can be woken.
    fn can_wake_player(&self) -> bool;

    /// The way that they have now.
    fn way(&self) -> Option<Self::Way>;
    /// Whether a way is one to land on something.
    fn is_landing(&self, way: &Self::Way) -> bool;
    /// Whether they wait until a way is found.
    fn waits_for_way(&self) -> bool;
    /// Whether they have come to the end of their way.
    fn has_arrived(&self) -> bool;
    /// Whether no way was found, or they could not go on.
    fn has_way_failed(&self) -> bool;
    /// The last two points of their way, if it has as many.
    fn last_points(&self) -> Option<(PathPoint, PathPoint)>;
    /// Takes a way that was looked for while they still moved, if it was found by now.
    fn take_late_way(&mut self);
    /// Goes somewhere, and begins in the direction in which they move now. With `again`, that is the way that changes, of
    /// which nothing is left. Returns whether a way is looked for.
    fn go(&mut self, walk: &Walk, again: Option<Self::Way>) -> (Self::Way, bool);
    /// Goes to something that is far away from the player. Returns whether there is a way.
    fn go_far(&mut self, target: ReferenceKey) -> bool;
    /// Lets them slow down at the end of a way after all.
    fn slow_down_at_end(&mut self, way: &Self::Way);

    /// The furniture that they are in.
    fn occupied_furniture(&self) -> Option<ReferenceKey>;
    /// The furniture that they use, or are on the way to.
    fn furniture(&self) -> Option<ReferenceKey>;
    /// Which place of their [furniture](Self::furniture) they want. Nothing if they did not choose one.
    fn place_in_furniture(&self) -> Option<u32>;
    /// Whether somebody is in a place of some furniture. Those who only have reserved it do not count.
    fn is_place_used(&self, furniture: ReferenceKey, place: Option<u32>) -> bool;
    /// Who is in a place of some furniture, or has reserved it.
    fn user_of_place(&self, furniture: ReferenceKey, place: Option<u32>) -> Option<ReferenceKey>;
    /// Chooses a place in their [furniture](Self::furniture) and the animation into it. With `standing`, it has to be
    /// one that begins while they stand. Returns whether there is one.
    fn choose_place(&mut self, standing: bool) -> bool;
    /// Takes the first place of some furniture that is free.
    fn take_free_place(&mut self, furniture: ReferenceKey) -> Option<u32>;
    /// The animation into the place that they chose. Nothing if there is none.
    fn way_in(&self) -> WayIn;

    /// Where they saw last what they want to use.
    fn last_seen(&self) -> Option<Vec3>;
    /// Plays the animation of using something. Returns whether there is one.
    fn play_use(&mut self, target: ReferenceKey) -> bool;
    /// Uses or takes something. Returns whether that was possible.
    fn activate(&mut self, target: ReferenceKey, object: Option<Link<Any>>, count: i32) -> bool;
    /// Does one thing that needs no answer.
    fn act(&mut self, deed: Deed);
}

/// What is known of something that somebody wants to use, besides its [`Presence`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Thing {
    /// Whether it is deleted.
    pub is_deleted: bool,
    /// Whether it is disabled.
    pub is_disabled: bool,
    /// Whether it is dead or destroyed.
    pub is_dead: bool,
    /// Whether it has a model now.
    pub is_loaded: bool,
    /// Whether it is furniture for those who fly to sit on.
    pub is_perch: bool,
    /// Whether it is a power armor that one can get into.
    pub is_power_armor: bool,
    /// Whether nobody may fetch it with the mouth.
    pub resists_fetching: bool,
}

/// How far somebody is in sitting or lying down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Rest {
    /// They do neither.
    #[default]
    Up = 0,
    /// They want to sit.
    WantsToSit = 1,
    /// They wait for the animation.
    WaitsToSit = 2,
    /// They sit, or ride.
    Sits = 3,
    /// They want to get up from sitting.
    WantsToStand = 4,
    /// They want to sleep.
    WantsToSleep = 5,
    /// They wait for the animation.
    WaitsToSleep = 6,
    /// They sleep.
    Sleeps = 7,
    /// They want to get up from sleeping.
    WantsToWake = 8,
}

impl Rest {
    /// Whether they sit or lie, and have finished doing so.
    pub const fn is_done(self) -> bool {
        matches!(self, Self::Sits | Self::Sleeps)
    }
}

/// The animation into a place of furniture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WayIn {
    /// Whether there is one.
    pub has_idle: bool,
    /// Where it begins.
    pub position: Vec3,
    /// Where they look there, as an angle from north in radians.
    pub heading: f32,
    /// Whether it can begin while they walk, so that they do not have to stop before.
    pub keeps_walking: bool,
}

/// Where somebody is to go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walk {
    /// The goal.
    pub position: Vec3,
    /// What that is in.
    pub space: Option<Space>,
    /// Whether the goal is the closest place to this on a navigation mesh.
    pub is_on_mesh: bool,
    /// How near to it is near enough.
    pub radius: f32,
    /// Whether they stop as soon as they are so near, and do not go on to the middle.
    pub stops_at_edge: bool,
    /// Where they look at the end.
    pub facing: Option<Facing>,
    /// Whether a way will do that does not get there. Nothing if it is as always for them.
    pub may_end_early: Option<bool>,
    /// Whether they may be put there if ways fail again and again.
    pub may_warp: bool,
    /// Whether the height of the goal counts, and not that of the ground there.
    pub has_exact_height: bool,
    /// Whether they do not slow down at the end, and do not look for an animation that ends there.
    pub keeps_speed: bool,
}

/// Where somebody looks at the end of a way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Facing {
    /// In a direction, as an angle from north in radians.
    Heading {
        /// The direction.
        heading: f32,
        /// How exactly, in radians. Nothing if it is as always.
        tolerance: Option<f32>,
    },
    /// At a position.
    At(Vec3),
}

/// Something that somebody does, without an answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// They have done what their package is about now.
    FinishAction,
    /// They turn their head to what they use.
    LookAt(ReferenceKey),
    /// They do not look at it any more.
    LookAway,
    /// They remember where it is.
    Remember(Vec3),
    /// Their head has to go so far up or down for it.
    ReachFor(f32),
    /// They get a package to ride somebody.
    Mount(ReferenceKey),
    /// They interrupt the sleep of the player.
    WakePlayer,
    /// Somebody else has to get up.
    LetStandUp(ReferenceKey),

    /// They choose furniture.
    ChooseFurniture(ReferenceKey),
    /// They do not want their furniture any more.
    ForgetFurniture,
    /// They do not want the place in it any more.
    ForgetPlace,
    /// The animation into furniture begins.
    Enter,
    /// They use furniture at once, without an animation.
    UseAtOnce {
        /// The furniture.
        furniture: ReferenceKey,
        /// Which place it is. Nothing if none was free.
        place: Option<u32>,
    },
    /// They are neither sitting nor lying from now on, without an animation.
    BeUp,
    /// They get a package to land on something.
    LandOn(ReferenceKey),

    /// They get out of their power armor.
    LeaveArmor,
    /// They get a package to go where there is room for that.
    MakeRoomToLeaveArmor,
    /// They get into power armor.
    EnterArmor(ReferenceKey),

    /// They forget their way.
    ForgetWay,
    /// They get a package for somebody who cannot go on.
    GiveUpWay,
    /// They run.
    Run,
    /// They move as fast as their package says.
    TakeSpeed,
    /// They take something into the mouth.
    PickUp(ReferenceKey),
}

/// What somebody uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    /// What an input of their package stands for, by its place.
    Input(usize),
    /// A reference that another procedure chose. Nothing if that did not happen yet.
    Only(Option<ReferenceKey>),
}

impl Goal {
    pub(super) fn target(self, person: &impl User) -> Option<ReferenceKey> {
        match self {
            Self::Input(input) => person.target(input).map(|target| target.reference),
            Self::Only(reference) => reference.filter(|&reference| person.presence(reference).is_some()),
        }
    }

    fn is(self, reference: ReferenceKey, person: &impl User) -> bool {
        match self {
            Self::Input(input) => person.is_target(input, reference),
            Self::Only(only) => only == Some(reference),
        }
    }

    fn object(self, person: &impl User) -> Option<Link<Any>> {
        match self {
            Self::Input(input) => person.target(input)?.object,
            Self::Only(only) => person.presence(only?)?.base,
        }
    }

    /// Whether the person has it themselves.
    fn is_own(self, person: &impl User) -> bool {
        match self {
            Self::Input(input) => person.target(input).is_some_and(|Target { access, .. }| access == Access::Own),
            Self::Only(_) => false,
        }
    }

    pub(super) fn has_next(self, person: &impl User) -> bool {
        match self {
            Self::Input(input) => person.has_next_target(input),
            Self::Only(_) => false,
        }
    }

    pub(super) fn go_on(self, person: &mut impl User) {
        if let Self::Input(input) = self {
            person.next_target(input);
        }
    }
}

/// What somebody waits for before something counts as used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Awaited {
    /// What has to happen.
    pub event: AwaitedEvent,
    /// Who it has to happen to.
    pub person: ReferenceKey,
    /// What it is about.
    pub target: ReferenceKey,
}

/// What can be awaited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum AwaitedEvent {
    /// The animation of taking something into the mouth has come so far.
    Fetched = 0,
    /// They have got into furniture.
    Entered = 1,
}

/// What is remembered of somebody who uses objects.
#[derive(Clone, Debug, PartialEq)]
pub struct Activation<W> {
    /// What they use.
    pub goal: Goal,
    /// What they want: the goal itself, or something in it. Nothing if it is not known yet.
    pub object: Option<Link<Any>>,
    /// From where they use it.
    pub area: Option<Area>,
    /// The way there.
    pub way: Option<W>,
    /// How many they still have to use. Below zero if it is not known yet.
    pub remaining: i32,
    /// For how many seconds they pretend to do something before they use an object for which there is no animation.
    pub seconds_left: f32,
    /// Whether they have begun to reach for the object.
    pub has_reached: bool,
    /// Whether the area is exactly where an animation into furniture begins.
    pub is_exact: bool,
    /// Whether it is clear if they can get into furniture without slowing down.
    pub has_checked_approach: bool,
    /// Whether they have to stop before they get into furniture, as they would come from the wrong side.
    pub has_to_stop: bool,
    /// Whether they could not get to the furniture, and try it once more.
    pub has_failed: bool,
    /// What has to happen before one counts as used.
    pub awaited: Option<Awaited>,
}

impl<W> Activation<W> {
    /// Nobody has begun yet to use this.
    pub fn new(goal: Goal) -> Self {
        Self {
            goal,
            object: None,
            area: None,
            way: None,
            remaining: -1,
            seconds_left: 0.0,
            has_reached: false,
            is_exact: false,
            has_checked_approach: true,
            has_to_stop: false,
            has_failed: false,
            awaited: None,
        }
    }

    /// The same for somebody who has chosen already what to use, how often, and from where.
    pub fn with(reference: Option<ReferenceKey>, object: Option<Link<Any>>, count: i32, area: Option<Area>) -> Self {
        Self { object, area, remaining: count, ..Self::new(Goal::Only(reference)) }
    }
}

/// How many objects a step says that people use, if it says it.
pub fn count(given: Given<'_>) -> Option<i32> {
    given.int(1)
}

impl<W: Clone + PartialEq> Activation<W> {
    /// Goes on for a frame, which took `seconds`, for somebody who does it for their package.
    ///
    /// What is not known yet is found out first. If the package does not say how many they use, it is one.
    pub fn go_on(
        &mut self,
        count: Option<i32>,
        habits: &Habits,
        seconds: f32,
        person: &mut impl Handler<Way = W>,
    ) -> Outcome {
        if self.object.is_none() || !self.is_anywhere(person) {
            self.begin(count, habits, person);
        }
        self.go_on_as_ordered(habits, seconds, person)
    }

    /// Finds out what is not known yet.
    fn begin(&mut self, count: Option<i32>, habits: &Habits, person: &mut impl Handler<Way = W>) {
        if self.object.is_none() {
            self.object = self.goal.object(person);
        }
        if !self.is_anywhere(person) {
            self.choose_area(habits, person);
        }
        if self.remaining < 0 {
            self.remaining = count.unwrap_or(1);
        }
    }

    /// Where somebody is put who begins with this while nobody sees it.
    pub fn first_area(
        &mut self,
        count: Option<i32>,
        habits: &Habits,
        person: &mut impl Handler<Way = W>,
    ) -> Option<Area> {
        if !self.is_anywhere(person) {
            self.begin(count, habits, person);
        }
        self.area.filter(|area| area.is_valid(person))
    }

    /// The same as [`go_on`](Self::go_on) for somebody who does it as a part of something else. It fails if something is not known.
    pub fn go_on_as_ordered(&mut self, habits: &Habits, seconds: f32, person: &mut impl Handler<Way = W>) -> Outcome {
        let Some(object) = self.object.filter(|_| self.is_anywhere(person)) else { return Outcome::Failed };
        match person.closeness() {
            Some(Closeness::High | Closeness::MiddleHigh) => self.go_on_near(object, habits, seconds, person),
            Some(Closeness::MiddleLow | Closeness::Low) => self.go_on_far(object, habits, person),
            None => Outcome::Continues,
        }
    }

    /// Whether there is an area from which they use the object.
    pub fn is_anywhere(&self, person: &impl User) -> bool {
        self.area.as_ref().is_some_and(|area| area.is_valid(person))
    }

    /// Chooses the area from which they can use what is there, and goes on to the next object if it is gone.
    fn choose_area(&mut self, habits: &Habits, person: &mut impl Handler<Way = W>) {
        let mut target = self.goal.target(person);
        while target.is_none() && self.goal.has_next(person) {
            self.goal.go_on(person);
            target = self.goal.target(person);
        }
        let Some((reference, Presence { kind, radius, .. })) =
            target.and_then(|target| Some((target, person.presence(target)?)))
        else {
            return;
        };
        let Habits { reach, nearness } = habits;
        let around = Around::new(reference, kind, reach.distance + radius, nearness);
        self.area = Some(Area::Around(around.with_height(reach.height + radius, nearness)));
        self.is_exact = false;
    }

    /// Goes on with the next object that was found.
    fn choose_next(&mut self, habits: &Habits, person: &mut impl Handler<Way = W>) {
        self.goal.go_on(person);
        self.object = self.goal.object(person);
        let target = self.goal.target(person);
        person.set_target(target);
        self.choose_area(habits, person);
    }

    /// Goes on with the next object if they need more, or ends.
    fn finish_one(&mut self, habits: &Habits, person: &mut impl Handler<Way = W>) -> Outcome {
        let needs_more = self.remaining > 0;
        if needs_more && self.goal.has_next(person) {
            self.choose_next(habits, person);
            return Outcome::Continues;
        }
        self.has_reached = false;
        person.act(Deed::LookAway);
        person.set_target(None);
        if needs_more { Outcome::Failed } else { Outcome::Succeeded }
    }

    /// Notes that an animation of somebody has come to the moment when they take something into the mouth.
    pub fn note_fetched(&mut self, who: ReferenceKey, person: &mut impl Handler<Way = W>) {
        let is_it = |awaited: &Awaited| awaited.event == AwaitedEvent::Fetched && awaited.person == who;
        let Some(target) = self.awaited.filter(is_it).map(|awaited| awaited.target) else { return };
        let (Some(presence), Some(thing)) = (person.presence(target), person.thing(target)) else { return };
        let count = self.object.map_or(0, |object| available(target, &presence, object, person));
        if thing.is_loaded {
            person.act(Deed::PickUp(target));
        }
        person.activate(target, None, 1);
        self.remaining -= count.min(self.remaining);
        person.act(Deed::FinishAction);
        self.awaited = None;
    }

    /// Notes that somebody has got into furniture.
    pub fn note_entered(&mut self, who: ReferenceKey, furniture: ReferenceKey) {
        let entered = Awaited { event: AwaitedEvent::Entered, person: who, target: furniture };
        if self.awaited == Some(entered) {
            self.remaining -= 1;
            self.awaited = None;
        }
    }

    /// What they want to use, with what is known of it.
    fn target(&self, person: &impl Handler<Way = W>) -> Option<(ReferenceKey, Presence, Thing)> {
        let target = self.goal.target(person)?;
        Some((target, person.presence(target)?, person.thing(target)?))
    }
}

/// How many of an object one gets out of a reference, or 1 if it is the reference itself.
fn available(reference: ReferenceKey, presence: &Presence, object: Link<Any>, person: &impl Handler) -> i32 {
    if presence.base == Some(object) { 1 } else { person.count_items(reference, object) }
}

/// Whether somebody has to get out of their power armor because of what they want to use, and is done then.
///
/// That is so if they want to use themselves, or a power armor that is disabled because they are in it.
fn ends_in_armor(target: Option<(ReferenceKey, Thing)>, person: &impl Handler) -> bool {
    person.wears_power_armor()
        && target.is_none_or(|(target, thing)| target == person.me() || thing.is_power_armor && thing.is_disabled)
}

/// Whether somebody has to get out of their power armor to use some furniture.
fn has_to_leave_armor(target: ReferenceKey, person: &impl Handler) -> bool {
    person.wears_power_armor() && !person.is_locked_in_armor() && person.could_use_without_armor(Some(target))
}

fn is_furniture(presence: &Presence) -> bool {
    presence.kind == Kind::Furniture
}

fn is_actor(presence: &Presence) -> bool {
    presence.kind == Kind::Actor
}
