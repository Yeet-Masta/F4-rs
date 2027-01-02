//! Somebody follows a leader: behind them, beside them, or until they can see them.
//!
//! These are the procedures `Follow`, `FollowTo` and `Pursue`. [`Follow::go_on`] does a frame of them. Close to the player,
//! a frame goes like this:
//!
//! 1. What ends it: the leader is gone or dead, somebody has arrived, or the leader leaves ([`near`]).
//! 2. How far away the leader is, and how close is close enough ([`distance`]).
//! 3. Whether the last way is still good, or companions have to be put beside the player
//!    ([`warp`](super::warp)).
//! 4. A new way: to the leader, or along with a leader whom they accompany ([`beside`]). The player follows no way that one
//!    could go along, so a new way is made ready while somebody is still on the old one ([`ahead`]).
//! 5. How fast they go ([`pace`]).

mod ahead;
mod beside;
pub mod distance;
mod near;
pub mod pace;

use f4_core::{random::Random, settings::settings};
use f4_navigation::{
    Facing, Path, PathPoint,
    follow::track::Mark,
    walk::{Body, speed},
};
use f4_world::ReferenceKey;
use glam::Vec3;

pub use self::ahead::Next;
use super::{
    order::{Aim, Order, Walker, WayKey, Where},
    warp::Patience,
};
use crate::{
    life::Movement,
    packages::{
        places::{Area, Surroundings},
        tree::{Outcome, Turn},
    },
};

settings! {
    /// How people follow.
    pub struct FollowSettings {
        /// How much further than both bodies need somebody is from the leader at least.
        least_padding: f32 = Game("fFollowMinRadiusPadding", 50.0),
        /// By how much they can be further away than that.
        most_padding: f32 = Game("fFollowMaxRadiusPadding", 50.0),
        /// How far they are from the leader at least, if the package does not say it.
        least: f32 = Game("fFollowSlowdownZoneWidth", 150.0),
        /// How far they are from the leader at most, if the package does not say it.
        most: f32 = Game("fFollowMatchSpeedZoneWidth", 128.0),
        /// How far the leader can go away from the end of a way before there is a new one.
        slack: f32 = Game("fAIMoveDistanceToRecalcFollowPath", 300.0),
        /// From how far away they have to see whom they pursue.
        sight_distance: f32 = Game("fAIPursueDistanceLineOfSight", 2500.0),
        /// How much room there is between those who follow the same leader.
        between: f32 = Game("fFollowSpaceBetweenFollowers", 100.0),
        /// From how far away they sprint to the player.
        sprint_distance: f32 = Game("fFollowStartSprintDistance", 500.0),
        /// Whether there is something special for leaders who follow no way.
        leads_freely: bool = Ini("bUseTargetNotFollowingPathBehavior:AI", true),
        /// Whether they look at such a leader at the end also if that one stands.
        always_faces: bool = Ini("bEndOfPathTracksTargetWhenTargetNotFollowingPath:AI", false),
        /// How many seconds they think ahead for where such a leader will be.
        seconds_ahead: f32 = Ini("fDefaultTimeAheadToCalculateGoal:Pathfinding", 2.0),
        /// The next way is made ready so many times the distance before the end that it takes to stop.
        readiness: f32 = Ini("fDistanceToStopMultiplierToBuildNewPath:Pathfinding", 1.2),
        /// How close to the speed of their way they have to be before the next one is made, as a part of it.
        speed_slack: f32 = Ini("fMaxSpeedPercentageReachedToMakeNewPath:Pathfinding", 0.1),
        /// How much of the next way decides how fast they can begin with it.
        look_ahead: f32 = Ini("fDistanceToCheck:Pathfinding", 100.0),
        /// How many seconds they wait at least until they go with a leader who starts to walk.
        least_delay: f32 = Ini("fMinTimeToStartMoving:Pathfinding", 0.25),
        /// How many seconds they wait at most.
        most_delay: f32 = Ini("fMaxTimeToStartMoving:Pathfinding", 1.0),
        /// Whom the leader will bump into on so much of their way does not wait.
        bump_part: f32 = Ini("fPercentageOfRadiusToStartPathingIntoRequest:Pathfinding", 0.8),
        /// Who is closer than this part of the least distance makes room for a leader who comes this way.
        room_part: f32 = Ini("fPrecentageMinRadiusToGetFollowersTo:Pathfinding", 0.9),
    }
}

