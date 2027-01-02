//! Decals on what bones move, such as blood on people.
//!
//! A [`Cut`] is made once, from the corners where the bones have them at that moment. It has the same bones as the mesh,
//! so it goes along with every movement.

use std::ops::Range;

use f4_core::settings::settings;
use f4_formats::nif::shape::TriShape;
use f4_forms::{Link, impact::Impact};
use glam::{Vec2, Vec3};

use super::{Decal, Quarter};

settings! {
    /// How many decals there can be on what bones move.
    pub struct SkinLimits {
        /// How many there can be. Before the next one is added, the oldest begins to fade.
        most: u32 = Ini("uMaxSkinDecals:Decals", 100),
        /// How many meshes can get one from a single hit.
        most_per_hit: i32 = Preferences("iMaxSkinDecalsPerFrame:Display", 8),
        /// How long each stays before it fades, in seconds.
        lifetime: f32 = Ini("fDecalLifetime:Display", 30.0),
        /// Whether they can also be on what has holes or can be seen through.
        on_see_through: bool = Ini("bAllowDecalsOnAlpha:Decals", true),
    }
}

/// Whether a shape of a body can have decals: what hides the ends of limbs cannot, nor can what is a decal itself.
///
/// `is_see_through` is for what has holes or mixes with what is behind it.
pub fn can_have_decals(name: &str, is_decal: bool, is_see_through: bool, limits: &SkinLimits) -> bool {
    let is_end_of_limb = ["MeatCuff_", "Stump_"].iter().any(|start| name.starts_with(start));
    !is_end_of_limb && !is_decal && (limits.on_see_through || !is_see_through)
}

/// A mesh with its corners where bones have them now, in the world.
#[derive(Clone, Copy, Debug)]
pub struct Pose<'a> {
    /// Places of the corners.
    pub corners: &'a [Vec3],
    /// Where the surface faces at each corner. Empty if the mesh does not say it.
    pub normals: &'a [Vec3],
    /// The corners of each triangle.
    pub triangles: &'a [[u16; 3]],
}

/// The triangles of a decal on a mesh.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cut {
    /// For each corner, its number in the mesh, from where it has its bones, and its place in the picture.
    pub corners: Vec<(u16, Vec2)>,
    /// The three corners of each triangle, as numbers in [`Self::corners`].
    pub triangles: Vec<[u16; 3]>,
    /// The number that each triangle has in the mesh. If a limb comes off, this says what goes with it.
    pub sources: Vec<u32>,
}

/// A corner as the decal sees it.
#[derive(Clone, Copy, Debug)]
struct Seen {
    /// Its place in the picture, which goes from 0 to 1.
    picture: Vec2,
    /// Whether the surface is seen from the edge there, where the picture would be drawn out too far.
    is_edge_on: bool,
}

impl Cut {
    /// Cuts a decal out of the triangles in `shown`, or gives nothing if it touches none.
    ///
    /// On skin, decals are only half as wide as on walls, and as high as they are wide. Numbers of triangles or corners
    /// that the mesh does not have are left out.
    pub fn new(decal: &Decal, pose: Pose<'_>, shown: &[Range<u32>]) -> Option<Self> {
        let into = decal.rotation.z_axis;
        let seen = see(decal, pose);
        let mut cut = Self::default();
        let mut new_numbers = vec![None; seen.len()];
        for number in shown.iter().cloned().flatten() {
            let Some(triangle) = pose.triangles.get(number as usize) else { break };
            let numbers = triangle.map(usize::from);
            let [Some(a), Some(b), Some(c)] = numbers.map(|number| pose.corners.get(number)) else { continue };
            let faces_decal = (b - a).cross(c - a).dot(into) < 0.0;
            if !faces_decal || !is_in_picture(numbers.map(|number| seen[number])) {
                continue;
            }
            cut.triangles.push(triangle.map(|old| {
                *new_numbers[usize::from(old)].get_or_insert_with(|| {
                    cut.corners.push((old, in_quarter(seen[usize::from(old)].picture, decal.quarter)));
                    // There are no more than in the mesh, whose numbers have 16 bits too.
                    (cut.corners.len() - 1) as u16
                })
            }));
            cut.sources.push(number);
        }
        (!cut.triangles.is_empty()).then_some(cut)
    }
}

