//! Files about trees as pictures: how they look (`.lst`) and where they are (`.btt`).
//!
//! The worlds of the game have no `.btt`, and their `.lst` are empty. Tools for mods can make both.

use f4_formats::{
    Result,
    reader::{Number, Reader},
};
use glam::{Vec2, Vec3};

/// How a sort of tree looks far away: two upright pictures that cross each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeLook {
    /// A number that the original reads and does not use. Blocks count the looks in the file instead.
    pub number: u32,
    /// Width and height, in game units.
    pub size: Vec2,
    /// The upper left corner in the world's picture of trees, from 0 to 1.
    pub upper_left: Vec2,
    /// The lower right corner.
    pub lower_right: Vec2,
}

/// The trees of one look in a block.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeGroup {
    /// Which of the looks, counted from 0.
    pub look: u32,
    /// The trees.
    pub trees: Vec<DistantTree>,
}

/// A tree far away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DistantTree {
    /// Where its foot is in the world.
    pub position: Vec3,
    /// How far it is turned around its height, in radians.
    pub rotation: f32,
    /// How large it is.
    pub scale: f32,
    /// The number of its reference, without that of the plugin: any plugin can have it.
    pub reference: u32,
    /// It is not shown at first.
    pub is_hidden: bool,
}

/// Reads how the trees of a world look (`.lst`).
///
/// # Errors
///
/// If the data is no such file.
pub fn read_tree_looks(data: &[u8]) -> Result<Vec<TreeLook>> {
    let mut reader = Reader::new(data);
    let count: u32 = reader.read()?;
    let looks = reader.list(count as usize)?;
    reader.finish()?;
    Ok(looks)
}

/// Reads the trees of a block (`.btt`).
///
/// # Errors
///
/// If the data is no such file.
pub fn read_trees(data: &[u8]) -> Result<Vec<TreeGroup>> {
    let mut reader = Reader::new(data);
    let count: u32 = reader.read()?;
    let mut groups = Vec::new();
    for _ in 0..count {
        let [look, trees]: [u32; 2] = reader.read()?;
        groups.push(TreeGroup { look, trees: reader.list(trees as usize)? });
    }
    reader.finish()?;
    Ok(groups)
}

impl Number for TreeLook {
    fn read(reader: &mut Reader) -> Result<Self> {
        let number = reader.read()?;
        let [width, height, left, top, right, bottom] = reader.read()?;
        // The editor wrote down where it had the mesh in memory.
        let _address: u64 = reader.read()?;
        Ok(Self {
            number,
            size: Vec2::new(width, height),
            upper_left: Vec2::new(left, top),
            lower_right: Vec2::new(right, bottom),
        })
    }
}

impl Number for DistantTree {
    fn read(reader: &mut Reader) -> Result<Self> {
        let [x, y, z, rotation, scale] = reader.read()?;
        let [reference, _unused]: [u32; 2] = reader.read()?;
        let [is_hidden, _, _, _]: [u8; 4] = reader.read()?;
        Ok(Self { position: Vec3::new(x, y, z), rotation, scale, reference, is_hidden: is_hidden != 0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(numbers: &[f32]) -> Vec<u8> {
        numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
    }

    #[test]
    fn looks_are_read() {
        let mut data = vec![1, 0, 0, 0, 7, 0, 0, 0];
        data.extend(bytes(&[300.0, 500.0, 0.25, 0.0, 0.5, 1.0]));
        assert!(read_tree_looks(&data).is_err());
        data.extend([0xff; 8]);
        let look = TreeLook {
            number: 7,
            size: Vec2::new(300.0, 500.0),
            upper_left: Vec2::new(0.25, 0.0),
            lower_right: Vec2::new(0.5, 1.0),
        };
        assert_eq!(read_tree_looks(&data).unwrap(), [look]);
        assert_eq!(read_tree_looks(&[0; 4]).unwrap(), []);
    }

    #[test]
    fn trees_are_read() {
        let mut data = vec![1, 0, 0, 0, 3, 0, 0, 0, 1, 0, 0, 0];
        data.extend(bytes(&[4096.0, -8192.0, 30.0, 1.5, 0.75]));
        data.extend([0x56, 0x34, 0x12, 0, 9, 9, 9, 9, 1, 8, 8, 8]);
        let tree = DistantTree {
            position: Vec3::new(4096.0, -8192.0, 30.0),
            rotation: 1.5,
            scale: 0.75,
            reference: 0x12_3456,
            is_hidden: true,
        };
        assert_eq!(read_trees(&data).unwrap(), [TreeGroup { look: 3, trees: vec![tree] }]);
        data.push(0);
        assert!(read_trees(&data).is_err());
    }
}
