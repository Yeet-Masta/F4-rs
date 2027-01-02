//! The triangles of a bolt.

use f4_core::{maths::Sphere, random::Random};
use f4_formats::nif::shape::VertexLayout;
use glam::{Vec2, Vec3};
use half::f16;

use super::{Division, Numbers};

/// How many corners are around each point of a branch: two for each strip.
const AROUND: usize = 4;

/// A bolt of lightning with its branches.
#[derive(Clone, Debug)]
pub struct Bolt {
    branches: Vec<Branch>,
    corners: Vec<Corner>,
    triangles: Vec<[u16; 3]>,
    bound: Sphere,
    /// How far it bends now.
    bend: f32,
}

/// The bolt itself, or a branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Branch {
    /// What it grows from, or nothing for the bolt itself.
    pub parent: Option<usize>,
    /// How many branches there are between it and the bolt. That one has 0, and its own branches 1.
    pub depth: u16,
    /// Its first corner.
    first: usize,
    /// How often it is cut in half.
    halvings: u16,
}

/// A corner of the triangles of a bolt.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corner {
    /// Where it is.
    pub position: Vec3,
    /// Its place in the texture: across the branch, and along it.
    pub texture: Vec2,
    /// How solid it is. Its color is white.
    pub alpha: f32,
}

impl Branch {
    /// How many pieces it has, one after the other.
    pub fn pieces(self) -> usize {
        1 << self.halvings
    }

    fn corners(self) -> std::ops::Range<usize> {
        self.first..self.first + (self.pieces() + 1) * AROUND
    }

    /// Two strips of triangles along it.
    fn triangles(self) -> impl Iterator<Item = [u16; 3]> {
        let piece = move |piece: usize| {
            let first = self.first + piece * AROUND;
            let strip = |first: usize| {
                let [left, right] = [first, first + 1];
                [[left, right, left + AROUND], [right, right + AROUND, left + AROUND]]
            };
            [strip(first), strip(first + 2)]
        };
        (0..self.pieces()).flat_map(piece).flatten().map(|corners| corners.map(|corner| corner as u16))
    }
}

impl Bolt {
    /// What a corner in [`vertices`](Self::vertices) consists of: its position, its place in the texture and its color.
    pub const LAYOUT: VertexLayout = VertexLayout { bits: 0x42_3000_0500_0406 };

    /// A bolt that has no form yet. There is none if it is not cut at all or more often than 12 times, or if it has more
    /// corners than a mesh can have.
    pub fn new(division: Division, dice: &mut Random) -> Option<Self> {
        const MOST: u16 = 12;
        if !(1..=MOST).contains(&division.halvings) {
            return None;
        }
        let mut branches = Vec::new();
        grow(&mut branches, None, division, 0, dice)?;
        let count = branches.last()?.corners().end;
        let triangles = branches.iter().flat_map(|branch| branch.triangles()).collect();
        let corners = vec![Corner::default(); count];
        Some(Self { branches, corners, triangles, bound: Sphere::default(), bend: 0.0 })
    }

    /// The bolt itself and all branches. Each comes after what it grows from.
    pub fn branches(&self) -> &[Branch] {
        &self.branches
    }

    /// Its corners.
    pub fn corners(&self) -> &[Corner] {
        &self.corners
    }

    /// The three corners of each triangle. They stay the same.
    pub fn triangles(&self) -> &[[u16; 3]] {
        &self.triangles
    }

    /// The sphere around it, which ends of branches can leave.
    pub fn bound(&self) -> Sphere {
        self.bound
    }

    /// Its corners for the graphics card.
    pub fn vertices(&self) -> Vec<u8> {
        self.corners.iter().flat_map(Corner::bytes).collect()
    }

    /// Gives it a new form.
    pub fn strike(&mut self, numbers: &Numbers, dice: &mut Random) {
        self.bound = Sphere::default();
        self.bend = numbers.bend;
        for index in 0..self.branches.len() {
            let branch = self.branches[index];
            let reach = Reach::new(branch.depth, numbers, dice);
            let mut offsets = vec![Vec2::ZERO; branch.pieces() + 1];
            bend(&mut offsets, reach.bend, dice);
            let origin = branch.parent.map_or(Vec3::ZERO, |parent| self.fork(self.branches[parent], dice));
            let fades = if branch.parent.is_none() { numbers.fades } else { numbers.branches_fade };
            let corners = &mut self.corners[branch.corners()];
            place(corners, &offsets, origin, &reach);
            color(corners, branch.parent.is_none(), fades);

            let radius = (reach.length * 0.5).max(reach.bend + reach.half_width);
            let center = origin + Vec3::Y * (reach.length * 0.5);
            self.bound = self.bound.merge(Sphere { center, radius });
        }
    }

    /// Where a new branch grows from another: at a random point of its first half.
    fn fork(&self, parent: Branch, dice: &mut Random) -> Vec3 {
        let point = dice.index_between(0, parent.pieces() as u32 / 2) as usize;
        let [left, right, ..] = self.corners[parent.first + point * AROUND..] else { return Vec3::ZERO };
        (left.position + right.position) * 0.5
    }

