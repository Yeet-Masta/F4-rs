//! Everything that somebody does for a package without an answer that matters in the same frame.
//!
//! Each procedure has a list of its own that says only what it can do. Here they are one list, in which nothing has two
//! names.

use f4_forms::{Any, Link, keyword::Keyword};
use f4_world::{ReferenceKey, furniture::Entry};
use glam::Vec3;

use crate::{
    life::{Flight, Movement},
    packages::{
        inputs::{Value, made},
        places::{Area, Space},
        tree::{
            behavior::Request,
            guard::{self, watch::Warning},
            live::{self, Animation, Posture},
            simple::HoldPosition,
            use_object::{activation, aiming::Step, weapon},
            walk::{
                escort::Lead,
                order::{WayKey, Where},
            },
        },
    },
};

/// Something that somebody does.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    // What they have in mind.
    /// They have done what their package is about now.
    FinishAction,
    /// They find out anew whether they ignore fights, as what steps say about it may have changed.
    ReconsiderCombat,
    /// Their package is about this, or about nothing.
    Target(Option<ReferenceKey>),
    /// They remember where something is that they go to.
    Remember(Vec3),
    /// Their package begins anew, as [`Errands::reset`](crate::packages::choose::Errands::reset) does it.
    BeginAnew,
    /// They look for another package as soon as possible.
    Reconsider,
    /// They do not think about packages again for so many seconds.
    WaitToThink(f32),
    /// They spend time in this area, or do not spend time anywhere.
    StayIn(Option<Area>),
    /// They hold this position in the fight that they are in, if any.
    HoldPosition(HoldPosition),
    /// What the package wants is done.
    Complete,
    /// They follow somebody, or nobody any more.
    Follow(Option<ReferenceKey>),
    /// They tell somebody that they follow, at this distance.
    Join {
        /// Whom.
        leader: ReferenceKey,
        /// How far behind.
        distance: f32,
    },
    /// They escort the player from now on, or not.
    CountAsEscort(bool),
    /// They count as fleeing from now on, or not.
    CountAsFleeing(bool),
    /// They count as a guard who suspects the player from now on, or not.
    SuspectPlayer(bool),
    /// They guard a thing, from this moment on. It has to be saved with the thing.
    GuardThing(ReferenceKey),
    /// Scripts hear that they begin to wait for others, or that they stop to do so.
    TellWaits(bool),

    // Packages that the game gives them, which interrupt theirs.
    /// What the game has made them do in between ends.
    EndInterruption,
    /// They get up from furniture, or end their flight.
    GetUp,
    /// They do what people do who cannot go on.
    BeBlocked,
    /// They ride somebody.
    Mount(ReferenceKey),
    /// They land on something, or close to it if they look for a good place.
    LandOn {
        /// On what.
        target: ReferenceKey,
        /// Whether they look for a good place.
        searches: bool,
    },
    /// They land at the place of an input.
    LandIn {
        /// The number of the input.
        input: u8,
        /// Whether they look for a good place.
        searches: bool,
    },
    /// They go where there is room to get out of their power armor.
    MakeRoomToLeaveArmor,
    /// They flee.
    Flee(made::Flight),
    /// They follow somebody and watch them.
    Watch {
        /// Whom.
        target: ReferenceKey,
        /// As long as they are here.
        while_in: Option<Value>,
        /// Until they are here.
        until_in: Option<Value>,
    },
    /// They warn somebody to leave.
    Warn(Warning),

    // What they look at.
    /// They look at somebody or something.
    LookAt(ReferenceKey),
    /// They look at it while they do something else, as their package wants it.
    Glance(ReferenceKey),
    /// Their head turns to somebody for their package, as when they aim at them, or to nobody for a while.
    WatchTarget(Option<ReferenceKey>),
    /// They do not watch anybody for their package any more, and their body does not turn to where their head looks.
    StopWatching,
    /// They do not look any more at what they used, or went to.
    LookAway,
    /// They do not look at anything special any more.
    LookAhead,
    /// The body turns to where the head looks.
    FollowHead,
    /// Their body does not turn any more to whom they have warned.
    StopFacing,
    /// Their body turns to a position.
    Face {
        /// The position.
        position: Vec3,
        /// How exactly, in radians. Without it, it is as usual.
        tolerance: Option<f32>,
    },
    /// They turn to a position with their feet, unless they turn already.
    TurnTo {
        /// The position.
        position: Vec3,
        /// How exactly, in radians.
        tolerance: f32,
    },
    /// They look neither up nor down.
    LookLevel,
    /// Their head has to go so far up or down for what they use.
    ReachFor(f32),
    /// They close their eyes.
    CloseEyes,

    // Ways.
    /// They take a way that was found.
    TakeWay(WayKey),
    /// Answers to all searches up to now do not matter any more.
    ForgetSearches,
    /// They forget their way.
    ForgetWay,
    /// They stand still.
    Stop,
    /// If there is no way, they may be put to the goal even while they talk, or not.
    AllowWarp(bool),
    /// They go at a pace on the way that they are on now, where 1 is walking and 2 is running.
    SetPace(f32),
    /// They begin to sprint, or stop it.
    Sprint(bool),

    // How they move.
    /// They move like this. If the package has a speed, it can count more.
    Move {
        /// How.
        movement: Movement,
        /// Whether the speed of the package counts.
        as_package_says: bool,
    },
    /// From now on they are in this gait, whatever else says how they move.
    SetGait(Movement),
    /// They move as fast as the package says from now on.
    TakeSpeed,
    /// They run from now on.
    Run,
    /// The movement that they are in ends.
    EndMovement,
    /// Their animations know how fast they fly.
    AnimateSpeed,
    /// They look in this direction at once.
    TurnAtOnce(f32),

    // Being somewhere else at once.
    /// They are put somewhere.
    Warp {
        /// Where.
        place: Where,
        /// Where they look, as an angle from north in radians. Nothing if that stays as it is.
        heading: Option<f32>,
        /// Who comes along, and how.
        kind: Warp,
    },

    // Flight.
    /// They begin to fly in this way, with its animation.
    BeginFlight(Flight),
    /// They fly in this way, without an animation.
    SetFlight(Flight),
    /// They are on the ground at once.
    StopFlying,

    // Furniture.
    /// They choose furniture.
    ChooseFurniture(ReferenceKey),
    /// They choose the way into it as well.
    ChooseWayIn {
        /// The furniture.
        furniture: ReferenceKey,
        /// Which place it is.
        place: u32,
        /// The way into it.
        entry: Entry<Animation>,
    },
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
    /// They are in this posture now.
    Pose(Posture),
    /// They stand at once, without an animation.
    StandAtOnce,
    /// Somebody else gets up.
    LetGetUp(ReferenceKey),
    /// They get out of their power armor.
    LeaveArmor,
    /// They get into power armor.
    EnterArmor(ReferenceKey),

    // Idles.
    /// Their idle ends.
    StopIdle,
    /// Idles are about this object.
    AimIdle(Option<ReferenceKey>),
    /// No other idle begins by itself.
    KeepIdle,
    /// The next idle of the package can begin without a pause before.
    ForgetPause,
    /// They wait again until the next idle of the package, unless one has just ended.
    RestIdles,
    /// They stand around: the action `ActionIdle`.
    StandAround,
    /// They make a sign to somebody for whom they wait.
    Wave(ReferenceKey),
    /// They shout that they flee.
    ShoutInFlight,
    /// They move as somebody of this kind from now on.
    ChangeArchetype(Link<Keyword>),
    /// They do things in this way from now on.
    ChangeFlavor(Link<Keyword>),
    /// They eat something that they have.
    Eat(Link<Any>),
    /// Whether they eat now.
    SetEating(bool),
    /// They take something into the mouth.
    PickUp(ReferenceKey),

    // What they have in their hands.
    /// They are on guard, or not any more.
    BeAlert(bool),
    /// Only the package says what they have in their hands, or that ends.
    ChooseEquipment(bool),
    /// They draw their weapon, or put it away.
    DrawWeapon(bool),
    /// They take off the weapons that they have in their hands.
    Disarm,
    /// Each hit counts, or that ends.
    AlwaysHit(bool),
    /// Hits do not hurt, or that ends.
    DoNoDamage(bool),
    /// All that they fire goes to this target, or that ends.
    ForceTarget(Option<ReferenceKey>),
    /// They do not begin a fight by themselves, or may do it again.
    PreventCombat(bool),
    /// They do not hold up their fists any more.
    LowerFists,
    /// They put their torch away, and do not think of it again for so many seconds.
    PutTorchAway {
        /// The seconds.
        seconds: f32,
    },
    /// They get their gun ready.
    ReadyGun,
    /// They stop blocking.
    StopBlocking,

    // What they do to others.
    /// They begin to fight somebody.
    Attack(ReferenceKey),
    /// They kill somebody.
    Kill(ReferenceKey),
    /// Somebody gets a package to follow them until they are at the goal.
    Lead(ReferenceKey, Lead),
    /// They let somebody go whom they have led.
    Release(ReferenceKey),
    /// They interrupt the sleep of the player.
    WakePlayer,
    /// They follow the player, as a step asks for it.
    FollowPlayer {
        /// How far behind, in game units.
        distance: f32,
    },
}

