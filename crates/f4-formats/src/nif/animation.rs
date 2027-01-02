//! What changes over time: controllers change an object, interpolators say how, keys hold the values.

mod extra;

use f4_core::name::Name;
use glam::{Quat, Vec3};

use super::{
    Link,
    block::{Input, Read, Text, parts},
};
use crate::Result;

parts! {
    /// What all controllers have.
    pub struct Controller {
        /// The next controller of the same object.
        pub next: Link,
        /// Whether it is active, and what happens at the end.
        pub flags: u16,
        /// Factor for the time.
        pub frequency: f32,
        /// Added to the time.
        pub phase: f32,
        /// Time of the first key.
        pub start: f32,
        /// Time of the last key.
        pub end: f32,
        /// The object that it changes.
        pub target: Link,
    }

    /// A controller that changes one thing. Its class says which.
    pub struct InterpolatedController {
        /// What all controllers have.
        pub controller: Controller,
        /// How it changes.
        pub interpolator: Link,
    }

    /// Changes the color of a light.
    pub struct LightColorController {
        /// The controller itself.
        pub controller: InterpolatedController,
        /// Which of the light's colors.
        pub color: u16,
    }

    /// Changes a number or color of a shader.
    pub struct ShaderController {
        /// The controller itself.
        pub controller: InterpolatedController,
        /// Which number or color.
        pub variable: u32,
    }

    /// Lets a bone follow behind.
    pub struct LagController {
        /// What all controllers have.
        pub controller: Controller,
        /// How fast it moves.
        pub speed: f32,
        /// How fast it turns.
        pub turn_speed: f32,
        /// How far behind it can be.
        pub max_distance: f32,
    }

    /// Makes lightning.
    pub struct LightningController {
        /// What all controllers have.
        pub controller: Controller,
        /// How its numbers change.
        pub interpolators: [Link; 9],
        /// How often a bolt is divided.
        pub subdivisions: u16,
        /// How many branches it has.
        pub branches: u16,
        /// How much that varies.
        pub branches_variation: u16,
        /// Length of a branch.
        pub length: f32,
        /// How much that varies.
        pub length_variation: f32,
        /// Width of the bolt.
        pub width: f32,
        /// Width of a branch as a part of that.
        pub branch_width: f32,
        /// How far it bends.
        pub arc_offset: f32,
        /// Whether the bolt gets weaker along its way.
        pub fade_bolt: bool,
        /// Whether the branches do.
        pub fade_branches: bool,
        /// Whether the bend moves.
        pub animate_arc: bool,
        /// The shader of the bolt.
        pub shader: Link,
    }

    /// All sequences of an object.
    pub struct ControllerManager {
        /// What all controllers have.
        pub controller: Controller,
        /// Whether to add up what several sequences do.
        pub cumulative: bool,
        /// The sequences.
        pub sequences: Vec<Link>,
        /// An [`ObjectNames`].
        pub names: Link,
    }

    /// Finds objects by their name.
    pub struct ObjectNames {
        /// The scene that the objects are in.
        pub scene: Link,
        /// The objects.
        pub objects: Vec<NamedObject>,
    }

    /// An object and its name.
    pub struct NamedObject {
        /// The name.
        pub name: Text,
        /// The object.
        pub object: Link,
    }

    /// One change in a [`Sequence`].
    pub struct SequenceItem {
        /// How it changes.
        pub interpolator: Link,
        /// The controller that would do it without the sequence.
        pub controller: Link,
        /// Which sequence wins if several change the same.
        pub priority: u8,
        /// Name of the object.
        pub object: Name,
        /// Class of the object's property to change.
        pub property: Name,
        /// Class of the controller.
        pub controller_kind: Name,
        /// Which of several such controllers.
        pub controller_id: Name,
        /// Which of several such interpolators.
        pub interpolator_id: Name,
    }

    /// Changes a position, rotation and size.
    pub struct TransformInterpolator {
        /// Position without keys. The lowest `f32` means none, as in the next two.
        pub translation: Vec3,
        /// Rotation without keys.
        pub rotation: Quat,
        /// Size without keys.
        pub scale: f32,
        /// A [`TransformKeys`].
        pub keys: Link,
    }

    /// Moves something along a path.
    pub struct PathInterpolator {
        /// What to do with the rotation.
        pub flags: u16,
        /// To which side it leans in a curve.
        pub bank_direction: i32,
        /// How far it leans at most.
        pub max_bank_angle: f32,
        /// How smoothly it leans.
        pub smoothing: f32,
        /// Which of its axes points along the path.
        pub axis: u16,
        /// Positions, as [`Keys`].
        pub path: Link,
        /// How far along the path it is, as [`Keys`].
        pub progress: Link,
    }
}

