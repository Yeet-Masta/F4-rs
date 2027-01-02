//! The ground outside, as bodies.

use std::sync::Arc;

use f4_core::crc::crc32;
use f4_formats::{Error, Result};
use f4_forms::{
    Forms,
    cell::{Cell, LandCell},
    form::Link,
    land::{Land, Quarter},
    landscape::GroundTexture,
};
use f4_physics::{
    Body, Filter, Layers, METER, Material, Motion, Pose, Shape, System,
    body::{Damping, Mass, TopSpeed},
    shape::Heights,
};
use glam::{Quat, Vec2};

use super::tagfile::{self, Object};

/// How far a quarter of a land reaches.
const QUARTER: f32 = Cell::SIZE / 2.0;

/// The ground of a cell: one body for each quarter, without those that one can fall through.
///
/// `height` is how high it is if the land does not say so itself, and `surface` gives the
/// [number of the material](surface) of a sort of ground. Some land has finer ground to stand on than what one sees.
///
/// # Errors
///
/// If the finer ground cannot be read.
pub fn ground(
    cell: &LandCell,
    land: &Land,
    height: f32,
    surface: impl Fn(Option<Link<GroundTexture>>) -> u32,
) -> Result<System> {
    let corner = Vec2::from_array(cell.position.map(|place| place as f32 * Cell::SIZE));
    let quarters = (0..land.quarters.len()).zip([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]]);
    let bodies = quarters.filter_map(|(quarter, side)| {
        // What can be stood on comes from the same file for all quarters, and the original does not look whether they
        // are hidden then.
        let found = if land.collision.is_empty() {
            if can_fall_through(cell, quarter) {
                return None;
            }
            Ok(seen(land, quarter, height, &surface))
        } else {
            finer(land.collision.get(quarter)?)
        };
        Some(found.map(|(heights, surfaces)| body(heights, &surfaces, corner + Vec2::from_array(side) * QUARTER)))
    });
    Ok(System { bodies: bodies.collect::<Result<_>>()?, joints: Vec::new() })
}

/// The number of the material of a sort of ground, or 0 if it has none.
pub fn surface(ground: Option<Link<GroundTexture>>, forms: &Forms) -> u32 {
    let material = ground.and_then(|ground| forms.get(ground)?.data.material).and_then(|material| forms.get(material));
    material.map_or(0, |material| crc32(0, material.data.name.bytes().map(|letter| letter.to_ascii_lowercase())))
}

/// Whether there is nothing to stand on in a quarter. If it is only hidden, one still stands on it.
fn can_fall_through(cell: &LandCell, quarter: usize) -> bool {
    /// Behind the bits for what is hidden are those for what does not collide either.
    const QUARTERS: usize = 4;
    let has = |bit: usize| cell.hidden_quarters >> bit & 1 != 0;
    has(quarter) && has(quarter + QUARTERS)
}

fn body(heights: Heights, surfaces: &[u32], corner: Vec2) -> Body {
    /// What Havok gives to everything that says nothing else.
    const FRICTION: f32 = 0.5;
    const BOUNCE: f32 = 0.0;
    /// All ground has the same group.
    const GROUP: u16 = 1;
    let material = |&surface: &u32| Material { surface, friction: FRICTION, bounce: BOUNCE, filter: None };
    Body {
        shape: Arc::new(Shape::Heights(heights)),
        materials: surfaces.iter().map(material).collect(),
        pose: Pose { position: corner.extend(0.0), rotation: Quat::IDENTITY },
        motion: Motion::Fixed,
        mass: Mass::default(),
        damping: Damping::default(),
        top_speed: TopSpeed::default(),
        filter: Filter { layer: Layers::GROUND, group: GROUP, ..Filter::default() },
        is_trigger: false,
    }
}

/// The ground that one sees, and the surfaces that its squares name.
fn seen(
    land: &Land,
    quarter: usize,
    height: f32,
    surface: impl Fn(Option<Link<GroundTexture>>) -> u32,
) -> (Heights, Vec<u32>) {
    const SQUARES: usize = Quarter::WIDTH - 1;

    let heights = (0..Quarter::POINTS)
        .map(|point| land.heights.as_ref().map_or(height, |heights| heights.points[Land::point(quarter, point)]));
    let mut surfaces = Vec::new();
    let squares = (0..SQUARES * SQUARES).map(|square| {
        let north_west = (square / SQUARES + 1) * Quarter::WIDTH + square % SQUARES;
        place_of(surface(main_ground(&land.quarters[quarter], north_west)), &mut surfaces)
    });
    let heights = Heights {
        width: Quarter::WIDTH as u32,
        spacing: Vec2::splat(QUARTER / SQUARES as f32),
        materials: squares.collect(),
        heights: heights.collect(),
    };
    (heights, surfaces)
}

/// The place of a surface in a list, which gets it if it is new.
fn place_of(surface: u32, surfaces: &mut Vec<u32>) -> u16 {
    let place = surfaces.iter().position(|&known| known == surface).unwrap_or_else(|| {
        surfaces.push(surface);
        surfaces.len() - 1
    });
    // There are not more of them than sorts of ground in a quarter.
    place as u16
}

/// What a point of a quarter is mostly made of.
fn main_ground(quarter: &Quarter, point: usize) -> Option<Link<GroundTexture>> {
    /// As the original calculates, whose rounding decides where two sorts of ground are equally strong.
    const PART: f32 = 1.0 / 255.0;
    let (mut main, mut most, mut sum) = (quarter.texture, 0.0, 0.0);
    for layer in quarter.layers.iter().flatten() {
        let amount = f32::from(layer.amounts[point]) * PART;
        if amount > most {
            (main, most) = (layer.texture, amount);
        }
        sum += amount;
    }
    if most > 1.0 - sum { main } else { quarter.texture }
}

