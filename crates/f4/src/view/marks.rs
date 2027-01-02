//! Hits that somebody wants to see: an option puts some where the camera looks.

use anyhow::{Context, Result};
use f4_core::{maths::Transform, name::Name, random::Random};
use f4_formats::nif::{
    Block,
    shape::{TriShape, VertexLayout},
};
use f4_forms::material;
use f4_render::{
    Frame, View,
    geometry_pass::Targets,
    light::Lights,
    mark_pass::{Look, Mark, MarkPass, Material, Moving, Relief, Slot, light_from_lamps},
};
use f4_scene::{
    decals::{self, Decal, Hit},
    land::Ground,
    mesh,
    model::Appearance,
};
use glam::{Vec2, Vec3};
use half::f16;
use wgpu::{CommandEncoder, TextureView};

use super::{
    canvas::Shot,
    draw::Things,
    library::Library,
    load::Game,
    scene::{Moment, Scene},
};

/// How many hits there are.
const COUNT: usize = 7;

/// The marks of some hits, which are all of the same impact.
pub struct Hits {
    marks: Vec<Decal>,
    look: Look,
    textures: [(Slot, TextureView); 4],
}

impl Hits {
    /// Hits in the middle of the picture, with the impact of a name. Fewer if there is nothing in some directions.
    pub fn new(game: &Game, scene: &Scene<'_>, library: &mut Library<'_>, view: &View, impact: &str) -> Result<Self> {
        /// Where they are in the picture, from its middle to its edges.
        const PLACES: [[f32; 2]; COUNT] =
            [[-0.5, 0.3], [0.0, 0.3], [0.5, 0.3], [-0.25, 0.0], [0.25, 0.0], [-0.3, -0.35], [0.3, -0.35]];
        let forms = &game.forms;
        let found = forms.named(Name::new(impact)).and_then(|id| forms.impacts.get(id));
        let found = found.with_context(|| format!("there is no impact {impact}"))?;
        let (set, decal) = decals::look(forms, &found.data).with_context(|| format!("{impact} leaves no marks"))?;
        let textures = &set.textures;
        let height = textures.height.as_deref().and_then(|name| library.mask(name));
        let relief = height.as_ref().map(|_| Relief {
            scale: decal.parallax_scale,
            steps: decal.parallax_passes,
            has_shadows: decal.flags & material::Decal::PARALLAX_SHADOWS != 0,
        });
        let color = textures.color.as_deref().and_then(|name| library.sky_texture(name));
        let mut other = |name: &Option<String>| library.mask(name.as_deref()?);
        let (normal, shine) = (other(&textures.normal), other(&textures.shine));
        let found =
            [(Slot::Color, color), (Slot::Normal, normal), (Slot::Height, height), (Slot::SmoothSpecular, shine)];
        let textures = found.map(|(slot, texture)| {
            (slot, texture.unwrap_or_else(|| library.uploaded(&slot.substitute(), slot.has_colors())))
        });

        let mut random = Random::new(1);
        let ways = PLACES.map(|place| way(view, place.into()));
        let hits = first_hits(game, scene, library, view.position, &ways);
        let marks = hits.into_iter().flatten().map(|hit| Decal::of_effect(&decal, hit, &mut random)).collect();
        Ok(Self { marks, look: Look { relief, multiplies: decal.flags & material::Decal::MULTIPLIES != 0 }, textures })
    }

    /// Draws the marks on what the geometry pass has drawn. What bones move has none of them.
    pub fn draw(
        &self,
        pass: &mut MarkPass<'_>,
        commands: &mut CommandEncoder,
        targets: &Targets,
        things: &Things<'_>,
        shot: &Shot<'_>,
    ) -> Result<()> {
        let &Shot { view, moment, lights, seconds, .. } = shot;
        let textures = &self.textures.each_ref().map(|(slot, texture)| (*slot, texture));
        let material = Material { look: self.look, textures };
        let marks: Vec<_> =
            self.marks.iter().map(|decal| mark(decal, &material, light(moment, lights, decal.place))).collect();
        let bodies = things.solid.iter().filter(|thing| !thing.bones.is_empty());
        let parts: Vec<_> = bodies.map(|thing| [(&*thing.mesh, thing.pose(&Transform::IDENTITY))]).collect();
        let moving: Vec<_> = parts.iter().map(|parts| Moving { place: &Transform::IDENTITY, parts }).collect();
        pass.draw(commands, targets, (&Frame::still(view, moment.fog), seconds), &marks, &moving)?;
        Ok(())
    }
}

