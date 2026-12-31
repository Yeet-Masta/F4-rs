//! Small files of the owner's `Data` folder that belong to meshes or worlds.

use f4_formats::{
    body::{SegmentBones, read_bone_scales},
    terrain::DistantTerrain,
};
use f4_oracle::data::check_archived;

#[test]
#[ignore = "needs the game's files"]
fn every_list_of_segments_can_be_read() {
    let count = check_archived(".ssf", |_, contents| {
        let shapes = SegmentBones::read(&contents).map_err(|error| error.to_string())?;
        if shapes.values().any(|bones| bones.base.is_empty() || bones.others.values().any(|bone| bone.is_empty())) {
            return Err(format!("{shapes:?}"));
        }
        Ok(())
    });
    assert!(count >= 714, "only {count}");
}

#[test]
#[ignore = "needs the game's files"]
fn every_list_of_bone_scales_can_be_read() {
    let count = check_archived(".sclp", |_, contents| {
        let scales = read_bone_scales(&contents).map_err(|error| error.to_string())?;
        if scales.iter().any(|(bone, scale)| bone.is_empty() || scale.min_element() <= -1.0) {
            return Err(format!("{scales:?}"));
        }
        Ok(())
    });
    assert!(count >= 68, "only {count}");
}

#[test]
#[ignore = "needs the game's files"]
fn every_distant_terrain_can_be_read() {
    let count = check_archived(".lod", |_, contents| {
        let terrain = DistantTerrain::read(&contents).map_err(|error| error.to_string())?;
        if (terrain.smallest, terrain.largest) != (4, 32) || !terrain.size.is_power_of_two() {
            return Err(format!("{terrain:?}"));
        }
        Ok(())
    });
    assert_eq!(count, 6);
}
