//! What there is in a cell, and the light there.

use anyhow::{Context, Result};
use f4_core::maths::Transform;
use f4_forms::{
    cell::{Cell, CellKind},
    form::{Form, Link},
    image::ImageSpace,
    landscape::GroundTexture,
    placed::PlacedObject,
    water::Water,
    world::{FromParent, World},
};
use f4_render::{
    frame::Fog,
    light::{Ambient, Sun},
};
use f4_scene::{
    cell, image,
    land::{self, Ground},
    light,
    sky::Sky,
    water::{self, Outside},
};
use glam::Vec3;

use super::load::Game;

/// What there is to draw, and the light of all of it.
pub struct Scene<'a> {
    pub things: Vec<Form<PlacedObject>>,
    pub lands: Vec<LandAround>,
    pub sun: Sun,
    /// Only outside. Rooms where one sees the sky do not have it yet.
    pub sky: Option<Sky<'a>>,
    /// What water outside takes its colors from.
    pub outside: Option<Outside<'a>>,
    /// The water on the land of cells.
    pub waters: Vec<(Transform, &'a Water)>,
    pub ambient: Ambient,
    pub fog: Fog,
    pub image_space: &'a ImageSpace,
    /// Where visitors stand, and their angles.
    pub start: Option<(Vec3, Vec3)>,
}

/// The land of a cell.
pub struct LandAround {
    pub place: Transform,
    pub grounds: Vec<Ground>,
    /// The height of its lowest point.
    pub lowest: f32,
}

impl<'a> Scene<'a> {
    /// A room.
    pub fn room(game: &'a Game, cell: &Form<Cell>) -> Result<Self> {
        const NO_LIGHT: &str = "this room has no light of its own";
        let (sun, ambient) = light::room(&cell.data, &game.forms).context(NO_LIGHT)?;
        let fog = light::fog(&cell.data, &game.forms).context(NO_LIGHT)?;
        let image_space = image::space(&cell.data, &game.forms).context("the game has no usual look for pictures")?;
        let sun = Sun { image_strength: image_space.light.sunlight_scale, ..sun };
        let things = cell::things(game.plugins(), cell.id)?;
        let start = cell::start(&things);
        Ok(Self {
            things,
            lands: Vec::new(),
            sun,
            sky: None,
            outside: None,
            waters: Vec::new(),
            ambient,
            fog,
            image_space,
            start,
        })
    }

    /// A cell outside with the ones around it, in the likeliest weather.
    pub fn outside(game: &'a Game, cell: &Form<Cell>, hour: f32) -> Result<Self> {
        /// How many cells the game loads around the one where the player is, in each direction.
        const AROUND: i32 = 2;
        let [x, y] = cell.data.position().context("this cell has no place")?;
        let world = cell.data.world.and_then(|world| game.forms.get(world)).context("this cell is in no world")?;
        let climate = from(game, &world.data, FromParent::Climate).climate;
        let climate = climate.and_then(|climate| game.forms.get(climate)).context("this world has no climate")?;
        let weather = climate.data.weathers.first().and_then(|weather| game.forms.get(weather.weather));
        let weather = weather.context("this climate has no weather")?;
        let sky = Sky { weather: &weather.data, climate: &climate.data, hour };

        let usual = from(game, &world.data, FromParent::Water).water.and_then(|water| game.forms.get(water));
        let usual = usual.map(|form| &form.data).or_else(|| water::usual(&game.forms));
        let usual = usual.context("the game has no usual water")?;
        let of_land = from(game, &world.data, FromParent::Land);

        let (mut things, mut lands, mut waters) = (Vec::new(), Vec::new(), Vec::new());
        let mut start = None;
        for place in (x - AROUND..=x + AROUND).flat_map(|x| (y - AROUND..=y + AROUND).map(move |y| [x, y])) {
            let near = place.map(i16::try_from);
            let [Ok(x), Ok(y)] = near else { continue };
            let Some(near) = world.data.cells.get(&[x, y]).and_then(|&near| game.forms.get(near)) else { continue };
            let found = cell::things(game.plugins(), near.id)?;
            if near.id == cell.id {
                start = cell::start(&found);
            }
            things.extend(found);
            let Some(land) = land_of(game, &world.data, near)? else { continue };
            if let Some(place) = water::place(&near.data, land.lowest, of_land.water_height) {
                let own = near.data.water.and_then(|water| game.forms.get(water));
                waters.push((place, own.map_or(usual, |form| &form.data)));
            }
            lands.push(land);
        }
        if let Some(persistent) = world.data.persistent_cell {
            let is_near = |thing: &Form<PlacedObject>| {
                let place = thing.data.position / Cell::SIZE;
                [(place.x, x), (place.y, y)].iter().all(|(place, own)| (place.floor() as i32 - own).abs() <= AROUND)
            };
            things.extend(cell::things(game.plugins(), persistent.id)?.into_iter().filter(is_near));
        }
        let image_space = sky.image_space(&game.forms).context("the game has no usual look for pictures")?;
        let has_sky = world.data.flags & World::HAS_NO_SKY == 0;
        let image_strength = image_space.light.sunlight_scale;
        let sun = Sun { has_shadows: has_sky, image_strength, ..sky.sun() };
        Ok(Self {
            things,
            lands,
            sun,
            sky: has_sky.then_some(sky),
            outside: Some(Outside { sky, strength: image_space.light.sky_scale, usual }),
            waters,
            ambient: sky.ambient(),
            fog: sky.fog(),
            image_space,
            start,
        })
    }
}

/// The world that a world takes something from.
fn from<'a>(game: &'a Game, world: &'a World, what: FromParent) -> &'a World {
    let parent = world.parent.filter(|_| world.uses_parent(what)).and_then(|parent| game.forms.get(parent));
    parent.map_or(world, |parent| from(game, &parent.data, what))
}

/// The land that one sees in a cell, if it has land.
fn land_of(game: &Game, world: &World, cell: &Form<Cell>) -> Result<Option<LandAround>> {
    let Some(CellKind::Land(own)) = &cell.data.kind else { return Ok(None) };
    if world.flags & World::HAS_NO_LAND != 0 {
        return Ok(None);
    }
    let from = from(game, world, FromParent::Land);
    let [x, y] = own.position;
    // The land can be that of the cell at the same place in another world.
    let source = from.cells.get(&[x as i16, y as i16]).map_or(cell.id, |cell| cell.id);
    let Some(land) = cell::land(game.plugins(), source)? else { return Ok(None) };
    let textures = |ground: Link<GroundTexture>| game.forms.get(ground)?.data.textures;
    let grounds = land::grounds(&land.data, from.land_height, textures);
    let is_seen = |quarter: &usize| own.hidden_quarters >> quarter & 1 == 0;
    let grounds = grounds.into_iter().enumerate().filter(|(quarter, _)| is_seen(quarter));
    Ok(Some(LandAround {
        place: land::place(own.position, &land.data),
        grounds: grounds.map(|(_, ground)| ground).collect(),
        lowest: land::lowest(&land.data, from.land_height),
    }))
}
