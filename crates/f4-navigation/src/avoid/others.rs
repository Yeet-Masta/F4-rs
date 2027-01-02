//! Others who walk around, and what somebody's path has to do with them.
//!
//! Those who move can be dodged, see [`choice`](super::choice). Around those who stand still there has to be another path.
//! So somebody remembers who is close, and whether they have stopped or begun to walk.

use f4_core::settings::settings;
use glam::Vec3;

use super::{Hazard, HazardKind, Mover, Verdict, outline::MovingBall};
use crate::walk::{choice::Path, speed::SLOWEST};

settings! {
    /// Whom somebody looks out for.
    pub struct OthersSettings {
        /// Whether anybody does at all.
        is_used: bool = Ini("bUseActorAvoidance:Pathfinding", true),
        /// Who does not dodge looks for another path after so many seconds if somebody is still on it.
        patience: f32 = Ini("fMaxTimeSizeAvoidNode:Pathfinding", 1.0),
        /// Others matter who are this close, in game units.
        nearest: f32 = Ini("fMinAvoidanceRadius:Pathfinding", 256.0),
        /// Nobody matters who is farther away than this.
        farthest: f32 = Ini("fMaxAvoidanceRadius:Pathfinding", 512.0),
        /// Between the two, others matter whom somebody could get to in so many seconds.
        seconds: f32 = Ini("fAvoidanceTimeDelta:Pathfinding", 3.0),
        /// How many count at most. There are never more than 32.
        most: i32 = Ini("iMaxActorsToAvoid:Pathfinding", 10),
        /// For how many seconds somebody who is blocked tries to dodge.
        longest_block: f32 = Ini("fMaxTimeBlockedByActors:Pathfinding", 1.0),
        /// How much farther than their radius a path stays away from others.
        hazard_room: f32 = Ini("fAvoidNodeRadiusAdd:Pathfinding", 11.0),
        /// What it costs to go through others, as [`Hazard::cost`].
        hazard_cost: f32 = Ini("fAvoidNodeCost:Pathfinding", 24.0),
    }
}

/// Who of two goes around the other: the one with the lower standing. `f4_ai` works it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Standing {
    /// How important they are.
    pub rank: u32,
    /// What decides if that is the same.
    pub tie: u32,
}

impl Default for Standing {
    /// Who does not know their standing yet makes way for nobody.
    fn default() -> Self {
        Self { rank: u32::MAX, tie: 0 }
    }
}

/// Somebody who is close. `K` tells one from the other.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Neighbor<K> {
    /// Who it is.
    pub who: K,
    /// Where they are.
    pub position: Vec3,
    /// The unit vector in which they move in the world.
    pub direction: Vec3,
    /// How fast they move.
    pub speed: f32,
    /// How much room they take.
    pub radius: f32,
    /// Whether others go around them.
    pub standing: Standing,
}

/// Answers who is around somebody.
pub trait Crowd<K> {
    /// Those who are closest to a position, and not farther away than this. The one who asks can be among them.
    fn nearest(&self, position: Vec3, within: f32, most: usize) -> Vec<Neighbor<K>>;

    /// The standing of the one who asks if they go this fast.
    fn standing(&self, speed: f32) -> Standing;

    /// Whether the one who asks has noticed somebody. Nobody goes around those whom they have not.
    fn has_noticed(&self, other: K) -> bool;
}

/// For whom somebody makes way on a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Courtesy<K> {
    /// For all who have a higher standing.
    Usual,
    /// For nobody.
    None,
    /// As usual, and for these whatever their standing is.
    Also(Vec<K>),
    /// As usual, but not for these.
    Except(Vec<K>),
}

impl<K: PartialEq> Courtesy<K> {
    /// Whether somebody makes way for another one whom they have noticed.
    pub fn is_for(&self, own: Standing, other: &K, theirs: Standing) -> bool {
        match self {
            Self::Usual => theirs > own,
            Self::None => false,
            Self::Also(list) => list.contains(other) || theirs > own,
            Self::Except(list) => !list.contains(other) && theirs > own,
        }
    }
}

/// What matters about others of what somebody has asked for when they got their path.
#[derive(Clone, Debug, PartialEq)]
pub struct Errand<K> {
    /// For whom they make way.
    pub courtesy: Courtesy<K>,
    /// How fast they go, where 1 is walking and 2 is running. Nothing if the request does not say.
    pub pace: Option<f32>,
}

/// Somebody whom another one watches.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Watched<K> {
    /// How they were in the last frame. The radius is the one that they had when they came close.
    pub neighbor: Neighbor<K>,
    /// Where the current path goes around them, if it does.
    pub avoided_at: Option<Vec3>,
    /// Seconds since they came close, or since they last stood on the path.
    pub age: f32,
    /// Whether the path has to be another one because of them.
    pub needs_path: bool,
}

