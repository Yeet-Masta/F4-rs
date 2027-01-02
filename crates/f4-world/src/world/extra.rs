//! More questions about worlds and cells.

use f4_core::maths::rotation;
use f4_forms::{Form, FormId, Forms, Link, cell::Cell, region::Region, world::World};
use glam::{Vec2, Vec3};

use super::large::LargeReferences;
use crate::{
    ReferenceKey, References,
    places::{regions, square_at},
};

/// How many squares one sees beyond the borders of a world, if nobody says it.
pub const USUAL_MARGIN: i32 = 10;

/// The squares of a world that somebody can get to: the one in the south-west and the one in the north-east.
///
/// With `margin`, those are the squares within the borders and so many more in each direction. Without, or if the world
/// has no borders, they are all squares of the world.
pub fn visitable_squares(world: &Form<World>, margin: Option<i32>, forms: &Forms) -> [[i16; 2]; 2] {
    let all = world.data.bounds.map(|corner| narrow(square_at(Vec2::from(corner))));
    let Some(margin) = margin else { return all };
    let sides = |region: &Form<Region>| {
        // A border without an area goes around the middle of the world, as in the original.
        let nowhere = [Vec2::MAX, Vec2::MIN];
        let corners = region.data.areas.iter().flat_map(|area| &area.corners).map(|&corner| Vec2::from(corner));
        corners.fold(nowhere, |[least, greatest], corner| [least.min(corner), greatest.max(corner)])
    };
    let mut borders = regions::borders_of(Link::new(world.id), forms).map(sides).map(|[least, greatest]| {
        [square_at(least).map(|place| place - margin), square_at(greatest).map(|place| place + margin)]
    });
    let Some(first) = borders.next() else { return all };
    borders.fold(first.map(narrow), |[least, greatest], [other_least, other_greatest]| {
        let pick = |choose: fn(i32, i32) -> i32, [x, y]: [i16; 2], [u, v]: [i32; 2]| {
            narrow([choose(x.into(), u), choose(y.into(), v)])
        };
        [pick(i32::min, least, other_least), pick(i32::max, greatest, other_greatest)]
    })
}

/// Squares have small numbers. Those of a world without a size are cut off, as in the original.
fn narrow(square: [i32; 2]) -> [i16; 2] {
    square.map(|place| place as i16)
}

/// Turns a place as if the north of the map were where a cell says. `north` is how far it is turned there, in radians:
/// that of a room, or that of the world. Compasses turn places the one way, and maps the other way.
pub fn turned_to_north(place: Vec3, north: f32, is_clockwise: bool) -> Vec3 {
    let angle = if is_clockwise { -north } else { north };
    if angle == 0.0 { place } else { rotation::from_axis(Vec3::Z, angle).transpose() * place }
}

impl References {
    /// The reference with this number, if it is drawn as a part of a [mesh](f4_forms::cell::CombinedObjects) that the
    /// editor made from many.
    pub fn combined(&self, id: FormId, forms: &Forms) -> Option<ReferenceKey> {
        let key = self.key(id)?;
        let cell = forms.get(self.get(key)?.cell?)?;
        cell.data.combined.references.contains_key(&Link::new(id)).then_some(key)
    }
}

/// The square with water that is nearest to somebody, whose own cell has none.
///
/// It looks at the next square on each side to which they are nearer than `radius`, and then at the one between both.
/// With a radius of more than half a square, any loaded square will do in the end: `anywhere` gives the first one with
/// water. If a square is as near as its opposite, that in the west or south counts.
pub fn water_nearby(
    position: Vec2,
    radius: f32,
    has_water: impl Fn([i32; 2]) -> bool,
    anywhere: impl FnOnce() -> Option<[i32; 2]>,
) -> Option<[i32; 2]> {
    const FARTHEST: f32 = Cell::SIZE / 2.0;
    let reach = radius.min(FARTHEST);
    let square = square_at(position);
    let side = |place: f32, square: i32| {
        let low = square as f32 * Cell::SIZE;
        if place - reach <= low { -1 } else { i32::from(place + reach >= low + Cell::SIZE) }
    };
    let [x, y] = square;
    let [east, north] = [side(position.x, x), side(position.y, y)];
    let is_diagonal = east != 0 && north != 0;
    let mut candidates =
        [(east != 0, [x + east, y]), (north != 0, [x, y + north]), (is_diagonal, [x + east, y + north])]
            .into_iter()
            .filter_map(|(is_near, square)| is_near.then_some(square));
    let found = candidates.find(|&square| has_water(square));
    found.or_else(|| if is_diagonal && radius > FARTHEST { anywhere() } else { None })
}

/// The squares around one: the three in the north from west to east, those in the west and the east, and then the three
/// in the south.
pub fn squares_around([x, y]: [i16; 2]) -> [[i16; 2]; 8] {
    const OFFSETS: [[i16; 2]; 8] = [[-1, 1], [0, 1], [1, 1], [-1, 0], [1, 0], [-1, -1], [0, -1], [1, -1]];
    OFFSETS.map(|[east, north]| [x.wrapping_add(east), y.wrapping_add(north)])
}

/// A thing in a world that may be large: its number, its place, and how far it reaches to each side.
pub type Extent = (FormId, Vec2, f32);

impl LargeReferences {
    /// Notes all things of a world that [are large](super::large::Largeness::is_large).
    pub fn add_all(&mut self, world: Link<World>, things: impl IntoIterator<Item = Extent>, forms: &Forms) {
        for (reference, place, size) in things {
            self.add(reference, world, place, size, forms);
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{Form, Forms, world::World};
    use glam::{Vec2, Vec3};

    use super::{turned_to_north, visitable_squares, water_nearby};

    #[test]
    fn a_world_without_borders_is_open_everywhere() {
        let mut data = World::default();
        data.bounds = [[-4097.0, 0.0], [8192.0, 4095.0]];
        let world = Form { data, ..Form::default() };
        for margin in [None, Some(3)] {
            assert_eq!(visitable_squares(&world, margin, &Forms::default()), [[-2, 0], [2, 0]]);
        }
    }

    #[test]
    fn a_quarter_turn_brings_the_north_to_a_side() {
        let turn = std::f32::consts::FRAC_PI_2;
        let sides = [true, false].map(|is_clockwise| turned_to_north(Vec3::Y, turn, is_clockwise).round());
        assert_eq!(sides[0], -sides[1]);
        assert_eq!(sides[0].abs(), Vec3::X);
        assert_eq!(turned_to_north(Vec3::ONE, 0.0, true), Vec3::ONE);
    }

    #[test]
    fn water_is_only_as_near_as_somebody_looks() {
        let has_water = |square| square == [1, 1];
        let nowhere = || None;
        let corner = Vec2::splat(4000.0);
        assert_eq!(water_nearby(corner, 100.0, has_water, nowhere), Some([1, 1]));
        assert_eq!(water_nearby(corner, 50.0, has_water, nowhere), None);
        assert_eq!(water_nearby(Vec2::splat(1000.0), 9000.0, |_| false, || Some([5, 5])), Some([5, 5]));
    }
}
