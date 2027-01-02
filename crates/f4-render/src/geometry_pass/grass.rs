//! Prepares grass.

use f4_core::maths::{Sphere, Transform};
use f4_formats::shader::Shader;
use glam::{Vec2, Vec3};
use wgpu::{Buffer, Queue};

use super::{GeometryPass, Kept, Material, Object, Shared, Technique};
use crate::{
    Features, View,
    grass::{Breeze, Patch, vertex_geometry},
    mesh::Mesh,
    resources::{bytes, changing, group},
    shader::Result,
};

/// A sort of grass that is ready to be drawn for the plants whose places count from one point.
pub struct Grass<'a> {
    kept: Kept,
    shader: &'a Shader<'a>,
    technique: Technique,
    features: Features,
    origin: Vec2,
    wave_period: f32,
    /// The constants that change with the wind.
    geometry: Buffer,
}

impl<'a> GeometryPass<'a> {
    /// Prepares the mesh of a sort of grass. Places of its plants count from `origin`.
    ///
    /// # Errors
    ///
    /// If the game has no shader for it, or one that needs something that is not there.
    pub fn prepare_grass(
        &mut self,
        mesh: &Mesh,
        material: &Material<'_>,
        origin: Vec2,
        wave_period: f32,
    ) -> Result<Grass<'a>> {
        /// It is known for each patch what the camera sees.
        const EVERYWHERE: Sphere = Sphere { center: Vec3::ZERO, radius: f32::INFINITY };
        let &Material { technique, look, .. } = material;
        let [shader, _] = self.shaders(technique)?;
        let room = vec![0.0; usize::from(shader.buffers[group::GEOMETRY as usize]) * 4];
        let geometry = changing(&self.device, &room);
        let shared = Shared { of_corners: vec![(group::GEOMETRY, geometry.clone())], ..Shared::default() };
        let object = self.prepare_with(mesh, material, (&Transform::IDENTITY, EVERYWHERE), Vec::new(), shared)?;
        let (kept, features) = (object.into(), look.features);
        Ok(Grass { kept, shader, technique, features, origin, wave_period, geometry })
    }
}

impl Grass<'_> {
    /// Lets the wind blow. It counts for everything that is submitted after this.
    pub fn set_breeze(&self, queue: &Queue, breeze: &Breeze, camera: Vec3) {
        let Self { shader, technique, features, origin, wave_period, .. } = self;
        let numbers = vertex_geometry(shader, (*technique, *features), *origin, *wave_period, breeze, camera);
        queue.write_buffer(&self.geometry, 0, &bytes(&numbers));
    }

    /// The patches that a camera sees, if there are any. Nothing is seen farther away than `end`.
    pub fn object<'s>(
        &'s self,
        patches: impl IntoIterator<Item = &'s Patch>,
        view: &View,
        end: f32,
    ) -> Option<Object<'s>> {
        let patches: Vec<_> = patches.into_iter().filter(|patch| patch.is_seen(view, end)).collect();
        (!patches.is_empty()).then(|| Object { patches, ..self.kept.object() })
    }
}
