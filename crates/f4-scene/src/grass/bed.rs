//! Small squares of land, and the plants in them.

use std::{array, f32::consts::TAU};

use f4_core::{
    maths::direction,
    random::{Random, fixed_unit},
};
use f4_forms::{
    cell::Cell,
    form::{Form, Link},
    land::{Land, Quarter},
    landscape::{Grass, GroundTexture},
};
use glam::{Mat3, Vec2, Vec3};
use half::f16;

use super::{
    Plant, Planting, Site, origin,
    surface::{self, Spot},
};

/// A square of land with three by three points.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bed {
    /// The quarter of the cell.
    quarter: usize,
    /// The point of the quarter in its middle.
    middle: usize,
}

/// A sort of grass in a [`Bed`].
#[derive(Clone, Copy, Debug)]
pub(super) struct Cover<'a> {
    /// The sort.
    pub grass: &'a Form<Grass>,
    /// How much of it there is at each of the bed's points, where 1 is everywhere.
    density: [f32; Bed::POINTS],
}

impl Bed {
    /// How long a side is.
    const SIZE: f32 = 256.0;
    /// How many points are in a row.
    const WIDTH: usize = 3;
    /// How many points it has.
    const POINTS: usize = Self::WIDTH * Self::WIDTH;

    /// The beds of a quarter, column after column from west to east.
    pub fn all(quarter: usize) -> impl Iterator<Item = Self> {
        let places = || (1..Quarter::WIDTH).step_by(Self::WIDTH - 1);
        places()
            .flat_map(move |column| places().map(move |row| Self { quarter, middle: row * Quarter::WIDTH + column }))
    }

    /// Its points in the quarter, row after row from the south-west.
    fn points(self) -> [usize; Self::POINTS] {
        let first = self.middle - Quarter::WIDTH - 1;
        array::from_fn(|point| first + point / Self::WIDTH * Quarter::WIDTH + point % Self::WIDTH)
    }

    /// Its south-west corner in the world.
    fn corner(self, cell: [i32; 2]) -> Vec2 {
        let quarter = Vec2::new((self.quarter % 2) as f32, (self.quarter / 2) as f32) * (Cell::SIZE / 2.0);
        let middle = [self.middle % Quarter::WIDTH, self.middle / Quarter::WIDTH].map(|place| place as f32);
        let corner = (Vec2::from(middle) - 1.0) * surface::STEP;
        Vec2::from(cell.map(|place| place as f32)) * Cell::SIZE + quarter + corner
    }

