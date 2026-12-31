//! Scene objects, and what hangs on them.

use f4_core::{
    maths::{Sphere, Transform},
    name::Name,
};
use glam::{Mat3, Quat, Vec3};

pub use super::block::Text;
use super::{
    Link,
    block::{Input, Read, parts},
};
use crate::Result;

parts! {
    /// Anything that has a name and can be animated.
    pub struct Object {
        /// What it is called.
        pub name: Name,
        /// Blocks with further facts about it.
        pub extra_data: Vec<Link>,
        /// The first of its controllers. Each links to the next.
        pub controller: Link,
    }

    /// The simplest further fact about an object: that it is there.
    pub struct ExtraData {
        /// What it is called.
        pub name: Name,
    }

    /// Text.
    pub struct TextData {
        /// What it is called.
        pub name: Name,
        /// The text.
        pub text: Name,
    }

    /// Several texts.
    pub struct TextListData {
        /// What it is called.
        pub name: Name,
        /// The texts.
        pub texts: Vec<Text>,
    }

    /// A number or flags.
    pub struct IntegerData {
        /// What it is called.
        pub name: Name,
        /// The number.
        pub value: u32,
    }

    /// Numbers.
    pub struct FloatsData {
        /// What it is called.
        pub name: Name,
        /// The numbers.
        pub values: Vec<f32>,
    }

    /// Bytes that only their user understands.
    pub struct BinaryData {
        /// What it is called.
        pub name: Name,
        /// The bytes.
        pub data: Vec<u8>,
    }

    /// Texts at points in time, such as the events of an animation.
    pub struct TextKeys {
        /// What it is called.
        pub name: Name,
        /// The texts in order of time.
        pub keys: Vec<TextKey>,
    }

    /// Text at a point in time.
    pub struct TextKey {
        /// Seconds from the start.
        pub time: f32,
        /// The text.
        pub text: Name,
    }

    /// The box around an object.
    pub struct Bounds {
        /// What it is called.
        pub name: Name,
        /// Its middle.
        pub center: Vec3,
        /// Half its size.
        pub half_size: Vec3,
    }

    /// Which bones to leave out from a distance.
    pub struct BoneLevels {
        /// What it is called.
        pub name: Name,
        /// The bones.
        pub bones: Vec<BoneLevel>,
    }

    /// The distance for one bone.
    pub struct BoneLevel {
        /// The distance.
        pub distance: u32,
        /// The bone's name.
        pub bone: Name,
    }

    /// The behavior graph that animates an object.
    pub struct BehaviorGraph {
        /// What it is called.
        pub name: Name,
        /// The file of the graph.
        pub file: Name,
        /// Whether the graph only controls the skeleton that the object brings.
        pub controls_base_skeleton: bool,
    }

    /// Places where other objects can be attached, such as parts of a weapon.
    pub struct ConnectPoints {
        /// What it is called.
        pub name: Name,
        /// The places.
        pub points: Vec<ConnectPoint>,
    }

    /// A place where another object can be attached.
    pub struct ConnectPoint {
        /// The node that it is on.
        pub parent: Text,
        /// What it is called.
        pub name: Text,
        /// How the other object is turned.
        pub rotation: Quat,
        /// Where it is.
        pub translation: Vec3,
        /// How large the other object gets.
        pub scale: f32,
    }

    /// Where an object can be attached to another.
    pub struct ConnectNames {
        /// What it is called.
        pub name: Name,
        /// Whether the object moves with the bones of the other.
        pub skinned: bool,
        /// Names of [`ConnectPoint`]s.
        pub points: Vec<Text>,
    }

    /// Where actors can use a piece of furniture.
    pub struct FurnitureMarkers {
        /// What it is called.
        pub name: Name,
        /// The places.
        pub markers: Vec<FurnitureMarker>,
    }

    /// Where an actor can use a piece of furniture.
    pub struct FurnitureMarker {
        /// Where the actor stands.
        pub position: Vec3,
        /// Where the actor looks.
        pub heading: f32,
        /// The game skips this.
        pub unused: u32,
    }

    /// Bodies, a ragdoll or cloth, as a file of the physics engine Havok.
    pub struct HavokSystem {
        /// The file.
        pub data: Vec<u8>,
    }

    /// Connects a scene object with a body in a [`HavokSystem`].
    pub struct Collision {
        /// The scene object.
        pub target: Link,
        /// Flags of the connection.
        pub flags: u16,
        /// The [`HavokSystem`].
        pub system: Link,
        /// Index of the body.
        pub body: u32,
    }

    /// Something with a place in the scene.
    pub struct Placed {
        /// Its name and what hangs on it.
        pub object: Object,
        /// Whether it is hidden and more. The game takes the lowest 24 bits.
        pub flags: u32,
        /// Where it is, relative to its parent.
        pub transform: Transform,
        /// What it collides with, a [`Collision`].
        pub collision: Link,
    }

    /// Something with children.
    pub struct Node {
        /// Its place.
        pub placed: Placed,
        /// The children, some of which can be missing.
        pub children: Vec<Link>,
    }

    /// A tree that bends in the wind.
    pub struct TreeNode {
        /// The node itself.
        pub node: Node,
        /// Bones of the trunk.
        pub trunk: Vec<Link>,
        /// Bones of the branches.
        pub branches: Vec<Link>,
    }

    /// A node with a number.
    pub struct ValueNode {
        /// The node itself.
        pub node: Node,
        /// The number.
        pub value: u32,
        /// How to use it.
        pub flags: u8,
    }

    /// A node whose children are drawn in their order.
    pub struct OrderedNode {
        /// The node itself.
        pub node: Node,
        /// The sphere around it.
        pub bound: Sphere,
        /// Whether the sphere counts, or is computed from the children.
        pub fixed_bound: bool,
    }

    /// A node with a shape around it for the visibility check.
    pub struct BoundedNode {
        /// The node itself.
        pub node: Node,
        /// A [`MultiBound`].
        pub bound: Link,
        /// How to check.
        pub culling: u32,
    }

    /// A node that shows some of the stages of an object's damage.
    pub struct RangeNode {
        /// The node itself.
        pub node: Node,
        /// The first stage.
        pub min: u8,
        /// The last stage.
        pub max: u8,
        /// The stage at the start.
        pub current: u8,
    }

    /// A node that shares a limited number of particle systems.
    pub struct MasterParticleSystem {
        /// The node itself.
        pub node: Node,
        /// How many particle systems can be active.
        pub max_emitters: u16,
        /// The particle systems.
        pub systems: Vec<Link>,
    }

    /// A node that turns towards the camera.
    pub struct BillboardNode {
        /// The node itself.
        pub node: Node,
        /// How it turns.
        pub mode: u16,
    }

    /// A node that shows one of its children.
    pub struct SwitchNode {
        /// The node itself.
        pub node: Node,
        /// When to update hidden children.
        pub flags: u16,
        /// The child that is shown.
        pub index: i32,
    }

    /// A camera.
    pub struct Camera {
        /// Its place.
        pub placed: Placed,
        /// Unused.
        pub flags: u16,
        /// What it sees: left, right, top, bottom at distance 1, near and far.
        pub frustum: [f32; 6],
        /// Whether things in the distance do not look smaller.
        pub orthographic: bool,
        /// The part of the screen for it: left, right, top, bottom.
        pub viewport: [f32; 4],
        /// Factor for the distances from which things look simpler.
        pub level_of_detail: f32,
        /// What it looks at.
        pub scene: Link,
        /// Unused.
        pub screen_polygons: Vec<Link>,
        /// Unused.
        pub screen_textures: Vec<Link>,
    }

    /// A light that shines in all directions.
    pub struct PointLight {
        /// Its place.
        pub placed: Placed,
        /// Factor for the colors.
        pub dimmer: f32,
        /// Color from all sides.
        pub ambient: Vec3,
        /// Color on rough surfaces.
        pub diffuse: Vec3,
        /// Color on shiny surfaces.
        pub specular: Vec3,
        /// How it gets weaker: constant, with the distance, and with its square.
        pub attenuation: [f32; 3],
    }

    /// A shape for the visibility check.
    pub struct MultiBound {
        /// An [`AlignedBox`] or [`OrientedBox`].
        pub shape: Link,
    }

    /// A box along the axes.
    pub struct AlignedBox {
        /// Its middle.
        pub center: Vec3,
        /// Half its size.
        pub half_size: Vec3,
    }

    /// A box in any direction.
    pub struct OrientedBox {
        /// Its middle.
        pub center: Vec3,
        /// Half its size.
        pub half_size: Vec3,
        /// How it is turned.
        pub rotation: Mat3,
    }
}

impl Read for Transform {
    /// Reads the order that scene objects have. [`rotation_first`] is for the other.
    fn read(input: &mut Input) -> Result<Self> {
        let translation = input.read()?;
        Ok(Self { translation, rotation: input.read()?, scale: input.read()? })
    }
}

/// Reads a transform that is not of a scene object.
pub(super) fn rotation_first(input: &mut Input) -> Result<Transform> {
    Ok(Transform { rotation: input.read()?, translation: input.read()?, scale: input.read()? })
}

impl Read for Sphere {
    fn read(input: &mut Input) -> Result<Self> {
        Ok(Self { center: input.read()?, radius: input.read()? })
    }
}