fn mark<'a>(decal: &Decal, material: &'a Material<'a>, light: Vec3) -> Mark<'a> {
    let &Decal { place, rotation, size, quarter } = decal;
    let quarter = quarter.map(|quarter| quarter as u8);
    Mark { material, place, rotation, size, quarter, visibility: 1.0, on: None, light }
}

/// Where the light goes at a place.
fn light(moment: &Moment<'_>, lights: &Lights, place: Vec3) -> Vec3 {
    if moment.outside.is_some() { moment.sun.direction } else { light_from_lamps(&lights.lamps, place) }
}

/// The direction in which one sees a place in the picture, whose edges are at 1.
fn way(view: &View, place: Vec2) -> Vec3 {
    let edge = Vec2::new(view.projection.x_axis.x, view.projection.y_axis.y);
    view.view.transpose().transform_vector3((place / edge).extend(1.0)).normalize()
}

/// What lies in some directions from a place: surfaces of things and the land.
fn first_hits(
    game: &Game,
    scene: &Scene<'_>,
    library: &mut Library<'_>,
    from: Vec3,
    ways: &[Vec3; COUNT],
) -> [Option<Hit>; COUNT] {
    let mut nearest = [f32::INFINITY; COUNT];
    let mut hits = [None; COUNT];
    let mut add = |place: &Transform, corners: &[Vec3], triangles: &[[u16; 3]]| {
        let back = place.inverse();
        for ((way, nearest), hit) in ways.iter().zip(&mut nearest).zip(&mut hits) {
            let start = back.point(from);
            let local = back.point(from + *way) - start;
            for triangle in triangles {
                let Some(triangle) = corners_of(corners, triangle) else { continue };
                let Some(distance) = distance(start, local, triangle).filter(|distance| distance < nearest) else {
                    continue;
                };
                *nearest = distance;
                let normal = normal_against(triangle.map(|corner| place.rotation * corner), *way);
                *hit = Some(Hit { place: from + *way * distance, normal });
            }
        }
    };
    for thing in &scene.things {
        let Some(look) = Appearance::of(&thing.data, &game.forms) else { continue };
        let Some(model) = library.model(look.path) else { continue };
        let at = f4_scene::cell::place(&thing.data);
        for part in mesh::parts(&model.file).iter().filter(|part| part.bones.is_empty()) {
            let is_surface =
                matches!(model.file.get(part.shape.geometry.shader), Some(Block::BSLightingShaderProperty(_)));
            let place = at * part.place.in_mesh();
            if is_surface && is_ahead(part.shape, &place, from, ways) {
                add(&place, &corners(&part.shape.vertices, part.shape.geometry.layout), &part.shape.triangles);
            }
        }
    }
    for land in &scene.lands {
        for ground in &land.grounds {
            add(&land.place, &corners(&ground.corners, Ground::LAYOUT), &Ground::triangles());
        }
    }
    hits
}

/// Whether one of the ways goes through the sphere around a shape.
fn is_ahead(shape: &TriShape, place: &Transform, from: Vec3, ways: &[Vec3]) -> bool {
    let bound = shape.geometry.bound;
    let to_middle = place.point(bound.center) - from;
    let radius = bound.radius * place.scale;
    ways.iter().any(|way| {
        let along = to_middle.dot(*way).max(0.0);
        to_middle.distance_squared(*way * along) <= radius * radius
    })
}

/// The places of the corners of a mesh.
fn corners(vertices: &[u8], layout: VertexLayout) -> Vec<Vec3> {
    let corner = |vertex: &[u8]| {
        let part = |number: usize| {
            if layout.has_full_precision() {
                vertex.get(number * 4..).and_then(|rest| rest.first_chunk()).map(|bytes| f32::from_le_bytes(*bytes))
            } else {
                let half = vertex.get(number * 2..).and_then(|rest| rest.first_chunk());
                half.map(|bytes| f16::from_le_bytes(*bytes).to_f32())
            }
        };
        Vec3::from([0, 1, 2].map(|number| part(number).unwrap_or_default()))
    };
    vertices.chunks_exact(layout.size().max(1)).map(corner).collect()
}

