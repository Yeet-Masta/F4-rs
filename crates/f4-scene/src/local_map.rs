//! The local map: a picture of the cells around the player from above.
//!
//! - [`Camera`] looks down on the player. What it sees is as large as the map of the Pip-Boy.
//! - [`Darkness`] lies over each cell, and hides what the player has not seen yet.
//! - [`parts_of_cell`] says what of a cell is drawn.
//! - [`picture`] makes the map from where the surfaces face that the camera sees.

pub mod picture;

use f4_core::{
    maths::{Frustum, Transform},
    settings,
};
use f4_render::View;
use f4_world::{cells::Place, seen::SeenCells};
use glam::{Mat3, Vec2, Vec3};

settings! {
    /// What the local map shows.
    pub struct Settings {
        /// How far the camera is above everything.
        height: f32 = Ini("fMapLocalHeight:MapMenu", 15_000.0),
        /// How far the map goes to each side of the player outside.
        radius: f32 = Ini("fLocalMapLoadedAreaRadius:MapMenu", 4096.0),
        /// How far it goes in rooms.
        room_radius: f32 = Ini("fLocalMapLoadedAreaRadius_Interior:MapMenu", 4096.0),
        /// How wide the smallest part is that one can see at once outside.
        least_width: f32 = Ini("fLocalMapMinFrustumWidth:MapMenu", 4096.0),
        /// How wide it is in rooms.
        least_room_width: f32 = Ini("fLocalMapMinFrustumWidth_Interior:MapMenu", 4096.0),
    }
}

/// How wide a square of land is.
const SQUARE: f32 = 4096.0;

/// Looks down on the player, with north at the top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// The lowest and the greatest place that the map shows. The greatest has the height of the camera added.
    bounds: [Vec3; 2],
    /// Where the player was when the map was opened.
    start: Vec3,
    /// How far it has been moved from there.
    offset: Vec3,
    /// How far it is turned, in radians.
    turn: f32,
    /// From 0, which shows as much as possible, to 1.
    zoom: f32,
    /// Half the width and height of the smallest part that one can see.
    least: Vec2,
    frustum: Frustum,
}

impl Camera {
    /// The distance of the camera to the highest thing that it sees.
    const NEAR: f32 = 100.0;
    /// How far it sees below the lowest place. The original takes the default of `fMapLocalHeight` for this, before it
    /// reads any file.
    const BELOW: f32 = 15_000.0;

    /// A camera over the player, whose place has to be that on the local map. `north` is the direction of north in
    /// their cell, in radians.
    pub fn new(player: Vec3, north: f32, is_in_room: bool, settings: &Settings) -> Self {
        /// The map is half as large as it could be.
        const ZOOM: f32 = 0.5;
        /// The height of the smallest part, for a width of 1.
        const SHAPE: f32 = 0.5625;

        let (radius, width) = if is_in_room {
            (settings.room_radius, settings.least_room_width)
        } else {
            (settings.radius, settings.least_width)
        };
        let up = Vec3::Z * settings.height;
        let mut camera = Self {
            bounds: [player - radius, player + radius + up],
            start: player + up,
            offset: Vec3::ZERO,
            turn: -north,
            zoom: ZOOM,
            least: Vec2::new(width, width * SHAPE) * 0.5,
            frustum: Frustum {
                left: 0.0,
                right: 0.0,
                top: 0.0,
                bottom: 0.0,
                near: Self::NEAR,
                far: 0.0,
                orthographic: true,
            },
        };
        camera.change(Vec3::ZERO, 0.0);
        camera
    }

    /// Moves it over the map, as far as there is more to see, and makes the part that one sees smaller or larger.
    ///
    /// `by` is to the right and up on the map, and counts more the more one sees. The game itself never does this: the
    /// movie moves the finished picture.
    pub fn change(&mut self, by: Vec3, zoom: f32) {
        let turned = Turned::new(-self.turn);
        let [least, greatest] = self.bounds;
        let corners = [greatest, greatest.with_y(least.y), least, least.with_y(greatest.y)];
        let corners = corners.map(|corner| turned.on_map(corner.with_z(0.0)).truncate());
        let first = corners.into_iter().fold(Vec2::MAX, Vec2::min);
        let last = corners.into_iter().fold(Vec2::MIN, Vec2::max);

        self.zoom = (self.zoom + zoom).clamp(0.0, 1.0);
        let half = (last - first) * 0.5;
        let width = (1.0 - self.zoom) * (half.x - self.least.x).max(0.0) + self.least.x;
        let has_shape = self.least.x != 0.0 && self.least.y != 0.0;
        let height = if has_shape { self.least.y / self.least.x } else { 1.0 } * width;
        let by = if self.least.x == 0.0 { by } else { by * (width / self.least.x) };
        self.offset += turned.in_world(by);
        self.frustum = Frustum {
            left: -width,
            right: width,
            top: height,
            bottom: -height,
            far: greatest.z - least.z + Self::BELOW,
            ..self.frustum
        };

        let room = (half - Vec2::new(width, height)).max(Vec2::ZERO);
        let start = turned.on_map(self.start).truncate() - (first + last) * 0.5;
        let offset = turned.on_map(self.offset);
        let limited = offset.truncate().max(-room - start).min(room - start);
        self.offset = turned.in_world(limited.extend(offset.z));
    }

