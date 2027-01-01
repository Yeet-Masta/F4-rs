//! What there is in the sky to draw.

use std::rc::Rc;

use anyhow::Result;
use f4_core::maths::Transform;
use f4_render::{
    Layer, View,
    mesh::Mesh,
    sky_pass::{Look, SkyPass, square},
};
use f4_scene::{facing::Facing, sky::Sky};
use wgpu::{Device, TextureView};

use super::library::Library;

/// Something in the sky.
pub struct SkyThing {
    pub mesh: Rc<Mesh>,
    /// Relative to the camera.
    pub place: Transform,
    pub look: Look,
    pub texture: Option<TextureView>,
}

/// All that is in the sky.
pub struct SkyThings {
    /// In the order in which they are drawn.
    pub things: Vec<Rc<SkyThing>>,
    pub glare: Option<Glare>,
}

/// The light around the sun.
pub struct Glare {
    /// How much one sees of the sun says how large the glare is.
    pub sun: Rc<SkyThing>,
    /// The glare with its full size.
    pub glare: SkyThing,
}

impl SkyThings {
    /// Gets everything from the files. `strength` is a factor for how bright the sky is.
    pub fn new(library: &mut Library<'_>, device: &Device, sky: &Sky<'_>, strength: f32, camera: &View) -> Self {
        /// No game is running, so no day is over, and no time in which clouds move.
        const DAYS: u32 = 0;
        const SECONDS: f32 = 0.0;
        /// Half of the sides of the squares for them.
        const SUN: f32 = 425.0;
        const GLARE: f32 = 600.0;
        let mut things = Vec::new();
        for (mesh, place, _) in library.sky(r"Sky\Atmosphere.nif") {
            things.push(Rc::new(SkyThing { mesh, place, look: sky.dome(strength), texture: None }));
        }
        if let Some((look, path)) = sky.stars(strength).zip(sky.climate.night_sky.as_deref()) {
            let turn = Transform { rotation: sky.stars_turn(DAYS), ..Transform::IDENTITY };
            for (mesh, place, texture) in library.sky(path) {
                let Some(texture) = library.sky_texture(&texture) else { continue };
                things.push(Rc::new(SkyThing { mesh, place: turn * place, look, texture: Some(texture) }));
            }
        }
        let place = Transform { translation: sky.sun_place(), ..Transform::IDENTITY };
        let place = Transform { rotation: Facing::Direction.turn(&place, camera), ..place };
        let mut square = |look: Option<Look>, half, texture: &Option<String>| {
            let (look, texture) = (look?, library.sky_texture(texture.as_deref()?)?);
            Some(SkyThing { mesh: Rc::new(square(device, half)), place, look, texture: Some(texture) })
        };
        let sun = square(sky.disc(strength), SUN, &sky.climate.sun).map(Rc::new);
        let glare = square(sky.glare(), GLARE, &sky.climate.sun_glare);
        things.extend(sun.clone());
        for (layer, (mesh, place, _)) in library.sky(r"Sky\Clouds.nif").into_iter().enumerate() {
            let Some((texture, look)) = sky.clouds(layer, SECONDS, strength) else { continue };
            let Some(texture) = library.sky_texture(texture) else { continue };
            things.push(Rc::new(SkyThing { mesh, place, look, texture: Some(texture) }));
        }
        Self { things, glare: sun.zip(glare).map(|(sun, glare)| Glare { sun, glare }) }
    }

    /// Prepares all but the glare.
    pub fn prepare(&self, pass: &mut SkyPass<'_>, camera: &View) -> Result<Vec<Layer<'_>>> {
        self.things.iter().map(|thing| thing.prepare(pass, 1.0, camera)).collect()
    }
}

impl SkyThing {
    /// Prepares it with another size.
    pub fn prepare(&self, pass: &mut SkyPass<'_>, size: f32, camera: &View) -> Result<Layer<'_>> {
        let place = Transform { scale: self.place.scale * size, ..self.place };
        Ok(pass.prepare(&self.mesh, &self.look, self.texture.as_ref(), &place, camera)?)
    }
}
