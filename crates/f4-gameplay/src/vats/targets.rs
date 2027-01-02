//! Whom and what the player can choose, and in which order.

use std::f32::consts::{PI, TAU};

use f4_core::settings::settings;
use f4_forms::{
    Forms,
    actor_value::ActorValueKind,
    body::{BodyPart, BodyParts},
};
use f4_world::ReferenceKey;
use glam::{Mat3, Vec3};

use crate::camera::picking::Bounds;

settings! {
    /// How targets are chosen.
    pub struct TargetSettings {
        /// Up to this distance, it counts whether there is a wall between a target and the camera.
        sight_distance: f32 = Ini("fVATSPotentialTargetRaycastDist:VATS", 3500.0),
        /// How much it counts for the first target whether it is in the middle of the picture, and not only near.
        angle_weight: f32 = Ini("fVATSInitialTargetAngleWeight:VATS", 10.0),
        /// How much it counts for the stick in which direction the next target is, and not only how far.
        stick_power: f32 = Ini("fVATSThumbstickSelectionAnglePower:VATS", 1.8),
    }
}

/// Nobody is a target from farther away.
pub const FARTHEST: f32 = 5000.0;

/// Somebody or something that could be a target. Besides actors, these are things that fly and can be shot down, such as
/// grenades and mines.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Candidate {
    /// Whether their cell is there.
    pub is_attached: bool,
    /// Whether it has a model now.
    pub has_model: bool,
    /// Whether the camera showed it in the last frame.
    pub is_drawn: bool,
    /// What matters for actors only.
    pub person: Option<Somebody>,
}

/// An actor who could be a target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Somebody {
    /// Whether they are a child.
    pub is_child: bool,
    /// Whether the game keeps V.A.T.S. from them, as scripts can ask for.
    pub is_excluded: bool,
    /// Whether nothing can hit them.
    pub is_ghost: bool,
    /// Whether the game thinks about them now, and whether they are about to appear or to disappear.
    pub fades: Option<bool>,
    /// Whether they are dead.
    pub is_dead: bool,
    /// Whether they are down, which does not count as dead.
    pub is_down: bool,
    /// Whether something makes them invisible.
    pub is_cloaked: bool,
}

impl Candidate {
    /// Whether the player can choose it. With `only_drawn`, it also has to be in the picture.
    pub fn is_valid(&self, only_drawn: bool) -> bool {
        let is_there = self.is_attached && self.has_model && (!only_drawn || self.is_drawn);
        is_there
            && self.person.is_none_or(|person| {
                !person.is_child
                    && !person.is_excluded
                    && !person.is_ghost
                    && person.fades == Some(false)
                    && (person.is_down || !person.is_dead)
                    && !person.is_cloaked
            })
    }
}

impl TargetSettings {
    /// Whether the player sees a candidate. Nothing says that it is not known whether the camera shows it, or whether a
    /// wall is between them.
    pub fn is_seen(&self, distance: f32, is_shown: bool, is_free: Option<bool>) -> bool {
        let is_free = is_free.unwrap_or(false);
        if distance > self.sight_distance { is_shown && is_free } else { is_shown || is_free }
    }
}

/// A target that can be chosen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    /// Who or what it is.
    pub key: ReferenceKey,
    /// Where it stands.
    pub position: Vec3,
    /// The middle of its body.
    pub middle: Vec3,
    /// Whether it is an actor who is no enemy of the player. Those come last.
    pub is_peaceful: bool,
}

/// Where the camera is and where it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Where it is.
    pub position: Vec3,
    /// How it is turned.
    pub turn: Mat3,
}

impl View {
    fn forward(&self) -> Vec3 {
        self.turn.y_axis
    }
}

/// All targets, from left to right, and the one that is chosen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Targets {
    list: Vec<Target>,
    chosen: Option<usize>,
}

impl Targets {
    /// Puts targets into their order: from left to right, beginning behind the player.
    pub fn new(targets: impl IntoIterator<Item = Target>, player: Vec3, heading: f32) -> Self {
        let mut list: Vec<_> = targets.into_iter().collect();
        list.sort_by(|a, b| {
            let [a, b] = [a, b].map(|target| heading_from(player, heading, target.position));
            a.total_cmp(&b)
        });
        Self { list, chosen: None }
    }

    /// All of them.
    pub fn list(&self) -> &[Target] {
        &self.list
    }

    /// The one that is chosen.
    pub fn chosen(&self) -> Option<&Target> {
        self.list.get(self.chosen?)
    }