/// Lays a decal on the corners of a mesh.
fn see(decal: &Decal, pose: Pose<'_>) -> Vec<Seen> {
    /// As the cosine of the angle between the decal and the surface.
    const EDGE: f32 = 0.05;
    let [right, down, into] = [decal.rotation.x_axis, decal.rotation.y_axis, decal.rotation.z_axis];
    let scale = 2.0 / decal.size.x;
    let normals = pose.normals.iter().map(Some).chain(std::iter::repeat(None));
    let see = |(&corner, normal): (&Vec3, Option<&Vec3>)| {
        let from_middle = corner - decal.place;
        Seen {
            picture: Vec2::new(from_middle.dot(right), from_middle.dot(down)) * scale + 0.5,
            is_edge_on: normal.is_some_and(|normal| normal.dot(into).abs() <= EDGE),
        }
    };
    pose.corners.iter().zip(normals).map(see).collect()
}

/// Whether a triangle can have a part in the picture. It is fast rather than exact, and lets some through that have none.
fn is_in_picture(corners: [Seen; 3]) -> bool {
    let is_in = |corner: Seen| corner.picture.cmpge(Vec2::ZERO).all() && corner.picture.cmple(Vec2::ONE).all();
    // On one side of the picture and on the other.
    let [low, high] =
        [Vec2::min, Vec2::max].map(|of| of(of(corners[0].picture, corners[1].picture), corners[2].picture));
    let reaches_across = (low.cmplt(Vec2::ZERO) & high.cmpgt(Vec2::ONE)).any();
    corners.iter().any(|&corner| !corner.is_edge_on && (is_in(corner) || reaches_across))
}

/// The same place in only a quarter of a picture.
fn in_quarter(place: Vec2, quarter: Option<Quarter>) -> Vec2 {
    let start = match quarter {
        None => return place,
        Some(Quarter::TopLeft) => Vec2::ZERO,
        Some(Quarter::TopRight) => Vec2::new(0.5, 0.0),
        Some(Quarter::BottomLeft) => Vec2::new(0.0, 0.5),
        Some(Quarter::BottomRight) => Vec2::splat(0.5),
    };
    place * 0.5 + start
}

/// The triangles of a shape that are in groups and shown. Each group is given by its first index and its triangles.
pub fn shown_triangles(shape: &TriShape, groups: impl IntoIterator<Item = (u32, u32)>) -> Vec<Range<u32>> {
    let count = u32::try_from(shape.triangles.len()).unwrap_or(u32::MAX);
    let range = |(start, triangles): (u32, u32)| {
        let first = (start / 3).min(count);
        first..first.saturating_add(triangles).min(count)
    };
    groups.into_iter().map(range).filter(|range| !range.is_empty()).collect()
}

/// A decal on a mesh. `K` names the mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct SkinMark<K> {
    /// The mesh.
    pub on: K,
    /// The impact, which says what it looks like.
    pub impact: Link<Impact>,
    /// Its triangles.
    pub cut: Cut,
}

/// How far a decal on skin is in its life.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Life {
    /// It is there, and for how long, in seconds.
    There(f32),
    /// It fades, and for how long it has.
    Fading(f32),
}

/// All decals on what bones move.
#[derive(Clone, Debug)]
pub struct SkinMarks<K> {
    /// The oldest first.
    marks: Vec<(SkinMark<K>, Life)>,
}

impl<K> Default for SkinMarks<K> {
    fn default() -> Self {
        Self { marks: Vec::new() }
    }
}

impl<K: PartialEq> SkinMarks<K> {
    /// How long they take to fade, in seconds.
    const FADE_TIME: f32 = 1.0;

    /// Adds a decal. If there are as many as there can be, the oldest that does not fade yet begins to do so.
    pub fn add(&mut self, mark: SkinMark<K>, limits: &SkinLimits) {
        if u32::try_from(self.marks.len()).unwrap_or(u32::MAX) >= limits.most
            && let Some((_, life)) = self.marks.iter_mut().find(|(_, life)| matches!(life, Life::There(_)))
        {
            *life = Life::Fading(0.0);
        }
        self.marks.push((mark, Life::There(0.0)));
    }