/// How somebody who looks out for others gets ahead.
#[derive(Clone, Copy)]
pub struct Going<'a> {
    /// The path, if there is one.
    pub path: Option<&'a dyn Path>,
    /// How far it is to where they will stop.
    pub to_stop: f32,
    /// How fast they were to move in the last frame.
    pub current_speed: f32,
    /// Whether they dodge others who move.
    pub dodges: bool,
    /// For how many seconds dodging has not helped, as [`Evasion::blocked`](super::choice::Evasion::blocked).
    pub blocked: f32,
    /// Whether they are on their way along a path, and so have looked around in this frame already.
    pub is_on_way: bool,
}

/// Looks out for others.
#[derive(Clone, Debug, PartialEq)]
pub struct Others<K> {
    pub(super) me: K,
    pub(super) errand: Option<Errand<K>>,
    pub(super) watched: Vec<Watched<K>>,
    pub(super) standing: Standing,
    /// Whether they only say around whom a path has to go, and do not look after the path.
    pub(super) gives_hazards_only: bool,
}

impl<K: Copy + PartialEq> Others<K> {
    /// Somebody who knows nobody yet.
    pub fn new(me: K) -> Self {
        Self { me, errand: None, watched: Vec::new(), standing: Standing::default(), gives_hazards_only: false }
    }

    /// Somebody who only asks for [`Self::hazards`], and goes on with the path then, whoever comes. Some controllers want
    /// that.
    pub fn for_hazards_only(me: K) -> Self {
        Self { gives_hazards_only: true, ..Self::new(me) }
    }

    /// Says whether they only give [`Self::hazards`], as in [`Self::for_hazards_only`], or look after the path as well.
    pub fn set_hazards_only(&mut self, gives_hazards_only: bool) {
        self.gives_hazards_only = gives_hazards_only;
    }

    /// Everybody whom they watch.
    pub fn watched(&self) -> &[Watched<K>] {
        &self.watched
    }

    /// Goes along a path from now on.
    pub fn set_path(&mut self, errand: Errand<K>) {
        self.errand = Some(errand);
    }

    /// Forgets everybody, as the path is done.
    pub fn finish_path(&mut self) {
        self.watched.clear();
    }

    /// Forgets the path, and everybody.
    pub fn clear_path(&mut self) {
        self.errand = None;
        self.watched.clear();
    }

    /// Looks after the path in a frame.
    pub fn next(
        &mut self,
        mover: &Mover<'_>,
        going: &Going<'_>,
        crowd: &dyn Crowd<K>,
        settings: &OthersSettings,
    ) -> Verdict {
        let is_rude = self.errand.as_ref().is_some_and(|errand| errand.courtesy == Courtesy::None);
        if !settings.is_used || self.gives_hazards_only || is_rude {
            return Verdict::Continue;
        }
        self.look_around(mover.seconds, mover, going, crowd, settings);
        let Some(errand) = self.errand.as_ref().filter(|_| going.to_stop > mover.size.length * 0.5) else {
            return Verdict::Continue;
        };
        let tries_too_long = going.dodges && going.blocked > settings.longest_block;
        let verdict = |watched: &Watched<K>| match watched.needs_path {
            _ if !makes_way(errand, self.standing, &watched.neighbor, crowd) => None,
            true => Some(Verdict::Repath),
            false => tries_too_long.then_some(Verdict::Fail(None)),
        };
        self.watched.iter().find_map(verdict).unwrap_or_default()
    }

    /// The places that another path has to go around, for somebody who asks for it with this errand. Those who walk are
    /// not among them if somebody dodges.
    ///
    /// Who is not on their way yet looks around for this.
    pub fn hazards(
        &mut self,
        errand: &Errand<K>,
        mover: &Mover<'_>,
        going: &Going<'_>,
        crowd: &dyn Crowd<K>,
        settings: &OthersSettings,
    ) -> Vec<Hazard> {
        if !going.is_on_way {
            self.look_around(0.0, mover, going, crowd, settings);
        }
        let standing = crowd.standing(mover.body.at_pace(errand.pace.unwrap_or(1.0)));
        let mut hazards = Vec::new();
        for watched in &mut self.watched {
            let Neighbor { position, radius, speed, .. } = watched.neighbor;
            let is_dodged = going.dodges && speed >= SLOWEST;
            let counts = !is_dodged && makes_way(errand, standing, &watched.neighbor, crowd);
            if counts {
                let radius = settings.hazard_room + radius;
                hazards.push(Hazard { position, radius, cost: settings.hazard_cost, kind: HazardKind::Blocked });
            }
            (watched.avoided_at, watched.needs_path) = (counts.then_some(position), false);
        }
        hazards
    }

