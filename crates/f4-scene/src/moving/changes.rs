//! What moving meshes change.

use f4_core::name::Name;
use f4_formats::nif::{Block, Nif, object::Placed};
use glam::{Mat3, Vec3};

/// A new value of something in a mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// The number of its block.
    pub block: usize,
    /// The value.
    pub value: Value,
}

/// A new value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Where something is in the node that it is in.
    Translation(Vec3),
    /// How it is turned there.
    Rotation(Mat3),
    /// How large it is.
    Scale(f32),
    /// Whether one can see it and what is in it.
    Shown(bool),
    /// Whether a modifier of particles does anything.
    Active(bool),
    /// A number.
    Number(Number, f32),
    /// A color.
    Color(Color, Vec3),
    /// Where an emitter is in its keys. Nothing if it has no sequence at the moment, so that it makes no particles. This
    /// does not come after a gap that is longer than its particles live. The time since the last one is left out then.
    Births(Option<Births>),
}

/// The keys by which an emitter makes particles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Births {
    /// The block of the interpolator that turns it on and off.
    pub shown: usize,
    /// The block of the interpolator for how many particles it makes in a second.
    pub rate: usize,
    /// What time it is for both.
    pub time: Option<f32>,
}

/// A number that can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Number {
    /// Factor for the color of a light.
    Brightness,
    /// How far a light shines.
    Reach,
    /// Half of what a camera sees from left to right, at distance 1. From top to bottom it is three quarters of that.
    ViewWidth,
    /// Pixels with less alpha than this are left out. From 0 to 255.
    AlphaThreshold,
    /// Of the look of an effect.
    Effect(EffectNumber),
    /// Of the look of a surface.
    Surface(SurfaceNumber),
    /// Of particles.
    Particles(ParticleNumber),
    /// Of a bolt of lightning.
    Lightning(LightningNumber),
}

/// A number of the look of an effect, as its `EffectShader` has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectNumber {
    /// Factor for the color.
    ColorScale,
    /// The angle at which how solid it is starts to change, in degrees.
    FalloffStart,
    /// The angle at which that stops, in degrees.
    FalloffStop,
    /// How solid it is at the first angle.
    StartAlpha,
    /// How solid it is at the second angle.
    StopAlpha,
    /// How solid it is.
    Alpha,
    /// Moves the texture from left to right.
    OffsetU,
    /// Stretches the texture from left to right.
    ScaleU,
    /// Moves the texture from top to bottom.
    OffsetV,
    /// Stretches the texture from top to bottom.
    ScaleV,
}

/// A number of the look of a surface. Some only count for surfaces with a certain [`Feature`](f4_formats::nif::material::Feature).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceNumber {
    /// How much it bends what is behind it.
    Refraction,
    /// How far light gets through the surface.
    SubsurfaceRolloff,
    /// Falloff of the light around the edges.
    RimPower,
    /// How deep it looks, if it is one with parallax.
    ParallaxScale,
    /// Distance between its layers, if it has two.
    LayerThickness,
    /// How much the upper layer bends the view of the lower one.
    LayerRefraction,
    /// Stretches the texture of the lower layer from left to right.
    LayerScaleU,
    /// Stretches it from top to bottom.
    LayerScaleV,
    /// Strength of the environment that it reflects, if that is a fixed one.
    EnvironmentScale,
    /// How smooth it is.
    Smoothness,
    /// Strength of reflections.
    SpecularScale,
    /// Strength of its own light.
    EmissiveScale,
    /// How solid it is.
    Alpha,
    /// Moves the textures from left to right.
    OffsetU,
    /// Stretches the textures from left to right.
    ScaleU,
    /// Moves the textures from top to bottom.
    OffsetV,
    /// Stretches the textures from top to bottom.
    ScaleV,
}

/// A number of an emitter or of a modifier of particles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleNumber {
    /// How fast particles start.
    Speed,
    /// Angle from the axis at which they start.
    Declination,
    /// How much that varies.
    DeclinationVariation,
    /// Angle about the axis at which they start.
    PlanarAngle,
    /// How large they are at the start.
    Radius,
    /// How long they last.
    LifeSpan,
    /// How strong gravity is.
    Gravity,
    /// How fast they turn.
    RotationSpeed,
    /// How much that varies.
    RotationSpeedVariation,
}

/// A number of a bolt of lightning. The first two are 1 for yes and 0 for no.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightningNumber {
    /// Whether there is a bolt.
    Generation,
    /// Whether it changes its form all the time.
    Mutation,
    /// How often it is divided.
    Subdivisions,
    /// How many branches it has.
    Branches,
    /// How much that varies.
    BranchesVariation,
    /// Length of a branch.
    Length,
    /// How much that varies.
    LengthVariation,
    /// Width of the bolt.
    Width,
    /// How far it bends.
    ArcOffset,
}

/// A color that can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    /// The color of a light on rough surfaces. It has none from all sides then.
    Diffuse,
    /// The color of a light from all sides. It has none on rough surfaces then.
    Ambient,
    /// The color of an effect.
    Effect,
    /// The color of a surface's reflections.
    Specular,
    /// The color of a surface's own light.
    Emissive,
}

impl EffectNumber {
    /// The number that a controller changes, by how files call it.
    pub fn new(number: u32) -> Option<Self> {
        Some(match number {
            0 => Self::ColorScale,
            1 => Self::FalloffStart,
            2 => Self::FalloffStop,
            3 => Self::StartAlpha,
            4 => Self::StopAlpha,
            5 => Self::Alpha,
            6 => Self::OffsetU,
            7 => Self::ScaleU,
            8 => Self::OffsetV,
            9 => Self::ScaleV,
            _ => return None,
        })
    }
}

