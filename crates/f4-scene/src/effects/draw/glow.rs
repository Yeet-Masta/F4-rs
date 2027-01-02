//! How a glow is drawn: its look at a moment, its textures, and the shapes that it is on.

use f4_core::maths::Sphere;
use f4_formats::nif::{Link, Nif};
use f4_forms::shader::EffectShader;
use f4_render::{
    Features,
    mark_pass::glow::{self, Kind, Look, Slot},
    surface,
};

use crate::{
    effects::cover::{Shape, leaves_out},
    temporary::glow::Shine,
};

/// How a glow with this record looks at a moment.
pub fn look(shader: &EffectShader, shine: &Shine) -> Look {
    let [source, _, destination] = shader.blend;
    Look {
        kind: Kind::from_bits_truncate(shader.flags),
        blend: glow::blend(source, destination),
        fill: shine.fill,
        fill_scale: shine.fill_scale,
        edge: shine.edge,
        edge_falloff: shader.edge_falloff,
        uv_offset: shine.texture_offset,
        uv_scale: shader.texture_scale.into(),
        hole_size: file(&shader.holes).map(|_| shine.hole_size),
    }
}

/// The files of its textures, in the folder `Textures`. Those of the surface below it come from that.
pub fn textures(shader: &EffectShader) -> impl Iterator<Item = (Slot, &str)> {
    // The texture with the holes takes the place of the other one.
    let fill = file(&shader.holes).or_else(|| file(&shader.texture));
    [(Slot::Fill, fill), (Slot::Palette, file(&shader.palette))]
        .into_iter()
        .filter_map(|(slot, file)| Some((slot, file?)))
}

fn file(name: &Option<String>) -> Option<&str> {
    name.as_deref().filter(|name| !name.is_empty())
}

/// What a glow has to know about a surface. `has_holes` says whether pixels are left out that are not solid enough, and
/// `body` is the sphere around all of somebody.
pub fn surface(look: &surface::Look, has_holes: bool, body: Sphere) -> glow::Surface {
    glow::Surface { features: look.features, alpha_threshold: has_holes.then_some(look.alpha_threshold), body }
}

/// Whether a surface can have a glow over it: those that bend what is behind them cannot.
pub fn can_glow(features: Features) -> bool {
    !features.intersects(Features::REFRACTION | Features::TEMPORARY_REFRACTION)
}

/// The blocks of all shapes of a mesh that a glow is on, if it is put on everything below `root`.
///
/// `features` says what the surface of a block has. Water and effects are no surfaces, and have none. `is_person` is for
/// the bodies of people, where magic in their hands has no glow.
pub fn shapes(
    mesh: &Nif,
    root: Link,
    shader: &EffectShader,
    is_person: bool,
    features: impl Fn(usize) -> Option<Features>,
) -> Vec<usize> {
    const SKIN: Features = Features::FACE.union(Features::SKIN_TINT);
    let mut shapes = Vec::new();
    let mut seen = vec![false; mesh.blocks.len()];
    let mut left = vec![root];
    while let Some(link) = left.pop() {
        let (Some(number), Some(block)) = (link.0, mesh.get(link)) else { continue };
        // A broken file could have nodes in a circle.
        if std::mem::replace(&mut seen[number], true) {
            continue;
        }
        if let Some(node) = block.node() {
            if !is_person || !leaves_out(&node.placed.object.name, shader) {
                left.extend(node.children.iter().rev());
            }
        } else if let Some(shape) = block.shape() {
            let features = features(number);
            let shape = Shape {
                name: &shape.geometry.placed.object.name,
                can_glow: features.is_some_and(can_glow),
                is_skin: features.is_some_and(|features| features.intersects(SKIN)),
            };
            if shape.glows(shader) {
                shapes.push(number);
            }
        }
    }
    shapes
}

#[cfg(test)]
mod tests {
    use f4_core::{maths::Transform, name::Name};
    use f4_formats::nif::{
        Block,
        object::{Node, Object, Placed},
        shape::{Geometry, TriShape, VertexLayout},
    };
    use glam::{Vec2, Vec4};

