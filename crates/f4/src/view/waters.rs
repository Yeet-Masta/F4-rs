//! The water of a cell.

use std::rc::Rc;

use f4_core::maths::Transform;
use f4_formats::visibility::Bounds;
use f4_forms::water::Water;
use f4_render::{
    View, effect_pass,
    geometry_pass::Targets,
    is_seen,
    light::Lights,
    mesh::{Mesh, Pose},
    shader,
    water_pass::{self, Material, WaterFlags, WaterPass},
};
use f4_scene::{
    visibility::in_world,
    water::{Outside, look},
};
use wgpu::TextureView;

use super::{
    draw::Placed,
    library::{Library, WaterPart},
};

/// Water with its place and textures.
pub struct WaterThing<'a> {
    mesh: Rc<Mesh>,
    /// The box around the mesh, if it is known.
    bounds: Option<Bounds>,
    place: Placed,
    flags: WaterFlags,
    water: &'a Water,
    waves: [TextureView; 3],
}

impl<'a> WaterThing<'a> {
    /// All water in a mesh file.
    pub fn all(library: &mut Library<'_>, path: &str, place: &Transform, water: Option<&'a Water>) -> Vec<Self> {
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
            bounds: part.bounds,
            place: Placed { mesh: *place, part: part.place.clone() },
            flags: part.flags,
            water,
            waves: waves.clone(),
        };
        model.waters.iter().map(part).collect()
    }

    /// The box where a camera has it in the world, if it is known.
    pub fn bounds(&self, view: &View) -> Option<Bounds> {
        self.bounds.as_ref().map(|bounds| in_world(bounds, &self.place.seen_from(view)))
    }

    /// Makes it ready to be drawn, if the camera sees it. It is in a room if there is nothing `outside` of it. Its
    /// waves have moved for so many seconds.
    pub fn prepare(
        &self,
        pass: &mut WaterPass<'_>,
        (view, lights): (&View, &Lights),
        (outside, seconds): (Option<&Outside<'_>>, f32),
        targets: &Targets,
    ) -> shader::Result<Option<water_pass::Water<'_>>> {
        let place = self.place.seen_from(view);
        if !is_seen(view, &self.mesh, Pose { place: &place, bones: &[] }) {
            return Ok(None);
        }
        let look = &look(self.water, outside, seconds);
        let material =
            Material { look, flags: self.flags, is_in_room: outside.is_none(), waves: self.waves.each_ref() };
        pass.prepare(&self.mesh, &material, &place, (view, lights), targets).map(Some)
    }
}