/// What a package says about following.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inputs {
    /// How far they are from the leader at least and at most. Without them, settings say so.
    pub range: [Option<f32>; 2],
    /// Whether they accompany the leader: they go along the same way, and do not only come closer.
    pub accompanies: bool,
    /// Whether they give up if they do not see the leader for a while.
    pub needs_sight: bool,
    /// Whether it is enough to see the leader.
    pub until_seen: bool,
    /// Whether they tell the leader to leave, and stop if that one does.
    pub warns: bool,
    /// Whether they fight whoever attacks the leader.
    pub protects: bool,
    /// Whether they ride.
    pub rides: bool,
    /// What ends it.
    pub ends: Ends,
}

/// The places that end it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ends {
    /// The follower is here.
    pub follower_at: Option<Area>,
    /// The leader is here.
    pub leader_at: Option<Area>,
    /// The leader is not here any more.
    pub leader_leaves: Option<Area>,
}

impl Inputs {
    /// What a package says that is there to pursue somebody: only until they are seen, and never beside them.
    pub fn pursuit(warns: bool, leader_at: Option<Area>, leader_leaves: Option<Area>) -> Self {
        Self { until_seen: true, warns, ends: Ends { follower_at: None, leader_at, leader_leaves }, ..Self::default() }
    }
}

/// What somebody remembers who follows.
#[derive(Clone, Debug, PartialEq)]
pub struct Follow {
    /// The leader, once they are known.
    pub leader: Option<ReferenceKey>,
    /// What the package said when they began.
    pub inputs: Inputs,
    /// How far they are from the leader at least and at most.
    pub range: [f32; 2],
    /// The way that they have asked for, as long as nobody sends them elsewhere.
    pub way: Option<WayKey>,
    /// The way that comes after that one.
    pub next: Option<Next>,
    /// Whether the leader follows no way that one could go along.
    pub is_leader_free: bool,
    /// How many seconds they have not seen the leader.
    pub seconds_unseen: f32,
    /// How many seconds are left until they go with a leader who walks. Nothing if they do not wait.
    pub delay: Option<f32>,
    /// When they are put beside the player.
    pub patience: Patience,
}

impl Default for Follow {
    fn default() -> Self {
        Self {
            leader: None,
            inputs: Inputs::default(),
            range: [128.0, 256.0],
            way: None,
            next: None,
            is_leader_free: false,
            seconds_unseen: 0.0,
            delay: None,
            patience: Patience::default(),
        }
    }
}

/// The leader, as far as it matters for those who follow.
#[derive(Clone, Debug, PartialEq)]
pub struct Leader {
    /// Where they are.
    pub place: Where,
    /// How much room there is around them.
    pub room: f32,
    /// How far the follower is from them, squared. Nothing if they are not in the same space.
    pub distance_squared: Option<f32>,
    /// Whether they are disabled.
    pub is_disabled: bool,
    /// Whether they are deleted.
    pub is_deleted: bool,
    /// Whether somebody has them, as it is with things.
    pub is_carried: bool,
    /// Whether they are dead.
    pub is_dead: bool,
    /// Whether they are in the same cell as the follower, and that is one that they have to leave.
    pub is_unwelcome: bool,
    /// What is only true of a person.
    pub person: Option<LeadingPerson>,
}