    use super::*;

    fn shader() -> EffectShader {
        EffectShader {
            texture: Some("fire.dds".into()),
            palette: Some(String::new()),
            blend: [5, 1, 2],
            edge_falloff: 3.0,
            texture_scale: [2.0, 4.0],
            flags: EffectShader::HAS_ALPHA | EffectShader::SKIN_ONLY,
            ..EffectShader::default()
        }
    }

    #[test]
    fn looks_come_from_the_record_and_the_moment() {
        let shine = Shine {
            fill: Vec4::new(0.1, 0.2, 0.3, 0.4),
            fill_scale: 1.5,
            edge: Vec4::new(-0.5, 0.0, 0.0, 1.0),
            texture_offset: Vec2::new(0.25, 0.75),
            hole_size: 77,
        };
        let plain = look(&shader(), &shine);
        // The source counts by how solid it is, and is added.
        let blend = plain.blend.map(|blend| (blend.source, blend.destination));
        assert_eq!((plain.kind, blend, plain.hole_size), (Kind::HAS_ALPHA, Some((6, 0)), None));
        assert_eq!((plain.fill, plain.fill_scale, plain.edge), (shine.fill, 1.5, shine.edge));
        assert_eq!(
            (plain.edge_falloff, plain.uv_offset, plain.uv_scale),
            (3.0, shine.texture_offset, Vec2::new(2.0, 4.0))
        );
        assert_eq!(textures(&shader()).collect::<Vec<_>>(), [(Slot::Fill, "fire.dds")]);

        let holes = EffectShader { holes: Some("holes.dds".into()), palette: Some("colors.dds".into()), ..shader() };
        assert_eq!(look(&holes, &shine).hole_size, Some(77));
        assert_eq!(textures(&holes).collect::<Vec<_>>(), [(Slot::Fill, "holes.dds"), (Slot::Palette, "colors.dds")]);
    }

    fn placed(name: &str) -> Placed {
        let object = Object { name: Name::new(name), extra_data: Vec::new(), controller: Link(None) };
        Placed { object, flags: 0, transform: Transform::IDENTITY, collision: Link(None) }
    }

    fn node(name: &str, children: &[usize]) -> Block {
        let children = children.iter().map(|&child| Link(Some(child))).collect();
        Block::NiNode(Box::new(Node { placed: placed(name), children }))
    }

    fn shape(name: &str) -> Block {
        let geometry = Geometry {
            placed: placed(name),
            bound: Sphere::default(),
            skin: Link(None),
            shader: Link(None),
            alpha: Link(None),
            layout: VertexLayout { bits: 0 },
        };
        Block::BSTriShape(Box::new(TriShape { geometry, vertex_count: 0, triangles: Vec::new(), vertices: Vec::new() }))
    }

    #[test]
    fn glows_leave_out_hands_with_magic_and_glass() {
        // The last node is in itself.
        let blocks = vec![
            node("Root", &[1, 2, 3, 4, 7]),
            shape("Skin"),
            shape("Shirt"),
            shape("Glass"),
            node("NPC L MagicNode [LMag]", &[5]),
            shape("Flame"),
            shape("Water"),
            node("Weapon", &[6, 8, 7]),
            shape("Gun"),
        ];
        let mesh = Nif { blocks, roots: vec![Link(Some(0))] };
        let features = |block| match block {
            1 => Some(Features::SKIN_TINT),
            3 => Some(Features::REFRACTION),
            6 => None,
            _ => Some(Features::empty()),
        };
        let on = |flags, is_person| {
            let shader = EffectShader { flags, ..shader() };
            shapes(&mesh, mesh.roots[0], &shader, is_person, features)
        };
        assert_eq!(on(0, true), [1, 2, 8]);
        assert_eq!(on(EffectShader::NO_WEAPONS, true), [1, 2]);
        assert_eq!(on(EffectShader::NO_WEAPONS, false), [1, 2, 5, 8]);
        assert_eq!(on(EffectShader::SKIN_ONLY, true), [1]);
    }
}
