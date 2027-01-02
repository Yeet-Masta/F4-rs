//! How companions come along: behind somebody who goes through a door, with the player who travels, and into jail.

use f4_forms::{FormId, package::Package};
use f4_navigation::walk::angles;
use f4_world::ReferenceKey;
use glam::{Vec2, Vec3};

use super::{
    followers::{self, Following, Readiness},
    lists::FollowerLists,
    teammates::Teammates,
};
use crate::packages::{
    choose::MadePackage,
    inputs::made::{self, Flight},
    places::Space,
    rules::{flags::Flags, kind::Action},
};

/// What somebody does because whom they follow goes somewhere, in the order in which to do it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// End what interrupts their package.
    EndInterruption,
    /// Stop to fight.
    StopFight,
    /// Let an alarm be, and everybody who fights them stops.
    SettleAlarm,
    /// Come to a halt.
    Halt,
    /// Forget the way on which they are.
    LeaveWay,
    /// Think as if they had not done so for an hour.
    ThinkSoon,
    /// Look for the best package.
    Choose {
        /// Whether they do so now. Otherwise it is when they [think](Self::ThinkSoon) next.
        at_once: bool,
    },
    /// Do not wait for the player any more.
    StopWaiting,
    /// Be somewhere else at once, [with everybody who follows them](followers::line_up).
    GoAlong(Meeting),
    /// Look for a place where one can stand.
    FindSafePlace,
}

/// Where somebody goes [along](Deed::GoAlong) to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Meeting {
    /// Where the player goes.
    Player,
    /// Where the mounts wait.
    Mounts,
}

/// Where somebody appears.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Appearance {
    /// The position in `space`.
    pub position: Vec3,
    /// Where they look, in radians. They neither look up nor down.
    pub heading: f32,
    /// In which room or world. Nobody can appear nowhere.
    pub space: Option<Space>,
}

/// What lies behind a door, for who steps out of it and makes room for their followers.
pub trait Exit {
    /// The place on the way of the person that is so much farther than `from`, in game units. Nothing if they have no way,
    /// or one that ends before that.
    fn on_way(&self, from: Vec3, distance: f32) -> Option<Ahead>;
    /// Whether one can walk at a place: it is on a navigation mesh, or at most 64 units above one.
    fn is_walkable(&self, place: Vec3) -> bool;
    /// How far one can go straight ahead on the meshes.
    fn straight(&self, from: Vec3, to: Vec3) -> Straight;
    /// How high the mesh is at a place.
    fn height(&self, place: Vec3) -> Option<f32>;
}

/// A place on the way of somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ahead {
    /// It is in the same room or world.
    Here(Vec3),
    /// It is in another one, as there is one more door.
    Elsewhere,
}

/// How far one can go straight ahead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Straight {
    /// All the way, to this place on the mesh.
    Free(Vec3),
    /// Only until here.
    Blocked(Vec3),
}

/// Where somebody steps out of a door, so that their company finds room behind them.
///
/// They go on for as long as the whole [line](followers::line_length) is: on their way, or straight ahead if they have
/// none. In front of a wall they stop a `radius` before it. If nobody follows, they stay at `door`.
pub fn step_aside(door: Vec3, heading: f32, radius: f32, line: f32, exit: &impl Exit) -> Vec3 {
    // That is not the same as `line <= 0.0` for what is no number.
    if !(line > 0.0) {
        return door;
    }
    match exit.on_way(door, line) {
        Some(Ahead::Here(place)) => return place,
        Some(Ahead::Elsewhere) => return door,
        None => {}
    }
    if !exit.is_walkable(door) {
        return door;
    }
    let ahead = angles::direction(Vec3::new(0.0, 0.0, heading)).truncate().extend(0.0);
    let goal = door + ahead * line;
    let wall = match exit.straight(door, goal) {
        Straight::Blocked(wall) => wall,
        Straight::Free(place) => match exit.straight(place, goal + ahead * radius) {
            Straight::Free(_) => return place,
            Straight::Blocked(wall) => wall,
        },
    };
    let way = wall - door;
    if way.y * way.y + way.x * way.x + way.z * way.z <= radius * radius {
        return door;
    }
    let place = -(ahead * radius - wall);
    Vec3 { z: exit.height(place).unwrap_or(place.z), ..place }
}

/// Where somebody and a marker are on the way of that person.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnWay {
    /// How far the closest place of the way to the person is, along it.
    pub person: f32,
    /// The same for the marker.
    pub marker: f32,
    /// The position of that place for the marker.
    pub closest: Vec2,
}

/// Whether somebody who escorts the player leads them past a `marker`, as far as their way says.
pub fn leads_to(marker: Vec2, way: OnWay) -> bool {
    /// How near the way comes to it, in game units north and east.
    const NEAR: f32 = 5000.0;

    way.marker > way.person && (way.closest - marker).abs().cmplt(Vec2::splat(NEAR)).all()
}

