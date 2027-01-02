//! What the files with the regions of faces say for the menu.

use f4_formats::{
    Error, Result,
    json::{self, Value},
};
use f4_forms::person::BoneShape;

use super::{Axis, Region};

/// What tints can belong to, in the order of [`TintChoice::slot`](f4_forms::race::TintChoice::slot).
const TINT_SLOTS: [&str; 26] = [
    "Forehead mask",
    "Eyes mask",
    "Nose mask",
    "Ears mask",
    "Cheeks mask",
    "Mouth mask",
    "Neck mask",
    "Lip color",
    "Cheek color",
    "Eyeliner",
    "Eye socket upper",
    "Eye socket lower",
    "Skin tone",
    "Paint",
    "Laugh lines",
    "Cheek color Lower",
    "Nose",
    "Chin",
    "Neck",
    "Forehead",
    "Dirt",
    "Scars",
    "Face detail",
    "Brows",
    "Wrinkles",
    "Beards",
];

/// The kinds of parts of heads, in the order of [`HeadPart::kind`](f4_forms::head::HeadPart::kind).
const PARTS: [&str; 10] =
    ["Misc", "Face", "Eyes", "Hair", "Facial Hair", "Scar", "Eyebrows", "Meatcaps", "Teeth", "Head Rear"];

/// Reads the regions of the faces of a race (`…FacialBoneRegions….txt`), as far as the menu needs them.
///
/// How far bones move for somebody is read by the scene, from the same file.
///
/// # Errors
///
/// If the text is no such file.
pub fn read_regions(text: &str) -> Result<Vec<Region>> {
    let file = json::parse(text)?;
    let regions = file.as_array().ok_or_else(|| wrong("a list of regions"))?;
    regions.iter().map(read_region).collect()
}

fn wrong(missing: &str) -> Error {
    Error::Invalid { position: 0, problem: format!("there is not {missing}") }
}

fn read_region(region: &Value) -> Result<Region> {
    let text = |name: &str| region.get(name).and_then(Value::as_str);
    let place_in = |names: &[&str], name: &str| {
        let wanted = text(name)?;
        names.iter().position(|other| other.eq_ignore_ascii_case(wanted))
    };
    let bones = region.get("BonesA").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let limits = bones.iter().flat_map(|bone| ["Minima", "Maxima"].map(|name| bone.get(name)));
    let limits = limits.map(read_shape).collect::<Result<Vec<_>>>()?;
    let sliders = region.get("AssociatedMorphSliders").and_then(Value::as_array);
    let sliders = sliders.map(Vec::as_slice).unwrap_or_default().iter();
    Ok(Region {
        id: region.get("ID").and_then(json::to_whole).ok_or_else(|| wrong("the number of a region"))?,
        name: text("Name").unwrap_or_default().into(),
        usual: read_shape(region.get("Defaults"))?,
        axes: Axis::moved(&limits),
        shapes: text("AssociatedMorphGroup").map(Into::into),
        tint_slot: place_in(&TINT_SLOTS, "AssociatedTintGroup").and_then(|slot| u16::try_from(slot).ok()),
        part: place_in(&PARTS, "AssociatedHeadPartType").and_then(|part| u32::try_from(part).ok()),
        sliders: sliders.filter_map(json::to_whole).collect(),
    })
}

fn read_shape(shape: Option<&Value>) -> Result<BoneShape> {
    let axes = |name: &str| {
        let axes = shape.and_then(|shape| shape.get(name));
        let axis = |axis: &str| axes.and_then(|axes| axes.get(axis)).map_or(Some(0.0), json::to_f32);
        let [x, y, z] = ["x", "y", "z"].map(axis);
        x.zip(y).zip(z).map(|((x, y), z)| [x, y, z]).ok_or_else(|| wrong("a number for each axis"))
    };
    Ok(BoneShape { position: axes("Position")?, rotation: axes("Rotation")?, scale: axes("Scale")? })
}

#[cfg(test)]
mod tests {
    use super::{Axis, read_regions};

    #[test]
    fn files_say_what_belongs_to_a_region() {
        let text = r#"[{"ID": 7, "Name": "Ears", "AssociatedMorphGroup": "Ear shapes", "AssociatedTintGroup": "BROWS",
            "AssociatedHeadPartType": "eyes", "AssociatedMorphSliders": [3, 5],
            "Defaults": {"Position": {"x": 0, "y": 0.5, "z": 0}},
            "BonesA": [{"Bone": "Ear", "Minima": {"Rotation": {"x": 0, "y": -15, "z": 0}},
                "Maxima": {"Position": {"x": 2, "y": 0, "z": 0}}}]}, {"ID": 8}]"#;
        let [ears, other] = read_regions(text).unwrap().try_into().unwrap();
        assert_eq!((ears.id, &*ears.name, ears.shapes.as_deref()), (7, "Ears", Some("Ear shapes")));
        assert_eq!((ears.tint_slot, ears.part, ears.sliders), (Some(23), Some(2), vec![3, 5]));
        assert_eq!(ears.usual.position, [0.0, 0.5, 0.0]);
        assert_eq!(ears.axes, Axis::MoveX.bit() | Axis::TurnY.bit());
        assert_eq!((other.id, other.axes, other.tint_slot, other.part), (8, 0, None, None));
        assert!(read_regions("{}").is_err() && read_regions("[{}]").is_err());
    }
}
