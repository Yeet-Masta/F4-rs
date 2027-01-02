//! Places at furniture: who can use which, how they get there, and where they stand when they leave.
//!
//! Each [`Marker`] of furniture is a place for somebody. The animations that lead into it and out of it decide from where
//! one gets there: [`Site::entries`] and [`Site::exits`] put the end of each animation into the world, and leave out those
//! where something is in the way. Whether anything is there is a question for physics, with a [`Sweep`].
//!
//! Which animations somebody has for a place depends on their graph and on conditions, of which [`foresight`] knows those
//! that only make sense once somebody is there.

pub mod foresight;

use f4_core::{
    maths::{
        Transform,
        rotation::{AngleOrder, from_axis, to_angles},
    },
    settings::settings,
};
use f4_forms::{
    Link,
    activator::{Furniture, Marker},
    keyword::Keyword,
};
use glam::{EulerRot, Mat3, Quat, Vec3};

/// An animation that leads into a place or out of it. `I` is the idle that plays it, and the graph if that matters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way<I> {
    /// Who plays it.
    pub idle: I,
    /// Where it ends, seen from where it begins, for somebody of ordinary size.
    pub end: Vec3,
    /// How one is turned at the end, compared with the start.
    pub turn: Quat,
    /// When the feet touch the ground.
    pub steps: Steps,
}

/// When the animation says that a foot is on the ground (`SyncFootLeft`, `SyncFootRight`), in seconds after its start.
/// So walking can go over into it without a step too many.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[expect(missing_docs, reason = "the names say it")]
pub struct Steps {
    pub left: Option<f32>,
    pub right: Option<f32>,
}

impl Steps {
    fn any(self) -> bool {
        self.left.is_some() || self.right.is_some()
    }
}

/// A point from which somebody gets into a place, or at which they are when they have left it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry<I> {
    /// The idle of the animation in between.
    pub idle: I,
    /// Where it is in the world.
    pub position: Vec3,
    /// Where one looks there: the angle about the z axis.
    pub heading: f32,
    /// When the feet touch the ground.
    pub steps: Steps,
}

/// The ways into one place, or out of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Place<I> {
    /// Which marker of the furniture it is.
    pub marker: usize,
    /// The points.
    pub entries: Vec<Entry<I>>,
}

/// A way that somebody takes in an animation, without looking.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passage {
    /// Where it begins.
    pub from: Vec3,
    /// Where it ends.
    pub to: Vec3,
    /// Whether it leads into the furniture, and not out of it.
    pub is_entry: bool,
}

settings! {
    /// How furniture is used.
    pub struct Use {
        /// How high something can be that does not stop somebody on the way into furniture or out of it, compared with
        /// how tall they are.
        curb: f32 = Game("fFurnitureCurbHeightPerc", 0.1),
        /// How far furniture can lean and still be used, in degrees.
        upright_angle: f32 = Game("fFurnitureUprightAngle", 10.0),
    }
}

/// A ball that physics moves along a [`Passage`] to find out whether something is in the way. [`Met`] says what counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sweep {
    /// Where the middle of the ball begins.
    pub from: Vec3,
    /// Where it ends.
    pub to: Vec3,
    /// How large the ball is.
    pub radius: f32,
}

/// What the ball of a [`Sweep`] has met.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Met {
    /// The furniture that somebody wants to use.
    Furniture,
    /// Somebody else, or whoever wants to use it.
    Person,
    /// The player.
    Player,
    /// A rope or cable.
    Spline,
    /// Power armor without anybody in it.
    PowerArmor,
    /// Anything else, such as a wall.
    Other,
}

impl Met {
    /// Whether it is in the way. The player only is if somebody `minds_player`.
    pub fn is_in_the_way(self, minds_player: bool) -> bool {
        match self {
            Self::Furniture | Self::Person | Self::Spline | Self::PowerArmor => false,
            Self::Player => minds_player,
            Self::Other => true,
        }
    }
}