    /// Where it is. It looks along its x axis, with y up and z to the right.
    pub fn place(&self) -> Transform {
        let above = self.bounds[1].z + Self::NEAR;
        let translation = (self.offset + self.start).with_z(above);
        let (sin, cos) = self.turn.sin_cos();
        let rotation = Mat3::from_cols(Vec3::NEG_Z, Vec3::new(sin, cos, 0.0), Vec3::new(cos, -sin, 0.0));
        Transform { rotation, translation, scale: 1.0 }
    }

    /// What it sees.
    pub fn frustum(&self) -> Frustum {
        self.frustum
    }

    /// What it does to the places of things, for the renderer.
    pub fn view(&self) -> View {
        View::new(&self.place(), &self.frustum)
    }

    /// The places in the world at the top left, the top right and the bottom left of the map.
    pub fn corners(&self) -> [Vec3; 3] {
        let Transform { rotation, translation, .. } = self.place();
        let Frustum { left, right, top, bottom, .. } = self.frustum;
        [[left, top], [right, top], [left, bottom]]
            .map(|[x, y]| translation + rotation.z_axis * x + rotation.y_axis * y)
    }

    /// The squares of land that are on the map, from west to east, and from south to north in each column. Of those that
    /// are loaded, what [`parts_of_cell`] says has to be drawn. A room is always drawn.
    pub fn squares(&self) -> impl Iterator<Item = [i16; 2]> {
        let [least, greatest] = self.bounds.map(|corner| corner.truncate() / SQUARE);
        // One that only touches the edge counts.
        let (first, last) = ((least - 1.0).ceil(), greatest.floor());
        let [columns, rows] = [(first.x, last.x), (first.y, last.y)].map(|(first, last)| first as i16..=last as i16);
        columns.flat_map(move |column| rows.clone().map(move |row| [column, row]))
    }

    /// The lowest and the greatest place that the map shows. In height, the camera is between them.
    pub fn bounds(&self) -> [Vec3; 2] {
        self.bounds
    }
}

/// A map that is turned around the axis that points up.
#[derive(Clone, Copy, Debug)]
struct Turned {
    sin: f32,
    cos: f32,
}

impl Turned {
    fn new(angle: f32) -> Self {
        let (sin, cos) = angle.sin_cos();
        Self { sin, cos }
    }

    fn on_map(self, Vec3 { x, y, z }: Vec3) -> Vec3 {
        Vec3::new(self.sin * y + self.cos * x, self.cos * y - self.sin * x, z)
    }

    fn in_world(self, Vec3 { x, y, z }: Vec3) -> Vec3 {
        Vec3::new(self.cos * x - self.sin * y, self.sin * x + self.cos * y, z)
    }
}

/// What lies over a cell, and hides what the player has not seen there.
#[derive(Clone, Debug, PartialEq)]
pub struct Darkness {
    /// Its corners, in rows from the south to the north.
    pub corners: Vec<DarkCorner>,
    /// Its triangles.
    pub triangles: Vec<[u16; 3]>,
}

/// A corner of [`Darkness`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DarkCorner {
    /// Where it is in the world.
    pub place: Vec2,
    /// How much of what is there one sees, from 0 to 1.
    pub seen: f32,
}

impl Darkness {
    /// The flag of a cell that stays dark.
    const STAYS_DARK: u32 = 1 << 13;

