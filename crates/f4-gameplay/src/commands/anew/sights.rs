//! What pictures and panels need that [`Engine`](crate::Engine) does not have.

use std::sync::Arc;

use f4_core::maths::Transform;
use f4_forms::{Link, navigation::Navigation, navmesh::NavMesh};
use f4_physics::{BodyKey, Material, Shape};
use f4_world::ReferenceKey;
use glam::Vec3;

/// Whoever has the models, the shapes of bodies, and the navigation meshes that are loaded.
///
/// It is only asked about what somebody wants to see. Nothing and empty lists mean that it does not know.
pub trait Sights {
    /// What a body is made of. Without an answer, the picture shows the box around it.
    fn solid(&self, body: BodyKey) -> Option<Solid>;

    /// The nodes of the model of something, each behind its parent.
    fn nodes(&self, thing: ReferenceKey) -> Vec<Node>;

    /// A navigation mesh, if it is loaded.
    fn navigation_mesh(&self, mesh: Link<Navigation>) -> Option<Arc<NavMesh>>;

    /// The paths that people follow now.
    fn ways(&self) -> Vec<Way>;

    /// The corners of a way from something to something else, with both ends, if there is one.
    fn way(&self, from: ReferenceKey, to: ReferenceKey) -> Option<Vec<Vec3>>;
}

/// What a body is made of.
#[derive(Clone, Debug)]
pub struct Solid {
    /// Its form.
    pub shape: Arc<Shape>,
    /// The materials of its [`Body`](f4_physics::Body). The first one is for what names none.
    pub materials: Arc<[Material]>,
    /// Where the body is in the world.
    pub place: Transform,
}

/// A node of a model.
#[derive(Clone, Debug)]
pub struct Node {
    /// Its name.
    pub name: String,
    /// The place of the one that it hangs on, in the same list.
    pub parent: Option<usize>,
    /// Where it is in the world.
    pub place: Transform,
    /// Whether it is a bone.
    pub is_bone: bool,
}

/// A path that somebody follows.
#[derive(Clone, Debug)]
pub struct Way {
    /// Who follows it.
    pub walker: ReferenceKey,
    /// Its corners, from where they are to where they go.
    pub corners: Vec<Vec3>,
}