/// How somebody is put elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Warp {
    /// They alone.
    Alone,
    /// With everybody who follows them.
    Together,
    /// They alone, as soon as nothing else uses them.
    Queued,
}

impl From<Request> for Deed {
    fn from(request: Request) -> Self {
        match request {
            Request::TakeSpeed => Self::Move { movement: Movement::WALKS, as_package_says: true },
            Request::PutWeaponAway => Self::DrawWeapon(false),
            Request::FollowPlayer { distance } => Self::FollowPlayer { distance },
            Request::StopFollowing => Self::Follow(None),
            Request::StopMoving => Self::Stop,
        }
    }
}

impl From<activation::Deed> for Deed {
    fn from(deed: activation::Deed) -> Self {
        use activation::Deed as From;
        match deed {
            From::FinishAction => Self::FinishAction,
            From::LookAt(target) => Self::LookAt(target),
            From::LookAway => Self::LookAway,
            From::Remember(position) => Self::Remember(position),
            From::ReachFor(height) => Self::ReachFor(height),
            From::Mount(mount) => Self::Mount(mount),
            From::WakePlayer => Self::WakePlayer,
            From::LetStandUp(who) => Self::LetGetUp(who),
            From::ChooseFurniture(furniture) => Self::ChooseFurniture(furniture),
            From::ForgetFurniture => Self::ForgetFurniture,
            From::ForgetPlace => Self::ForgetPlace,
            From::Enter => Self::Enter,
            From::UseAtOnce { furniture, place } => Self::UseAtOnce { furniture, place },
            From::BeUp => Self::Pose(Posture::Up),
            From::LandOn(target) => Self::LandOn { target, searches: false },
            From::LeaveArmor => Self::LeaveArmor,
            From::MakeRoomToLeaveArmor => Self::MakeRoomToLeaveArmor,
            From::EnterArmor(armor) => Self::EnterArmor(armor),
            From::ForgetWay => Self::ForgetWay,
            From::GiveUpWay => Self::BeBlocked,
            From::Run => Self::Run,
            From::TakeSpeed => Self::TakeSpeed,
            From::PickUp(target) => Self::PickUp(target),
        }
    }
}

