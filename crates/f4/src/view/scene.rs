//! What there is in a cell, and the light there.

use std::{collections::HashSet, f32::consts::TAU};

use anyhow::{Context, Result};
use f4_core::maths::Transform;
use f4_forms::{
    Forms,
    cell::{Cell, CellKind},
    form::{Form, FormId, Link},
    image::ImageSpace,
    landscape::GroundTexture,
    placed::{PlacedObject, PlacedPerson},
    sky::Climate,
    water::Water,
    weather::{Weather, WeatherNumbers},
    world::{FromParent, World},
};
use f4_physics::System;
use f4_render::{
    frame::Fog,
    grass::Wind,
    light::{Ambient, Sun},
};
use f4_scene::{
    cell, collision,
    distant::LoadedCells,
    grass::Gusts,
    image,
    land::{self, Ground},
    light,
    sky::Sky,
    water::{self, Outside},
};
use glam::{Vec2, Vec3};

use super::load::Game;

/// What there is to draw.
pub struct Scene<'a> {
    pub things: Vec<Form<PlacedObject>>,
    pub people: Vec<Form<PlacedPerson>>,
    pub lands: Vec<LandAround>,
    /// The water on the land of cells.
    pub waters: Vec<(Transform, &'a Water)>,
    /// Where visitors stand, and their angles.
    pub start: Option<(Vec3, Vec3)>,
    light: Light<'a>,
    /// What is known about the surroundings, if it is outside.
    pub outside: Option<Surroundings<'a>>,
}

/// The world around the cells that are there.
pub struct Surroundings<'a> {
    pub world: &'a Form<World>,
    pub loaded: LoadedCells,
    /// The things in all of the world that are always loaded, but not there when a game starts.
    pub missing: HashSet<FormId>,
}

/// Where the light comes from.
enum Light<'a> {
    /// A room, where it does not change.
    Room(Box<Moment<'a>>),
    /// A world with its weather and its usual water.
    World { forms: &'a Forms, world: &'a World, climate: &'a Climate, weather: &'a Weather, water: &'a Water },
}

/// The light at an hour, and how the picture looks then.
#[derive(Clone, Copy)]
pub struct Moment<'a> {
    pub sun: Sun,
    pub ambient: Ambient,
    pub fog: Fog,
    pub image_space: &'a ImageSpace,
    /// How far the wind blows in a second, and where to. There is none in rooms.
    pub wind: Vec3,
    /// How that moves grass.
    pub gusts: Wind,
    /// The sky, if one sees it. Rooms where one does do not have it yet.
    pub sky: Option<Sky<'a>>,
    /// What water outside takes its colors from.
    pub outside: Option<Outside<'a>>,
}

/// The land of a cell.
pub struct LandAround {
    pub place: Transform,
    pub grounds: Vec<Ground>,
    /// The height of its lowest point.
    pub lowest: f32,
    /// What one stands on.
    pub bodies: System,
}

impl<'a> Scene<'a> {
    /// A room, or a cell outside with what is around it.
    pub fn new(game: &'a Game, cell: &Form<Cell>) -> Result<Self> {
        if cell.data.is_room() { Self::room(game, cell) } else { Self::outside(game, cell) }
    }

    /// A room.
    fn room(game: &'a Game, cell: &Form<Cell>) -> Result<Self> {
        const NO_LIGHT: &str = "this room has no light of its own";
        let (sun, ambient) = light::room(&cell.data, &game.forms).context(NO_LIGHT)?;
        let fog = light::fog(&cell.data, &game.forms).context(NO_LIGHT)?;
        let image_space = image::space(&cell.data, &game.forms).context("the game has no usual look for pictures")?;
        let sun = Sun { image_strength: image_space.light.sunlight_scale, ..sun };
        let things = cell::things(game.plugins(), cell.id)?;
        let people = cell::things(game.plugins(), cell.id)?;
        let start = cell::start(&things);
        let light = Light::Room(Box::new(Moment {
            sun,
            ambient,
            fog,
            image_space,
            wind: Vec3::ZERO,
            gusts: Wind::default(),
            sky: None,
            outside: None,
        }));
        Ok(Self { things, people, lands: Vec::new(), waters: Vec::new(), start, light, outside: None })
    }