    /// That over a square of land or a room. In rooms it is as large as the `bounds` of the camera. `flags` are those of
    /// the record of the cell.
    pub fn over(cell: Place, flags: u32, camera: &Camera, seen: &SeenCells) -> Option<Self> {
        /// How many corners it has in each direction.
        const IN_SQUARE: u16 = 16;
        const IN_ROOM: u16 = 32;

        if flags & Self::STAYS_DARK != 0 {
            return None;
        }
        let (count, [first, last]) = match cell {
            Place::Square(_, square) => {
                let first = Vec2::from(square.map(f32::from)) * SQUARE;
                (IN_SQUARE, [first, first + SQUARE])
            }
            Place::Room(_) => (IN_ROOM, camera.bounds().map(Vec3::truncate)),
        };
        let step = 1.0 / f32::from(count - 1);
        let corner = |row: u16, column: u16| {
            let part = Vec2::new(f32::from(column), f32::from(row)) * step;
            let place = (last - first) * part + first;
            /// So many points around a place can have been seen.
            const ALL: f32 = 4.0;
            DarkCorner { place, seen: seen.brightness(cell, place) as f32 / ALL }
        };
        let corners = (0..count).flat_map(|row| (0..count).map(move |column| corner(row, column))).collect();
        let squares = (0..count - 1).flat_map(|column| (0..count - 1).map(move |row| row * count + column));
        let triangles = squares.flat_map(|at| {
            let [right, above, across] = [at + 1, at + count, at + count + 1];
            [[at, right, across], [at, across, above]]
        });
        Some(Self { corners, triangles: triangles.collect() })
    }
}

/// A part of what belongs to a cell. Their numbers are those that the original has for the nodes of a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CellPart {
    /// Its land.
    Land = 2,
    /// Things that do not move.
    Static = 3,
    /// What is in rooms that hide each other.
    Portal = 6,
    /// What is in boxes that hide what is in them.
    Box = 7,
}

/// What of a cell is on the local map, in the order in which it is drawn. People, lamps and things that move are not.
///
/// A world of a fixed size does not show its land. Rooms have none, but the original looks for it.
pub fn parts_of_cell(world_has_fixed_size: bool) -> impl Iterator<Item = CellPart> {
    let parts = [CellPart::Land, CellPart::Static, CellPart::Portal, CellPart::Box];
    parts.into_iter().filter(move |part| !(world_has_fixed_size && *part == CellPart::Land))
}

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Link};

    use super::*;

    const PLAYER: Vec3 = Vec3::new(1000.0, 2000.0, 300.0);

    #[test]
    fn the_map_shows_three_quarters_of_what_is_loaded() {
        let camera = Camera::new(PLAYER, 0.0, false, &Settings::default());
        // Half way between 4096 and 8192, and nine sixteenths of that.
        let [north_west, north_east, south_west] = camera.corners().map(Vec3::truncate);
        assert_eq!(north_west, Vec2::new(1000.0 - 3072.0, 2000.0 + 1728.0));
        assert_eq!(north_east, Vec2::new(1000.0 + 3072.0, 2000.0 + 1728.0));
        assert_eq!(south_west, Vec2::new(1000.0 - 3072.0, 2000.0 - 1728.0));
    }

    #[test]
    fn cells_with_another_north_turn_the_map() {
        let camera = Camera::new(PLAYER, std::f32::consts::FRAC_PI_2, true, &Settings::default());
        let [top_left, top_right, _] = camera.corners();
        let to_the_right = (top_right - top_left).normalize();
        assert!(to_the_right.abs_diff_eq(Vec3::Y, 1e-6), "{to_the_right}");
    }

    #[test]
    fn squares_around_the_player_are_on_the_map() {
        let camera = Camera::new(PLAYER, 0.0, false, &Settings::default());
        // From -3096 to 5096, and from -2096 to 6096.
        let squares: Vec<_> = camera.squares().collect();
        assert_eq!(squares, [[-1, -1], [-1, 0], [-1, 1], [0, -1], [0, 0], [0, 1], [1, -1], [1, 0], [1, 1]]);
    }

    #[test]
    fn what_nobody_has_seen_is_dark() {
        let camera = Camera::new(PLAYER, 0.0, false, &Settings::default());
        let cell = Place::Square(Link::new(FormId(0x3c)), [1, -2]);
        let darkness = Darkness::over(cell, 0, &camera, &SeenCells::default()).unwrap();
        assert_eq!((darkness.corners.len(), darkness.triangles.len()), (16 * 16, 15 * 15 * 2));
        assert_eq!(darkness.corners[0], DarkCorner { place: Vec2::new(4096.0, -8192.0), seen: 0.0 });
        assert_eq!(darkness.corners[255].place, Vec2::new(8192.0, -4096.0));
        assert!(Darkness::over(cell, 1 << 13, &camera, &SeenCells::default()).is_none());
    }
}
