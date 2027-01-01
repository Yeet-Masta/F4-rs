//! The water of a cell.

use std::rc::Rc;

use f4_core::maths::Transform;
use f4_forms::water::Water;
use f4_render::{
    View, effect_pass,
    geometry_pass::Targets,
    light::Lights,
    mesh::Mesh,
    shader,
    water_pass::{self, Look, Material, WaterFlags, WaterPass},
};
use f4_scene::water::{Outside, look};
use wgpu::TextureView;

use super::library::{Library, WaterPart};

/// Water with its place and look.
pub struct WaterThing {
    mesh: Rc<Mesh>,
    place: Transform,
    flags: WaterFlags,
    look: Look,
    waves: [TextureView; 3],
    is_in_room: bool,
}

impl WaterThing {
    /// All water in a mesh file.
    pub fn all(
        library: &mut Library<'_>,
        path: &str,
        (place, camera): (&Transform, &View),
        water: Option<&Water>,
        outside: Option<&Outside<'_>>,
    ) -> Vec<Self> {
        let Some(model) = library.model(path).filter(|model| !model.waters.is_empty()) else { return Vec::new() };
        let Some(water) = water else {
            library.note("water that no record describes".to_owned());
            return Vec::new();
        };
        let waves = water
            .textures
            .each_ref()
            .map(|name| library.effect_texture(effect_pass::Slot::Normal, name.as_deref().unwrap_or_default()));
        let part = |part: &WaterPart| Self {
            mesh: part.mesh.clone(),
            place: part.place.in_world(place, camera),
            flags: part.flags,
            look: look(water, outside, 0.0),
            waves: waves.clone(),
            is_in_room: outside.is_none(),
        };
        model.waters.iter().map(part).collect()
    }

    /// Makes it ready to be drawn.
    pub fn prepare(
        &self,
        pass: &mut WaterPass<'_>,
        scene: (&View, &Lights),
        targets: &Targets,
    ) -> shader::Result<water_pass::Water<'_>> {
        let Self { mesh, place, flags, look, waves, is_in_room } = self;
        let material = Material { look, flags: *flags, is_in_room: *is_in_room, waves: waves.each_ref() };
        pass.prepare(mesh, &material, place, scene, targets)
    }
}
