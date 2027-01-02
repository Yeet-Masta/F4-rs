//! Limbs that the game's own shader cuts off, on `llvmpipe`.
//!
//! What the game tells its shaders is in the program `cut_limbs`. One with the game in it may only use so much memory,
//! and drawing many pictures at once on the processor takes all of that.

mod divided;
#[path = "../cut_limbs/meshes.rs"]
mod meshes;
mod pictures;

use f4_core::name::Name;
use f4_formats::nif::shape::TriShape;
use f4_render::limb_cut::{Blade, Source};
use glam::Vec3;
use meshes::{Shape, Worn, each_worn};

impl<'a> Shape<'a> {
    /// All segments with the bones where they can be cut, and the numbers of these in the skin.
    fn all_cuts(&self) -> Vec<(usize, Name, usize)> {
        let of_segment = |segment| {
            let bones = self.cuttable(segment).into_iter();
            bones.map(move |(bone, number)| (segment, bone, number))
        };
        (0..self.shown.len()).flat_map(of_segment).collect()
    }

    /// A cut this far along the bone with this number, as the shape was fitted to it.
    fn blade(&self, number: usize, offset: f32) -> Blade {
        let bone = self.fitted.bones[number].transform.inverse();
        Blade {
            place: bone.point(Vec3::X * offset.max(0.0)),
            to_body: bone.rotation * Vec3::NEG_X,
            bone: bone.rotation,
        }
    }

    fn source(&self) -> Source<'a> {
        let TriShape { geometry, vertices, triangles, .. } = self.triangles;
        Source { layout: geometry.layout, corners: vertices, triangles }
    }
}
