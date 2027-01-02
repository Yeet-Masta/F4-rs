//! The map of places that people have or go to in fights.
//!
//! Nobody goes to a place that somebody else has, into the line of fire of a friend, or to where a friend would be in
//! their own. Enemies do not count, apart from one question.

use std::{
    collections::BTreeMap,
    f32::consts::{FRAC_PI_2, PI, TAU},
};

use f4_core::{
    maths::{Sphere, direction, heading},
    settings::settings,
};
use f4_world::ActorKey;
use glam::Vec3;

use crate::{
    combat::{
        controller::Fighter,
        events::{EventKind, Listener, PathState},
        shapes::{Body, Capsule, CapsuleSizes, Segment, Shape, Solid},
    },
    detection::cones::turn,
};

settings! {
    /// How far people keep away from each other.
    pub struct PlacesSettings {
        /// How much farther a place reaches than the body of who has it.
        buffer: f32 = Game("fCombatPositionRadiusBuffer", 8.0),
        /// How many degrees are left between two people around a target.
        angle_buffer: f32 = Game("fCombatPositionAngleBuffer", 0.25),
        /// Who cannot shoot farther than this has no line of fire that matters.
        least_range: f32 = Game("fCombatPositionLOFMinimumRange", 384.0),
    }
}

/// Which of their places is meant. Nobody has more than one of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Purpose {
    /// Where somebody is, or where they go to.
    Main,
    /// The end of a way that is only a part of another one.
    PartOfWay,
}

/// A place that somebody has: a ball around where they will stand.
pub type TakenPlace = Sphere;

/// What has to be known of people for the map.
pub trait Crowd {
    /// Whether somebody is still in the game.
    fn is_there(&self, actor: ActorKey) -> bool;
    /// Whether two fight each other.
    fn are_fighting(&self, actor: ActorKey, other: ActorKey) -> bool;
    /// How large somebody is, and where they are.
    fn body(&self, actor: ActorKey) -> Body;
    /// How wide the model of somebody is.
    fn width(&self, actor: ActorKey) -> f32;
    /// Where somebody shoots.
    fn line_of_fire(&self, actor: ActorKey) -> LineOfFire;
    /// The direction in which somebody aims, in radians.
    fn aim_heading(&self, actor: ActorKey) -> f32;
}

/// Where somebody shoots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineOfFire {
    /// How far their weapons reach. 0 for who does not fight.
    pub range: f32,
    /// How high their eyes are.
    pub eye_height: f32,
    /// At what they shoot: for the player what is under the crosshair, if their weapon is drawn, and for others where
    /// they [saw their target last](crate::combat::state::TargetSight::last_visible_place).
    pub target: Option<Vec3>,
}

/// What happened to a way that somebody takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    /// What was done with it before.
    pub from: PathState,
    /// What is done with it now.
    pub to: PathState,
    /// Where it ends, if it was found.
    pub destination: Option<Vec3>,
    /// Whether it is a part of another way.
    pub is_part: bool,
    /// Whether it should have a part that is a way of its own, and has none yet.
    pub lacks_part: bool,
    /// Whether somebody is moved along it by an animation.
    pub is_animated: bool,
}

/// How far one could go around a target to each side before somebody is in the way, in radians. It is negative if
/// somebody is there already. The sides are those of who looks at the target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    /// Clockwise, as seen from above.
    pub left: f32,
    /// Counterclockwise.
    pub right: f32,
}

/// Lets a fighter have a place in [`Places`] as long as they fight. It is one of the things that they
/// [keep](Fighter::kept).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlaceKeeper {
    /// The fighter, if they are still there.
    pub actor: Option<ActorKey>,
}

/// The places that people have in fights.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    /// In an order that does not change from run to run.
    pub(super) taken: BTreeMap<(ActorKey, Purpose), TakenPlace>,
}

impl PlaceKeeper {
    /// What the map has to hear of a fighter: [ways](Places::follow_way), and that they [move](Places::take) somewhere
    /// without one.
    const EVENTS: [EventKind; 2] = [EventKind::PathChanged, EventKind::Moved];