/// Ground from a file of the physics engine.
fn finer(data: &[u8]) -> Result<(Heights, Vec<u32>)> {
    let invalid = |problem: &str| Error::Invalid { position: 0, problem: format!("finer ground: {problem}") };
    let objects = tagfile::read(data)?;
    let object = |number: usize| objects.get(number.checked_sub(1)?);
    let ground = object(1).filter(|ground| ground.class == "hknpCompressedHeightFieldShape");
    let ground = ground.ok_or_else(|| invalid("there is no ground"))?;

    // The file counts from north to south, and its heights are along its second axis.
    let size = |name| usize::try_from(ground.integer(name)).ok().filter(|&size| size > 0);
    let [Some(columns), Some(rows)] = ["intSizeX", "intSizeZ"].map(size) else {
        return Err(invalid("it has no squares"));
    };
    let numbers = |name| ground.list(name).iter().filter_map(tagfile::Value::as_integer);
    let stored: Vec<_> = numbers("storage").collect();
    let width = columns.saturating_add(1);
    if width.checked_mul(rows.saturating_add(1)) != Some(stored.len()) {
        return Err(invalid("it has another number of heights than it says"));
    }
    let scale = ground.vector("intToFloatScale").truncate() * METER;
    let height = |&stored: &i64| (stored as f32 * ground.real("scale") + ground.real("offset")) * scale.y;
    let heights = stored.rchunks_exact(width).flatten().map(height).collect();

    let list = object(ground.link("properties")).and_then(|properties| {
        let mut properties = properties.objects("entries").filter_map(|entry| object(entry.link("object")));
        properties.find(|property| property.class == "hknpBSMaterialProperties")
    });
    let listed = list.into_iter().flat_map(|list: &Object| list.objects("MaterialA"));
    let mut surfaces: Vec<_> = listed.map(|surface| surface.integer("uiMaterialCRC") as u32).collect();
    // Squares whose number is not in the list have the surface of the whole.
    let whole = surfaces.len();
    surfaces.push(ground.integer("userData") as u32);
    let place = |&number: &i64| usize::try_from(number).map_or(whole, |number| number.min(whole)) as u16;
    // A square has the number of its north-western corner. Without numbers, all have that of the whole.
    let numbers: Vec<_> = numbers("shapeTags").collect();
    let materials = if numbers.len() == stored.len() {
        numbers.rchunks_exact(width).skip(1).flat_map(|row| &row[..columns]).map(place).collect()
    } else {
        vec![place(&-1); columns * rows]
    };
    let spacing = Vec2::new(scale.x, scale.z);
    Ok((Heights { width: width as u32, spacing, heights, materials }, surfaces))
}

#[cfg(test)]
mod tests {
    use f4_forms::{form::FormId, land::Layer};

    use super::*;

    #[test]
    fn squares_are_what_their_north_western_corner_mostly_is() {
        let ground = |id| Some(Link::new(FormId(id)));
        let layer = |id, amounts: &[(usize, u8)]| {
            let mut layer = Layer { texture: ground(id), amounts: Box::new([0; Quarter::POINTS]) };
            amounts.iter().for_each(|&(point, amount)| layer.amounts[point] = amount);
            Some(layer)
        };
        // The corners of the first three squares in the north of them.
        let [first, second, third] = [17, 18, 19];
        let mut land = Land::default();
        let quarter = &mut land.quarters[3];
        quarter.texture = ground(1);
        // More than all else together, half of it, and two that only are more together.
        quarter.layers[0] = layer(2, &[(first, 128), (second, 127), (third, 100)]);
        quarter.layers[2] = layer(3, &[(third, 100), (0, 255)]);
        let cell = LandCell { position: [-1, 2], ..LandCell::default() };
        let system = ground_of(&cell, &land);
        let body = &system.bodies[3];
        assert_eq!(body.pose.position, glam::Vec3::new(-2048.0, 10240.0, 0.0));
        let Shape::Heights(heights) = &*body.shape else { panic!("no ground") };
        let surfaces: Vec<_> = heights.materials[..4].iter().map(|&own| body.materials[own as usize].surface).collect();
        assert_eq!(surfaces, [2, 1, 2, 1]);
        assert!(heights.heights.iter().all(|&height| height == -5.0));
    }

    fn ground_of(cell: &LandCell, land: &Land) -> System {
        ground(cell, land, -5.0, |ground| ground.map_or(0, |ground| ground.id.0)).unwrap()
    }

    #[test]
    fn one_falls_through_quarters_that_say_so_twice() {
        let bodies = |hidden_quarters| {
            ground_of(&LandCell { hidden_quarters, ..LandCell::default() }, &Land::default()).bodies.len()
        };
        assert_eq!(bodies(0), 4);
        assert_eq!(bodies(0b0000_1111), 4);
        assert_eq!(bodies(0b0010_0000), 4);
        assert_eq!(bodies(0b0010_0010), 3);
        assert_eq!(bodies(0xff), 0);
    }

    #[test]
    fn broken_finer_ground_is_an_error() {
        let mut land = Land::default();
        land.collision.push(b"nothing".to_vec());
        assert!(ground(&LandCell::default(), &land, 0.0, |_| 0).is_err());
    }
}