    /// Bends it more or less without a new form. A bolt that is straight stays so, which gives `false`.
    pub fn bend_to(&mut self, bend: f32) -> bool {
        let before = std::mem::replace(&mut self.bend, bend);
        if before == 0.0 {
            return false;
        }
        let factor = bend / before;
        for around in self.corners.as_chunks_mut::<AROUND>().0 {
            let middle = ((around[0].position + around[1].position) * 0.5).with_y(0.0);
            let change = middle * factor - middle;
            around.iter_mut().for_each(|corner| corner.position += change);
        }
        self.bound.radius *= factor;
        true
    }
}

/// How far a branch goes.
struct Reach {
    length: f32,
    half_width: f32,
    bend: f32,
}

impl Reach {
    fn new(depth: u16, numbers: &Numbers, dice: &mut Random) -> Self {
        let depth = f32::from(depth);
        let size = 0.5_f32.powf(depth);
        let variation = 0.25_f32.powf(depth) * (dice.signed_unit() * numbers.length_variation);
        Self {
            length: size * numbers.length + variation,
            half_width: numbers.branch_width.powf(depth) * numbers.width * 0.5,
            bend: size * numbers.bend,
        }
    }
}

/// Adds a branch and all that grows from it. There is nothing if it gets too many corners.
fn grow(
    branches: &mut Vec<Branch>,
    parent: Option<usize>,
    division: Division,
    depth: u16,
    dice: &mut Random,
) -> Option<()> {
    let Division { halvings, branches: average, branches_variation: variation } = division;
    let first = branches.last().map_or(0, |last| last.corners().end);
    let branch = Branch { parent, depth, first, halvings };
    // The original goes on with numbers that are too small, and draws something else.
    if branch.corners().end > usize::from(u16::MAX) {
        return None;
    }
    let own = branches.len();
    branches.push(branch);
    let least = average.saturating_sub(variation);
    let count = dice.index_between(least.into(), u32::from(average) + u32::from(variation) + 1);
    let division =
        Division { halvings: halvings.saturating_sub(1), branches: average / 2, branches_variation: variation / 2 };
    for _ in 0..count {
        grow(branches, Some(own), division, depth + 1, dice)?;
    }
    Some(())
}

/// Moves the points between two ends to one side, those in the middle the farthest. Then it does the same with both
/// halves, half as far.
fn bend(offsets: &mut [Vec2], most: f32, dice: &mut Random) {
    let pieces = offsets.len() - 1;
    let angle = dice.angle();
    let offset = Vec2::new(angle.cos() * most, angle.sin() * most);
    let step = 1.0 / pieces as f32;
    for (number, point) in offsets.iter_mut().enumerate().take(pieces).skip(1) {
        *point += offset * (1.0 - (number as f32 * step - 0.5).abs() * 2.0);
    }
    let middle = pieces / 2;
    if middle + 1 < pieces {
        bend(&mut offsets[..=middle], most * 0.5, dice);
        bend(&mut offsets[middle..], most * 0.5, dice);
    }
}

/// Puts the corners of a branch around its points.
fn place(corners: &mut [Corner], offsets: &[Vec2], origin: Vec3, reach: &Reach) {
    let pieces = offsets.len() - 1;
    let step = reach.length / pieces as f32;
    let along_step = 1.0 / pieces as f32;
    for (number, (around, offset)) in corners.as_chunks_mut::<AROUND>().0.iter_mut().zip(offsets).enumerate() {
        let (number, half) = (number as f32, reach.half_width);
        let sides = [Vec2::new(-half, 0.0), Vec2::new(half, 0.0), Vec2::new(0.0, half), Vec2::new(0.0, -half)];
        for (index, (corner, side)) in around.iter_mut().zip(sides).enumerate() {
            let at = *offset + side;
            corner.position = Vec3::new(at.x, number * step, at.y) + origin;
            corner.texture = Vec2::new((index % 2) as f32, number * along_step);
        }
    }
}

/// Says how solid the corners of a branch are. The bolt begins with nothing, and all end with nothing.
fn color(corners: &mut [Corner], is_bolt: bool, fades: bool) {
    let points = corners.as_chunks_mut::<AROUND>().0;
    let last = points.len() - 1;
    let scale = 1.0 / (last * last) as f32;
    for (number, around) in points.iter_mut().enumerate() {
        let alpha = match number {
            0 => f32::from(u8::from(!is_bolt)),
            _ if number == last => 0.0,
            _ if fades => 1.0 - number as f32 * scale * number as f32,
            _ => 1.0,
        };
        around.iter_mut().for_each(|corner| corner.alpha = alpha);
    }
}

impl Corner {
    fn bytes(&self) -> impl Iterator<Item = u8> {
        let position = self.position.extend(0.0).to_array().map(f32::to_le_bytes);
        let texture = self.texture.to_array().map(|number| f16::from_f32(number).to_le_bytes());
        let color = [255, 255, 255, (self.alpha * 255.0) as u8];
        position.into_iter().flatten().chain(texture.into_iter().flatten()).chain(color)
    }
}
