//! What there is in a cell, and the light there.

use std::collections::{HashMap, HashSet};

use anyhow::{Context, Result};
use f4_core::maths::Transform;
use f4_forms::{
    Forms,
    cell::{Cell, CellKind},
    form::{Form, Link},
    image::ImageSpace,
    landscape::GroundTexture,
    placed::PlacedObject,
    region::Region,
    sky::Climate,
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
    sky::{Drift, Exposure, Moon, Sky},
    water::{self, Outside},
};
use f4_world::weather::Downpour;
use glam::Vec3;

use super::{load::Game, sky::day::Day};

/// What there is to draw.
pub struct Scene<'a> {
    pub things: Vec<Form<PlacedObject>>,
    pub lands: Vec<LandAround>,
    /// The water on the land of cells.
    pub waters: Vec<(Transform, &'a Water)>,
    /// Where visitors stand, and their angles.
    pub start: Option<(Vec3, Vec3)>,
    /// The cells outside, by their places.
    cells: HashMap<[i32; 2], &'a Cell>,
    /// The regions that these are in, or that a room has its weather from.
    regions: HashSet<Link<Region>>,
    climate: Option<Link<Climate>>,
    exposure: Exposure,
    light: Light<'a>,
}

/// Where the light comes from.
enum Light<'a> {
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
    /// How wet everything is, and how strong the rain is.
    pub downpour: Downpour,
    /// The sky, if one sees it.
    pub sky: Option<Sky<'a>>,
    /// The moons that one sees.
    pub moons: Vec<Moon>,
    /// How far clouds have moved, and how many days are over.
    pub drift: Drift,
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
        let start = cell::start(&things);
        let exposure = Exposure::of(&cell.data, None);
        let moment = Moment {
            sun,
            ambient,
            fog,
            image_space: image_space.clone(),
            wind: Vec3::ZERO,
            downpour: Downpour::default(),
            sky: None,
            moons: Vec::new(),
            drift: Drift::default(),
            days: 0,
            outside: None,
        };
        let light = Light::Room(&game.forms, Box::new(moment));
        let (lands, waters, cells) = (Vec::new(), Vec::new(), HashMap::new());
        let regions = cell.data.sky_region.into_iter().collect();
        Ok(Self { things, lands, waters, start, cells, regions, climate: None, exposure, light })
    }

    /// A cell outside with the ones around it.
    fn outside(game: &'a Game, cell: &Form<Cell>) -> Result<Self> {
        /// How many cells the game loads around the one where the player is, in each direction.
        const AROUND: i32 = 2;
        let [x, y] = cell.data.position().context("this cell has no place")?;
        let world = cell.data.world.and_then(|world| game.forms.get(world)).context("this cell is in no world")?;
        let climate = from(game, &world.data, FromParent::Climate).climate;

        let usual = from(game, &world.data, FromParent::Water).water.and_then(|water| game.forms.get(water));
        let usual = usual.map(|form| &form.data).or_else(|| water::usual(&game.forms));
        let usual = usual.context("the game has no usual water")?;
        let of_land = from(game, &world.data, FromParent::Land);

        let (mut things, mut lands, mut waters) = (Vec::new(), Vec::new(), Vec::new());
        let mut cells = HashMap::new();
        let mut start = None;
        for place in (x - AROUND..=x + AROUND).flat_map(|x| (y - AROUND..=y + AROUND).map(move |y| [x, y])) {
            let near = place.map(i16::try_from);
            let [Ok(x), Ok(y)] = near else { continue };
            let Some(near) = world.data.cells.get(&[x, y]).and_then(|&near| game.forms.get(near)) else { continue };
            cells.insert(place, &near.data);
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
        let light = Light::World { forms: &game.forms, world: &world.data, water: usual };
        let regions = cells.values().flat_map(|cell| &cell.regions).copied().collect();
        Ok(Self { things, lands, waters, start, cells, regions, climate, exposure: Exposure::Open, light })
    }

    /// The climate, and how much of the sky one sees.
    pub fn place(&self) -> (Option<Link<Climate>>, Exposure) {
        (self.climate, self.exposure)
    }

    /// The regions that the weather can come from.
    pub fn regions(&self) -> impl Iterator<Item = Link<Region>> {
        self.regions.iter().copied()
    }

    /// The cell outside at a place, if it is one of those that are there.
    pub fn cell_at(&self, place: Vec3) -> Option<&'a Cell> {
        let place = place / Cell::SIZE;
        self.cells.get(&[place.x, place.y].map(|part| part.floor() as i32)).copied()
    }

    /// The light at a moment of a day.
    pub fn moment(&self, day: &Day<'a>) -> Result<Moment<'a>> {
        const NO_LOOK: &str = "the game has no usual look for pictures";
        let sky = day.sky();
        let (forms, world, water, sky) = match (&self.light, sky) {
            (Light::Room(_, moment), None) => return Ok(Moment::clone(moment)),
            (Light::Room(forms, moment), Some(sky)) => {
                let seen = Moment {
                    sky: Some(sky),
                    moons: day.moons(&sky),
                    drift: day.drift(),
                    days: day.days_passed(),
                    ..Moment::clone(moment)
                };
                if self.exposure != Exposure::Open {
                    return Ok(seen);
                }
                let image_space = sky.image_space(forms).context(NO_LOOK)?;
                let image_strength = image_space.light.sunlight_scale;
                let sun = Sun { has_shadows: seen.sun.has_shadows, image_strength, ..sky.sun() };
                return Ok(Moment { sun, ambient: sky.ambient(), fog: sky.fog(), image_space, ..seen });
            }
            (&Light::World { forms, world, water }, sky) => (forms, world, water, sky.context("there is no weather")?),
        };
        let image_space = sky.image_space(forms).context(NO_LOOK)?;
        let has_sky = world.flags & World::HAS_NO_SKY == 0;
        let light = &image_space.light;
        Ok(Moment {
            sun: Sun { has_shadows: has_sky, image_strength: light.sunlight_scale, ..sky.sun() },
            ambient: sky.ambient(),
            fog: sky.fog(),
            wind: day.wind(),
            downpour: day.downpour(),
            sky: has_sky.then_some(sky),
            moons: day.moons(&sky),
            drift: day.drift(),
            days: day.days_passed(),
            outside: Some(Outside { sky, strength: light.sky_scale, usual: water }),
            image_space,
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