    /// A cell outside with the ones around it, in the likeliest weather.
    fn outside(game: &'a Game, cell: &Form<Cell>) -> Result<Self> {
        /// How many cells the game loads around the one where the player is, in each direction.
        const AROUND: i32 = 2;
        let [x, y] = cell.data.position().context("this cell has no place")?;
        let world = cell.data.world.and_then(|world| game.forms.get(world)).context("this cell is in no world")?;
        let climate = from(game, world, FromParent::Climate).data.climate;
        let climate = climate.and_then(|climate| game.forms.get(climate)).context("this world has no climate")?;
        let weather = climate.data.weathers.first().and_then(|weather| game.forms.get(weather.weather));
        let weather = weather.context("this climate has no weather")?;

        let usual = from(game, world, FromParent::Water).data.water.and_then(|water| game.forms.get(water));
        let usual = usual.map(|form| &form.data).or_else(|| water::usual(&game.forms));
        let usual = usual.context("the game has no usual water")?;
        let of_land = &from(game, world, FromParent::Land).data;

        let (mut things, mut people, mut lands, mut waters) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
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
            people.extend(cell::things(game.plugins(), near.id)?);
            let Some(land) = land_of(game, world, near)? else { continue };
            if let Some(place) = water::place(&near.data, land.lowest, of_land.water_height) {
                let own = near.data.water.and_then(|water| game.forms.get(water));
                waters.push((place, own.map_or(usual, |form| &form.data)));
            }
            lands.push(land);
        }
        let mut missing = HashSet::new();
        if let Some(persistent) = world.data.persistent_cell {
            let is_near = |position: Vec3| {
                let place = position / Cell::SIZE;
                [(place.x, x), (place.y, y)].iter().all(|(place, own)| (place.floor() as i32 - own).abs() <= AROUND)
            };
            let always: Vec<Form<PlacedObject>> = cell::things(game.plugins(), persistent.id)?;
            let others = always.iter().map(|thing| (thing.id, thing)).collect();
            missing = always.iter().filter(|thing| !cell::is_there(thing, &others)).map(|thing| thing.id).collect();
            things.extend(always.into_iter().filter(|thing| is_near(thing.data.position)));
            let all: Vec<Form<PlacedPerson>> = cell::things(game.plugins(), persistent.id)?;
            people.extend(all.into_iter().filter(|person| is_near(person.data.position)));
        }
        let light = Light::World {
            forms: &game.forms,
            world: &world.data,
            climate: &climate.data,
            weather: &weather.data,
            water: usual,
        };
        let loaded = LoadedCells::around([x, y], 2 * AROUND + 1);
        let outside = Some(Surroundings { world, loaded, missing });
        Ok(Self { things, people, lands, waters, start, light, outside })
    }

    /// The light at an hour of the day.
    pub fn moment(&self, hour: f32) -> Result<Moment<'a>> {
        let (forms, world, water, sky) = match self.light {
            Light::Room(ref moment) => return Ok(**moment),
            Light::World { forms, world, climate, weather, water } => {
                (forms, world, water, Sky { weather, climate, hour })
            }
        };
        let image_space = sky.image_space(forms).context("the game has no usual look for pictures")?;
        let has_sky = world.flags & World::HAS_NO_SKY == 0;
        let image_strength = image_space.light.sunlight_scale;
        Ok(Moment {
            sun: Sun { has_shadows: has_sky, image_strength, ..sky.sun() },
            ambient: sky.ambient(),
            fog: sky.fog(),
            image_space,
            wind: wind(&sky.weather.numbers),
            gusts: Gusts::default().wind(&sky.weather.numbers),
            sky: has_sky.then_some(sky),
            outside: Some(Outside { sky, strength: image_space.light.sky_scale, usual: water }),
        })
    }
}

/// The wind of a weather: how far it blows in a second, and where to.
///
/// In the original, the direction changes a bit each time the weather does. Here it stays in the middle.
fn wind(weather: &WeatherNumbers) -> Vec3 {
    const FASTEST: f32 = 100.0;
    let part = |number: u8| f32::from(number) / 255.0;
    let direction = Vec2::from_angle(part(weather.wind_direction) * TAU);
    (direction * part(weather.wind_speed) * FASTEST).extend(0.0)
}

/// The world that a world takes something from.
pub fn from<'a>(game: &'a Game, world: &'a Form<World>, what: FromParent) -> &'a Form<World> {
    let parent = world.data.parent.filter(|_| world.data.uses_parent(what)).and_then(|parent| game.forms.get(parent));
    parent.map_or(world, |parent| from(game, parent, what))
}

/// The land that one sees in a cell, if it has land.
fn land_of(game: &Game, world: &Form<World>, cell: &Form<Cell>) -> Result<Option<LandAround>> {
    let Some(CellKind::Land(own)) = &cell.data.kind else { return Ok(None) };
    if world.data.flags & World::HAS_NO_LAND != 0 {
        return Ok(None);
    }
    let from = &from(game, world, FromParent::Land).data;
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
        bodies: collision::ground(own, &land.data, from.land_height, |ground| collision::surface(ground, &game.forms))?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wind_blows_as_the_weather_says() {
        let of = |wind_speed, wind_direction| {
            wind(&WeatherNumbers { wind_speed, wind_direction, ..WeatherNumbers::default() })
        };
        assert_eq!(of(0, 77), Vec3::ZERO);
        assert!(of(255, 0).abs_diff_eq(Vec3::X * 100.0, 1e-3));
        // A third of a turn, from east over north.
        let third = Vec3::new(-0.5, 0.75_f32.sqrt(), 0.0);
        assert!(of(51, 85).abs_diff_eq(third * 20.0, 1e-3), "{}", of(51, 85));
    }
}
