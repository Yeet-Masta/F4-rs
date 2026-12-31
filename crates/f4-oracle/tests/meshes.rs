//! Meshes of the owner's `Data` folder.

use f4_formats::nif::{Block, Nif, shape::TriShape};
use f4_oracle::data::{check_archived, path_of};

/// These are of newer versions, which the original does not read either.
const TOO_NEW: [&str; 2] = [r"Meshes\Actors\Mirelurk\LS_Mirelurk.nif", r"Meshes\Interface\Objects\Screen.nif"];

#[test]
#[ignore = "needs the game's files"]
fn every_mesh_can_be_read() {
    for (extension, expected) in [(".nif", 226_044), (".btr", 8_271), (".bto", 802)] {
        let count = check_archived(extension, |entry, contents| {
            let nif = Nif::read(&contents);
            if TOO_NEW.contains(&path_of(entry)) {
                return nif.map_or(Ok(()), |_| Err("a version that the original refuses".into()));
            }
            check(&nif.map_err(|error| error.to_string())?)
        });
        assert!(count >= expected, "only {count} files with {extension}");
    }
}

/// Checks what the sizes of blocks do not show.
fn check(nif: &Nif) -> Result<(), String> {
    let [root] = nif.roots[..] else { return Err(format!("{} roots", nif.roots.len())) };
    if nif.get(root).is_none() {
        return Err("no root".into());
    }
    for (index, block) in nif.blocks.iter().enumerate() {
        check_block(nif, block).map_err(|problem| format!("block {index}: {problem}"))?;
    }
    Ok(())
}

fn check_block(nif: &Nif, block: &Block) -> Result<(), String> {
    let shape: &TriShape = match block {
        Block::BSTriShape(shape) => shape,
        Block::BSMeshLODTriShape(levels) => {
            let sum: u32 = levels.triangles.iter().sum();
            if !levels.shape.triangles.is_empty() && sum as usize != levels.shape.triangles.len() {
                return Err(format!("{sum} triangles in levels of {}", levels.shape.triangles.len()));
            }
            &levels.shape
        }
        Block::BSSubIndexTriShape(shape) => {
            let segments = &shape.segments;
            let tops = segments.segments.iter().filter(|segment| segment.parent == u32::MAX);
            let sum: u32 = tops.map(|segment| segment.triangles).sum();
            // Half of the terrain files count each twice.
            if segments.triangles != sum && segments.triangles != sum * 2 {
                return Err("another number of triangles in the segments".into());
            }
            &shape.shape
        }
        Block::BSSkinInstance(skin) => {
            return match nif.get(skin.data) {
                Some(Block::BSSkinBoneData(data)) if data.bones.len() == skin.bones.len() => Ok(()),
                _ => Err("a skin without data for its bones".into()),
            };
        }
        _ => return Ok(()),
    };
    if shape.triangles.iter().flatten().any(|&vertex| vertex >= shape.vertex_count) {
        return Err("a triangle with a vertex that is not there".into());
    }
    let links = [shape.geometry.skin, shape.geometry.shader, shape.geometry.alpha];
    match links.map(|link| nif.get(link)) {
        [
            None | Some(Block::BSSkinInstance(_)),
            None
            | Some(
                Block::BSLightingShaderProperty(_)
                | Block::BSEffectShaderProperty(_)
                | Block::BSSkyShaderProperty(_)
                | Block::BSWaterShaderProperty(_),
            ),
            None | Some(Block::NiAlphaProperty(_)),
        ] => Ok(()),
        _ => Err("a shape with links to something else".into()),
    }
}