impl Use {
    /// The cosine of the angle by which furniture can lean. The angle is a bit larger than the setting, so that one that
    /// is exactly as large still counts.
    pub fn upright_cosine(&self) -> f32 {
        (self.upright_angle + 0.001).to_radians().cos()
    }

    /// How to look for what is in the way of somebody who is so wide and so tall. There is nothing to look for if the way
    /// is shorter than they are wide.
    ///
    /// The part right at the free end is left out if somebody gets in, and the part at the furniture if they get out.
    pub fn sweep(&self, passage: &Passage, width: f32, height: f32) -> Option<Sweep> {
        let way = passage.to - passage.from;
        let length = way.length();
        if length <= width {
            return None;
        }
        let margin = way / length * width;
        let raised = Vec3::Z * (self.curb * height + width);
        let (from, to) =
            if passage.is_entry { (passage.from, passage.to - margin) } else { (passage.from + margin, passage.to) };
        Some(Sweep { from: from + raised, to: to + raised, radius: width * 0.5 })
    }
}

/// Furniture that stands somewhere.
#[derive(Clone, Copy, Debug)]
pub struct Site<'a> {
    /// What it is.
    pub furniture: &'a Furniture,
    /// Where it stands.
    pub position: Vec3,
    /// How it is turned about the z axis. That it may lean does not matter.
    pub heading: f32,
    /// The size of whoever uses it, where 1 is ordinary.
    pub user_scale: f32,
}

impl Site<'_> {
    /// The markers that somebody may use. `has` says whether they have a label.
    ///
    /// Some places are only for people with a label. Who has one gets the first such place and no other.
    pub fn markers_for(&self, has: impl Fn(Link<Keyword>) -> bool) -> impl Iterator<Item = (usize, &Marker)> {
        let own = self.furniture.markers.iter().position(|marker| marker.keyword.is_some_and(&has));
        self.furniture.markers.iter().enumerate().filter(move |&(index, marker)| {
            self.furniture.is_marker_enabled(index) && own.map_or(marker.keyword.is_none(), |own| own == index)
        })
    }

    /// The points from which somebody can get into each place. `ways` gives the animations for a marker, and `is_blocked`
    /// says whether something is in the way.
    pub fn entries<I>(
        &self,
        has: impl Fn(Link<Keyword>) -> bool,
        ways: impl FnMut(usize, &Marker) -> Vec<Way<I>>,
        is_blocked: impl FnMut(&Passage) -> bool,
    ) -> Vec<Place<I>> {
        self.places(true, has, ways, is_blocked)
    }

    /// The points at which somebody is who has left each place, in the same way.
    pub fn exits<I>(
        &self,
        has: impl Fn(Link<Keyword>) -> bool,
        ways: impl FnMut(usize, &Marker) -> Vec<Way<I>>,
        is_blocked: impl FnMut(&Passage) -> bool,
    ) -> Vec<Place<I>> {
        self.places(false, has, ways, is_blocked)
    }

    fn places<I>(
        &self,
        are_entries: bool,
        has: impl Fn(Link<Keyword>) -> bool,
        mut ways: impl FnMut(usize, &Marker) -> Vec<Way<I>>,
        mut is_blocked: impl FnMut(&Passage) -> bool,
    ) -> Vec<Place<I>> {
        let mut places = Vec::new();
        for (index, marker) in self.markers_for(has) {
            let place = self.place(marker);
            let entries = ways(index, marker).into_iter().filter_map(|way| {
                let end = self.end(&way);
                let point = place * if are_entries { end.inverse() } else { end };
                let (from, to) = if are_entries {
                    (point.translation, place.translation)
                } else {
                    (place.translation, point.translation)
                };
                (!is_blocked(&Passage { from, to, is_entry: are_entries })).then(|| Entry {
                    idle: way.idle,
                    position: point.translation,
                    heading: to_angles(AngleOrder::Zxy, &point.rotation).z,
                    steps: way.steps,
                })
            });
            let entries: Vec<_> = entries.collect();
            if !entries.is_empty() {
                places.push(Place { marker: index, entries });
            }
        }
        places
    }

    /// The idle with which somebody gets up from a marker. `ground` gives the nearest point where one can walk.
    ///
    /// An idle without [`steps`](Way::steps) that ends within 5 units of such a point is taken at once. Otherwise the one
    /// that ends nearest to one counts.
    pub fn way_up<I>(
        &self,
        marker: &Marker,
        ways: impl IntoIterator<Item = Way<I>>,
        mut ground: impl FnMut(Vec3) -> Option<Vec3>,
        mut is_blocked: impl FnMut(&Passage) -> bool,
    ) -> Option<I> {
        /// The square of how near is near enough.
        const NEAR: f32 = 25.0;

        let place = self.place(marker);
        // The nearest of each kind, with how near it ends.
        let mut plain: Option<(f32, I)> = None;
        let mut with_steps: Option<(f32, I)> = None;
        for way in ways {
            let end = (place * self.end(&way)).translation;
            let distance = ground(end).map_or(f32::MAX, |ground| (end - ground).truncate().length_squared());
            if is_blocked(&Passage { from: place.translation, to: end, is_entry: false }) {
                continue;
            }
            let has_steps = way.steps.any();
            if !has_steps && distance < NEAR {
                return Some(way.idle);
            }
            let best = if has_steps { &mut with_steps } else { &mut plain };
            if best.as_ref().is_none_or(|&(nearest, _)| distance < nearest) {
                *best = Some((distance, way.idle));
            }
        }
        match (plain, with_steps) {
            (Some((near, plain)), Some((other, with_steps))) => {
                let is_nowhere = near == f32::MAX && other == f32::MAX;
                Some(if near < other || is_nowhere { plain } else { with_steps })
            }
            (plain, with_steps) => plain.or(with_steps).map(|(_, idle)| idle),
        }
    }

    /// Where a marker is in the world.
    fn place(&self, marker: &Marker) -> Transform {
        standing(self.position, self.heading) * standing(Vec3::from_array(marker.position), marker.heading)
    }

    /// Where a way ends, seen from its start.
    fn end<I>(&self, way: &Way<I>) -> Transform {
        Transform { rotation: turned(way.turn), translation: way.end * self.user_scale, scale: 1.0 }
    }
}