    /// What grows here: first on the ground below all others, then on those on top of it.
    pub fn covers<'a, G>(
        self,
        land: &Land,
        planting: &Planting,
        grasses: impl Fn(Link<GroundTexture>) -> G,
    ) -> Vec<Cover<'a>>
    where
        G: IntoIterator<Item = &'a Form<Grass>>,
    {
        /// How many sorts a bed can have.
        const MOST: usize = 16;
        /// A layer only matters where a point has more of it than this.
        const TRACE: u8 = 25;
        const ALL: f32 = 255.0;

        let quarter = &land.quarters[self.quarter];
        let points = self.points();
        let sorts = usize::try_from(planting.sorts_after_first.saturating_add(1)).unwrap_or(0);
        let least = match planting.least_cover {
            least if least > 1.0 => 0.9,
            least => least.max(0.0),
        };

        let mut covers = Vec::new();
        let mut add = |texture, is_covered: [bool; Self::POINTS]| {
            let room = MOST - covers.len();
            covers.extend(grasses(texture).into_iter().take(sorts.min(room)).map(|grass| {
                let density = f32::from(grass.data.density) * 0.01;
                let density = is_covered.map(|is_covered| if is_covered { density } else { 0.0 });
                let average = density.iter().sum::<f32>() * (1.0 / Self::POINTS as f32);
                Cover { grass, density: if average >= least { density } else { [0.0; Self::POINTS] } }
            }));
        };
        let layers = || quarter.layers.iter().flatten();
        if let Some(texture) = quarter.texture {
            let rest = |point: usize| {
                1.0 - layers().fold(0.0, |sum, layer| sum + f32::from(layer.amounts[point]) * (1.0 / ALL))
            };
            add(texture, points.map(|point| rest(point) > least));
        }
        for layer in layers() {
            let amounts = points.map(|point| layer.amounts[point]);
            if let Some(texture) = layer.texture
                && amounts.iter().any(|&amount| amount > TRACE)
            {
                add(texture, amounts.map(|amount| f32::from(amount) > (least * ALL).trunc()));
            }
        }
        covers
    }

    /// The plants of a sort. `random` decides which places stay empty.
    pub fn plants(self, site: &Site<'_>, planting: &Planting, cover: &Cover<'_>, random: &mut Random) -> Vec<Plant> {
        let grass = &cover.grass.data;
        if cover.density == [0.0; Self::POINTS] {
            return Vec::new();
        }
        let rows = rows(planting, grass);
        let share = 1.0 / rows as f32;
        let half_step = share * Self::SIZE * 0.5;
        let (corner, origin) = (self.corner(site.cell), origin(site.cell));
        let slopes = grass.slopes.map(cosine);
        let [east, north] = site.cell;
        let mut numbers = Numbers(east.wrapping_mul(north) as u32);

        let mut plants = Vec::new();
        for column in 0..rows {
            for row in 0..rows {
                let middle = Vec2::new(column as f32, row as f32) + 0.5;
                if !cover.has_plant(middle * 2.0 * share, random) {
                    continue;
                }
                let offset = Vec2::new(numbers.signed(), numbers.signed()) * half_step;
                let place = corner + middle * half_step * 2.0 + offset - origin;
                // The ground is looked at where the rounded place is, so that plants do not float above it.
                let place = place.to_array().map(f16::from_f32);
                let Some(spot) = surface::spot(site, origin + Vec2::from(place.map(f16::to_f32))) else { continue };
                let [least, greatest] = slopes;
                let is_too_flat_or_steep = spot.normal.z > least || spot.normal.z < greatest;
                if !is_too_flat_or_steep && is_at_right_height(grass, spot.height, site.water) {
                    plants.push(plant(grass, place, &spot, &mut numbers));
                }
            }
        }
        plants
    }
}

impl Cover<'_> {
    /// Decides whether there is a plant at a place, which counts in points from the south-west corner.
    fn has_plant(&self, place: Vec2, random: &mut Random) -> bool {
        const CHANCES: f32 = 32768.0;
        let [column, row] = place.to_array().map(|place| place as usize);
        let part = place - place.trunc();
        let in_row = |row: usize| {
            let first = row * Bed::WIDTH + column;
            (1.0 - part.x) * self.density[first] + part.x * self.density[first + 1]
        };
        let density = in_row(row) * (1.0 - part.y) + in_row(row + 1) * part.y;
        let chances = (density * CHANCES) as i32;
        chances != 0 && random.integer_between(0, CHANCES as i32 - 1) < chances
    }
}

/// Random numbers that are always the same for a cell.
struct Numbers(u32);

impl Numbers {
    /// The next number from 0 to just below 1.
    fn unit(&mut self) -> f32 {
        let number = fixed_unit(self.0 as usize);
        self.0 = self.0.wrapping_add(1);
        number
    }

    /// The next number from -1 to just below 1.
    fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}

/// How many rows and columns of plants are in a bed.
fn rows(planting: &Planting, grass: &Grass) -> u32 {
    let fitting = |distance: f32| {
        let rows = Bed::SIZE / distance;
        // What does not fit into 64 bits leaves 0 in the lower half of them.
        if rows.abs() < i64::MAX as f32 { rows as i64 as u32 } else { 0 }
    };
    // With less than 0, the original writes behind its memory.
    fitting(grass.position_range).min(fitting(planting.least_distance.max(0) as f32))
}

/// The cosine of an angle in degrees, from a table with 512 steps for a full turn.
fn cosine(degrees: u8) -> f32 {
    const STEPS: f32 = 512.0;
    let step = (f32::from(degrees) * (TAU / 360.0) * (STEPS / TAU)) as usize;
    // The original adds up the angles in its table, which is not the same as multiplying them.
    (0..step).fold(0.0, |angle: f32, _| angle + TAU / STEPS).cos()
}