    /// The others whom somebody dodges, each as wide as both together.
    pub fn balls(&self, mover: &Mover<'_>, crowd: &dyn Crowd<K>) -> Vec<MovingBall> {
        let Some(errand) = &self.errand else { return Vec::new() };
        let others = self.watched.iter().map(|watched| &watched.neighbor);
        let others = others.filter(|other| makes_way(errand, self.standing, other, crowd));
        let ball = |other: &Neighbor<K>| MovingBall {
            center: other.position,
            radius: mover.size.radius + other.radius,
            velocity: other.direction * other.speed,
        };
        others.map(ball).collect()
    }

    /// Whether somebody is closer than this to anybody whom they watch.
    pub fn is_anybody_close(&self, mover: &Mover<'_>, distance: f32) -> bool {
        self.errand.is_some()
            && self.watched.iter().any(|Watched { neighbor, .. }| {
                let reach = mover.size.radius + distance + neighbor.radius;
                (neighbor.position - mover.body.position).length_squared() < reach * reach
            })
    }

    /// Finds out who is close now.
    fn look_around(
        &mut self,
        seconds: f32,
        mover: &Mover<'_>,
        going: &Going<'_>,
        crowd: &dyn Crowd<K>,
        settings: &OthersSettings,
    ) {
        /// What the original has room for.
        const ROOM: usize = 32;
        let position = mover.body.position;
        let reach = settings.seconds * going.current_speed;
        let reach = if reach > settings.farthest { settings.farthest } else { reach.max(settings.nearest) };
        let most = usize::try_from(settings.most).map_or(ROOM, |most| most.min(ROOM));
        let near = crowd.nearest(position, reach + mover.size.length * 0.5, most);
        let old = std::mem::take(&mut self.watched);
        let is_level = |other: &Neighbor<K>| is_beside(other.position, position, mover);
        for neighbor in near.into_iter().filter(|other| other.who != self.me && is_level(other)) {
            let before = old.iter().find(|watched| watched.neighbor.who == neighbor.who);
            self.watched.push(watch(before, neighbor, seconds, mover, going, settings));
        }
        let speed = self.errand.as_ref().and_then(|errand| errand.pace).map_or(0.0, |pace| mover.body.at_pace(pace));
        self.standing = crowd.standing(speed);
    }
}

/// Whether somebody with this standing goes around another one.
fn makes_way<K: Copy + PartialEq>(
    errand: &Errand<K>,
    own: Standing,
    other: &Neighbor<K>,
    crowd: &dyn Crowd<K>,
) -> bool {
    crowd.has_noticed(other.who) && errand.courtesy.is_for(own, &other.who, other.standing)
}

/// How somebody is watched from now on.
fn watch<K: Copy>(
    before: Option<&Watched<K>>,
    neighbor: Neighbor<K>,
    seconds: f32,
    mover: &Mover<'_>,
    going: &Going<'_>,
    settings: &OthersSettings,
) -> Watched<K> {
    let moves = neighbor.speed >= SLOWEST;
    let moved = before.is_none_or(|before| before.neighbor.speed >= SLOWEST);
    let mut watched = match before {
        Some(before) => Watched {
            neighbor: Neighbor { radius: before.neighbor.radius, ..neighbor },
            age: before.age + seconds,
            ..*before
        },
        None => Watched { neighbor, avoided_at: None, age: 0.0, needs_path: false },
    };
    if going.dodges {
        match (moved, moves) {
            (true, false) => watched.needs_path = is_on_path(&watched.neighbor, mover, going.path),
            // The path still goes around where they stood.
            (false, true) => watched.needs_path = watched.avoided_at.is_some(),
            (true, true) | (false, false) => {}
        }
    } else {
        let has_changed = moved != moves || settings.patience < watched.age;
        watched.needs_path = has_changed && is_on_path(&watched.neighbor, mover, going.path);
        if watched.needs_path {
            watched.age = 0.0;
        }
    }
    watched
}

/// Whether two positions are on the same floor for somebody of this height.
fn is_beside(other: Vec3, position: Vec3, mover: &Mover<'_>) -> bool {
    const TOLERANCE: f32 = 1.1;
    (other.z - position.z).abs() < mover.size.height * TOLERANCE
}

