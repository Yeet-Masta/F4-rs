//! Which part of a body belongs to which bone (`.ssf`), and how clothes change its size (`.sclp`).

mod extra;

use std::collections::BTreeMap;

use f4_core::name::Name;
use glam::Vec3;
use serde::Deserialize;

use crate::{Error, Result, reader::text};

/// Which bone each segment of a shape belongs to. When that bone is hit or lost, so is the segment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SegmentBones {
    /// The bone of all segments that [`Self::others`] does not have.
    pub base: Name,
    /// Bones of single segments or of their parts. The number has the index of the segment in bits 16 to 23, and that of
    /// the part in bits 8 to 15.
    pub others: BTreeMap<u32, Name>,
}

/// One bone and its segments in the current form of the files.
#[derive(Deserialize)]
struct Bone {
    #[serde(rename = "BoneName")]
    name: String,
    #[serde(rename = "BoneDeltaList")]
    segments: Vec<u32>,
}

/// What a file says about a shape. The first two forms are from before segments had bones.
#[derive(Deserialize)]
struct Shape {
    #[serde(rename = "bAllSegmentsAreEnabled")]
    enabled: Option<bool>,
    #[serde(rename = "uiBaseCollisionFilter")]
    filter: Option<u32>,
    #[serde(rename = "BaseBoneName")]
    base: Option<String>,
    #[serde(rename = "uiNumDeltas", default)]
    count: usize,
    #[serde(rename = "Deltas")]
    switched: Option<Vec<u32>>,
    #[serde(rename = "CollisionFilterDeltas")]
    filters: Option<Vec<u32>>,
    #[serde(rename = "DeltaBones", default)]
    bones: Vec<Bone>,
}

impl SegmentBones {
    /// In place of a bone, for segments that old files only called enabled.
    pub const GENERIC: &str = "Generic";
    /// In place of a bone, for segments that are not enabled.
    pub const DISABLED: &str = "Disabled";

    /// Reads an `.ssf` file, which has a list for each shape of a mesh, by the shape's name.
    ///
    /// # Errors
    ///
    /// If the data is no such file.
    pub fn read(data: &[u8]) -> Result<BTreeMap<Box<str>, Self>> {
        // One file of the game is only `null`.
        let shapes: Option<BTreeMap<Box<str>, Shape>> = json(data)?;
        let shapes = shapes.unwrap_or_default();
        Ok(shapes.into_iter().map(|(name, shape)| (name, Self::new(shape))).collect())
    }

    /// The bone of a segment.
    pub fn of(&self, segment: u32) -> Name {
        *self.others.get(&segment).unwrap_or(&self.base)
    }

    fn new(shape: Shape) -> Self {
        let enabled = shape.enabled.unwrap_or(false);
        let base = match shape {
            Shape { enabled: Some(true), .. } => Name::new(Self::GENERIC),
            Shape { enabled: Some(false), .. } => Name::new(Self::DISABLED),
            Shape { filter: Some(filter), .. } => {
                // The original only has room for four letters.
                let mut name = format!("*{filter}");
                name.truncate(4);
                Name::new(&name)
            }
            Shape { base, .. } => Name::new(base.as_deref().unwrap_or(Self::DISABLED)),
        };
        let count = shape.count;
        let others = if let Some(switched) = shape.switched {
            let other = Name::new(if enabled { Self::DISABLED } else { Self::GENERIC });
            switched.into_iter().take(count).map(|segment| (segment, other)).collect()
        } else if let Some(filters) = shape.filters {
            let filters = filters.into_iter().take(count);
            filters.map(|filter| (filter & 0xff_ffff, Name::new(&format!("*{}", filter >> 24)))).collect()
        } else {
            let bones = shape.bones.into_iter().take(count).map(|bone| (Name::new(&bone.name), bone.segments));
            let bones = bones.filter(|(name, _)| *name != base);
            bones.flat_map(|(name, segments)| segments.into_iter().map(move |segment| (segment, name))).collect()
        };
        Self { base, others }
    }
}

