//! What there is in a cell, and the light there.

use anyhow::{Context, Result};
use f4_core::maths::Transform;
use f4_formats::visibility::VisibilityMap;
use f4_forms::{
    Forms,
    cell::{Cell, CellKind},
    form::{Form, Link},
    image::ImageSpace,
    landscape::GroundTexture,
    water::Water,
    world::{FromParent, World},
};
use f4_game::{Day, source_world};
use f4_gameplay::Engine;
use f4_render::{
    frame::Fog,
    grass::Wind,
    light::{Ambient, Sun},
};
use f4_scene::{
    cell, image,
    land::{self, Ground},
    light,
    sky::{Drift, Exposure, Moon, Sky},
    visibility::{self, RoomMap},
    water::{self, Outside},
};
use f4_world::weather::{self, Downpour, Gusts};
use glam::Vec3;

use super::load::Game;

/// Where the light of a room or a world comes from, beside the weather.
pub enum Scene<'a> {
    /// A room with the light that it has of its own.
    Room(&'a Forms, Box<Moment<'a>>),
    /// A world with its usual water.
    World { forms: &'a Forms, world: &'a World, water: &'a Water },
}

/// The light at an hour, and how the picture looks then.
#[derive(Clone)]
pub struct Moment<'a> {
    pub sun: Sun,
    pub ambient: Ambient,
    pub fog: Fog,
    pub image_space: ImageSpace,
    /// How far the wind blows in a second, and where to. There is none in rooms.
    pub wind: Vec3,
    /// How that moves grass.
    pub gusts: Wind,
    /// How wet everything is, and how strong the rain is.
    pub downpour: Downpour,
    /// The sky, if one sees it.
    pub sky: Option<Sky<'a>>,
    /// The moons that one sees.
    pub moons: Vec<Moon>,
    /// How far clouds have moved.
    pub drift: Drift,
    /// How many days are over.
    pub days: u32,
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
        let moment = Moment {
            sun,
            ambient,
            fog,
            image_space: image_space.clone(),
            wind: Vec3::ZERO,
            gusts: Wind::default(),
            downpour: Downpour::default(),
            sky: None,
            moons: Vec::new(),
            drift: Drift::default(),
            days: 0,
            outside: None,
        };
        Ok(Self::Room(&game.forms, Box::new(moment)))
    }

    /// The light of a world.
    pub fn world(game: &'a Game, world: &'a Form<World>) -> Result<Self> {
        let water = usual_water(game, world).context("the game has no usual water")?;
        Ok(Self::World { forms: &game.forms, world: &world.data, water })
    }

    /// The light as the weather and the time have it now.
    pub fn moment<'m>(&'m self, day: &Day, engine: &'m Engine) -> Result<Moment<'m>> {
        const NO_LOOK: &str = "the game has no usual look for pictures";
        let sky = day.sky(engine);
        let (forms, world, water, sky) = match (self, sky) {
            (Self::Room(_, moment), None) => return Ok(Moment::clone(moment)),
            (Self::Room(forms, moment), Some(sky)) => {
                let (moons, drift) = (day.moons(&sky, engine), day.drift);
                let days = engine.calendar.whole_days_passed();
                let seen = Moment { sky: Some(sky), moons, drift, days, ..Moment::clone(moment) };
                if sky.exposure != Exposure::Open {
                    return Ok(seen);
                }
                let image_space = sky.image_space(forms).context(NO_LOOK)?;
                let image_strength = image_space.light.sunlight_scale;
                let sun = Sun { has_shadows: seen.sun.has_shadows, image_strength, ..sky.sun() };
                return Ok(Moment { sun, ambient: sky.ambient(), fog: sky.fog(), image_space, ..seen });
            }
            (&Self::World { forms, world, water }, sky) => {
                (forms, world, water, sky.context("this world has no weather")?)
            }
        };
        let image_space = sky.image_space(forms).context(NO_LOOK)?;
        let has_sky = world.flags & World::HAS_NO_SKY == 0;
        let light = &image_space.light;
        let Gusts { frequency, weakest, strongest } = day.gusts();
        Ok(Moment {
            sun: Sun { has_shadows: has_sky, image_strength: light.sunlight_scale, ..sky.sun() },
            ambient: sky.ambient(),
            fog: sky.fog(),
            wind: way_of(&day.wind),
            gusts: Wind { angle: day.wind.angle, speeds: [weakest, strongest], frequency },
            downpour: day.downpour,
            sky: has_sky.then_some(sky),
            moons: day.moons(&sky, engine),
            drift: day.drift,
            days: engine.calendar.whole_days_passed(),
            outside: Some(Outside { sky, strength: light.sky_scale, usual: water }),
            image_space,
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

/// How far wind blows in a second, and where to.
fn way_of(wind: &weather::Wind) -> Vec3 {
    const FASTEST: f32 = 100.0;
    (wind.direction() * wind.speed * FASTEST).extend(0.0)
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
    use std::f32::consts::TAU;

    use super::*;

    #[test]
    fn wind_blows_as_far_as_it_is_fast() {
        let mut wind = weather::Wind::default();
        assert_eq!(way_of(&wind), Vec3::ZERO);
        // A third of a turn, from east over north.
        (wind.speed, wind.angle) = (0.2, TAU / 3.0);
        let way = way_of(&wind);
        assert!(way.abs_diff_eq(Vec3::new(-0.5, 0.75_f32.sqrt(), 0.0) * 20.0, 1e-3), "{way}");
    }
}
