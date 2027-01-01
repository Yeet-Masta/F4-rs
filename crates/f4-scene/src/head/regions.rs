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

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"[{
        "ID": 58, "Name": "Chin", "IsNeckRegion": true, "AssociatedMorphSliders": [3],
        "Defaults": {"Position": {"x": 0, "y": 0, "z": 0}},
        "BonesA": [{
            "Bone": "bone_C_Chin",
            "Minima": {"Position": {"x": -2, "y": -1, "z": 0}, "Rotation": {"x": -90, "y": 0, "z": 0},
                       "Scale": {"x": -0.5, "y": -0.25, "z": 0}},
            "Maxima": {"Position": {"x": 4, "y": 8, "z": 0}, "Rotation": {"x": 0, "y": 0, "z": 180},
                       "Scale": {"x": 1, "y": 0.5, "z": 0}}
        }]
    }]"#;

    #[test]
    fn sliders_go_to_both_sides() {
        let regions = read_regions(FILE.as_bytes()).unwrap();
        let mut person = Person::default();
        let sliders =
            BoneShape { position: [0.5, -1.0, 1.0], rotation: [-1.0, 0.0, 0.5], scale: [0.5, 9.0, 9.0] };
        person.looks.face_bones = vec![(58, sliders), (59, sliders)];
        person.looks.face_bones_factor = 2.0;
        let change = BoneChange::of(&person, Name::new("BONE_C_CHIN"), &regions);
        // To the right by half of the most, and back by all of the least, both twice. The least is negative, and so is the
        // slider for it, so that the original takes away the sign of one.
        assert_eq!(change.position, Vec3::new(4.0, -2.0, 0.0));
        assert!(change.angles.abs_diff_eq(Vec3::new(-180.0, 0.0, 180.0) * 1_f32.to_radians(), 1e-5));
        assert_eq!(change.size, Vec3::new(1.0, 0.5, 0.0));
        assert_eq!(BoneChange::of(&person, Name::new("bone_C_Nose"), &regions), BoneChange::default());
    }

    #[test]
    fn bones_change_along_their_own_axes() {
        // The x axis of the bone points along y, and its y axis along z.
        let rotation = Mat3::from_cols(Vec3::Y, Vec3::Z, Vec3::X);
        let place = Transform { rotation, translation: Vec3::splat(10.0), scale: 1.0 };
        let change = BoneChange { position: Vec3::X * 3.0, angles: Vec3::ZERO, size: Vec3::new(1.0, 0.0, 0.0) };
        let changed = change.applied_to(&place);
        assert_eq!(changed.translation, Vec3::new(10.0, 13.0, 10.0));
        assert_eq!(changed.point(Vec3::new(1.0, 1.0, 0.0)), Vec3::new(10.0, 15.0, 11.0));
        assert_eq!(BoneChange::default().applied_to(&place), place);
    }

    #[test]
    fn other_files_are_refused() {
        assert!(read_regions(b"{}").is_err() && read_regions(b"").is_err());
    }
}