/// Where somebody can go when they have to get out of furniture at once: the nearest exit, of `marker` if they are at
/// one.
///
/// If there is none that is free, this is where the first of the `ways` out leads from where they are, whatever is in the
/// way there. `user` is where they are.
pub fn nearest_exit<I>(
    exits: &[Place<I>],
    marker: Option<usize>,
    user: &Transform,
    ways: impl FnOnce() -> Option<Way<I>>,
) -> Option<Vec3> {
    let places = exits.iter().filter(|place| marker.is_none_or(|marker| place.marker == marker));
    let mut nearest = None;
    for entry in places.flat_map(|place| &place.entries) {
        let distance = (user.translation - entry.position).length_squared();
        if nearest.is_none_or(|(best, _)| distance < best) {
            nearest = Some((distance, entry.position));
        }
    }
    nearest.map(|(_, position)| position).or_else(|| ways().map(|way| end_from(user, &way)))
}

/// Where somebody gets who plays an animation that leads out of furniture, wherever they are.
///
/// Their size counts twice, as in the original.
pub fn end_from<I>(user: &Transform, way: &Way<I>) -> Vec3 {
    user.point(way.end * user.scale)
}

/// Something that stands upright.
fn standing(translation: Vec3, heading: f32) -> Transform {
    Transform { rotation: from_axis(Vec3::Z, heading), translation, scale: 1.0 }
}

/// How somebody is turned at the end of an animation.
///
/// The original takes the turn apart into angles and puts them together in another order, with the one about the y axis
/// the wrong way around. That changes nothing for those who stand upright at the end, as nearly all do.
fn turned(turn: Quat) -> Mat3 {
    let Vec3 { x, y, z } = to_angles(AngleOrder::Zxy, &Mat3::from_quat(turn));
    Mat3::from_euler(EulerRot::ZYX, -z, y, -x)
}

#[cfg(test)]
mod tests;