    /// Takes the place where a fighter with a radius is when their fight begins.
    pub fn begin(
        fighter: &mut Fighter,
        here: Vec3,
        radius: f32,
        places: &mut Places,
        settings: &PlacesSettings,
    ) -> Self {
        let this = Self { actor: Some(fighter.actor) };
        this.listen(fighter);
        places.take(fighter.actor, Purpose::Main, here, radius, settings);
        this
    }

    /// Lets the map hear of what the fighter does. That has to be done again after loading.
    pub fn listen(self, fighter: &mut Fighter) {
        Self::EVENTS.into_iter().for_each(|event| fighter.listeners.listen(event, Listener::Places));
    }

    /// Gives up all places of the fighter when their fight is over.
    pub fn end(self, fighter: &mut Fighter, places: &mut Places) {
        Self::EVENTS.into_iter().for_each(|event| fighter.listeners.leave(event, Listener::Places));
        if let Some(actor) = self.actor {
            places.leave_all(actor);
        }
    }
}

impl Places {
    /// Takes a place for somebody with a radius, instead of the one that they had for the same purpose.
    pub fn take(&mut self, actor: ActorKey, purpose: Purpose, at: Vec3, radius: f32, settings: &PlacesSettings) {
        self.taken.insert((actor, purpose), settings.around(at, radius));
    }

    /// Gives up the place that somebody has for a purpose.
    pub fn leave(&mut self, actor: ActorKey, purpose: Purpose) {
        self.taken.remove(&(actor, purpose));
    }

    /// Gives up all places that somebody has, as when their fight is over.
    pub fn leave_all(&mut self, actor: ActorKey) {
        self.taken.retain(|&(other, _), _| other != actor);
    }

    /// The place that somebody has.
    pub fn of(&self, actor: ActorKey, purpose: Purpose) -> Option<Vec3> {
        self.taken.get(&(actor, purpose)).map(|place| place.center)
    }

    /// Takes in what happened to a way of somebody with a radius, who is at `here`.
    pub fn follow_way(&mut self, actor: ActorKey, way: &Way, here: Vec3, radius: f32, settings: &PlacesSettings) {
        let purpose = if way.is_part { Purpose::PartOfWay } else { Purpose::Main };
        if let (PathState::Following, Some(destination)) = (way.to, way.destination) {
            self.take(actor, purpose, destination, radius, settings);
            if way.lacks_part {
                self.leave(actor, Purpose::PartOfWay);
            }
            return;
        }
        let has_ended = was_taken(way.from) && is_over(way.to);
        if !has_ended || way.is_animated && way.to != PathState::Completed {
            return;
        }
        if way.is_part && way.to == PathState::Failed {
            self.leave(actor, Purpose::PartOfWay);
        } else {
            self.take(actor, purpose, here, radius, settings);
        }
    }

    /// Whether nobody else has a place where somebody with a radius would stand, be it a friend or an enemy.
    pub fn is_empty(&self, actor: ActorKey, radius: f32, at: Vec3, settings: &PlacesSettings) -> bool {
        let wanted = settings.around(at, radius);
        self.taken.iter().all(|(&(other, _), place)| other == actor || !touches(place, &wanted))
    }

    /// Whether no friend has a place where somebody would stand.
    pub fn is_free(&self, actor: ActorKey, at: Vec3, crowd: &impl Crowd, settings: &PlacesSettings) -> bool {
        let wanted = settings.around(at, crowd.body(actor).radius);
        self.friends(actor, crowd).all(|(_, place)| !touches(place, &wanted))
    }

    /// The same, and a place where the shots of no friend pass.
    pub fn is_out_of_fire(
        &self,
        actor: ActorKey,
        at: Vec3,
        crowd: &impl Crowd,
        settings: &PlacesSettings,
        sizes: &CapsuleSizes,
    ) -> bool {
        let body = capsule(actor, at, crowd, sizes);
        self.is_free(actor, at, crowd, settings)
            && self
                .friends(actor, crowd)
                .all(|(other, place)| settings.fire(other, place.center, crowd).is_none_or(|fire| !meet(&fire, &body)))
    }

