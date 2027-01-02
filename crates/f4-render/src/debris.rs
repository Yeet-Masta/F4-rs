//! Debris: many small pieces of a few models, each model drawn in one call.
//!
//! [`parts`] says what there is to draw of a model. [`Pieces`] are all that share a mesh and a look. They stay ready, and
//! only where they are is written anew for each picture.
//!
//! They throw no shadows: the game asks for shaders for that which its package does not have, so that it leaves them out.

mod part;

use f4_core::maths::{Sphere, Transform};
use f4_formats::material::Tiling;
use glam::Vec3;
use wgpu::{Buffer, Queue, TextureView};

pub use self::part::{Paint, Part, parts};

use crate::{
    Features,
    frame::{linear, rows},
    geometry_pass::{GeometryPass, Kept, Material, Object, Shared, Slot, Technique},
    mesh::Mesh,
    resources::{bytes, changing},
    shader::Result,
    surface::{Look, matrix, threshold},
};

/// How many numbers shaders want for each piece.
pub const NUMBERS: usize = 36;
/// How many pieces a call can draw. Shaders have no room for more.
pub const MOST_AT_ONCE: usize = 455;

/// All pieces that have the same mesh and the same look.
pub struct Pieces {
    mesh: Mesh,
    /// Where the mesh is in the model.
    inside: Transform,
    technique: Technique,
    look: Look,
    textures: Vec<(Slot, TextureView)>,
    tiling: Tiling,
    two_sided: bool,
    /// One for each call. Those at the end can be empty.
    batches: Vec<Batch>,
}

/// As many pieces as one call can draw.
struct Batch {
    kept: Kept,
    /// The numbers of each piece.
    numbers: Buffer,
    count: u32,
    /// The sphere around all of them.
    bound: Sphere,
}

impl Pieces {
    /// Makes ready what is drawn for each piece. `material` is as for a single thing with this mesh, and `inside` says
    /// where the mesh is in the model.
    ///
    /// # Errors
    ///
    /// If the game has no shader for many such things at once. It has them for plain surfaces only.
    pub fn new(pass: &mut GeometryPass<'_>, mesh: &Mesh, material: &Material<'_>, inside: &Transform) -> Result<Self> {
        let &Material { technique, look, textures, tiling, two_sided } = material;
        let mut pieces = Self {
            mesh: mesh.clone(),
            inside: *inside,
            technique: technique | Technique::INSTANCED,
            look: look.clone(),
            textures: textures.iter().map(|&(slot, texture)| (slot, texture.clone())).collect(),
            tiling,
            two_sided,
            batches: Vec::new(),
        };
        let first = pieces.batch(pass)?;
        pieces.batches.push(first);
        Ok(pieces)
    }

    /// Says where the models of all pieces are. It counts for everything that is submitted after this.
    ///
    /// # Errors
    ///
    /// If there are more than ever before, and nothing can be made ready for them.
    pub fn place(&mut self, pass: &mut GeometryPass<'_>, queue: &Queue, places: &[Transform]) -> Result<()> {
        while self.batches.len() * MOST_AT_ONCE < places.len() {
            let more = self.batch(pass)?;
            self.batches.push(more);
        }
        let mut groups = places.chunks(MOST_AT_ONCE);
        for batch in &mut self.batches {
            let group = groups.next().unwrap_or_default();
            let group: Vec<_> = group.iter().map(|&place| place * self.inside).collect();
            batch.count = group.len() as u32;
            if group.is_empty() {
                continue;
            }
            batch.bound = bound(self.mesh.bound, &group);
            let all: Vec<_> = group.iter().flat_map(|place| numbers(&self.look, self.technique, place)).collect();
            queue.write_buffer(&batch.numbers, 0, &bytes(&all));
        }
        Ok(())
    }