    /// Goes on with the time.
    pub fn update(&mut self, seconds: f32, limits: &SkinLimits) {
        self.marks.retain_mut(|(_, life)| match life {
            Life::There(age) => {
                *age += seconds;
                if *age > limits.lifetime {
                    *life = Life::Fading(0.0);
                }
                true
            }
            Life::Fading(age) => {
                *age += seconds;
                *age <= Self::FADE_TIME
            }
        });
    }

    /// All decals, and how visible each is.
    pub fn iter(&self) -> impl Iterator<Item = (&SkinMark<K>, f32)> {
        self.marks.iter().map(|(mark, life)| {
            let visibility = match life {
                Life::There(_) => 1.0,
                Life::Fading(age) => 1.0 - age / Self::FADE_TIME,
            };
            (mark, visibility)
        })
    }

    /// Takes away the decals on a mesh.
    pub fn remove_from(&mut self, mesh: &K) {
        self.marks.retain(|(mark, _)| mark.on != *mesh);
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::*;
    use crate::decals::facing;

    /// A wall that faces west, as two triangles of 8 by 8, with its corners counted from below on the south side. The
    /// third triangle is the back of the wall.
    const CORNERS: [Vec3; 4] =
        [Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 8.0, 0.0), Vec3::new(5.0, 8.0, 8.0), Vec3::new(5.0, 0.0, 8.0)];
    const TRIANGLES: [[u16; 3]; 3] = [[0, 2, 1], [0, 3, 2], [0, 1, 2]];
    /// All triangles, and only the back with some that there are not.
    const ALL: Range<u32> = 0..3;
    const BACK: Range<u32> = 2..9;
    const WALL: Pose<'_> = Pose { corners: &CORNERS, normals: &[], triangles: &TRIANGLES };

    fn decal(size: f32) -> Decal {
        Decal { place: Vec3::new(5.0, 4.0, 4.0), rotation: facing(Vec3::X), size: Vec3::splat(size), quarter: None }
    }

    #[test]
    fn pictures_are_not_skewed() {
        // Half of 16 is as wide as the wall, so each corner of the wall is a corner of the picture. The original turns
        // the decal the wrong way around, which is a skewed picture unless it lies flat.
        let cut = Cut::new(&decal(16.0), WALL, &[ALL]).unwrap();
        assert_eq!(cut.sources, [0, 1]);
        let mut places: Vec<_> = cut.corners.iter().map(|(_, place)| place.to_array()).collect();
        places.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(places, [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]]);

        let quarter = Decal { quarter: Some(Quarter::BottomRight), ..decal(16.0) };
        let cut = Cut::new(&quarter, WALL, &[ALL]).unwrap();
        assert!(cut.corners.iter().all(|(_, place)| place.cmpge(Vec2::splat(0.5)).all()));
    }

    #[test]
    fn decals_beside_a_mesh_are_not_there() {
        let beside = Decal { place: Vec3::new(5.0, 40.0, 4.0), ..decal(16.0) };
        assert_eq!(Cut::new(&beside, WALL, &[ALL]), None);
        // Hidden triangles, and some that there are not.
        assert_eq!(Cut::new(&decal(16.0), WALL, &[BACK]), None);
    }

    #[test]
    fn the_oldest_decal_fades_first() {
        let limits = SkinLimits { most: 2, ..SkinLimits::default() };
        let mark = |on| SkinMark { on, impact: Link::new(FormId(1)), cut: Cut::default() };
        let mut marks = SkinMarks::default();
        let seen = |marks: &SkinMarks<u32>| marks.iter().map(|(mark, seen)| (mark.on, seen)).collect::<Vec<_>>();
        (0..3).for_each(|on| marks.add(mark(on), &limits));
        marks.update(0.25, &limits);
        assert_eq!(seen(&marks), [(0, 0.75), (1, 1.0), (2, 1.0)]);
        marks.update(1.0, &limits);
        assert_eq!(seen(&marks), [(1, 1.0), (2, 1.0)]);
        // After half a minute, they fade by themselves.
        marks.update(29.0, &limits);
        marks.update(0.5, &limits);
        assert_eq!(seen(&marks), [(1, 0.5), (2, 0.5)]);
        marks.remove_from(&1);
        assert_eq!(seen(&marks), [(2, 0.5)]);
    }
}