    /// The same, and a place from which no friend would be hit.
    pub fn is_good_to_shoot(
        &self,
        actor: ActorKey,
        at: Vec3,
        crowd: &impl Crowd,
        settings: &PlacesSettings,
        sizes: &CapsuleSizes,
    ) -> bool {
        let Some(fire) = settings.fire(actor, at, crowd) else {
            return self.is_out_of_fire(actor, at, crowd, settings, sizes);
        };
        self.is_out_of_fire(actor, at, crowd, settings, sizes)
            && self
                .friends(actor, crowd)
                .all(|(other, place)| !meet(&fire, &capsule(other, place.center, crowd, sizes)))
    }

    /// How far somebody could go around a target, at a distance from it, without coming too near to a friend or into a
    /// friend's line of fire. It is never more than a quarter of a turn.
    pub fn free_arc(
        &self,
        actor: ActorKey,
        target: Vec3,
        distance: f32,
        crowd: &impl Crowd,
        settings: &PlacesSettings,
    ) -> Arc {
        let circle = Circle::new(actor, target, distance, crowd, settings);
        let mut arc = Arc { left: FRAC_PI_2, right: FRAC_PI_2 };
        for (other, place) in self.friends(actor, crowd) {
            let limits = [circle.limit_by_body(place), circle.limit_by_fire(place, other, crowd)];
            for (side, angle) in limits.into_iter().flatten() {
                let free = match side {
                    Side::Left => &mut arc.left,
                    Side::Right => &mut arc.right,
                };
                *free = free.min(angle);
            }
        }
        arc
    }

    /// The places of all others who are there and do not fight somebody.
    fn friends<'a>(
        &'a self,
        actor: ActorKey,
        crowd: &'a impl Crowd,
    ) -> impl Iterator<Item = (ActorKey, &'a TakenPlace)> + 'a {
        self.taken
            .iter()
            .map(|(&(other, _), place)| (other, place))
            .filter(move |&(other, _)| other != actor && crowd.is_there(other) && !crowd.are_fighting(actor, other))
    }
}

fn was_taken(state: PathState) -> bool {
    match state {
        PathState::Building | PathState::Following | PathState::Retrying | PathState::Paused => true,
        PathState::None
        | PathState::Completed
        | PathState::Failed
        | PathState::Queued
        | PathState::Built
        | PathState::Requeuing => false,
    }
}

/// Whether nobody is on a way any more, or not yet again.
fn is_over(state: PathState) -> bool {
    match state {
        PathState::Completed | PathState::Failed | PathState::Queued | PathState::Built | PathState::Requeuing => true,
        PathState::None | PathState::Building | PathState::Following | PathState::Retrying | PathState::Paused => false,
    }
}

fn touches(place: &TakenPlace, other: &TakenPlace) -> bool {
    let reach = place.radius + other.radius;
    (place.center - other.center).length_squared() < reach * reach
}

fn meet(one: &Capsule, other: &Capsule) -> bool {
    Shape::from(Solid::Capsule(*one)).overlaps(&Solid::Capsule(*other).into())
}

/// The space that somebody would take up at a place.
fn capsule(actor: ActorKey, at: Vec3, crowd: &impl Crowd, sizes: &CapsuleSizes) -> Capsule {
    Body { feet: at, leaning_head: None, ..crowd.body(actor) }.capsule(sizes, 0.0)
}

impl PlacesSettings {
    fn around(&self, at: Vec3, radius: f32) -> TakenPlace {
        Sphere { center: at, radius: self.buffer + radius }
    }

    /// Where the shots of somebody would pass if they stood at a place.
    fn fire(&self, actor: ActorKey, at: Vec3, crowd: &impl Crowd) -> Option<Capsule> {
        let LineOfFire { range, eye_height, target } = crowd.line_of_fire(actor);
        let target = target.filter(|_| range >= self.least_range)?;
        let eyes = at + Vec3::Z * eye_height;
        Some(Capsule { segment: Segment::between(eyes, target), radius: crowd.width(actor) * 0.5 })
    }
}