/// Whether the ground is where the sort wants to be, seen from the water. See [`Grass::water`].
fn is_at_right_height(grass: &Grass, height: f32, water: f32) -> bool {
    let distance = f32::from(grass.water_distance);
    let (low, high) = (water - distance, distance + water);
    match grass.water {
        // This lets it grow below the water too, down to that distance.
        0 => height >= low,
        1 => (water..=high).contains(&height),
        2 => height <= low,
        3 => (low..=water).contains(&height),
        4 => height >= high || height <= low,
        5 => (low..=high).contains(&height),
        // The original does nothing for the two kinds that are left.
        _ => true,
    }
}

/// A plant at a place, as far as the sort and the ground decide.
fn plant(grass: &Grass, place: [f16; 2], spot: &Spot, numbers: &mut Numbers) -> Plant {
    /// How bright the eye sees red, green and blue here.
    const LIGHT: Vec3 = Vec3::new(0.31, 0.37, 0.32);
    const BRIGHTEST: f32 = 0.99;

    let range = grass.color_range;
    let change = range * 0.5 * (numbers.unit() - 0.5) + (1.0 - range);
    let brightness = match spot.color.dot(LIGHT) * change {
        bright if bright >= 1.0 => BRIGHTEST,
        brightness => brightness.max(0.0),
    };
    let axes = turn(grass, spot.normal, numbers);
    let [x, y] = place;
    Plant {
        place: [x, y, f16::from_f32(spot.height)],
        brightness: f16::from_f32(brightness),
        axes: axes.to_cols_array_2d().map(|axis| axis.map(f16::from_f32)),
        stretch: f16::from_f32(numbers.signed() * grass.height_range),
    }
}

/// Turns a plant by up to half a turn, and leans it with the ground if its sort does that.
fn turn(grass: &Grass, normal: Vec3, numbers: &mut Numbers) -> Mat3 {
    let cosine = numbers.signed();
    let sine = (1.0 - cosine * cosine).sqrt();
    let turned = Mat3::from_cols(Vec3::new(cosine, sine, 0.0), Vec3::new(-sine, cosine, 0.0), Vec3::Z);
    if grass.flags & Plant::FITS_SLOPE == 0 {
        return turned;
    }
    let side = direction(beside(normal));
    Mat3::from_cols(side.cross(normal), side, normal) * turned
}

/// A vector at a right angle to another, in the plane of its two longest parts.
fn beside(vector: Vec3) -> Vec3 {
    let Vec3 { x, y, z } = vector;
    let size = vector.abs();
    if size.x <= size.y && size.x <= size.z {
        Vec3::new(0.0, -z, y)
    } else if size.y <= size.x && size.y <= size.z {
        Vec3::new(-z, 0.0, x)
    } else {
        Vec3::new(-y, x, 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beds_cover_a_quarter() {
        let corners: Vec<_> = Bed::all(3).map(|bed| bed.corner([1, -1])).collect();
        assert_eq!(corners.len(), 64);
        assert_eq!(corners[..2], [[6144.0, -2048.0], [6144.0, -1792.0]].map(Vec2::from));
        assert_eq!(corners[63], Vec2::new(7936.0, -256.0));
        let first = Bed { quarter: 0, middle: 18 };
        assert_eq!(first.points(), [0, 1, 2, 17, 18, 19, 34, 35, 36]);
    }

    #[test]
    fn rows_are_not_closer_than_allowed() {
        let rows = |position_range, least_distance| {
            let grass = Grass { position_range, ..Grass::default() };
            rows(&Planting { least_distance, ..Planting::default() }, &grass)
        };
        assert_eq!([rows(100.0, 20), rows(64.0, 20), rows(1.0, 20), rows(300.0, 20)], [2, 4, 12, 0]);
        assert_eq!([rows(0.0, 20), rows(f32::NAN, 20), rows(64.0, 0), rows(64.0, -5)], [0; 4]);
    }

    #[test]
    fn water_keeps_grass_away() {
        // The water is at 100, and the distance is 10.
        let heights = [89.0, 90.0, 95.0, 100.0, 105.0, 110.0, 111.0];
        let expected = ["-xxxxxx", "---xxx-", "xx-----", "-xxx---", "xx---xx", "-xxxxx-", "xxxxxxx"];
        for (water, expected) in (0..).zip(expected) {
            let grass = Grass { water_distance: 10, water, ..Grass::default() };
            let grows = heights.map(|height| if is_at_right_height(&grass, height, 100.0) { 'x' } else { '-' });
            assert_eq!(grows.iter().collect::<String>(), expected, "{water}");
        }
    }
}
