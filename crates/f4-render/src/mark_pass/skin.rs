//! Marks on what bones move, such as blood on people. Each is made of triangles of the mesh below it and moves with the
//! same bones, so the effect pass can draw it with the pose of that mesh.

use f4_formats::{
    material::{Blend, Falloff, Tiling},
    nif::shape::{TriShape, VertexLayout, VertexPart},
};
use glam::{Vec2, Vec3};
use half::f16;
use wgpu::Device;

use crate::{Features, effect_pass::Look, mesh::Mesh};

/// What is past the edges of the picture of a mark: the pixels at its edges.
pub const TILING: Tiling = Tiling { u: false, v: false };

/// How a mark looks that is as visible as `visibility` says, from 0 to 1. `layout` is that of the mesh below it.
///
/// It darkens what it is on with the colors of its texture, where that is solid.
pub fn look(layout: VertexLayout, visibility: f32) -> Look {
    const ZERO: u32 = 1;
    const SOURCE_COLOR: u32 = 2;
    let features = Features::DYNAMIC_DECAL | Features::DEPTH_TEST | Features::DEPTH_WRITE | Features::CAST_SHADOWS;
    let look = Look {
        features,
        has_texture: true,
        has_palette: false,
        has_reflection_textures: false,
        uv_offset: Vec2::ZERO,
        uv_scale: Vec2::ONE,
        color: Vec3::ONE,
        color_scale: 1.0,
        alpha: 1.0,
        fade: visibility,
        blend: Some(Blend { source: ZERO, destination: SOURCE_COLOR }),
        alpha_threshold: None,
        falloff: Falloff { start: 0.0, stop: 0.0, start_alpha: 0.0, stop_alpha: 0.0 },
        lighting_influence: u8::MAX,
        soft_depth: 100.0,
        environment_scale: 1.0,
        sprites: None,
    };
    look.with_layout(layout, true)
}

/// Makes the mesh of a mark. For each corner, `corners` has its number in the mesh below it and its place in the picture.
/// `triangles` has numbers in `corners`. Nothing is made if the mesh has no textures or does not have such a corner.
pub fn mesh(device: &Device, below: &TriShape, corners: &[(u16, Vec2)], triangles: &[[u16; 3]]) -> Option<Mesh> {
    let vertices = vertices(below, corners)?;
    let is_there = |corner: &u16| usize::from(*corner) < corners.len();
    triangles
        .as_flattened()
        .iter()
        .all(is_there)
        .then(|| Mesh::from_corners(device, &vertices, triangles, below.geometry.layout, below.geometry.bound))
}

/// The corners of a mark: those of the mesh below it, with other places in the picture.
fn vertices(below: &TriShape, corners: &[(u16, Vec2)]) -> Option<Vec<u8>> {
    let layout = below.geometry.layout;
    let (size, texture) = (layout.size(), layout.offset(VertexPart::Texture)?);
    let mut vertices = Vec::with_capacity(corners.len() * size);
    for (number, place) in corners {
        let start = usize::from(*number) * size;
        let end = vertices.len() + texture;
        vertices.extend(below.vertices.get(start..start + size)?);
        let place = place.to_array().map(|part| f16::from_f32(part).to_le_bytes());
        vertices.get_mut(end..end + size_of_val(&place))?.copy_from_slice(place.as_flattened());
    }
    Some(vertices)
}

#[cfg(test)]
mod tests {
    use f4_core::{
        maths::{Sphere, Transform},
        name::Name,
    };
    use f4_formats::nif::{
        Link,
        object::{Object, Placed},
        shape::Geometry,
    };

    use super::*;

    /// Three corners of 12 bytes: a place of 8 and one in the texture of 4.
    fn shape(bits: u64) -> TriShape {
        let object = Object { name: Name::new(""), extra_data: Vec::new(), controller: Link(None) };
        let placed = Placed { object, flags: 0, transform: Transform::IDENTITY, collision: Link(None) };
        let none = Link(None);
        let bound = Sphere { center: Vec3::ZERO, radius: 1.0 };
        let geometry = Geometry { placed, bound, skin: none, shader: none, alpha: none, layout: VertexLayout { bits } };
        TriShape { geometry, vertex_count: 3, vertices: (0..36).collect(), triangles: vec![[0, 1, 2]] }
    }

    #[test]
    fn corners_get_new_places_in_the_picture() {
        const LAYOUT: u64 = 3 | 2 << 8 | 1 << 44 | 1 << 45;
        let below = shape(LAYOUT);
        let corners = [(2, Vec2::new(0.5, 1.0)), (0, Vec2::ZERO)];
        // As half floats, 0.5 is 0x3800 and 1 is 0x3c00.
        let expected =
            [&[24, 25, 26, 27, 28, 29, 30, 31, 0, 0x38, 0, 0x3c][..], &[0, 1, 2, 3, 4, 5, 6, 7, 0, 0, 0, 0]].concat();
        assert_eq!(vertices(&below, &corners), Some(expected));
        assert_eq!(vertices(&below, &[(3, Vec2::ZERO)]), None);
        // Without places in a texture.
        assert_eq!(vertices(&shape(3 | 1 << 44), &corners), None);
    }
}