impl From<Step> for Deed {
    fn from(step: Step) -> Self {
        match step {
            Step::KeepIdle => Self::KeepIdle,
            Step::BeAlert(is_alert) => Self::BeAlert(is_alert),
            Step::ChooseEquipment(chooses) => Self::ChooseEquipment(chooses),
            Step::DrawWeapon(draws) => Self::DrawWeapon(draws),
            Step::Face { position, tolerance } => Self::Face { position, tolerance: Some(tolerance) },
            Step::FaceNothing => Self::LookAhead,
            Step::Watch(target) => Self::WatchTarget(target),
            Step::LookLevel => Self::LookLevel,
            Step::AlwaysHit(hits) => Self::AlwaysHit(hits),
            Step::DoNoDamage(spares) => Self::DoNoDamage(spares),
        }
    }
}

impl From<weapon::Deed> for Deed {
    fn from(deed: weapon::Deed) -> Self {
        use weapon::Deed as From;
        match deed {
            From::ForceTarget(target) => Self::ForceTarget(target),
            From::PreventCombat(prevents) => Self::PreventCombat(prevents),
            From::LowerFists => Self::LowerFists,
            From::PutTorchAway { seconds } => Self::PutTorchAway { seconds },
            From::ReadyGun => Self::ReadyGun,
            From::StopBlocking => Self::StopBlocking,
        }
    }
}