#[derive(Clone, Copy)]
enum Side {
    Left,
    Right,
}

impl Side {
    /// On which side of somebody who looks in a direction a vector points.
    fn of(vector: Vec3, looking: Vec3) -> Self {
        if flat_dot(vector, to_the_right(looking)) > 0.0 { Self::Right } else { Self::Left }
    }

    /// 1 for what is on the right, and -1 for the left.
    fn sign(self) -> f32 {
        match self {
            Self::Left => -1.0,
            Self::Right => 1.0,
        }
    }

    fn is_right(self) -> bool {
        matches!(self, Self::Right)
    }
}

/// A unit vector to the right of a direction, as seen from above.
fn to_the_right(looking: Vec3) -> Vec3 {
    direction(looking.cross(Vec3::Z))
}

/// How far two vectors point in the same direction on a map.
fn flat_dot(one: Vec3, other: Vec3) -> f32 {
    one.x * other.x + one.y * other.y
}

/// The circle around a target on which somebody could go.
struct Circle {
    target: Vec3,
    /// Where they are now.
    here: Vec3,
    /// The direction from the target to them, as an angle and as a unit vector.
    angle: f32,
    outwards: Vec3,
    /// How near to the target their body comes, and how far away from it.
    inner: f32,
    outer: f32,
    /// How much of the circle they need, in radians, by their radius and by the width of their model.
    radius_angle: f32,
    width_angle: f32,
}

impl Circle {
    fn new(actor: ActorKey, target: Vec3, distance: f32, crowd: &impl Crowd, settings: &PlacesSettings) -> Self {
        const DEGREE: f32 = PI / 180.0;

        let body = crowd.body(actor);
        let to_actor = body.feet - target;
        let angle = heading(to_actor).unwrap_or_else(|| {
            let back = (crowd.aim_heading(actor) - PI) % TAU;
            if back < 0.0 { back + TAU } else { back }
        });
        let radius = settings.buffer + body.radius;
        let angle_per_unit = 1.0 / distance;
        let buffer = settings.angle_buffer * DEGREE;
        Self {
            target,
            here: body.feet,
            angle,
            outwards: direction(to_actor),
            inner: distance - radius,
            outer: radius + distance,
            radius_angle: radius * angle_per_unit + buffer,
            width_angle: crowd.width(actor) * 0.5 * angle_per_unit + buffer,
        }
    }

    /// How far one could go until the place of somebody else. Nothing if that is far from the circle, or on the other
    /// side of the target.
    fn limit_by_body(&self, place: &TakenPlace) -> Option<(Side, f32)> {
        let to_place = place.center - self.target;
        let distance_squared = to_place.truncate().length_squared();
        let reach = place.radius + self.outer;
        if flat_dot(to_place, self.outwards) <= 0.0 || distance_squared >= reach * reach {
            return None;
        }
        let side = Side::of(self.here - place.center, self.outwards);
        let distance = distance_squared.sqrt();
        let edge = heading(to_place)? + place.radius / distance * side.sign();
        let own = if distance < self.inner - place.radius { self.width_angle } else { self.radius_angle };
        Some((side, turn(self.angle, edge).abs() - own))
    }