    /// What can be drawn with other solid things. Each of these is one call.
    pub fn objects(&self) -> impl Iterator<Item = Object<'_>> {
        let batches = self.batches.iter().filter(|batch| batch.count > 0);
        batches.map(|batch| Object { copies: batch.count, bound: batch.bound, ..batch.kept.object() })
    }

    fn batch(&self, pass: &mut GeometryPass<'_>) -> Result<Batch> {
        /// The number that shaders have for the buffer.
        const PIECES: u32 = 13;
        const NOWHERE: Sphere = Sphere { center: Vec3::ZERO, radius: 0.0 };

        let numbers = changing(&pass.device, &[0.0; NUMBERS * MOST_AT_ONCE]);
        let shared = || vec![(PIECES, numbers.clone())];
        let shared = Shared { of_corners: shared(), of_pixels: shared() };
        let textures: Vec<_> = self.textures.iter().map(|(slot, texture)| (*slot, texture)).collect();
        let material = Material {
            technique: self.technique,
            look: &self.look,
            textures: &textures,
            tiling: self.tiling,
            two_sided: self.two_sided,
        };
        let object = pass.prepare_with(&self.mesh, &material, (&Transform::IDENTITY, NOWHERE), Vec::new(), shared)?;
        Ok(Batch { kept: object.into(), numbers, count: 0, bound: NOWHERE })
    }
}

/// What shaders get for a piece at a place.
///
/// They have room for where it was in the last picture, too, but none of the game's shaders looks at that: for what comes
/// after them, debris moves only with the camera.
pub fn numbers(look: &Look, technique: Technique, place: &Transform) -> [f32; NUMBERS] {
    let Look { uv_offset, uv_scale, smoothness, back_light_power, subsurface_rolloff, .. } = *look;
    let specular_scale = if look.features.contains(Features::SPECULAR) { look.specular_scale } else { 0.0 };
    let least_alpha = if technique.contains(Technique::ALPHA_TEST) { threshold(look.alpha_threshold) } else { 1.0 };
    let [x, y, z, _] = rows(matrix(place));
    let mut numbers = [0.0; NUMBERS];
    let all = [
        x,
        y,
        z,
        x,
        y,
        z,
        uv_offset.extend(uv_scale.x).extend(uv_scale.y),
        [smoothness, specular_scale, back_light_power, subsurface_rolloff].into(),
        linear(look.emissive).extend(least_alpha),
    ];
    for (to, from) in numbers.as_chunks_mut().0.iter_mut().zip(all) {
        *to = from.to_array();
    }
    numbers
}

/// The sphere around pieces that each have this one around them in their own space.
fn bound(own: Sphere, places: &[Transform]) -> Sphere {
    let spheres = || places.iter().map(|place| (place.point(own.center), own.radius * place.scale));
    let [min, max] = spheres().fold([Vec3::INFINITY, Vec3::NEG_INFINITY], |[min, max], (center, radius)| {
        [min.min(center - radius), max.max(center + radius)]
    });
    let center = (min + max) * 0.5;
    let radius = spheres().map(|(point, radius)| point.distance(center) + radius).fold(0.0, f32::max);
    Sphere { center, radius }
}

#[cfg(test)]
mod tests {
    use f4_core::maths::{Sphere, Transform};
    use glam::{Mat3, Vec3};

    use super::bound;

    #[test]
    fn a_sphere_is_around_all_pieces() {
        let own = Sphere { center: Vec3::X, radius: 1.0 };
        let at = |translation, scale| Transform { rotation: Mat3::IDENTITY, translation, scale };
        // Alone, it is that of the piece.
        let alone = bound(own, &[at(Vec3::Y * 5.0, 2.0)]);
        assert_eq!((alone.center, alone.radius), (Vec3::new(2.0, 5.0, 0.0), 2.0));
        // One around 0 with the radius 1, and one around 10 with 2. Together they go from -1 to 12.
        let both = bound(own, &[at(-Vec3::X, 1.0), at(Vec3::X * 8.0, 2.0)]);
        assert_eq!((both.center, both.radius), (Vec3::X * 5.5, 6.5));
    }
}
