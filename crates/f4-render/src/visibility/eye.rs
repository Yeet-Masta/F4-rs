use f4_formats::visibility::{Bounds, Side};
use glam::{Mat4, Vec3, Vec4};

use super::mask::{Mask, Rectangle, SIZE, bits};
use crate::View;

/// How many pixels there are from the middle of the picture to its edge.
const HALF: f32 = SIZE as f32 / 2.0;

/// How much larger a shape is drawn to each side, in pixels. The game divides by way of the processor's estimate, which
/// is off by up to 1.5 / 4096. We divide exactly, and must not lose what the game sees for its error.
const PIXEL_MARGIN: f32 = HALF * 2.0 / 4096.0;

/// The camera of a query. Places are relative to it from here on, so that large coordinates lose nothing.
#[derive(Clone, Debug)]
pub(super) struct Eye {
    pub(super) position: Vec3,
    /// From places to those in the picture, before the division.
    matrix: Mat4,
    /// Planes around what it sees, with their fronts inside. Their normals have any length. The first is the nearest.
    planes: [Vec4; 6],
    /// The box around what it sees.
    reach: Bounds,
    /// How much larger boxes are to each side than they should be, as the game's coordinates are not exact.
    pub(super) margin: f32,
    /// The same in the picture, before the division.
    margin_in_picture: f32,
    /// Whether left and right are the other way round than usual.
    is_mirrored: bool,
}

/// The box around the corners of the view at these depths.
fn around(inverse: &Mat4, depths: impl Iterator<Item = f32>) -> Bounds {
    let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let places = depths.flat_map(|depth| corners.map(|[x, y]| inverse.project_point3(Vec3::new(x, y, depth))));
    places.fold(Bounds { low: Vec3::INFINITY, high: Vec3::NEG_INFINITY }, |around, place| Bounds {
        low: around.low.min(place),
        high: around.high.max(place),
    })
}

/// The box around all of the view. As in the game, it is a little larger to where the camera looks.
fn reach(inverse: &Mat4, forward: Vec3, margin: f32) -> Bounds {
    /// How much of its size is added.
    const PART: f32 = 0.0001;
    /// If the camera looks this little along an axis, the game's rounding says to which side.
    const LEVEL: f32 = 0.0001;

    let Bounds { low, high } = around(inverse, [0.0, 1.0].into_iter());
    let added = (high - low) * PART;
    let margin = Vec3::splat(margin);
    let level = forward.length() * LEVEL;
    Bounds {
        low: low - margin - Vec3::select(forward.cmplt(Vec3::splat(level)), added, Vec3::ZERO),
        high: high + margin + Vec3::select(forward.cmpgt(Vec3::splat(-level)), added, Vec3::ZERO),
    }
}

/// The corners of a box in the picture, before the division. The bits of the number of a corner say on which axes it has
/// the higher coordinate.
struct Corners([Vec4; 8]);

/// A line in the picture: what to add for each pixel to the right and up. What is behind it is less than 0.
#[derive(Clone, Copy)]
struct Line {
    start: f32,
    right: f32,
    up: f32,
}

impl Eye {
    pub(super) fn new(view: &View) -> Self {
        /// The game computes with places in the world, and each number has 24 bits. Some steps add up.
        const ERROR: f32 = 8.0 / (1 << 23) as f32;

        let matrix = view.combined();
        let [x, y, depth, size] = [0, 1, 2, 3].map(|row| matrix.row(row));
        let margin = (view.position.abs().max_element() + 1.0) * ERROR;
        let scale = [x, y, depth, size].map(|row| row.truncate().abs().element_sum()).into_iter().fold(0.0, f32::max);
        Self {
            position: view.position,
            matrix,
            planes: [depth, size - depth, size - x, size + x, size - y, size + y],
            reach: reach(&matrix.inverse(), depth.truncate(), margin),
            margin,
            margin_in_picture: margin * scale,
            is_mirrored: x.truncate().cross(y.truncate()).dot(size.truncate()) < 0.0,
        }
    }

    /// A box relative to the camera, and larger by `margin` to each side.
    pub(super) fn relative(&self, bounds: &Bounds, margin: f32) -> Bounds {
        let margin = Vec3::splat(margin + self.margin);
        Bounds { low: bounds.low - self.position - margin, high: bounds.high - self.position + margin }
    }

    /// The box around the nearest rectangle that it sees.
    pub(super) fn near_side(&self) -> Bounds {
        around(&self.matrix.inverse(), [0.0].into_iter())
    }

    /// Whether a box reaches in front of each side of what it sees. A large box beside the view can do that too.
    pub(super) fn may_see(&self, bounds: &Bounds) -> bool {
        self.planes.iter().all(|plane| {
            let normal = plane.truncate();
            let foremost = Vec3::select(normal.cmpgt(Vec3::ZERO), bounds.high, bounds.low);
            normal.dot(foremost) + plane.w >= 0.0
        })
    }

    /// The same, but without most of the large boxes beside the view.
    pub(super) fn sees(&self, bounds: &Bounds) -> bool {
        let is_reached = bounds.low.cmple(self.reach.high).all() && bounds.high.cmpge(self.reach.low).all();
        is_reached && self.may_see(bounds)
    }

    fn corners(&self, bounds: &Bounds) -> Corners {
        Corners(std::array::from_fn(|corner| {
            let is_high = glam::BVec3::new(corner & 1 != 0, corner & 2 != 0, corner & 4 != 0);
            self.matrix * Vec3::select(is_high, bounds.high, bounds.low).extend(1.0)
        }))
    }