    /// Chooses the one that is chosen first. Enemies come before others, and what is in front of the camera before what
    /// is behind it. Then it is the nearest one, where what is aside counts as farther away.
    pub fn choose_first(&mut self, settings: &TargetSettings, view: &View) {
        let rank = |target: &Target| {
            let way = target.position - view.position;
            let (ahead, distance) = (way.dot(view.forward()), way.length());
            let angle = if distance > 0.0 { angle_of(ahead / distance) } else { PI };
            (target.is_peaceful, ahead < 0.0, (settings.angle_weight * angle + 1.0) * distance)
        };
        let ranks = self.list.iter().map(rank).enumerate();
        let first = ranks.min_by(|(_, a), (_, b)| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)));
        self.chosen = first.map(|(place, _)| place);
    }

    /// Takes over what was chosen before, if it is still there, and else the first from the left. Says whether it is
    /// another one now.
    pub fn choose_again(&mut self, before: Option<ReferenceKey>) -> bool {
        let kept = self.list.iter().position(|target| Some(target.key) == before);
        self.chosen = kept.or((!self.list.is_empty()).then_some(0));
        kept.is_none()
    }

    /// Chooses the next one to the right, or else to the left.
    pub fn cycle(&mut self, to_the_right: bool) {
        let count = self.list.len();
        if count == 0 {
            return;
        }
        self.chosen = Some(match (self.chosen, to_the_right) {
            (Some(chosen), true) => (chosen + 1) % count,
            (Some(chosen), false) => (chosen + count - 1) % count,
            (None, true) => 0,
            // One step to the left of nothing is two from the right.
            (None, false) => (count * 2 - 2) % count,
        });
    }

    /// Chooses the one that is in the middle of the picture, if any is in front of the camera.
    pub fn choose_faced(&mut self, view: &View) {
        let nearness = |target: &Target| (target.middle - view.position).normalize_or_zero().dot(view.forward());
        let ahead = self.list.iter().map(nearness).enumerate().filter(|&(_, nearness)| nearness > 0.0);
        let best = ahead.reduce(|best, next| if next.1 > best.1 { next } else { best });
        if let (Some(_), Some((place, _))) = (self.chosen, best) {
            self.chosen = Some(place);
        }
    }

    /// Chooses the one in a direction on the screen, as a stick says it: to the right and up. Says whether there is one.
    pub fn choose_towards(&mut self, settings: &TargetSettings, view: &View, [right, up]: [f32; 2]) -> bool {
        let forward = view.forward();
        let wanted = forward.cross(view.turn * Vec3::new(right, 0.0, up)).normalize_or_zero();
        let cost = |target: &Target| {
            let way = (target.middle - view.position).normalize_or_zero();
            let direction = angle_of(forward.cross(way).normalize_or_zero().dot(wanted));
            direction.powf(settings.stick_power) * angle_of(forward.dot(way))
        };
        let others = self.list.iter().enumerate().filter(|&(place, _)| Some(place) != self.chosen);
        let costs = others.map(|(place, target)| (place, cost(target))).filter(|&(_, cost)| cost < f32::MAX);
        let best = costs.reduce(|best, next| if next.1 < best.1 { next } else { best });
        if let Some((place, _)) = best {
            self.chosen = Some(place);
        }
        best.is_some()
    }
}

/// How far to the right something is from where the player looks, within half a turn.
fn heading_from(player: Vec3, heading: f32, place: Vec3) -> f32 {
    let way = place - player;
    let heading = way.x.atan2(way.y) - heading;
    if heading > PI {
        (heading + PI) % TAU - PI
    } else if heading < -PI {
        (heading + PI) % TAU + PI
    } else {
        heading
    }
}

fn angle_of(cosine: f32) -> f32 {
    cosine.clamp(-1.0, 1.0).acos()
}

/// What the camera of the menu shows of a target: see [`Picking`](crate::camera::picking::Picking).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Extent {
    /// Two corners of the box around an actor as they stand now. Nothing if there is none.
    Pose(Option<[Vec3; 2]>),
    /// Where a thing is, and two corners of the box around its model, as if it were at the origin.
    Model(Vec3, [Vec3; 2]),
}

impl Extent {
    /// The middle and the size, with some room around it.
    pub fn bounds(&self) -> Option<Bounds> {
        const ROOM: f32 = 30.0;

        let (position, [low, high]) = match *self {
            Self::Pose(corners) => (Vec3::ZERO, corners?),
            Self::Model(position, corners) => (position, corners),
        };
        Some(Bounds { middle: (low + high) * 0.5 + position, size: (high - low).max_element() + ROOM })
    }
}

/// A part of a target at which the player can aim.
#[derive(Clone, Debug, PartialEq)]
pub struct Part<'a> {
    /// The part. Nothing stands for the whole of something that is no body.
    pub part: Option<&'a BodyPart>,
    /// All [parts of the model](f4_forms::body::BodyPartNumbers::segment) that light up with it.
    pub segments: Vec<u8>,
}

/// What matters for which parts can be chosen.
pub struct Chooser<'a> {
    /// Whether the player strikes. Then they choose only the whole of somebody.
    pub strikes: bool,
    /// Whether the target has the keyword that keeps the player from choosing a part.
    pub is_restricted: bool,
    /// Whether a limb was lost, by its [kind](f4_forms::body::BodyPartNumbers::kind).
    pub is_lost: &'a dyn Fn(u8) -> bool,
    /// Whether the model of the target has a node.
    pub has_node: &'a dyn Fn(&str) -> bool,
}

/// The [kinds](f4_forms::body::BodyPartNumbers::kind) of parts that can be hit. Among the others are the point that others
/// look at, and the weapon.
const KINDS: [u8; 16] = [0, 1, 2, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 20];

