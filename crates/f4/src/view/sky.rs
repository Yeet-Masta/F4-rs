//! What there is in the sky to draw.

use std::{collections::HashMap, sync::Arc};

use anyhow::Result;
use f4_core::maths::Transform;
use f4_forms::{Link, sky::Climate};
use f4_render::{
    Layer, View,
    mesh::Mesh,
    sky_pass::{Look, SkyPass, square},
};
use f4_scene::{
    facing::Facing,
    sky::{self, MoonKind, Phase, Sky},
};
use wgpu::TextureView;

use super::{library::Library, scene::Moment};

/// Something in the sky with its texture. Its place is relative to the camera.
struct SkyPart {
    mesh: Arc<Mesh>,
    place: Transform,
    texture: Option<TextureView>,
}

/// All that there can be in the sky of a climate.
pub struct SkyParts {
    dome: Vec<SkyPart>,
    stars: Vec<SkyPart>,
    sun: Option<SkyPart>,
    /// The light around the sun.
    glare: Option<SkyPart>,
    /// Squares with half of their sides 1, for each moon and phase that has a texture.
    moons: Vec<((MoonKind, Phase), SkyPart)>,
    /// One for each layer. Their textures come from the weather.
    clouds: Vec<SkyPart>,
    /// The textures of clouds that there were so far, by their names. Some cannot be read.
    cloud_textures: HashMap<String, Option<TextureView>>,
    /// Which climate it is.
    pub climate: Option<Link<Climate>>,
}

/// The sun and its glare at a moment.
pub struct Glare<'a> {
    sun: &'a SkyPart,
    glare: &'a SkyPart,
    place: Transform,
    look: Look,
}

impl SkyParts {
    /// Gets everything from the files but the clouds, which [`follow`](Self::follow) gets.
    pub fn new(library: &Library<'_>, sky: &Sky<'_>, climate: Option<Link<Climate>>) -> Self {
        /// Half of the sides of the squares for them.
        const SUN: f32 = 425.0;
        const GLARE: f32 = 600.0;
        let part = |(mesh, place, _)| SkyPart { mesh, place, texture: None };
        let dome = library.sky(r"Sky\Atmosphere.nif").into_iter().map(part).collect();
        let mut stars = Vec::new();
        for (mesh, place, texture) in sky.climate.night_sky.as_deref().map_or_else(Vec::new, |path| library.sky(path)) {
            let Some(texture) = library.sky_texture(&texture) else { continue };
            stars.push(SkyPart { mesh, place, texture: Some(texture) });
        }
        let square = |half, texture: &Option<String>| {
            let texture = library.sky_texture(texture.as_deref()?)?;
            Some(SkyPart {
                mesh: Arc::new(square(library.device(), half)),
                place: Transform::IDENTITY,
                texture: Some(texture),
            })
        };
        let sun = square(SUN, &sky.climate.sun);
        let glare = square(GLARE, &sky.climate.sun_glare);
        let moons = MoonKind::ALL.into_iter().flat_map(|kind| Phase::ALL.map(|phase| (kind, phase)));
        let moons = moons.filter_map(|(kind, phase)| Some(((kind, phase), square(1.0, &Some(kind.texture(phase)))?)));
        let moons = moons.collect();
        let clouds = library.sky(r"Sky\Clouds.nif").into_iter().map(part).collect();
        Self { dome, stars, sun, glare, moons, clouds, cloud_textures: HashMap::new(), climate }
    }

    /// Gets a texture of clouds that there are now, if one is still missing, or all of them if that should be at once.
    /// The clouds of a new weather begin invisible, so nobody notices that they come one after another.
    pub fn follow(&mut self, library: &Library<'_>, sky: &Sky<'_>, is_at_once: bool) {
        let weathers = [Some(sky.weather), sky.change.map(|change| change.from)].into_iter().flatten();
        for name in weathers.flat_map(sky::cloud_textures) {
            if !self.cloud_textures.contains_key(name) {
                self.cloud_textures.insert(name.to_owned(), library.sky_texture(name));
                if !is_at_once {
                    break;
                }
            }
        }
    }

    /// Prepares all that one sees of a sky at a moment, and says what there is to know for the glare. `strength` is a
    /// factor for how bright the sky is.
    pub fn prepare(
        &self,
        pass: &mut SkyPass<'_>,
        camera: &View,
        sky: &Sky<'_>,
        (moment, strength): (&Moment<'_>, f32),
    ) -> Result<(Vec<Layer<'_>>, Option<Glare<'_>>)> {
        let mut layers = Vec::new();
        for part in &self.dome {
            layers.push(part.prepare(pass, &sky.dome(strength), &part.place, camera)?);
        }
        if let Some(look) = sky.stars(strength) {
            let turn = Transform { rotation: sky.stars_turn(moment.days), ..Transform::IDENTITY };
            for part in &self.stars {
                layers.push(part.prepare(pass, &look, &(turn * part.place), camera)?);
            }
        }
        let place = Transform { translation: sky.sun_place(), ..Transform::IDENTITY };
        let place = Transform { rotation: Facing::Direction.turn(&place, camera), ..place };
        let sun = self.sun.as_ref().zip(sky.disc(strength));
        if let Some((part, look)) = &sun {
            layers.push(part.prepare(pass, look, &place, camera)?);
        }
        for moon in &moment.moons {
            let part = self.moons.iter().find(|(shown, _)| *shown == (moon.kind, moon.phase));
            let Some(((_, part), look)) = part.zip(moon.look(strength)) else { continue };
            let place = Transform { translation: moon.place, scale: moon.size, ..Transform::IDENTITY };
            let place = Transform { rotation: Facing::Direction.turn(&place, camera), ..place };
            layers.push(part.prepare(pass, &look, &place, camera)?);
        }
        for (layer, part) in self.clouds.iter().enumerate() {
            for (name, look) in sky.clouds(layer, &moment.drift, strength) {
                let Some(Some(texture)) = self.cloud_textures.get(name) else { continue };
                layers.push(pass.prepare(&part.mesh, &look, Some(texture), &part.place, camera)?);
            }
        }
        let glare = sun.zip(self.glare.as_ref()).zip(sky.glare());
        Ok((layers, glare.map(|(((sun, _), glare), look)| Glare { sun, glare, place, look })))
    }
}

impl Glare<'_> {
    /// The sun, which hides the glare if one does not see it.
    pub fn sun(&self) -> (&Mesh, &Transform) {
        (&self.sun.mesh, &self.place)
    }
}

impl<'a> Glare<'a> {
    /// Prepares it with a size that depends on how much one sees of the sun.
    pub fn prepare(&self, pass: &mut SkyPass<'_>, size: f32, camera: &View) -> Result<Layer<'a>> {
        self.glare.prepare(pass, &self.look, &Transform { scale: self.place.scale * size, ..self.place }, camera)
    }
}

impl SkyPart {
    fn prepare(&self, pass: &mut SkyPass<'_>, look: &Look, place: &Transform, camera: &View) -> Result<Layer<'_>> {
        Ok(pass.prepare(&self.mesh, look, self.texture.as_ref(), place, camera)?)
    }
}