impl SurfaceNumber {
    /// The number that a controller changes, by how files call it. The original knows four more, from 16 to 19, for a
    /// kind of surface that no file has.
    pub fn new(number: u32) -> Option<Self> {
        Some(match number {
            0 => Self::Refraction,
            1 => Self::SubsurfaceRolloff,
            2 => Self::RimPower,
            3 => Self::ParallaxScale,
            4 => Self::LayerThickness,
            5 => Self::LayerRefraction,
            6 => Self::LayerScaleU,
            7 => Self::LayerScaleV,
            8 => Self::EnvironmentScale,
            9 => Self::Smoothness,
            10 => Self::SpecularScale,
            11 => Self::EmissiveScale,
            12 => Self::Alpha,
            20 => Self::OffsetU,
            21 => Self::ScaleU,
            22 => Self::OffsetV,
            23 => Self::ScaleV,
            _ => return None,
        })
    }
}

impl LightningNumber {
    /// All of them, in the order in which a controller has them.
    pub const ALL: [Self; 9] = [
        Self::Generation,
        Self::Mutation,
        Self::Subdivisions,
        Self::Branches,
        Self::BranchesVariation,
        Self::Length,
        Self::LengthVariation,
        Self::Width,
        Self::ArcOffset,
    ];

    /// What sequences call it.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Generation => "Generation",
            Self::Mutation => "Mutation",
            Self::Subdivisions => "Subdivision",
            Self::Branches => "NumBranches",
            Self::BranchesVariation => "NumBranchesVar",
            Self::Length => "Length",
            Self::LengthVariation => "LengthVar",
            Self::Width => "Width",
            Self::ArcOffset => "ArcOffset",
        }
    }
}

/// Something that happened in a sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// It has come past a text. See [`Sound`] for what the original does with some of them.
    Text {
        /// The number of the sequence.
        sequence: usize,
        /// The number of the text in its [`Sequence::texts`](super::Sequence::texts).
        index: usize,
        /// The text.
        text: Name,
    },
    /// It has come to its end and stopped.
    Finished {
        /// The number of the sequence.
        sequence: usize,
    },
}

/// A sound that a text of a sequence asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sound<'a> {
    /// The editor's name of a `SNDR`.
    pub descriptor: &'a str,
    /// The node that it comes from. Otherwise, or if there is no such node, it comes from `AttachSound` or the root.
    pub node: Option<&'a str>,
}

impl<'a> Sound<'a> {
    /// The sound, if the text asks for one: `Sound: ` and then the names.
    pub fn new(text: &'a str) -> Option<Self> {
        const START: &str = "Sound: ";
        let (start, rest) = text.split_at_checked(START.len())?;
        let mut words = rest.split([' ', '\t', '\r', '\n']).filter(|word| !word.is_empty());
        if !start.eq_ignore_ascii_case(START) {
            return None;
        }
        Some(Self { descriptor: words.next()?, node: words.next() })
    }
}

impl Change {
    /// Puts something that has moved, or that is shown or hidden, into a mesh, so that whatever reads that finds it there.
    /// All other values are left out.
    pub fn place(&self, mesh: &mut Nif) {
        const HIDDEN: u32 = 1;
        let Some(placed) = mesh.blocks.get_mut(self.block).and_then(placed_mut) else { return };
        match self.value {
            Value::Translation(translation) => placed.transform.translation = translation,
            Value::Rotation(rotation) => placed.transform.rotation = rotation,
            Value::Scale(scale) => placed.transform.scale = scale,
            Value::Shown(shown) => placed.flags = placed.flags & !HIDDEN | u32::from(!shown),
            Value::Active(_) | Value::Number(..) | Value::Color(..) | Value::Births(_) => {}
        }
    }
}

/// The place of a block in the scene, if it has one.
fn placed_mut(block: &mut Block) -> Option<&mut Placed> {
    let node = match block {
        Block::NiCamera(camera) => return Some(&mut camera.placed),
        Block::NiPointLight(light) => return Some(&mut light.placed),
        Block::NiParticleSystem(system) => return Some(&mut system.geometry.placed),
        Block::BSTriShape(shape) => return Some(&mut shape.geometry.placed),
        Block::BSMeshLODTriShape(levels) => return Some(&mut levels.shape.geometry.placed),
        Block::BSSubIndexTriShape(segmented) => return Some(&mut segmented.shape.geometry.placed),
        Block::NiNode(node) | Block::BSLeafAnimNode(node) => node,
        Block::BSTreeNode(tree) => &mut tree.node,
        Block::BSValueNode(value) => &mut value.node,
        Block::BSOrderedNode(ordered) => &mut ordered.node,
        Block::BSMultiBoundNode(bounded) => &mut bounded.node,
        Block::BSBlastNode(range) | Block::BSDamageStage(range) => &mut range.node,
        Block::BSMasterParticleSystem(master) => &mut master.node,
        Block::NiBillboardNode(billboard) => &mut billboard.node,
        Block::NiSwitchNode(switch) => &mut switch.node,
        _ => return None,
    };
    Some(&mut node.placed)
}

#[cfg(test)]
mod tests {
    use super::Sound;

    #[test]
    fn some_texts_ask_for_sounds() {
        let sound = |descriptor, node| Some(Sound { descriptor, node });
        assert_eq!(Sound::new("Sound: DoorOpen"), sound("DoorOpen", None));
        assert_eq!(Sound::new("sound:  DoorOpen\tHinge \r\n"), sound("DoorOpen", Some("Hinge")));
        for text in ["", "start", "Sound: ", "SoundPlay.DoorOpen", "ein Türgeräusch"] {
            assert_eq!(Sound::new(text), None, "{text}");
        }
    }
}
