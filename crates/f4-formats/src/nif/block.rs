use f4_core::name::Name;
use glam::{Mat3, Quat, Vec2, Vec3, Vec4};

use super::{Link, animation::*, material::*, object::*, particles::*, shape::*};
use crate::{
    Result,
    reader::{Number, Reader, text},
};

/// The bytes of one block, and the names that blocks refer to by number.
pub(super) struct Input<'a> {
    reader: Reader<'a>,
    names: &'a [Name],
    /// How many blocks there are to link to.
    blocks: usize,
}

/// Something that a block is made of.
pub(super) trait Read: Sized {
    fn read(input: &mut Input) -> Result<Self>;

    /// Hands over each link to another block that is in it. What has none leaves this out.
    fn each_link(&mut self, _see: &mut dyn FnMut(&mut Link)) {}
}

/// Text that is stored in the block itself, unlike most names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text(pub Box<str>);

/// Declares structs that are stored as their fields in order.
macro_rules! parts {
    ($($(#[$about:meta])* pub struct $name:ident { $($(#[$field_about:meta])* pub $field:ident: $type:ty,)* })*) => {$(
        $(#[$about])*
        #[derive(Clone, Debug)]
        pub struct $name { $($(#[$field_about])* pub $field: $type,)* }

        impl $crate::nif::block::Read for $name {
            fn read(input: &mut $crate::nif::block::Input) -> $crate::Result<Self> {
                Ok(Self { $($field: input.read()?,)* })
            }

            fn each_link(&mut self, see: &mut dyn FnMut(&mut $crate::nif::Link)) {
                $($crate::nif::block::Read::each_link(&mut self.$field, see);)*
            }
        }
    )*};
}
pub(super) use parts;

macro_rules! blocks {
    ($($name:ident $(= $stored:literal)?: $type:ty,)*) => {
        /// A block of a file, named as in the file.
        #[derive(Clone, Debug)]
        pub enum Block {
            $(
                #[doc = concat!("See [`", stringify!($type), "`].")]
                $name(Box<$type>),
            )*
        }

        impl Block {
            pub(super) fn read(kind: &[u8], input: &mut Input) -> Result<Self> {
                $(
                    if kind == blocks!(@ $name $($stored)?).as_bytes() {
                        return Ok(Self::$name(Box::new(input.read()?)));
                    }
                )*
                Err(input.reader.invalid("no such type of block"))
            }

            /// Hands over each link to another block that is in it.
            pub(super) fn each_link(&mut self, see: &mut dyn FnMut(&mut Link)) {
                match self {
                    $(Self::$name(block) => block.each_link(see),)*
                }
            }

            /// The name of its class, as in the file.
            pub fn kind(&self) -> &'static str {
                match self {
                    $(Self::$name(_) => blocks!(@ $name $($stored)?),)*
                }
            }
        }
    };
    (@ $name:ident) => { stringify!($name) };
    (@ $name:ident $stored:literal) => { $stored };
}

blocks! {
    // Scene objects.
    NiNode: Node,
    BSLeafAnimNode: Node,
    BSTreeNode: TreeNode,
    BSValueNode: ValueNode,
    BSOrderedNode: OrderedNode,
    BSMultiBoundNode: BoundedNode,
    BSBlastNode: RangeNode,
    BSDamageStage: RangeNode,
    BSMasterParticleSystem: MasterParticleSystem,
    NiBillboardNode: BillboardNode,
    NiSwitchNode: SwitchNode,
    NiCamera: Camera,
    NiPointLight: PointLight,
    BSMultiBound: MultiBound,
    BSMultiBoundAABB: AlignedBox,
    BSMultiBoundOBB: OrientedBox,
    // What hangs on a scene object.
    NiExtraData: ExtraData,
    NiStringExtraData: TextData,
    NiStringsExtraData: TextListData,
    NiIntegerExtraData: IntegerData,
    BSXFlags: IntegerData,
    NiBinaryExtraData: BinaryData,
    NiTextKeyExtraData: TextKeys,
    BSBound: Bounds,
    BSBoneLODExtraData: BoneLevels,
    BSEyeCenterExtraData: FloatsData,
    BSBehaviorGraphExtraData: BehaviorGraph,
    BSConnectPointParents = "BSConnectPoint::Parents": ConnectPoints,
    BSConnectPointChildren = "BSConnectPoint::Children": ConnectNames,
    BSFurnitureMarkerNode: FurnitureMarkers,
    BSClothExtraData: HavokSystem,
    BhkPhysicsSystem = "bhkPhysicsSystem": HavokSystem,
    BhkRagdollSystem = "bhkRagdollSystem": HavokSystem,
    BhkNPCollisionObject = "bhkNPCollisionObject": Collision,
    // Shapes.
    BSTriShape: TriShape,
    BSMeshLODTriShape: LevelsTriShape,
    BSSubIndexTriShape: SegmentedTriShape,
    BSPositionData: PositionData,
    BSPackedCombinedSharedGeomDataExtra: CombinedShapes,
    BSSkinInstance = "BSSkin::Instance": Skin,
    BSSkinBoneData = "BSSkin::BoneData": SkinBones,
    // How shapes look.
    NiAlphaProperty: Alpha,
    BSLightingShaderProperty: LightingShader,
    BSEffectShaderProperty: EffectShader,
    BSSkyShaderProperty: SkyShader,
    BSWaterShaderProperty: WaterShader,
    BSShaderTextureSet: TextureSet,
    // Animation.
    NiControllerManager: ControllerManager,
    NiControllerSequence: Sequence,
    NiDefaultAVObjectPalette: ObjectNames,
    NiMultiTargetTransformController: MultiTargetController,
    NiTransformController: InterpolatedController,
    NiVisController: InterpolatedController,
    NiLightDimmerController: InterpolatedController,
    NiLightRadiusController: InterpolatedController,
    NiLightColorController: LightColorController,
    BSFrustumFOVController: InterpolatedController,
    BSNiAlphaPropertyTestRefController: InterpolatedController,
    BSEffectShaderPropertyFloatController: ShaderController,
    BSEffectShaderPropertyColorController: ShaderController,
    BSLightingShaderPropertyFloatController: ShaderController,
    BSLightingShaderPropertyColorController: ShaderController,
    BSLightingShaderPropertyUShortController: ShaderController,
    BSLagBoneController: LagController,
    BSProceduralLightningController: LightningController,
    NiTransformInterpolator: TransformInterpolator,
    NiFloatInterpolator: ValueInterpolator<f32>,
    NiPoint3Interpolator: ValueInterpolator<Vec3>,
    NiBoolInterpolator: ValueInterpolator<u8>,
    NiBoolTimelineInterpolator: ValueInterpolator<u8>,
    NiPathInterpolator: PathInterpolator,
    NiBlendFloatInterpolator: BlendInterpolator<f32>,
    NiBlendPoint3Interpolator: BlendInterpolator<Vec3>,
    NiBlendBoolInterpolator: BlendInterpolator<u8>,
    NiTransformData: TransformKeys,
    NiFloatData: Keys<f32>,
    NiPosData: Keys<Vec3>,
    NiBoolData: Keys<u8>,
    // Particles.
    NiParticleSystem: ParticleSystem,
    NiPSysData: ParticleData,
    NiPSysUpdateCtlr: Controller,
    NiPSysEmitterCtlr: EmitterController,
    BSPSysMultiTargetEmitterCtlr: MultiEmitterController,
    NiPSysModifierActiveCtlr: ModifierController,
    NiPSysEmitterSpeedCtlr: ModifierController,
    NiPSysEmitterDeclinationCtlr: ModifierController,
    NiPSysEmitterDeclinationVarCtlr: ModifierController,
    NiPSysEmitterPlanarAngleCtlr: ModifierController,
    NiPSysEmitterInitialRadiusCtlr: ModifierController,
    NiPSysEmitterLifeSpanCtlr: ModifierController,
    NiPSysGravityStrengthCtlr: ModifierController,
    NiPSysInitialRotSpeedCtlr: ModifierController,
    NiPSysInitialRotSpeedVarCtlr: ModifierController,
    NiPSysBoxEmitter: BoxEmitter,
    NiPSysSphereEmitter: SphereEmitter,
    NiPSysCylinderEmitter: CylinderEmitter,
    NiPSysMeshEmitter: MeshEmitter,
    NiPSysPositionModifier: Modifier,
    NiPSysAgeDeathModifier: AgeModifier,
    NiPSysSpawnModifier: SpawnModifier,
    NiPSysBoundUpdateModifier: BoundUpdateModifier,
    NiPSysDragModifier: DragModifier,
    NiPSysGravityModifier: GravityModifier,
    NiPSysRotationModifier: RotationModifier,
    NiPSysBombModifier: BombModifier,
    NiPSysColliderManager: CollisionModifier,
    NiPSysPlanarCollider: PlanarCollider,
    NiPSysSphericalCollider: SphericalCollider,
    BSPSysLODModifier: DistanceModifier,
    BSPSysSimpleColorModifier: ColorModifier,
    BSPSysScaleModifier: ScaleModifier,
    BSPSysSubTexModifier: FrameModifier,
    BSPSysInheritVelocityModifier: InheritVelocityModifier,
    BSPSysRecycleBoundModifier: RecycleModifier,
    BSWindModifier: StrengthModifier,
    BSParentVelocityModifier: StrengthModifier,
}

/// What all controllers have, of a block that is one.
macro_rules! controller_of {
    ($block:expr $(, $mutable:tt)?) => {
        Some(match $block {
            Block::NiPSysUpdateCtlr(controller) => &$($mutable)? **controller,
            Block::NiControllerManager(manager) => &$($mutable)? manager.controller,
            Block::NiMultiTargetTransformController(targets) => &$($mutable)? targets.controller,
            Block::NiTransformController(controller)
            | Block::NiVisController(controller)
            | Block::NiLightDimmerController(controller)
            | Block::NiLightRadiusController(controller)
            | Block::BSFrustumFOVController(controller)
            | Block::BSNiAlphaPropertyTestRefController(controller) => &$($mutable)? controller.controller,
            Block::NiLightColorController(light) => &$($mutable)? light.controller.controller,
            Block::BSEffectShaderPropertyFloatController(shader)
            | Block::BSEffectShaderPropertyColorController(shader)
            | Block::BSLightingShaderPropertyFloatController(shader)
            | Block::BSLightingShaderPropertyColorController(shader)
            | Block::BSLightingShaderPropertyUShortController(shader) => &$($mutable)? shader.controller.controller,
            Block::BSLagBoneController(lag) => &$($mutable)? lag.controller,
            Block::BSProceduralLightningController(lightning) => &$($mutable)? lightning.controller,
            Block::NiPSysEmitterCtlr(emitter) => &$($mutable)? emitter.controller.controller.controller,
            Block::BSPSysMultiTargetEmitterCtlr(emitter) => &$($mutable)? emitter.controller.controller.controller.controller,
            Block::NiPSysModifierActiveCtlr(modifier)
            | Block::NiPSysEmitterSpeedCtlr(modifier)
            | Block::NiPSysEmitterDeclinationCtlr(modifier)
            | Block::NiPSysEmitterDeclinationVarCtlr(modifier)
            | Block::NiPSysEmitterPlanarAngleCtlr(modifier)
            | Block::NiPSysEmitterInitialRadiusCtlr(modifier)
            | Block::NiPSysEmitterLifeSpanCtlr(modifier)
            | Block::NiPSysGravityStrengthCtlr(modifier)
            | Block::NiPSysInitialRotSpeedCtlr(modifier)
            | Block::NiPSysInitialRotSpeedVarCtlr(modifier) => &$($mutable)? modifier.controller.controller,
            _ => return None,
        })
    };
}

impl Block {
    /// The place in the scene, if it has one.
    pub fn placed(&self) -> Option<&Placed> {
        match self {
            Self::NiCamera(camera) => Some(&camera.placed),
            Self::NiPointLight(light) => Some(&light.placed),
            Self::NiParticleSystem(system) => Some(&system.geometry.placed),
            _ => self.node().map(|node| &node.placed).or_else(|| Some(&self.shape()?.geometry.placed)),
        }
    }

    /// The same to change it.
    pub fn placed_mut(&mut self) -> Option<&mut Placed> {
        match self {
            Self::NiCamera(camera) => Some(&mut camera.placed),
            Self::NiPointLight(light) => Some(&mut light.placed),
            Self::NiParticleSystem(system) => Some(&mut system.geometry.placed),
            Self::BSTriShape(_) | Self::BSMeshLODTriShape(_) | Self::BSSubIndexTriShape(_) => {
                Some(&mut self.shape_mut()?.geometry.placed)
            }
            _ => Some(&mut self.node_mut()?.placed),
        }
    }

    /// The children, if it can have any.
    pub fn node(&self) -> Option<&Node> {
        match self {
            Self::NiNode(node) | Self::BSLeafAnimNode(node) => Some(node),
            Self::BSTreeNode(tree) => Some(&tree.node),
            Self::BSValueNode(value) => Some(&value.node),
            Self::BSOrderedNode(ordered) => Some(&ordered.node),
            Self::BSMultiBoundNode(bounded) => Some(&bounded.node),
            Self::BSBlastNode(range) | Self::BSDamageStage(range) => Some(&range.node),
            Self::BSMasterParticleSystem(master) => Some(&master.node),
            Self::NiBillboardNode(billboard) => Some(&billboard.node),
            Self::NiSwitchNode(switch) => Some(&switch.node),
            _ => None,
        }
    }

    /// The same to change it.
    pub fn node_mut(&mut self) -> Option<&mut Node> {
        match self {
            Self::NiNode(node) | Self::BSLeafAnimNode(node) => Some(node),
            Self::BSTreeNode(tree) => Some(&mut tree.node),
            Self::BSValueNode(value) => Some(&mut value.node),
            Self::BSOrderedNode(ordered) => Some(&mut ordered.node),
            Self::BSMultiBoundNode(bounded) => Some(&mut bounded.node),
            Self::BSBlastNode(range) | Self::BSDamageStage(range) => Some(&mut range.node),
            Self::BSMasterParticleSystem(master) => Some(&mut master.node),
            Self::NiBillboardNode(billboard) => Some(&mut billboard.node),
            Self::NiSwitchNode(switch) => Some(&mut switch.node),
            _ => None,
        }
    }

    /// The triangles, if it has any.
    pub fn shape(&self) -> Option<&TriShape> {
        match self {
            Self::BSTriShape(shape) => Some(shape),
            Self::BSMeshLODTriShape(levels) => Some(&levels.shape),
            Self::BSSubIndexTriShape(segmented) => Some(&segmented.shape),
            _ => None,
        }
    }

    /// The same to change it.
    pub fn shape_mut(&mut self) -> Option<&mut TriShape> {
        match self {
            Self::BSTriShape(shape) => Some(shape),
            Self::BSMeshLODTriShape(levels) => Some(&mut levels.shape),
            Self::BSSubIndexTriShape(segmented) => Some(&mut segmented.shape),
            _ => None,
        }
    }

    /// What all controllers have, if it is one.
    pub fn controller(&self) -> Option<&Controller> {
        controller_of!(self)
    }

    /// The same to change it.
    pub fn controller_mut(&mut self) -> Option<&mut Controller> {
        controller_of!(self, mut)
    }

    /// The interpolator of a controller that has just one.
    pub fn interpolator(&self) -> Option<Link> {
        Some(match self {
            Self::NiTransformController(controller)
            | Self::NiVisController(controller)
            | Self::NiLightDimmerController(controller)
            | Self::NiLightRadiusController(controller)
            | Self::BSFrustumFOVController(controller)
            | Self::BSNiAlphaPropertyTestRefController(controller) => controller.interpolator,
            Self::NiLightColorController(light) => light.controller.interpolator,
            Self::BSEffectShaderPropertyFloatController(shader)
            | Self::BSEffectShaderPropertyColorController(shader)
            | Self::BSLightingShaderPropertyFloatController(shader)
            | Self::BSLightingShaderPropertyColorController(shader)
            | Self::BSLightingShaderPropertyUShortController(shader) => shader.controller.interpolator,
            Self::NiPSysModifierActiveCtlr(modifier)
            | Self::NiPSysEmitterSpeedCtlr(modifier)
            | Self::NiPSysEmitterDeclinationCtlr(modifier)
            | Self::NiPSysEmitterDeclinationVarCtlr(modifier)
            | Self::NiPSysEmitterPlanarAngleCtlr(modifier)
            | Self::NiPSysEmitterInitialRadiusCtlr(modifier)
            | Self::NiPSysEmitterLifeSpanCtlr(modifier)
            | Self::NiPSysGravityStrengthCtlr(modifier)
            | Self::NiPSysInitialRotSpeedCtlr(modifier)
            | Self::NiPSysInitialRotSpeedVarCtlr(modifier) => modifier.controller.interpolator,
            _ => return None,
        })
    }

    /// What all modifiers of particles have, if it is one.
    pub fn modifier(&self) -> Option<&Modifier> {
        Some(match self {
            Self::NiPSysBoxEmitter(emitter) => &emitter.emitter.modifier,
            Self::NiPSysSphereEmitter(emitter) => &emitter.emitter.modifier,
            Self::NiPSysCylinderEmitter(emitter) => &emitter.emitter.modifier,
            Self::NiPSysMeshEmitter(emitter) => &emitter.emitter.modifier,
            Self::NiPSysPositionModifier(modifier) => modifier,
            Self::NiPSysAgeDeathModifier(age) => &age.modifier,
            Self::NiPSysSpawnModifier(spawn) => &spawn.modifier,
            Self::NiPSysBoundUpdateModifier(bound) => &bound.modifier,
            Self::NiPSysDragModifier(drag) => &drag.modifier,
            Self::NiPSysGravityModifier(gravity) => &gravity.modifier,
            Self::NiPSysRotationModifier(rotation) => &rotation.modifier,
            Self::NiPSysBombModifier(bomb) => &bomb.modifier,
            Self::NiPSysColliderManager(collision) => &collision.modifier,
            Self::BSPSysLODModifier(distance) => &distance.modifier,
            Self::BSPSysSimpleColorModifier(color) => &color.modifier,
            Self::BSPSysScaleModifier(scale) => &scale.modifier,
            Self::BSPSysSubTexModifier(frame) => &frame.modifier,
            Self::BSPSysInheritVelocityModifier(inherit) => &inherit.modifier,
            Self::BSPSysRecycleBoundModifier(recycle) => &recycle.modifier,
            Self::BSWindModifier(strength) | Self::BSParentVelocityModifier(strength) => &strength.modifier,
            _ => return None,
        })
    }
}

impl<'a> Input<'a> {
    pub(super) fn new(data: &'a [u8], names: &'a [Name], blocks: usize) -> Self {
        Self { reader: Reader::new(data), names, blocks }
    }

    pub(super) fn read<T: Read>(&mut self) -> Result<T> {
        T::read(self)
    }

    /// Reads the last thing in the input.
    pub(super) fn read_last<T: Read>(mut self) -> Result<T> {
        let last = self.read()?;
        self.finish()?;
        Ok(last)
    }

    /// Reads `count` things.
    pub(super) fn list<T: Read>(&mut self, count: impl Into<u64>) -> Result<Vec<T>> {
        let mut list = Vec::new();
        for _ in 0..count.into() {
            list.push(self.read()?);
        }
        Ok(list)
    }

    /// Reads a list with its length in 16 bits in front. Usually it has 32.
    pub(super) fn short_list<T: Read>(&mut self) -> Result<Vec<T>> {
        let count: u16 = self.read()?;
        self.list(count)
    }

    pub(super) fn bytes(&mut self, count: usize) -> Result<&'a [u8]> {
        self.reader.bytes(count)
    }

    pub(super) fn invalid(&self, problem: impl Into<String>) -> crate::Error {
        self.reader.invalid(problem)
    }

    pub(super) fn finish(self) -> Result<()> {
        self.reader.finish()
    }
}

macro_rules! numbers {
    ($($type:ty)*) => {$(
        impl Read for $type {
            fn read(input: &mut Input) -> Result<Self> {
                Number::read(&mut input.reader)
            }
        }
    )*};
}
numbers!(u8 u16 u32 u64 i32 f32);

impl Read for bool {
    fn read(input: &mut Input) -> Result<Self> {
        Ok(input.read::<u8>()? != 0)
    }
}

impl<T: Read, const N: usize> Read for [T; N] {
    fn read(input: &mut Input) -> Result<Self> {
        let list = input.list(N as u64)?;
        list.try_into().map_err(|_| input.invalid("a list of the wrong length"))
    }

    fn each_link(&mut self, see: &mut dyn FnMut(&mut Link)) {
        self.iter_mut().for_each(|item| item.each_link(see));
    }
}

impl<T: Read> Read for Vec<T> {
    fn read(input: &mut Input) -> Result<Self> {
        let count: u32 = input.read()?;
        input.list(count)
    }

    fn each_link(&mut self, see: &mut dyn FnMut(&mut Link)) {
        self.iter_mut().for_each(|item| item.each_link(see));
    }
}

impl Read for Link {
    fn read(input: &mut Input) -> Result<Self> {
        let index: i32 = input.read()?;
        match usize::try_from(index) {
            Ok(index) if index >= input.blocks => Err(input.invalid(format!("there is no block {index}"))),
            index => Ok(Self(index.ok())),
        }
    }

    fn each_link(&mut self, see: &mut dyn FnMut(&mut Link)) {
        see(self);
    }
}

impl Read for Name {
    fn read(input: &mut Input) -> Result<Self> {
        let index: i32 = input.read()?;
        let Ok(index) = usize::try_from(index) else { return Ok(Self::new("")) };
        input.names.get(index).copied().ok_or_else(|| input.invalid(format!("there is no name {index}")))
    }
}

impl Read for Text {
    fn read(input: &mut Input) -> Result<Self> {
        let length: u32 = input.read()?;
        Ok(Self(text(input.bytes(length as usize)?).into()))
    }
}

impl Read for Vec2 {
    fn read(input: &mut Input) -> Result<Self> {
        input.read().map(Self::from_array)
    }
}

impl Read for Vec3 {
    fn read(input: &mut Input) -> Result<Self> {
        input.read().map(Self::from_array)
    }
}

impl Read for Vec4 {
    fn read(input: &mut Input) -> Result<Self> {
        input.read().map(Self::from_array)
    }
}

impl Read for Quat {
    fn read(input: &mut Input) -> Result<Self> {
        let [w, x, y, z] = input.read()?;
        Ok(Self::from_xyzw(x, y, z, w))
    }
}

impl Read for Mat3 {
    fn read(input: &mut Input) -> Result<Self> {
        // A file has them row after row.
        Ok(Self::from_cols_array(&input.read()?).transpose())
    }
}
