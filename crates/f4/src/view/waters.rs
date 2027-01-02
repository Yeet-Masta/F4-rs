//! The water of a cell.

use std::sync::Arc;

use f4_core::maths::Transform;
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
    mesh,
    water::{Outside, look},
};
use wgpu::TextureView;

use super::{
    draw::Placed,
    library::{Library, WaterPart},
};

/// Water with its place and textures.
pub struct WaterThing<'a> {
    mesh: Arc<Mesh>,
    pub place: Placed,
    flags: WaterFlags,
    water: &'a Water,
    waves: [TextureView; 3],
}

impl<'a> WaterThing<'a> {
    /// All water in a mesh file.
    pub fn all(library: &Library<'_>, path: &str, place: &Transform, water: Option<&'a Water>) -> Vec<Self> {
        let Some(model) = library.model(path).filter(|model| !model.waters.is_empty()) else { return Vec::new() };
        let Some(water) = water else {
            library.note("water that no record describes".to_owned());
            return Vec::new();
        };
        let waves = Self::waves(library, water);
        let part = |part: &WaterPart| Self {
            mesh: part.mesh.clone(),
            place: Placed { mesh: *place, part: part.place.clone(), bounds: part.bounds },
            flags: part.flags,
            water,
            waves: waves.clone(),
        };
        model.waters.iter().map(part).collect()
    }

    /// The textures of the waves of a sort of water.
    pub fn waves(library: &Library<'_>, water: &Water) -> [TextureView; 3] {
        let names = water.textures.each_ref().map(|name| name.as_deref().unwrap_or_default());
        names.map(|name| library.effect_texture(effect_pass::Slot::Normal, name))
    }

    /// Water beyond the loaded cells.
    pub fn far(mesh: Arc<Mesh>, place: Transform, water: &'a Water, waves: &[TextureView; 3]) -> Self {
        let place = Placed { mesh: place, part: mesh::Place::default(), bounds: None };
        let flags = WaterFlags::DISTANT | WaterFlags::REFLECTIONS;
        Self { mesh, place, flags, water, waves: waves.clone() }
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
