//! What there is in a cell, and the light there.

use std::f32::consts::TAU;

use anyhow::{Context, Result};
use f4_core::maths::Transform;
use f4_formats::visibility::VisibilityMap;
use f4_forms::{
    Forms,
    cell::{Cell, CellKind},
    form::{Form, Link},
    image::ImageSpace,
    landscape::GroundTexture,
    sky::Climate,
    water::Water,
    weather::{Weather, WeatherNumbers},
    world::{FromParent, World},
};
use f4_game::source_world;
use f4_render::{
    frame::Fog,
    grass::Wind,
    light::{Ambient, Sun},
};
use f4_scene::{
    cell,
    grass::Gusts,
    image,
    land::{self, Ground},
    light,
    sky::Sky,
    visibility::{self, RoomMap},
    water::{self, Outside},
};
use glam::{Vec2, Vec3};

use super::load::Game;

/// The light of a room, or of a world with its weather.
pub enum Scene<'a> {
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
}

impl<'a> Scene<'a> {
    /// The light of a room.
    pub fn room(game: &'a Game, cell: Link<Cell>) -> Result<Self> {
        const NO_LIGHT: &str = "this room has no light of its own";
        let cell = game.forms.get(cell).context("there is no such room")?;
        let (sun, ambient) = light::room(&cell.data, &game.forms).context(NO_LIGHT)?;
        let fog = light::fog(&cell.data, &game.forms).context(NO_LIGHT)?;
        let image_space = image::space(&cell.data, &game.forms).context("the game has no usual look for pictures")?;
        let sun = Sun { image_strength: image_space.light.sunlight_scale, ..sun };
        Ok(Self::Room(Box::new(Moment {
            sun,
            ambient,
            fog,
            image_space,
            wind: Vec3::ZERO,
            gusts: Wind::default(),
            sky: None,
            outside: None,
        })))
    }

    /// The light of a world in its likeliest weather.
    pub fn world(game: &'a Game, world: &'a Form<World>) -> Result<Self> {
        let climate = source_world(&game.forms, world, FromParent::Climate).data.climate;
        let climate = climate.and_then(|climate| game.forms.get(climate)).context("this world has no climate")?;
        let weather = climate.data.weathers.first().and_then(|weather| game.forms.get(weather.weather));
        let weather = weather.context("this climate has no weather")?;
        let water = usual_water(game, world).context("the game has no usual water")?;
        Ok(Self::World {
            forms: &game.forms,
            world: &world.data,
            climate: &climate.data,
            weather: &weather.data,
            water,
        })
    }

    /// The sky, if one sees it. Its weather is the same at each hour.
    pub fn sky(&self) -> Option<Sky<'a>> {
        match *self {
            Self::World { world, climate, weather, .. } if world.flags & World::HAS_NO_SKY == 0 => {
                Some(Sky { weather, climate, hour: 0.0 })
            }
            Self::Room(_) | Self::World { .. } => None,
        }
    }

    /// The light at an hour of the day.
    pub fn moment(&self, hour: f32) -> Result<Moment<'a>> {
        let (forms, world, water, sky) = match *self {
            Self::Room(ref moment) => return Ok(**moment),
            Self::World { forms, world, climate, weather, water } => {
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

/// The map of what walls hide in a room, if there is one that fits it.
pub fn room_map(game: &Game, cell: Link<Cell>) -> Result<Option<RoomMap>> {
    let cell = game.forms.get(cell).context("there is no such room")?;
    let files = &game.installed.files;
    let file = visibility::file(game.plugins(), cell)?.filter(|file| files.exists(file));
    let Some(file) = file else { return Ok(None) };
    let map = VisibilityMap::read(&files.read(&file)?).with_context(|| format!("cannot read {file}"))?;
    Ok(RoomMap::new(map, game.plugins(), cell, &cell::things(game.plugins(), cell.id)?)?)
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

/// The water that a world has where nothing says more.
pub fn usual_water<'a>(game: &'a Game, world: &'a Form<World>) -> Option<&'a Water> {
    let own = source_world(&game.forms, world, FromParent::Water).data.water.and_then(|water| game.forms.get(water));
    own.map(|form| &form.data).or_else(|| water::usual(&game.forms))
}

/// The land that one sees in a cell, if it has land.
pub fn land_of(game: &Game, world: &Form<World>, cell: &Form<Cell>) -> Result<Option<LandAround>> {
    let Some(CellKind::Land(own)) = &cell.data.kind else { return Ok(None) };
    if world.data.flags & World::HAS_NO_LAND != 0 {
        return Ok(None);
    }
    let from = &source_world(&game.forms, world, FromParent::Land).data;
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