    /// The pixels around a box, or nothing if there are none.
    pub(super) fn rectangle(&self, bounds: &Bounds) -> Option<Rectangle> {
        self.corners(bounds).rectangle(self.margin_in_picture)
    }

    /// The pixels of `picture` through which one sees an opening, or nothing if there are none. `side` says to where the
    /// opening leads from the camera.
    ///
    /// An opening is a thin box. Its outline has four lines: each one is on the near face of the box, or on the far one
    /// if the side between them can be seen.
    pub(super) fn look_through(&self, bounds: &Bounds, side: Side, picture: &Mask) -> Option<Mask> {
        let corners = self.corners(bounds);
        let is_before_end = corners.0.iter().any(|corner| corner.z <= corner.w + self.margin_in_picture);
        let is_ahead = corners.0.iter().any(|corner| corner.w >= -self.margin_in_picture);
        if !is_before_end || !is_ahead {
            return None;
        }
        let rectangle = corners.rectangle(self.margin_in_picture)?.blocks();
        if !picture.touches(&rectangle) {
            return None;
        }

        let (next, last) = ((side.axis + 1) % 3, (side.axis + 2) % 3);
        // Around the near face: the corners of each line, and whether its side can be seen.
        let edges = [
            ([0, 1 << next], bounds.low[last] > 0.0),
            ([1 << next, 1 << next | 1 << last], bounds.high[next] < 0.0),
            ([1 << next | 1 << last, 1 << last], bounds.high[last] < 0.0),
            ([1 << last, 0], bounds.low[next] > 0.0),
        ];
        let is_turned = side.is_up != self.is_mirrored;
        let lines = edges.map(|(ends, is_far)| {
            let face = if is_far == side.is_up { 1 << side.axis } else { 0 };
            let [start, end] = ends.map(|corner: usize| corners.0[corner | face]);
            if is_turned { Line::new(end, start) } else { Line::new(start, end) }
        });

        let mut seen = Mask::EMPTY;
        let mut any = 0;
        for (row, pixels) in picture.within(&rectangle) {
            if pixels != 0 {
                let columns = lines.iter().fold(pixels, |left, line| left & line.pixels(row));
                seen.0[row] = columns;
                any |= columns;
            }
        }
        (any != 0).then_some(seen)
    }

    /// The part of a box that may be seen. It can be larger than that, but never smaller.
    fn visible_part(&self, bounds: &Bounds) -> Bounds {
        todo!("{bounds:?}")
    }
}

impl Corners {
    /// The pixels around all corners, as far as they are in the picture.
    fn rectangle(&self, margin: f32) -> Option<Rectangle> {
        let is_partly_behind = self.0.iter().any(|corner| corner.w <= margin);
        let range = |axis: usize| {
            let [mut low, mut high] = [f32::INFINITY, f32::NEG_INFINITY];
            for corner in &self.0 {
                let (place, size) = (corner[axis], corner.w);
                // For a corner behind the camera there is no place in the picture. Then the sides of the view that it is
                // beyond say how far the box reaches.
                let (is_above_low, is_below_high) = (place > margin - size, place < size - margin);
                let exact = || if size == 0.0 { place } else { place / size };
                low = low.min(match (is_partly_behind, is_above_low, is_below_high) {
                    (false, ..) | (true, true, true) => exact(),
                    (true, false, _) => -1.0,
                    (true, true, false) => 1.0,
                });
                high = high.max(match (is_partly_behind, is_above_low, is_below_high) {
                    (false, ..) | (true, true, true) => exact(),
                    (true, _, false) => 1.0,
                    (true, false, true) => -1.0,
                });
            }
            // Numbers below 0 become 0.
            let start = (low * HALF + HALF - PIXEL_MARGIN) as usize;
            let end = ((high * HALF + HALF + PIXEL_MARGIN).ceil() as usize).min(SIZE);
            (start < end).then_some(start..end)
        };
        Some(Rectangle { columns: range(0)?, rows: range(1)? })
    }
}

impl Line {
    /// The line through two places in the picture, with what is to one hand of it behind it. It lies so that a pixel
    /// is behind it if any part of it is.
    fn new(start: Vec4, end: Vec4) -> Self {
        /// How much of the sum of all parts is lost by adding them in another order.
        const ERROR: f32 = 1.0 / (1 << 18) as f32;

        let right = (start.y * end.w - start.w * end.y) / HALF;
        let up = (start.w * end.x - start.x * end.w) / HALF;
        let middle = start.x * end.y - start.y * end.x;
        let reach = (right.abs() + up.abs()) * 0.5;
        let error = (middle.abs() + reach * SIZE as f32) * ERROR;
        // The middle of the first pixel.
        let first = 0.5 - HALF;
        Self { start: middle + (right + up) * first - reach - error, right, up }
    }

    /// The pixels of a row that are behind it.
    fn pixels(&self, row: usize) -> u64 {
        let first = self.start + self.up * row as f32;
        // Casts give 0 for what is less.
        let crossing = -first / self.right;
        let columns = if self.right > 0.0 {
            0..(crossing.ceil() as usize).min(SIZE)
        } else if self.right < 0.0 {
            // A pixel on the line is not behind it.
            let start = if crossing < 0.0 { 0 } else { (crossing as usize).saturating_add(1).min(SIZE) };
            start..SIZE
        } else if first < 0.0 {
            0..SIZE
        } else {
            0..0
        };
        bits(&columns)
    }
}
