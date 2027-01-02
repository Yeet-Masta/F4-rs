//! What is drawn over the finished picture.

use f4_core::maths::Sphere;
use wgpu::*;

use crate::{
    View,
    camera::sees,
    geometry_pass::use_world_depths,
    light::Lamp,
    mesh::{Drawing, Mesh, Pose},
    skin,
};

/// Something that is ready to be drawn over the finished picture: an effect, or a surface that one can see through.
pub struct Layer<'a> {
    pub(crate) drawing: Drawing,
    pub(crate) mesh: &'a Mesh,
    /// How far away it is, if what is behind it must be drawn before.
    pub(crate) distance: Option<f32>,
}

impl Layer<'_> {
    /// Whether what is behind it must be drawn before.
    pub fn is_see_through(&self) -> bool {
        self.distance.is_some()
    }
}

/// Draws layers into a picture: first those that hide what is behind them, then the others from far to near.
pub fn draw_layers<'a>(
    commands: &mut CommandEncoder,
    image: &Texture,
    depth: &Texture,
    layers: impl IntoIterator<Item = &'a Layer<'a>>,
) {
    let image = image.create_view(&TextureViewDescriptor::default());
    let whole_depth = depth.create_view(&TextureViewDescriptor::default());
    let (mut see_through, solid): (Vec<_>, Vec<_>) = layers.into_iter().partition(|layer| layer.is_see_through());
    let distance = |layer: &Layer<'_>| layer.distance.unwrap_or(0.0);
    see_through.sort_by(|a, b| distance(b).total_cmp(&distance(a)));
    for (layers, depth_ops) in
        [(solid, Some(Operations { load: LoadOp::Load, store: StoreOp::Store })), (see_through, None)]
    {
        let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &image,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
            })],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &whole_depth,
                depth_ops,
                stencil_ops: None,
            }),
            ..RenderPassDescriptor::default()
        });
        use_world_depths(&mut pass, depth.size());
        for layer in layers {
            layer.drawing.run(&mut pass, layer.mesh);
        }
    }
}

/// Whether a camera could see something of a mesh.
pub fn is_seen(view: &View, mesh: &Mesh, pose: Pose<'_>) -> bool {
    sees(&view.planes(), seen_bound(mesh, pose))
}

/// The sphere around what a camera may see of a mesh in the world. Bones can move corners anywhere if the mesh does not
/// know what each of them moves.
pub(crate) fn seen_bound(mesh: &Mesh, pose: Pose<'_>) -> Sphere {
    let bound = bound(mesh, pose);
    if pose.bones.is_empty() || !mesh.bone_bounds.is_empty() {
        bound
    } else {
        Sphere { radius: f32::INFINITY, ..bound }
    }
}

/// The sphere around a mesh in the world.
pub(crate) fn bound(mesh: &Mesh, pose: Pose<'_>) -> Sphere {
    let bones = pose.bones.iter().copied().zip(mesh.bone_bounds.iter().copied());
    skin::bound(bones).unwrap_or_else(|| Sphere {
        center: pose.place.point(mesh.bound.center),
        radius: mesh.bound.radius * pose.place.scale,
    })
}

/// How far ahead of the camera something is.
pub(crate) fn distance(view: &View, bound: Sphere) -> f32 {
    view.view.row(2).truncate().dot(bound.center - view.position)
}

/// The lamps that reach something.
pub(crate) fn near_lamps(lamps: &[Lamp], bound: Sphere) -> Vec<Lamp> {
    let reaches = |lamp: &&Lamp| lamp.position.distance(bound.center) < lamp.radius + bound.radius;
    lamps.iter().filter(reaches).copied().collect()
}