/// A leader who is a person.
#[derive(Clone, Debug, PartialEq)]
pub struct LeadingPerson {
    /// The one who walks: they, or what they ride. What follows is about that one as well, up to how they move.
    pub mover: ReferenceKey,
    /// How they stand and move.
    pub body: Body,
    /// Whether they really get ahead.
    pub is_moving: bool,
    /// How they move.
    pub movement: Movement,
    /// Whether they sneak.
    pub sneaks: bool,
    /// How many times as large as usual they are.
    pub scale: f32,
    /// Whether they ride.
    pub rides: bool,
    /// How tall they are.
    pub height: f32,
    /// Whether they are the player.
    pub is_player: bool,
    /// Whether they sprint.
    pub is_sprinting: bool,
    /// Whether they swim.
    pub is_swimming: bool,
    /// Whether they are under water.
    pub is_under_water: bool,
    /// How high the water around them is, if there is any.
    pub water: Option<f32>,
    /// Whether the follower is one of those whom they lead.
    pub leads_follower: bool,
    /// Where their own way ends, if they follow one.
    pub way_end: Option<Vec3>,
}

impl LeadingPerson {
    /// Whether they want to go somewhere.
    fn is_walking(&self) -> bool {
        self.body.motion.speed >= speed::SLOWEST
    }

    /// How fast they go, where 1 is walking and 2 is running.
    fn pace(&self) -> f32 {
        speed::pace(&self.body.speeds, self.body.motion.speed)
    }
}

/// The follower. Who rides counts as one with what they ride.
#[derive(Clone, Debug, PartialEq)]
pub struct Follower {
    /// Where they are.
    pub place: Where,
    /// How they stand and move.
    pub body: Body,
    /// How much room there is around them.
    pub room: f32,
    /// How much room they need on a way.
    pub path_radius: f32,
    /// How many times as large as usual they are.
    pub scale: f32,
    /// Whether they are on furniture, or on the way to it.
    pub is_on_furniture: bool,
    /// Whether they really get ahead.
    pub is_moving: bool,
    /// Whether they stop right now.
    pub is_stopping: bool,
    /// How they move.
    pub movement: Movement,
    /// Whether they can run.
    pub can_run: bool,
    /// How fast they get faster, as a part of their running speed per second.
    pub acceleration: f32,
    /// How far they still get if they stop now.
    pub stop_distance: f32,
    /// In which water they can be.
    pub water: InWater,
    /// How much further away they are because others follow as well, see [`distance::behind_others`]. Nobody makes room
    /// for others if the leader is a thing.
    pub behind_others: f32,
}

impl Follower {
    /// Whether they want to go somewhere.
    fn is_walking(&self) -> bool {
        self.body.motion.speed >= speed::SLOWEST
    }
}

/// Whether somebody can be in water.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InWater {
    /// Only out of it.
    Never,
    /// In it and out of it.
    #[default]
    Sometimes,
    /// Only in it.
    Always,
}

/// Somebody who can follow others.
pub trait Companion: Walker {
    /// The leader, if they are still in the world.
    fn leader(&self, leader: ReferenceKey) -> Option<Leader>;

    /// The person themselves.
    fn follower(&self) -> Follower;

    /// What is asked for the way that they are on now.
    fn order_mut(&mut self) -> Option<&mut Order>;

    /// Whether the way that they are on now was tried for long enough to say that it does not work.
    fn had_time(&self) -> bool;

    /// Notes that they follow somebody, or nobody any more.
    fn set_leader(&mut self, leader: Option<ReferenceKey>);

    /// Notes whom their package is about.
    fn set_target(&mut self, target: ReferenceKey);

    /// Notes where they have seen the leader last.
    fn remember(&mut self, position: Vec3);

    /// Tells the leader that they follow, at this distance.
    fn join(&mut self, leader: ReferenceKey, distance: f32);

    /// Fights whoever attacks the leader, and says whether there is somebody.
    fn protect(&mut self, leader: ReferenceKey) -> bool;

    /// Looks at somebody while they walk.
    fn look_at(&mut self, target: ReferenceKey);

    /// Whether they can see somebody, as far as detection knows it already.
    fn detects(&mut self, target: ReferenceKey) -> Option<bool>;

    /// Whether they can see somebody.
    fn sees(&mut self, target: ReferenceKey) -> bool;