/// Whether a part can be hurt on its own.
fn has_condition(part: &BodyPart, forms: &Forms) -> bool {
    let value = part.numbers.actor_value.and_then(|value| forms.get(value));
    value.is_some_and(|value| value.data.kind == ActorValueKind::Condition)
}

/// The limbs that a blow can hit, by their kinds, with how easy each is to hit. See
/// [`Plan::commands`](super::plan::Plan::commands).
pub fn limbs_for_blows(body: &BodyParts, forms: &Forms) -> Vec<(u8, u8)> {
    let limbs = KINDS.iter().filter_map(|&kind| body.part(kind)).filter(|part| has_condition(part, forms));
    limbs.map(|part| (part.numbers.kind, part.numbers.hit_chance)).collect()
}

impl Chooser<'_> {
    /// The parts of a body, in the order in which one goes through them.
    pub fn parts<'b>(&self, body: &'b BodyParts, forms: &Forms) -> Vec<Part<'b>> {
        const HEAD: u8 = 1;

        let mut parts: Vec<Part<'b>> = Vec::new();
        let head = self.strikes.then_some(HEAD);
        for part in head.into_iter().chain(KINDS).filter_map(|kind| body.part(kind)) {
            if !self.can_choose(part, forms) {
                continue;
            }
            // Parts with the same name, such as both halves of an arm, are one.
            let same = if self.strikes || self.is_restricted {
                parts.first_mut()
            } else {
                parts.iter_mut().find(|other| other.part.is_some_and(|other| other.title == part.title))
            };
            if let Some(same) = same {
                same.segments.push(part.numbers.segment);
            } else if part.target.as_deref().is_some_and(self.has_node) {
                parts.push(Part { part: Some(part), segments: vec![part.numbers.segment] });
            }
        }
        parts
    }

    fn can_choose(&self, part: &BodyPart, forms: &Forms) -> bool {
        part.target.as_ref().is_some_and(|target| !target.is_empty())
            && (self.is_restricted || has_condition(part, forms))
            && !(self.is_lost)(part.numbers.kind)
    }
}

/// The part after the one that is chosen, or the one before it.
pub fn next_part(chosen: usize, count: usize, forward: bool) -> Option<usize> {
    (count > 1).then(|| (chosen + if forward { 1 } else { count - 1 }) % count)
}

#[cfg(test)]
mod tests {
    use glam::{Mat3, Vec3};
    use slotmap::KeyData;

    use super::{Extent, Target, TargetSettings, Targets, View, next_part};

    fn targets(places: [(f32, f32); 3]) -> Targets {
        let list = (1..).zip(places).map(|(number, (x, y))| Target {
            key: KeyData::from_ffi(1 << 32 | number).into(),
            position: Vec3::new(x, y, 0.0),
            middle: Vec3::new(x, y, 0.0),
            is_peaceful: false,
        });
        Targets::new(list, Vec3::ZERO, 0.0)
    }

    fn chosen(targets: &Targets) -> (f32, f32) {
        targets.chosen().map(|target| (target.position.x, target.position.y)).unwrap()
    }

    const VIEW: View = View { position: Vec3::ZERO, turn: Mat3::IDENTITY };

    #[test]
    fn one_goes_through_targets_from_left_to_right() {
        let mut targets = targets([(50.0, 100.0), (-50.0, 100.0), (0.0, 400.0)]);
        targets.choose_first(&TargetSettings::default(), &VIEW);
        // The far one is right ahead: 400 against 111.8 * (10 * 0.46 + 1).
        assert_eq!(chosen(&targets), (0.0, 400.0));
        targets.cycle(true);
        assert_eq!(chosen(&targets), (50.0, 100.0));
        targets.cycle(true);
        assert_eq!(chosen(&targets), (-50.0, 100.0));
        targets.cycle(false);
        assert_eq!(chosen(&targets), (50.0, 100.0));
    }

    #[test]
    fn the_stick_goes_to_the_side() {
        let mut targets = targets([(50.0, 100.0), (-50.0, 100.0), (0.0, 400.0)]);
        targets.choose_first(&TargetSettings::default(), &VIEW);
        assert!(targets.choose_towards(&TargetSettings::default(), &VIEW, [-1.0, 0.0]));
        assert_eq!(chosen(&targets), (-50.0, 100.0));
    }

    #[test]
    fn a_single_part_has_no_next_one() {
        assert_eq!([next_part(0, 1, true), next_part(2, 3, true), next_part(0, 3, false)], [None, Some(0), Some(2)]);
    }

    #[test]
    fn a_model_has_some_room_around_it() {
        let corners = [Vec3::new(-10.0, -20.0, 0.0), Vec3::new(10.0, 20.0, 30.0)];
        let bounds = Extent::Model(Vec3::X, corners).bounds().unwrap();
        assert_eq!((bounds.middle, bounds.size), (Vec3::new(1.0, 0.0, 15.0), 70.0));
        assert!(Extent::Pose(None).bounds().is_none());
    }
}