/// Reads an `.sclp` file: how much larger clothes make each bone of the body that wears them.
///
/// The result has what to add to the bone's size, which is 1 without clothes. Bones that keep their size
/// are left out.
///
/// # Errors
///
/// If the data is no such file.
pub fn read_bone_scales(data: &[u8]) -> Result<Vec<(Name, Vec3)>> {
    #[derive(Deserialize)]
    struct Entry {
        #[serde(rename = "Name")]
        name: String,
        #[serde(rename = "Scale")]
        scale: Scale,
    }
    #[derive(Deserialize)]
    struct Scale {
        x: f32,
        y: f32,
        z: f32,
    }
    /// Up to this difference the size counts as the same.
    const SAME: f32 = 0.0001;

    let entries: Vec<Entry> = json(data)?;
    let scales = entries
        .into_iter()
        .map(|Entry { name, scale: Scale { x, y, z } }| (Name::new(&name), Vec3::new(x, y, z) - 1.0));
    Ok(scales.filter(|(_, scale)| scale.abs().max_element() > SAME).collect())
}

/// Reads a file with the limits for how far the build of a body may change each bone: the least size to the side and up,
/// and then the greatest.
///
/// # Errors
///
/// If the data is no such file.
pub fn read_bone_limits(data: &[u8]) -> Result<Vec<(String, [f32; 4])>> {
    #[derive(Deserialize)]
    struct Entry {
        bone: String,
        #[serde(default)]
        miny: f32,
        #[serde(default)]
        minz: f32,
        #[serde(default)]
        maxy: f32,
        #[serde(default)]
        maxz: f32,
    }
    let entries: Vec<Entry> = json(data)?;
    Ok(entries.into_iter().map(|Entry { bone, miny, minz, maxy, maxz }| (bone, [miny, minz, maxy, maxz])).collect())
}

/// Reads JSON whose text may be of the encoding that the game's other files have.
fn json<T: for<'a> Deserialize<'a>>(data: &[u8]) -> Result<T> {
    serde_json::from_str(&text(data)).map_err(|error| Error::Invalid { position: 0, problem: error.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_for_bones_come_from_json() {
        let text = br#"[{"bone": "Chest", "miny": -1, "minz": 0.5, "maxy": 2, "maxz": 3}, {"bone": "Neck"}]"#;
        let expected = [("Chest".to_owned(), [-1.0, 0.5, 2.0, 3.0]), ("Neck".to_owned(), [0.0; 4])];
        assert_eq!(read_bone_limits(text).unwrap(), expected);
        assert!(read_bone_limits(b"[").is_err());
    }

    fn bones(text: &str) -> SegmentBones {
        SegmentBones::read(format!("{{ \"Body:0\": {{ {text} }} }}").as_bytes()).unwrap().remove("Body:0").unwrap()
    }

    #[test]
    fn segments_have_bones() {
        let text = r#""BaseBoneName": "DISABLED", "uiNumDeltas": 3, "DeltaBones": [
            { "BoneName": "Head", "BoneDeltaList": [1, 65537] },
            { "BoneName": "disabled", "BoneDeltaList": [2] },
            { "BoneName": "Arm", "BoneDeltaList": [3] }]"#;
        let bones = bones(text);
        assert_eq!(bones.base, Name::new(SegmentBones::DISABLED));
        assert_eq!(
            bones.others,
            BTreeMap::from([(1, Name::new("Head")), (3, Name::new("Arm")), (65537, Name::new("Head"))])
        );
        assert_eq!([bones.of(1), bones.of(3)], [Name::new("Head"), Name::new("Arm")]);
    }

    #[test]
    fn old_forms() {
        let switched = bones(r#""bAllSegmentsAreEnabled": true, "uiNumDeltas": 1, "Deltas": [7, 8]"#);
        assert_eq!(switched.base, Name::new(SegmentBones::GENERIC));
        assert_eq!(switched.others, BTreeMap::from([(7, Name::new(SegmentBones::DISABLED))]));

        let filters = bones(r#""uiBaseCollisionFilter": 12345, "uiNumDeltas": 1, "CollisionFilterDeltas": [83886087]"#);
        assert_eq!((&*filters.base, &*filters.others[&7]), ("*123", "*5"));

        assert_eq!(bones("").base, Name::new(SegmentBones::DISABLED));
        assert!(SegmentBones::read(b"null\n").unwrap().is_empty());
    }

    #[test]
    fn scales_are_differences() {
        let text = br#"[{ "Name": "Arm", "Scale": { "x": 1.0, "y": 1.5, "z": 1 } },
            { "Name": "Leg", "Scale": { "x": 1.00005, "y": 1, "z": 1 } }]"#;
        assert_eq!(read_bone_scales(text).unwrap(), [(Name::new("Arm"), Vec3::new(0.0, 0.5, 0.0))]);
    }
}
