//! Regions of a face, and how their bones move for somebody.

use f4_core::{
    maths::{AngleOrder, Transform, rotation},
    name::Name,
};
use f4_formats::{Error, Result, reader::text};
use f4_forms::person::{BoneShape, Person};
use glam::{Mat3, Vec3};
use serde::Deserialize;

/// A region of the face whose shape people can change.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    /// The number that [people](f4_forms::person::Looks::face_bones) have for it.
    pub id: u32,
    /// The bones that move with it, without the `skin_` in front of their names in skeletons.
    pub bones: Vec<RegionBone>,
}

/// A bone in a region, and how far people can move it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegionBone {
    /// Its name.
    pub name: Name,
    /// What -1 stands for.
    pub least: BoneShape,
    /// What 1 stands for.
    pub most: BoneShape,
}

/// Reads the regions of the faces of a race (`…FacialBoneRegions….txt`). Angles are in degrees.
///
/// What belongs to a region in the menu for faces is left out.
///
/// # Errors
///
/// If the data is no such file.
pub fn read_regions(data: &[u8]) -> Result<Vec<Region>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct RegionEntry {
        #[serde(rename = "ID")]
        id: u32,
        bones_a: Vec<BoneEntry>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct BoneEntry {
        bone: String,
        minima: ShapeEntry,
        maxima: ShapeEntry,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct ShapeEntry {
        position: Axes,
        rotation: Axes,
        scale: Axes,
    }
    #[derive(Deserialize)]
    struct Axes {
        x: f32,
        y: f32,
        z: f32,
    }
    let axes = |Axes { x, y, z }| [x, y, z];
    let shape = |ShapeEntry { position, rotation, scale }| BoneShape {
        position: axes(position),
        rotation: axes(rotation),
        scale: axes(scale),
    };
    let regions: Vec<RegionEntry> = serde_json::from_str(&text(data))
        .map_err(|error| Error::Invalid { position: 0, problem: error.to_string() })?;
    let bone = |BoneEntry { bone, minima, maxima }| RegionBone {
        name: Name::new(&bone),
        least: shape(minima),
        most: shape(maxima),
    };
    let region =
        |RegionEntry { id, bones_a }| Region { id, bones: bones_a.into_iter().map(bone).collect::<Vec<RegionBone>>() };
    Ok(regions.into_iter().map(region).collect())
}

/// How a bone differs from that of other people: how far it is moved, its angles, and how much larger it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoneChange {
    /// How far it is moved, along its own axes.
    pub position: Vec3,
    /// By how much it is turned about each axis, in radians.
    pub angles: Vec3,
    /// What is added to its size along each axis.
    pub size: Vec3,
}

impl RegionBone {
    /// What the sliders of somebody do to the bone. `strength` is for all of them.
    ///
    /// One slider is for the size along all axes, though each axis has its own limits.
    pub fn change(&self, sliders: &BoneShape, strength: f32) -> BoneChange {
        let part = |slider: f32, least: f32, most: f32| {
            (if slider > 0.0 { slider * most } else { -(slider * least) }) * strength
        };
        let all = |sliders: [f32; 3], least: [f32; 3], most: [f32; 3]| {
            Vec3::from_array(std::array::from_fn(|axis| part(sliders[axis], least[axis], most[axis])))
        };
        let Self { least, most, .. } = self;
        BoneChange {
            position: all(sliders.position, least.position, most.position),
            angles: all(sliders.rotation, least.rotation, most.rotation) * 1_f32.to_radians(),
            size: all([sliders.scale[0]; 3], least.scale, most.scale),
        }
    }
}

impl BoneChange {
    /// What all regions of a face together do to a bone.
    pub fn of(person: &Person, bone: Name, regions: &[Region]) -> Self {
        let mut all = Self::default();
        for (id, sliders) in &person.looks.face_bones {
            let Some(region) = regions.iter().find(|region| region.id == *id) else { continue };
            let Some(bone) = region.bones.iter().rfind(|other| other.name == bone) else { continue };
            let change = bone.change(sliders, person.looks.face_bones_factor);
            all.position += change.position;
            all.angles += change.angles;
            all.size += change.size;
        }
        all
    }

    /// Where a bone is after the change, next to the bone above it.
    pub fn applied_to(&self, place: &Transform) -> Transform {
        if *self == Self::default() {
            return *place;
        }
        let turn = rotation::from_angles(AngleOrder::Zxy, self.angles) * Mat3::from_diagonal(self.size + 1.0);
        Transform {
            rotation: place.rotation * turn,
            translation: place.translation + place.rotation * self.position,
            scale: place.scale,
        }
    }
}