/// Changes of several objects that belong together, such as the opening of a door.
#[derive(Clone, Debug)]
pub struct Sequence {
    /// What it is called.
    pub name: Name,
    /// How many places the game adds if there are too few.
    pub grow_by: u32,
    /// The changes.
    pub items: Vec<SequenceItem>,
    /// How much it counts among others.
    pub weight: f32,
    /// A [`TextKeys`](super::object::TextKeys) with its events.
    pub text_keys: Link,
    /// What happens at the end.
    pub cycle: u32,
    /// Factor for the time.
    pub frequency: f32,
    /// Time of the first key.
    pub start: f32,
    /// Time of the last key.
    pub end: f32,
    /// The controller manager.
    pub manager: Link,
    /// Name of the object whose movement counts for the whole.
    pub root: Name,
    /// Notes. The game's own files have none.
    pub notes: Vec<Link>,
}

/// Changes one value.
#[derive(Clone, Debug)]
pub struct ValueInterpolator<T> {
    /// The value without keys. The lowest `f32`, or 2 for a yes or no, means none.
    pub value: T,
    /// The [`Keys`].
    pub keys: Link,
}

/// Mixes several interpolators. The game fills it while sequences run.
#[derive(Clone, Debug)]
pub struct BlendInterpolator<T> {
    /// How it mixes.
    pub flags: u8,
    /// How many interpolators it has room for.
    pub size: u8,
    /// Interpolators that count less than this are left out.
    pub threshold: f32,
    /// The value at the start.
    pub value: T,
}

/// Values at points in time.
#[derive(Clone, Debug, Default)]
pub struct Keys<T> {
    /// How to get from one to the next.
    pub curve: Curve,
    /// The values in order of time.
    pub keys: Vec<Key<T>>,
}

/// How to get from one key to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Curve {
    /// On a straight line.
    #[default]
    Linear,
    /// On a curve with a direction at each key.
    Bezier,
    /// On a curve through the keys, with tension, continuity and bias.
    Tcb,
    /// Not at all until the next key.
    Step,
}

/// A value at a point in time.
#[derive(Clone, Copy, Debug)]
pub struct Key<T> {
    /// Seconds from the start.
    pub time: f32,
    /// The value.
    pub value: T,
    /// The direction of the curve before and after the key, for [`Curve::Bezier`].
    pub tangents: Option<[T; 2]>,
    /// Tension, continuity and bias, for [`Curve::Tcb`].
    pub tcb: Option<[f32; 3]>,
}

/// Positions, rotations and sizes at points in time.
#[derive(Clone, Debug)]
pub struct TransformKeys {
    /// The rotations.
    pub rotations: RotationKeys,
    /// The positions.
    pub translations: Keys<Vec3>,
    /// The sizes.
    pub scales: Keys<f32>,
}

/// Rotations at points in time.
#[derive(Clone, Debug)]
pub enum RotationKeys {
    /// Whole rotations. They have no tangents, whatever the curve.
    Whole(Keys<Quat>),
    /// Angles about the three axes, each with its own times.
    Angles(Box<[Keys<f32>; 3]>),
}