    /// Begins to look for a way, while they are still on another one.
    fn prepare(&mut self, order: &Order) -> SearchKey;

    /// The way that was found, or that there is none. Nothing if the search goes on.
    fn prepared(&mut self, search: SearchKey) -> Option<Option<Path>>;

    /// Goes another way from now on. If `joins_at` is given, it is the place on the old way from which the new one leads.
    fn change_to(&mut self, next: Next) -> WayKey;

    /// The place on the way that they are on which is the closest to a position, and where the way leads from there.
    fn closest_on_way(&self, position: Vec3) -> Option<(Mark, Vec3)>;

    /// At which place of their way they are.
    fn place_on_way(&self) -> Mark;

    /// How much is left of the way that they are on, in game units.
    fn way_left(&self) -> Option<f32>;

    /// Where the way ends that they are on.
    fn way_end(&self) -> Option<Vec3>;

    /// How fast they are to go on their way, where 1 is walking and 2 is running. It is 0 if nobody has said it yet.
    fn way_pace(&self) -> f32;

    /// The points of the way that they are on.
    fn points(&self) -> &[PathPoint];

    /// Where they will be on their way after so many units, and where it leads from there.
    fn after(&self, distance: f32) -> Option<(Vec3, Vec3)>;

    /// Goes at a pace on the way that they are on now.
    fn set_pace(&mut self, pace: f32);

    /// Begins to sprint, or stops it.
    fn set_sprinting(&mut self, sprints: bool);

    /// Sets whether they walk or run.
    fn set_gait(&mut self, gait: Movement);

    /// Whether the player can be warned again by now.
    fn may_warn(&self) -> bool;

    /// Looks for something to say to somebody who has to leave, and whether there is anything.
    fn finds_warning(&mut self, leader: ReferenceKey) -> bool;

    /// Says it.
    fn warn(&mut self);

    /// The cell that they are in is not one any more that others have to leave.
    fn stop_to_warn(&mut self);

    /// Looks whether they have to be put beside the player, and does so. Says whether their way is lost.
    fn catch_up(&mut self, patience: &mut Patience) -> bool;
}

/// A search for the next way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SearchKey(pub u32);

/// What surrounds somebody who follows, for a frame.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a, W> {
    /// The person.
    pub person: ReferenceKey,
    /// Where everything is.
    pub world: &'a W,
    /// How long the frame takes, in seconds.
    pub seconds: f32,
    /// Whether they are so close to the player that it matters how they go.
    pub is_near_player: bool,
    /// The settings.
    pub settings: &'a FollowSettings,
}

/// How exactly they look in the direction of the leader, in radians.
const FACING: f32 = std::f32::consts::FRAC_PI_4;

impl Follow {
    /// Follows for a frame.
    ///
    /// `targets` are those whom the package means, if it means anybody. They are asked for until the leader is known.
    /// `inputs` is what the package says, of which most only counts when they begin.
    pub fn go_on<W: Surroundings, C: Companion>(
        &mut self,
        scene: &Scene<'_, W>,
        targets: impl FnOnce() -> Option<Vec<Option<ReferenceKey>>>,
        inputs: &Inputs,
        turn: &mut Turn,
        companion: &mut C,
        random: &mut Random,
    ) -> Outcome {
        if !inputs.until_seen {
            self.set_range(inputs.range, scene.settings);
        }
        if self.leader.and_then(|leader| companion.leader(leader)).is_none()
            && let Some(outcome) = self.begin(targets(), inputs, scene.settings, companion)
        {
            return outcome;
        }
        let Some((key, leader)) = self.leader.and_then(|key| Some((key, companion.leader(key)?))) else {
            return Outcome::Continues;
        };
        self.inputs.rides = inputs.rides;
        companion.set_leader(Some(key));
        if scene.is_near_player {
            self.go_on_near(scene, (key, &leader), turn, companion, random)
        } else {
            self.go_on_far(scene, (key, &leader), companion)
        }
    }