impl From<guard::Deed> for Deed {
    fn from(deed: guard::Deed) -> Self {
        use guard::Deed as From;
        match deed {
            From::GetUp => Self::GetUp,
            From::StandAround => Self::StandAround,
            From::StopIdle => Self::StopIdle,
            From::EndMovement => Self::EndMovement,
            From::TakeSpeed => Self::TakeSpeed,
            From::AnimateSpeed => Self::AnimateSpeed,
            From::LookAt(position) => Self::Face { position, tolerance: None },
            From::ShoutInFlight => Self::ShoutInFlight,
            From::CountAsFleeing(flees) => Self::CountAsFleeing(flees),
            From::SuspectPlayer(suspects) => Self::SuspectPlayer(suspects),
            From::EndInterruption => Self::EndInterruption,
            From::Flee(flight) => Self::Flee(flight),
            From::Watch { target, while_in, until_in } => Self::Watch { target, while_in, until_in },
            From::Warn(warning) => Self::Warn(warning),
            From::GuardThing(thing) => Self::GuardThing(thing),
            From::TakeTarget(target) => Self::Target(Some(target)),
            From::BeginFlight(flight) => Self::BeginFlight(flight),
            From::SetFlight(flight) => Self::SetFlight(flight),
            From::Kill(who) => Self::Kill(who),
            From::Appear { position, cell, world, heading } => {
                let space = world.map(Space::World).or(cell.map(Space::Room));
                Self::Warp { place: Where { position, space }, heading, kind: Warp::Queued }
            }
        }
    }
}

impl Deed {
    /// What somebody does who spends time. Choosing how fast to go needs an answer, so that is no deed.
    pub(super) fn of_resident(deed: live::Deed<WayKey>) -> Result<Self, Approach> {
        use live::Deed as From;
        Ok(match deed {
            From::FinishAction => Self::FinishAction,
            From::Target(target) => Self::Target(target),
            From::LookAhead => Self::LookAhead,
            From::StopFacing => Self::StopFacing,
            From::BeginAnew => Self::BeginAnew,
            From::WaitToThink(seconds) => Self::WaitToThink(seconds),
            From::StayIn(area) => Self::StayIn(Some(area)),
            From::LeaveArea => Self::StayIn(None),
            From::CloseEyes => Self::CloseEyes,
            From::TakePath(way) => Self::TakeWay(way),
            From::ForgetSearches => Self::ForgetSearches,
            From::ForgetPath => Self::ForgetWay,
            From::GiveUpPath => Self::BeBlocked,
            From::Walk => Self::Move { movement: Movement::WALKS, as_package_says: false },
            From::Approach { distance_squared, radius } => return Err(Approach { distance_squared, radius }),
            From::Warp { position, heading, space } => {
                Self::Warp { place: Where { position, space }, heading: Some(heading), kind: Warp::Alone }
            }
            From::Fly(flight) => Self::SetFlight(flight),
            From::ChooseFurniture(furniture) => Self::ChooseFurniture(furniture),
            From::ChooseWayIn { furniture, place, entry } => Self::ChooseWayIn { furniture, place, entry },
            From::ForgetFurniture => Self::ForgetFurniture,
            From::Remember(position) => Self::Remember(position),
            From::UseAtOnce { furniture, place } => Self::UseAtOnce { furniture, place: Some(place) },
            From::Pose(posture) => Self::Pose(posture),
            From::StandAtOnce => Self::StandAtOnce,
            From::GetUp => Self::GetUp,
            From::EnterPowerArmor(armor) => Self::EnterArmor(armor),
            From::StopIdle => Self::StopIdle,
            From::AimIdle(target) => Self::AimIdle(target),
            From::ChangeArchetype(archetype) => Self::ChangeArchetype(archetype),
            From::ChangeFlavor(flavor) => Self::ChangeFlavor(flavor),
            From::Eat(food) => Self::Eat(food),
            From::SetEating(eats) => Self::SetEating(eats),
        })
    }
}

/// Somebody chooses how fast to go by how far away they are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Approach {
    /// The square of the distance.
    pub distance_squared: f32,
    /// How near is near enough.
    pub radius: f32,
}