impl Read for Sequence {
    fn read(input: &mut Input) -> Result<Self> {
        let name = input.read()?;
        let count: u32 = input.read()?;
        Ok(Self {
            name,
            grow_by: input.read()?,
            items: input.list(count)?,
            weight: input.read()?,
            text_keys: input.read()?,
            cycle: input.read()?,
            frequency: input.read()?,
            start: input.read()?,
            end: input.read()?,
            manager: input.read()?,
            root: input.read()?,
            notes: input.short_list()?,
        })
    }

    fn each_link(&mut self, see: &mut dyn FnMut(&mut Link)) {
        self.items.each_link(see);
        self.text_keys.each_link(see);
        self.manager.each_link(see);
        self.notes.each_link(see);
    }
}

impl<T: Read> Read for ValueInterpolator<T> {
    fn read(input: &mut Input) -> Result<Self> {
        Ok(Self { value: input.read()?, keys: input.read()? })
    }

    fn each_link(&mut self, see: &mut dyn FnMut(&mut Link)) {
        self.keys.each_link(see);
    }
}

impl<T: Read> Read for BlendInterpolator<T> {
    fn read(input: &mut Input) -> Result<Self> {
        /// The interpolator belongs to a sequence, which sets everything itself.
        const MANAGED: u8 = 1;
        let [flags, size] = input.read()?;
        let threshold = input.read()?;
        if flags & MANAGED == 0 {
            // The original could store what the interpolator was doing. No file of the game does.
            return Err(input.invalid("a blend interpolator without a sequence"));
        }
        Ok(Self { flags, size, threshold, value: input.read()? })
    }
}

/// Reads how many keys there are and, if any, the kind of curve.
fn read_curve(input: &mut Input) -> Result<Option<(u32, u32)>> {
    let count: u32 = input.read()?;
    if count == 0 { Ok(None) } else { Ok(Some((count, input.read()?))) }
}

fn read_keys<T: Read>(input: &mut Input, count: u32, curve: u32, tangents: bool) -> Result<Keys<T>> {
    let curve = match curve {
        1 => Curve::Linear,
        2 => Curve::Bezier,
        3 => Curve::Tcb,
        5 => Curve::Step,
        _ => return Err(input.invalid(format!("no such kind of curve: {curve}"))),
    };
    let mut keys = Vec::new();
    for _ in 0..count {
        keys.push(Key {
            time: input.read()?,
            value: input.read()?,
            tangents: (tangents && curve == Curve::Bezier).then(|| input.read()).transpose()?,
            tcb: (curve == Curve::Tcb).then(|| input.read()).transpose()?,
        });
    }
    Ok(Keys { curve, keys })
}

impl<T: Read> Read for Keys<T> {
    fn read(input: &mut Input) -> Result<Self> {
        let Some((count, curve)) = read_curve(input)? else {
            return Ok(Self { curve: Curve::Linear, keys: Vec::new() });
        };
        read_keys(input, count, curve, true)
    }
}

impl Read for RotationKeys {
    fn read(input: &mut Input) -> Result<Self> {
        const ANGLES: u32 = 4;
        match read_curve(input)? {
            None => Ok(Self::Whole(Keys::default())),
            Some((_, ANGLES)) => Ok(Self::Angles(Box::new(input.read()?))),
            Some((count, curve)) => Ok(Self::Whole(read_keys(input, count, curve, false)?)),
        }
    }
}

impl Read for TransformKeys {
    fn read(input: &mut Input) -> Result<Self> {
        Ok(Self { rotations: input.read()?, translations: input.read()?, scales: input.read()? })
    }
}

/// A controller for many nodes at once. Sequences do the work.
#[derive(Clone, Debug)]
pub struct MultiTargetController {
    /// What all controllers have.
    pub controller: Controller,
    /// The nodes.
    pub targets: Vec<Link>,
}

impl Read for MultiTargetController {
    fn read(input: &mut Input) -> Result<Self> {
        Ok(Self { controller: input.read()?, targets: input.short_list()? })
    }

    fn each_link(&mut self, see: &mut dyn FnMut(&mut Link)) {
        self.controller.each_link(see);
        self.targets.each_link(see);
    }
}