    /// Finds the leader. If that does not work, it says how it ends.
    ///
    /// Only the first target counts. If that one is gone and another is there, nothing happens at all, as the original
    /// finds the other, but notes the first.
    fn begin(
        &mut self,
        targets: Option<Vec<Option<ReferenceKey>>>,
        inputs: &Inputs,
        settings: &FollowSettings,
        companion: &impl Companion,
    ) -> Option<Outcome> {
        let targets = targets.unwrap_or_default();
        let is_there = |target: &Option<ReferenceKey>| target.is_some_and(|key| companion.leader(key).is_some());
        if !targets.iter().any(is_there) {
            return Some(Outcome::Failed);
        }
        self.leader = targets.first().copied().flatten();
        if inputs.until_seen {
            // These stay as they are, and are not put in order.
            self.range = [settings.least, settings.most];
        }
        self.inputs = inputs.clone();
        None
    }

    /// Takes the two distances, whichever is the larger one.
    fn set_range(&mut self, [least, most]: [Option<f32>; 2], settings: &FollowSettings) {
        let (least, most) = (least.unwrap_or(settings.least), most.unwrap_or(settings.most));
        self.range = if most >= least { [least, most] } else { [most, least] };
    }

    /// Whether a place ends it.
    fn has_ended<W: Surroundings>(&self, scene: &Scene<'_, W>, leader: ReferenceKey) -> bool {
        let is_at = |area: &Option<Area>, who| area.as_ref().map(|area| area.contains(who, scene.world));
        let Ends { follower_at, leader_at, leader_leaves } = &self.inputs.ends;
        is_at(follower_at, scene.person) == Some(true)
            || is_at(leader_at, leader) == Some(true)
            || is_at(leader_leaves, leader) == Some(false)
    }

    /// Whether the package wants an end, and not to follow forever.
    fn has_places(&self) -> bool {
        let Ends { follower_at, leader_at, leader_leaves } = &self.inputs.ends;
        follower_at.is_some() || leader_at.is_some() || leader_leaves.is_some()
    }

    /// Follows where the player is not close. Nobody sees whether they stop to follow, so they only go to the leader now
    /// and then.
    fn go_on_far<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        (key, leader): (ReferenceKey, &Leader),
        companion: &mut impl Companion,
    ) -> Outcome {
        if self.inputs.warns && !leader.is_unwelcome {
            return Outcome::Succeeded;
        }
        if leader.is_dead || leader.is_disabled || leader.is_deleted {
            return Outcome::Failed;
        }
        companion.set_target(key);
        self.forget_lost_way(companion);
        let [least, most] = self.range;
        if leader.person.is_some() {
            companion.join(key, (least + most) * 0.5);
        }
        if self.has_ended(scene, key) {
            return Outcome::Succeeded;
        }
        let is_on_way = self.way.is_some() && !companion.on_way().is_done;
        let is_too_far = leader.distance_squared.is_none_or(|distance| distance > most * most);
        if !is_on_way && (is_too_far || self.has_places()) && !companion.mount(self.inputs.rides) {
            let aim = leader.person.as_ref().map(aim_at);
            self.way = companion.go(&Order { aim, ignores: Some(key), ..Order::new(leader.place, least) });
        }
        Outcome::Continues
    }

    /// Forgets the way if somebody else has sent them away from it.
    fn forget_lost_way(&mut self, companion: &impl Companion) {
        if self.way != companion.way() {
            self.way = None;
        }
    }

    /// Stops to follow, whether it is finished or not.
    pub fn stop(self, companion: &mut impl Companion) {
        companion.set_sprinting(false);
        if self.inputs.warns {
            companion.stop_to_warn();
        }
        companion.set_leader(None);
    }
}

/// Where somebody looks at the end: where a leader goes who moves, and otherwise to them.
fn aim_at(leader: &LeadingPerson) -> Aim {
    let at = if leader.is_moving {
        Facing::Heading(leader.body.motion.direction.z)
    } else {
        Facing::Toward(leader.body.position)
    };
    Aim { at, tolerance: Some(FACING) }
}