/// Somebody who may come along when the player goes somewhere else at once.
pub trait Passenger {
    /// Whether they are dead. Who cannot die, and only lies there, is too.
    fn is_dead(&self) -> bool;
    /// Whether they are a companion of the player.
    fn is_teammate(&self) -> bool;
    /// Whether they fight.
    fn is_in_fight(&self) -> bool;
    /// Whether they [follow](Following::follows) the player.
    fn follows_player(&self) -> bool;
    /// Whether they [lead](leads_to) the player to where the player goes now.
    fn leads_there(&self) -> bool;
    /// Whether they wait for the player, by their `WaitingForPlayer`.
    fn waits(&self) -> bool;
    /// Whether they [escort](Following::is_escorting) the player anywhere.
    fn is_escorting(&self) -> bool;
    /// Whether somebody commands them.
    fn is_commanded(&self) -> bool;
    /// Whether they are among those who think the [most](crate::packages::choose::Closeness::High).
    fn is_close(&self) -> bool;
    /// Does something.
    fn act(&mut self, deed: Deed);
}

/// Takes somebody along if they belong to the player, who goes somewhere else at once.
///
/// With `mounts_wait`, who is commanded goes to where the mounts do.
pub fn take_along(person: &mut impl Passenger, mounts_wait: bool) {
    if person.is_dead() {
        return;
    }
    person.act(Deed::EndInterruption);
    if person.is_teammate() && person.is_in_fight() {
        person.act(Deed::StopFight);
        person.act(Deed::Choose { at_once: true });
    }
    if !(person.follows_player() || person.leads_there() || person.waits()) {
        if person.is_escorting() {
            person.act(Deed::LeaveWay);
        }
        return;
    }
    let was_close = person.is_close();
    let meeting = if mounts_wait && person.is_commanded() { Meeting::Mounts } else { Meeting::Player };
    person.act(Deed::GoAlong(meeting));
    if was_close && person.is_close() {
        person.act(Deed::FindSafePlace);
    }
    if person.waits() {
        person.act(Deed::StopWaiting);
        person.act(Deed::Choose { at_once: false });
    }
}

/// What somebody in the [company](FollowerLists::company) of the player does when the player goes through a door.
pub fn pull(is_in_fight: bool, has_mind: bool) -> impl Iterator<Item = Deed> {
    let fight = is_in_fight.then_some(Deed::StopFight);
    fight.into_iter().chain([Deed::Halt]).chain(has_mind.then_some(Deed::ThinkSoon))
}

/// Everybody in the list of the player who looks for a better package at once, because the player went through a door.
pub fn who_rechecks(
    lists: &FollowerLists,
    player: ReferenceKey,
    has_mind: impl Fn(ReferenceKey) -> bool,
) -> impl Iterator<Item = ReferenceKey> {
    lists.of(player).iter().map(|follower| follower.person).filter(move |&person| has_mind(person))
}

/// What somebody close to the player does when the player gets ready to go somewhere: who follows them
/// [closely](Following::follows_closely) chooses what to do.
pub fn get_ready(following: &Following, readiness: Readiness, player: ReferenceKey) -> Option<Deed> {
    following.follows_closely(readiness, player).then_some(Deed::Choose { at_once: false })
}

/// What those who are close to the player do when the player makes peace: all companions do so too.
pub fn make_peace(
    close: impl IntoIterator<Item = ReferenceKey>,
    teammates: &Teammates,
) -> impl Iterator<Item = (ReferenceKey, Deed)> {
    let companions = close.into_iter().filter(|&person| teammates.of(person).is_teammate);
    companions.flat_map(|person| [(person, Deed::SettleAlarm), (person, Deed::StopFight)])
}

/// Where a companion waits for the player who goes to jail, and whether their package has them wait from now on.
///
/// `inside` is where the other side of the door of the jail leads, if there is such a door. A companion `with_package` is
/// told whether to wait.
pub fn go_to_jail(inside: Option<Appearance>, with_package: bool, waits: bool) -> Option<(Appearance, Option<bool>)> {
    inside.map(|inside| (inside, with_package.then_some(waits)))
}

/// The package with which somebody flees who [stays away](crate::packages::tree::guard::stay_away::StayAway) from others.
///
/// From the one that they do now it takes over how fast they are, how they fight, whether they have drawn their weapon, and
/// the quest to which it belongs.
pub fn flee(id: FormId, flight: &Flight, current: Option<&Package>) -> MadePackage {
    let mut made = MadePackage::with_steps(id, Action::CustomFlee, made::flee(flight));
    let package = &mut made.package;
    let mut flags = Flags::MUST_REACH_PLACE | Flags::MUST_COMPLETE;
    if let Some(current) = current {
        flags |= Flags::from_bits_retain(current.flags) & Flags::WEAPON_DRAWN;
        package.combat_style = current.combat_style;
        package.quest = current.quest;
        package.speed = current.speed;
    }
    package.flags = flags.bits();
    made
}
