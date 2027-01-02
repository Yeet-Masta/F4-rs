//! What there is in the sky to draw.

use std::sync::Arc;

use anyhow::Result;
use f4_core::maths::Transform;
use f4_render::{
    Layer, View,
    mesh::Mesh,
    sky_pass::{Look, SkyPass, square},
};
use f4_scene::{facing::Facing, sky::Sky};
use wgpu::TextureView;

use super::library::Library;

/// Something in the sky with its texture. Its place is relative to the camera.
struct SkyPart {
    mesh: Arc<Mesh>,
    place: Transform,
    texture: Option<TextureView>,
}

/// All that there can be in the sky of a weather.
pub struct SkyParts {
    dome: Vec<SkyPart>,
    stars: Vec<SkyPart>,
    sun: Option<SkyPart>,
    /// The light around the sun.
    glare: Option<SkyPart>,
    /// One for each layer.
    clouds: Vec<SkyPart>,
}

/// The sun and its glare at a moment.
pub struct Glare<'a> {
    sun: &'a SkyPart,
    glare: &'a SkyPart,
    place: Transform,
    look: Look,
}

impl SkyParts {
    /// Gets everything from the files.
    pub fn new(library: &Library<'_>, sky: &Sky<'_>) -> Self {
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
        let mut square = |half, texture: &Option<String>| {
            let texture = library.sky_texture(texture.as_deref()?)?;
            Some(SkyPart {
                mesh: Arc::new(square(library.device(), half)),
                place: Transform::IDENTITY,
                texture: Some(texture),
            })
        };
        let sun = square(SUN, &sky.climate.sun);
        let glare = square(GLARE, &sky.climate.sun_glare);
        let clouds = library.sky(r"Sky\Clouds.nif").into_iter().enumerate();
        let clouds = clouds.map(|(layer, (mesh, place, _))| {
            let texture = sky.cloud_texture(layer).and_then(|texture| library.sky_texture(texture));
            SkyPart { mesh, place, texture }
        });
        Self { dome, stars, sun, glare, clouds: clouds.collect() }
    }

    /// Prepares all that one sees at a moment, and says what there is to know for the glare. Clouds have moved for so
    /// many seconds. `strength` is a factor for how bright the sky is.
    pub fn prepare(
        &self,
        pass: &mut SkyPass<'_>,
        camera: &View,
        sky: &Sky<'_>,
        (seconds, strength): (f32, f32),
    ) -> Result<(Vec<Layer<'_>>, Option<Glare<'_>>)> {
        /// No game is running, so no day is over.
        const DAYS: u32 = 0;
        let mut layers = Vec::new();
        for part in &self.dome {
            layers.push(part.prepare(pass, &sky.dome(strength), &part.place, camera)?);
        }
        if let Some(look) = sky.stars(strength) {
            let turn = Transform { rotation: sky.stars_turn(DAYS), ..Transform::IDENTITY };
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
        for (layer, part) in self.clouds.iter().enumerate().filter(|(_, part)| part.texture.is_some()) {
            if let Some((_, look)) = sky.clouds(layer, seconds, strength) {
                layers.push(part.prepare(pass, &look, &part.place, camera)?);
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
