//! Things that go along with the one that the player moves: what stands on it, or everything that it touches.

use f4_core::maths::{AngleOrder, Transform, rotation::to_angles};
use f4_physics::{Bounds, METER, Near, Pose, Sought};
use glam::Vec3;

use super::{Surroundings, add_new, hold::standing, item::block_around};

/// A thing that could be moved together with others.
#[derive(Clone, Debug, PartialEq)]
pub struct Member<T> {
    /// Where it is.
    pub place: Transform,
    /// The box around its model, in the space of the model.
    pub bounds: Bounds,
    /// The boxes around its bodies, in the world.
    pub boxes: Vec<Bounds>,
    /// What stands on it.
    pub carries: Vec<T>,
    /// Whether it goes along with what it stands on: it can be built, carried or scrapped for components. Anything else
    /// is [hidden](Load::hidden).
    pub comes_along: bool,
    /// Whether it can be chosen: it belongs to the settlement, can be built, stands on no other thing, and is neither
    /// a wire nor somebody who walks.
    pub can_come: bool,
}

/// What stands on a thing that is moved, and on that.
#[derive(Clone, Debug, PartialEq)]
pub struct Load<T> {
    /// What goes along.
    pub things: Vec<T>,
    /// What is hidden meanwhile. It comes back if the thing is put back, and is gone once it has
    /// [moved](super::Origin::has_moved).
    pub hidden: Vec<T>,
}

/// What the player moves at once.
#[derive(Clone, Debug, PartialEq)]
pub struct Selection<T> {
    /// All of it, the first one included.
    pub things: Vec<T>,
    /// What is hidden meanwhile, as for a [`Load`].
    pub hidden: Vec<T>,
    /// The one that is put on the ground: of the lowest ones that which is nearest to the middle.
    pub lowest: T,
}

/// Chooses all things that touch `first`, those that touch them, and so on.
///
/// The original compares boxes around single triangles, so that it also chooses things that are a little further away.
///
/// `member` says what a thing is like, or nothing if it is gone. Without others there is nothing to select.
pub fn expand<S: Surroundings>(
    around: &S,
    first: S::Thing,
    member: impl Fn(S::Thing) -> Option<Member<S::Thing>>,
) -> Option<Selection<S::Thing>> {
    /// Things that are this far apart still touch, in meters.
    const GAP: f32 = 0.1;
    /// How much higher something can be and still be one of the lowest.
    const LEVEL: f32 = 5.0;

    let start = member(first).filter(|start| start.can_come)?;
    let mut things = vec![first];
    for thing in everything_on(first, &member) {
        add_new(&mut things, thing);
    }
    let corners = |member: &Member<S::Thing>| [member.bounds.min, member.bounds.max].map(|at| member.place.point(at));
    let [mut low, mut high] = corners(&start);
    let mut lowest = vec![(first, start.place.translation)];
    let mut next = 0;
    while let Some(&thing) = things.get(next) {
        next += 1;
        for area in member(thing).map(|member| member.boxes).unwrap_or_default() {
            let (shape, pose) = (block_around(area.grown(GAP * METER)), Pose::default());
            let mut hits = Vec::new();
            around
                .physics()
                .closest(&Near { shape: &shape, pose, distance: 0.0, sought: Sought::default() }, &mut hits);
            for other in hits.into_iter().filter_map(|hit| around.owner(hit.body)) {
                if things.contains(&other) {
                    continue;
                }
                let Some(found) = member(other).filter(|found| found.can_come) else { continue };
                things.push(other);
                let [min, max] = corners(&found);
                if min.z < low.z - LEVEL {
                    lowest.clear();
                }
                if min.z <= low.z + LEVEL {
                    lowest.push((other, found.place.translation));
                }
                if min.z < low.z - LEVEL {
                    low.z = min.z;
                }
                low = low.min(min).with_z(low.z);
                high = high.max(max);
            }
        }
    }
    let middle = (low + high).truncate() * 0.5;
    let distance = |place: Vec3| place.truncate().distance_squared(middle);
    let (lowest, _) = lowest.into_iter().min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)))?;
    if things.len() == 1 {
        return None;
    }
    let mut all = Load { things, hidden: Vec::new() };
    for thing in all.things.clone() {
        let load = Load::of(thing, &member);
        load.things.into_iter().for_each(|thing| add_new(&mut all.things, thing));
        load.hidden.into_iter().for_each(|thing| add_new(&mut all.hidden, thing));
    }
    all.things.retain(|thing| !all.hidden.contains(thing));
    Some(Selection { things: all.things, hidden: all.hidden, lowest })
}