fn corners_of(corners: &[Vec3], triangle: &[u16; 3]) -> Option<[Vec3; 3]> {
    let [a, b, c] = triangle.map(|corner| corners.get(usize::from(corner)).copied());
    Some([a?, b?, c?])
}

/// Where a triangle faces on the side that one sees when one looks a way.
fn normal_against([a, b, c]: [Vec3; 3], way: Vec3) -> Vec3 {
    let normal = (b - a).cross(c - a).normalize_or(Vec3::Z);
    if normal.dot(way) > 0.0 { -normal } else { normal }
}

/// How many times one has to go a way until one is at a triangle, if it is in front.
fn distance(start: Vec3, way: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    /// A way along the triangle does not meet it.
    const LEAST: f32 = 1e-9;
    let (to_b, to_c) = (b - a, c - a);
    let side = way.cross(to_c);
    let volume = to_b.dot(side);
    if volume.abs() < LEAST {
        return None;
    }
    let from_a = (start - a) / volume;
    let part_b = from_a.dot(side);
    let other_side = from_a.cross(to_b);
    let part_c = way.dot(other_side);
    let distance = to_c.dot(other_side);
    (part_b >= 0.0 && part_c >= 0.0 && part_b + part_c <= 1.0 && distance > 0.0).then_some(distance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::viewpoint::Viewpoint;

    #[test]
    fn ways_go_through_triangles() {
        let triangle = [Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 4.0, 0.0), Vec3::new(5.0, 0.0, 4.0)];
        let to = |y: f32, z: f32| distance(Vec3::new(1.0, y, z), Vec3::X * 2.0, triangle);
        assert_eq!(to(1.0, 1.0), Some(2.0));
        assert_eq!([to(3.0, 3.0), to(-0.1, 1.0), to(1.0, -0.1)], [None; 3]);
        // Behind one, and along it.
        assert_eq!(distance(Vec3::new(6.0, 1.0, 1.0), Vec3::X, triangle), None);
        assert_eq!(distance(Vec3::new(1.0, 1.0, 1.0), Vec3::Y, triangle), None);
    }

    #[test]
    fn hits_are_on_the_side_that_one_sees() {
        let triangle = [Vec3::ZERO, Vec3::X * 2.0, Vec3::Y * 3.0];
        for way in [Vec3::new(3.0, 0.0, -1.0), Vec3::new(3.0, 0.0, 1.0)] {
            assert_eq!(normal_against(triangle, way), Vec3::Z * -way.z);
        }
    }

    #[test]
    fn one_looks_through_places_in_the_picture() {
        let north = Viewpoint { place: Vec3::ZERO, heading: 0.0, pitch: 0.0 };
        let view = north.camera([1000, 500]);
        assert!(way(&view, Vec2::ZERO).abs_diff_eq(Vec3::Y, 1e-6));
        // At the right edge, 40 degrees to the east.
        let east = way(&view, Vec2::X);
        assert!((east.x.atan2(east.y).to_degrees() - 40.0).abs() < 0.01, "{east}");
        assert!(way(&view, Vec2::Y).z > 0.3);
    }

    #[test]
    fn corners_have_16_or_32_bits() {
        // 4 words of which the first two have the place, and 3 with full precision.
        let half = [0x3c00_u16, 0xc000, 0x3800, 0, 9, 9, 9, 9].map(u16::to_le_bytes);
        assert_eq!(corners(half.as_flattened(), VertexLayout { bits: 4 }), [Vec3::new(1.0, -2.0, 0.5)]);
        let full = [1.0_f32, -2.0, 0.5, 9.0].map(f32::to_le_bytes);
        assert_eq!(corners(full.as_flattened(), VertexLayout { bits: 4 | 1 << 54 }), [Vec3::new(1.0, -2.0, 0.5)]);
    }
}