    /// How far one could go until the line of fire of somebody else who stands at a place. Nothing if the line does not
    /// come near the circle.
    fn limit_by_fire(&self, place: &TakenPlace, other: ActorKey, crowd: &impl Crowd) -> Option<(Side, f32)> {
        let aim = crowd.line_of_fire(other).target?;
        let half_width = crowd.width(other) * 0.5;
        let (to_place, to_aim) = (place.center - self.target, aim - self.target);

        // Both ends are so near to the target that the line never comes to the circle.
        let inner = self.inner - half_width;
        let inner_squared = inner * inner;
        if to_place.truncate().length_squared() <= inner_squared && to_aim.length_squared() <= inner_squared {
            return None;
        }
        let line = Segment::between(place.center, aim);
        // As in the original, which divides by 0 here: one cannot go to the right at all, however far away somebody is
        // who shoots straight up or down.
        if line.vector().truncate().length_squared() == 0.0 {
            return Some((Side::Right, -self.radius_angle));
        }
        let reach = half_width + self.outer;
        if line.map_distance_squared_to(self.target) >= reach * reach {
            return None;
        }

        // The edge of the line that is on the side of who goes around the target.
        let shot = line.vector();
        let near_side = Side::of(self.here - place.center, shot);
        let edge_start = place.center + to_the_right(shot) * half_width * near_side.sign();
        // If the target is on the same side, the body has to stay out of the line with its far end.
        let is_target_beside = flat_dot(to_place.cross(Vec3::Z), shot) > 0.0;
        let circle = if is_target_beside == near_side.is_right() { self.outer } else { self.inner };

        let goes_outwards = flat_dot(self.outwards, shot) > 0.0;
        let crossing = crossing(edge_start - self.target, shot, circle, goes_outwards);
        let crossing = edge_start + shot * crossing - self.target;
        let to_crossing = turn(self.angle, heading(crossing).unwrap_or(self.angle));

        let side = if goes_outwards == near_side.is_right() { Side::Right } else { Side::Left };
        // Going to the right makes the angle smaller.
        let is_past = side.is_right() != (to_crossing < 0.0);
        let angle = if is_past { -to_crossing.abs() } else { to_crossing.abs() };
        Some((side, angle - self.radius_angle))
    }
}

/// The part of a line after which it crosses a circle around the origin, as on a map: the last time or the first. The
/// nearest point if it never does.
fn crossing(start: Vec3, line: Vec3, radius: f32, last: bool) -> f32 {
    let per_length = 1.0 / line.truncate().length_squared();
    let along = flat_dot(-start, line);
    let missing = along * along * per_length - start.truncate().length_squared() + radius * radius;
    let root = (missing * per_length).max(0.0).sqrt();
    let nearest = along * per_length;
    if last { nearest + root } else { nearest - root }
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Sphere;
    use slotmap::KeyData;

    use super::{ActorKey, PathState, Places, PlacesSettings, Purpose, Vec3, Way};

    fn actor(number: u64) -> ActorKey {
        KeyData::from_ffi((1 << 32) | number).into()
    }

    #[test]
    fn nobody_stands_where_somebody_goes() {
        let (settings, mut places) = (PlacesSettings::default(), Places::default());
        places.take(actor(1), Purpose::Main, Vec3::ZERO, 20.0, &settings);
        assert_eq!(places.taken[&(actor(1), Purpose::Main)], Sphere { center: Vec3::ZERO, radius: 28.0 });
        // Both bodies have a radius of 20 and 8 units around them.
        let is_empty = |who, x| places.is_empty(actor(who), 20.0, Vec3::X * x, &settings);
        assert_eq!([is_empty(2, 55.0), is_empty(2, 56.0), is_empty(1, 0.0)], [false, true, true]);
    }

    #[test]
    fn who_follows_a_way_has_its_end() {
        let (settings, mut places) = (PlacesSettings::default(), Places::default());
        let way = Way {
            from: PathState::Building,
            to: PathState::Following,
            destination: Some(Vec3::X),
            is_part: false,
            lacks_part: false,
            is_animated: false,
        };
        let mut follow = |way: Way| {
            places.follow_way(actor(1), &way, Vec3::Y, 1.0, &settings);
            places.of(actor(1), Purpose::Main)
        };
        assert_eq!(follow(way), Some(Vec3::X));
        let failed = Way { from: PathState::Following, to: PathState::Failed, ..way };
        // While an animation moves them, they are not where they are.
        assert_eq!(follow(Way { is_animated: true, ..failed }), Some(Vec3::X));
        assert_eq!(follow(failed), Some(Vec3::Y));
        places.leave_all(actor(1));
        assert_eq!(places, Places::default());
    }
}