/// All that stands on a thing, and on that.
fn everything_on<T: Copy + PartialEq>(thing: T, member: &impl Fn(T) -> Option<Member<T>>) -> Vec<T> {
    let mut found = vec![thing];
    let mut next = 0;
    while let Some(&thing) = found.get(next) {
        next += 1;
        for other in member(thing).map(|member| member.carries).unwrap_or_default() {
            add_new(&mut found, other);
        }
    }
    found.split_off(1)
}

impl<T: Copy + PartialEq> Load<T> {
    /// What stands on a thing that is taken up. `member` is as for [`expand`].
    pub fn of(thing: T, member: &impl Fn(T) -> Option<Member<T>>) -> Self {
        let comes = |thing: &T| member(*thing).is_some_and(|member| member.comes_along);
        let (things, hidden) = everything_on(thing, member).into_iter().partition(comes);
        Self { things, hidden }
    }
}

/// A thing that goes along.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Follower<T> {
    /// The thing.
    pub thing: T,
    /// Where it was before.
    pub place: Vec3,
    /// How it was turned before, as angles.
    pub angles: Vec3,
    /// Where it is, seen from the thing that is moved.
    relative: Transform,
}

/// All things that go along.
#[derive(Clone, Debug, PartialEq)]
pub struct Group<T> {
    followers: Vec<Follower<T>>,
    /// Their wires, which are hidden meanwhile.
    pub wires: Vec<T>,
}

impl<T> Default for Group<T> {
    fn default() -> Self {
        Self { followers: Vec::new(), wires: Vec::new() }
    }
}

impl<T: Copy + PartialEq> Group<T> {
    /// What goes along.
    pub fn followers(&self) -> &[Follower<T>] {
        &self.followers
    }

    /// Lets a thing go along with one that is at `parent`, with this heading. Only its turning about the vertical axis
    /// goes along.
    pub fn add(&mut self, thing: T, place: Vec3, angles: Vec3, parent: Vec3, heading: f32) {
        if !self.followers.iter().any(|follower| follower.thing == thing) {
            let relative = standing(parent, heading).inverse() * standing(place, angles.z);
            self.followers.push(Follower { thing, place, angles, relative });
        }
    }

    /// Where everything is if the thing that is moved is at a place: its place and its heading.
    pub fn poses(&self, place: Vec3, heading: f32) -> impl Iterator<Item = (T, Vec3, f32)> {
        let parent = standing(place, heading);
        self.followers.iter().map(move |follower| {
            let pose = parent * follower.relative;
            (follower.thing, pose.translation, to_angles(AngleOrder::Zxy, &pose.rotation).z)
        })
    }

    /// Whether everything is inside the settlement if the thing that is moved is at a place.
    pub fn is_inside(&self, around: &impl Surroundings, place: Vec3, heading: f32) -> bool {
        self.poses(place, heading).all(|(_, place, _)| around.is_inside(place))
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use glam::Vec3;

    use f4_core::maths::Transform;
    use f4_physics::Bounds;

    use super::{Group, Load, Member};

    #[test]
    fn what_cannot_be_built_is_hidden() {
        // A lamp stands on a crate, which stands on a table, with a sheet of paper.
        let member = |thing: &str| {
            let (carries, comes_along) = match thing {
                "table" => (vec!["crate", "paper"], true),
                "crate" => (vec!["lamp"], true),
                "lamp" => (Vec::new(), true),
                _ => (Vec::new(), false),
            };
            let bounds = Bounds::EMPTY;
            Some(Member { place: Transform::IDENTITY, bounds, boxes: Vec::new(), carries, comes_along, can_come: true })
        };
        let load = Load::of("table", &member);
        assert_eq!(load, Load { things: vec!["crate", "lamp"], hidden: vec!["paper"] });
    }

    #[test]
    fn what_stands_on_a_table_turns_with_it() {
        let mut group = Group::default();
        let parent = Vec3::new(10.0, 0.0, 0.0);
        group.add(7, Vec3::new(10.0, 5.0, 3.0), Vec3::ZERO, parent, 0.0);
        group.add(7, Vec3::ZERO, Vec3::ZERO, parent, 0.0);
        let poses: Vec<_> = group.poses(Vec3::new(0.0, 0.0, 1.0), FRAC_PI_2).collect();
        assert_eq!(poses.len(), 1);
        let (thing, place, heading) = poses[0];
        assert_eq!(thing, 7);
        // Angles of the game go clockwise, seen from above.
        assert!(place.abs_diff_eq(Vec3::new(5.0, 0.0, 4.0), 1e-4), "{place}");
        assert!((heading - FRAC_PI_2).abs() < 1e-5);
    }
}
