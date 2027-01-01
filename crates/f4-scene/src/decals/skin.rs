//! Decals on what bones move, such as blood on people.
//!
//! A [`Cut`] is made once, from the corners where the bones have them at that moment. It has the same bones as the mesh,
//! so it goes along with every movement.

use std::ops::Range;

use f4_core::settings::settings;
use f4_formats::nif::shape::TriShape;
use f4_forms::{Link, impact::Impact};
use glam::{Mat3, Vec2, Vec3};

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
    /// On skin, decals are only half as wide as on walls, and as high as they are wide. `turn` is a random angle by
    /// which they are turned once more. Numbers of triangles or corners that the mesh does not have are left out.
    pub fn new(decal: &Decal, turn: f32, pose: Pose<'_>, shown: &[Range<u32>]) -> Option<Self> {
        let seen = Projection::new(decal, turn).corners(pose);
        let mut cut = Self::default();
        let mut new_numbers = vec![None; seen.len()];
        for number in shown.iter().cloned().flatten() {
            let Some(triangle) = pose.triangles.get(number as usize) else { break };
            let numbers = triangle.map(usize::from);
            let [Some(a), Some(b), Some(c)] = numbers.map(|number| pose.corners.get(number)) else { continue };
            let faces_decal = (b - a).cross(c - a).dot(decal.into) < 0.0;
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

/// How a decal is laid on skin.
struct Projection {
    place: Vec3,
    /// From the world to the plane of the picture.
    to_picture: Mat3,
    into: Vec3,
}

impl Projection {
    fn new(decal: &Decal, turn: f32) -> Self {
        let scale = 2.0 / decal.size.x;
        let to_picture = Mat3::from_diagonal(Vec3::new(scale, scale, 1.0)) * Mat3::from_rotation_z(turn);
        Self { place: decal.place, to_picture: to_picture * decal.rotation, into: decal.into }
    }

    fn corners(&self, pose: Pose<'_>) -> Vec<Seen> {
        /// As the cosine of the angle between the decal and the surface.
        const EDGE: f32 = 0.05;
        let normals = pose.normals.iter().map(Some).chain(std::iter::repeat(None));
        let see = |(&corner, normal): (&Vec3, Option<&Vec3>)| Seen {
            picture: (self.to_picture * (corner - self.place)).truncate() + 0.5,
            is_edge_on: normal.is_some_and(|normal| normal.dot(self.into).abs() <= EDGE),
        };
        pose.corners.iter().zip(normals).map(see).collect()
    }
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