/// Whether somebody who follows a path would touch another one who stands there.
fn is_on_path<K>(other: &Neighbor<K>, mover: &Mover<'_>, path: Option<&dyn Path>) -> bool {
    let Some((place, _)) = path.and_then(|path| path.closest(other.position)) else { return false };
    let reach = mover.size.width * 0.5 + other.radius;
    let distance_squared = (place.position - other.position).truncate().length_squared();
    is_beside(place.position, other.position, mover) && distance_squared < reach * reach
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        avoid::Size,
        walk::{
            Body,
            choice::{PathPlace, TurnInPlace},
        },
    };

    /// A path along the y axis.
    struct North;

    impl Path for North {
        fn direction(&self) -> Option<Vec3> {
            Some(Vec3::Y)
        }

        fn after(&self, _: f32) -> Option<PathPlace> {
            None
        }

        fn closest(&self, position: Vec3) -> Option<(PathPlace, f32)> {
            Some((PathPlace { position: Vec3::Y * position.y, direction: Vec3::Y }, position.y))
        }

        fn turn_in_place(&self) -> Option<TurnInPlace> {
            None
        }

        fn direction_after(&self, _: f32) -> Option<Vec3> {
            None
        }
    }

    /// Somebody whom others notice, or not.
    struct One(Neighbor<char>, bool);

    impl Crowd<char> for One {
        fn nearest(&self, position: Vec3, within: f32, _: usize) -> Vec<Neighbor<char>> {
            Vec::from_iter((self.0.position.distance(position) < within).then_some(self.0))
        }

        fn standing(&self, _: f32) -> Standing {
            Standing { rank: 5, tie: 0 }
        }

        fn has_noticed(&self, _: char) -> bool {
            self.1
        }
    }

    fn neighbor(x: f32, speed: f32) -> Neighbor<char> {
        let standing = Standing { rank: 5, tie: 1 };
        Neighbor { who: 'b', position: Vec3::new(x, 100.0, 0.0), direction: Vec3::X, speed, radius: 20.0, standing }
    }

    #[test]
    fn who_stops_on_the_path_is_in_the_way() {
        let (body, settings) = (Body::default(), OthersSettings::default());
        let size = Size { radius: 20.0, width: 40.0, height: 120.0, ..Size::default() };
        let mover = Mover { body: &body, direction: Vec3::Y, size, seconds: 0.1 };
        let mut going = Going {
            path: Some(&North),
            to_stop: 500.0,
            current_speed: 100.0,
            dodges: true,
            blocked: 0.0,
            is_on_way: false,
        };
        let errand = Errand { courtesy: Courtesy::Usual, pace: Some(1.0) };
        let mut others = Others::new('a');
        others.set_path(errand.clone());
        let mut next =
            |going: &Going<'_>, other, is_noticed| others.next(&mover, going, &One(other, is_noticed), &settings);
        // Those who walk get dodged, until that does not help any more.
        assert_eq!(next(&going, neighbor(30.0, 50.0), true), Verdict::Continue);
        going.blocked = 1.5;
        assert_eq!(next(&going, neighbor(30.0, 50.0), true), Verdict::Fail(None));
        going.blocked = 0.0;
        // Half of the width and the radius are 40 together.
        assert_eq!(next(&going, neighbor(41.0, 0.0), true), Verdict::Continue);
        assert_eq!(next(&going, neighbor(39.0, 50.0), true), Verdict::Continue);
        assert_eq!(next(&going, neighbor(39.0, 0.0), false), Verdict::Continue);
        assert_eq!(next(&going, neighbor(39.0, 0.0), true), Verdict::Repath);

        let here = One(neighbor(39.0, 0.0), true);
        let hazards = others.hazards(&errand, &mover, &going, &here, &settings);
        let position = Vec3::new(39.0, 100.0, 0.0);
        assert_eq!(hazards, [Hazard { position, radius: 31.0, cost: 24.0, kind: HazardKind::Blocked }]);
        assert_eq!(others.next(&mover, &going, &here, &settings), Verdict::Continue);
        // Once they walk again, the path need not go around that place.
        assert_eq!(others.next(&mover, &going, &One(neighbor(39.0, 50.0), true), &settings), Verdict::Repath);
        assert_eq!(others.balls(&mover, &here)[0].radius, 40.0);
    }

    #[test]
    fn courtesy_has_exceptions() {
        let [low, high] = [1, 2].map(|rank| Standing { rank, tie: 0 });
        let is_for = |courtesy: Courtesy<char>| [low, high].map(|own| courtesy.is_for(own, &'b', high));
        assert_eq!(is_for(Courtesy::Usual), [true, false]);
        assert_eq!(is_for(Courtesy::None), [false, false]);
        assert_eq!(is_for(Courtesy::Also(vec!['b'])), [true, true]);
        assert_eq!(is_for(Courtesy::Except(vec!['b'])), [false, false]);
        assert_eq!(is_for(Courtesy::Except(vec!['c'])), [true, false]);
    }
}
