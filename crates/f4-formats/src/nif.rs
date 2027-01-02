//! Meshes and scene files (`.nif`, `.btr`, `.bto`): a list of blocks that refer to each other.
//!
//! The variants of [`Block`] have the names that the files use. Classes that store the same share a type.

pub mod animation;
mod block;
pub mod material;
pub mod object;
pub mod particles;
pub mod shape;

pub use self::block::Block;
use self::block::Input;
use crate::{
    Error, Result,
    reader::{Reader, text},
};
use f4_core::name::Name;

/// A mesh or scene file.
#[derive(Clone, Debug)]
pub struct Nif {
    /// Everything in the file. A [`Link`] is an index into this.
    pub blocks: Vec<Block>,
    /// The blocks that nothing else refers to.
    pub roots: Vec<Link>,
}

/// Refers to another block, or to none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Link(pub Option<usize>);

impl Nif {
    /// Reads a whole file.
    ///
    /// # Errors
    ///
    /// If the data is no such file.
    pub fn read(data: &[u8]) -> Result<Self> {
        /// All of the game's files have these.
        const VERSION: u32 = 0x1402_0007;
        const STREAM: u32 = 130;

        let mut reader = Reader::new(data);
        let line = data.iter().position(|&byte| byte == b'\n').map_or(0, |end| end + 1);
        if !reader.bytes(line)?.starts_with(b"Gamebryo File Format") {
            return Err(Error::Invalid { position: 0, problem: "this is not a mesh".into() });
        }
        let version: u32 = reader.read()?;
        let little_endian: u8 = reader.read()?;
        let _user_version: u32 = reader.read()?;
        let count: u32 = reader.read()?;
        let stream: u32 = reader.read()?;
        if version != VERSION || little_endian != 1 || stream != STREAM {
            return Err(reader.invalid(format!("meshes of version {version:#x}, {stream} are not known")));
        }
        // The author, two scripts that made the file, and its path back then.
        for _ in 0..4 {
            let length: u8 = reader.read()?;
            reader.bytes(length.into())?;
        }

        let types: u16 = reader.read()?;
        let types = (0..types).map(|_| sized_text(&mut reader)).collect::<Result<Vec<_>>>()?;
        let type_of: Vec<u16> = reader.list(count as usize)?;
        let sizes: Vec<u32> = reader.list(count as usize)?;
        let [names, _longest]: [u32; 2] = reader.read()?;
        let names = (0..names).map(|_| Ok(Name::new(&text(sized_text(&mut reader)?)))).collect::<Result<Vec<_>>>()?;
        let groups: u32 = reader.read()?;
        reader.list::<u32>(groups as usize)?;

        let mut blocks = Vec::with_capacity(sizes.len());
        for (kind, size) in type_of.into_iter().zip(sizes) {
            // The highest bit is for the physics engine that the game no longer uses.
            let kind = types.get(usize::from(kind & 0x7fff)).ok_or_else(|| reader.invalid("a block without a type"))?;
            let mut input = Input::new(reader.bytes(size as usize)?, &names, count as usize);
            let block = Block::read(kind, &mut input).and_then(|block| input.finish().map(|()| block));
            let in_block =
                |error| Error::Block { index: blocks.len(), kind: text(kind).into(), error: Box::new(error) };
            blocks.push(block.map_err(in_block)?);
        }
        let roots = Input::new(reader.bytes(reader.left())?, &names, blocks.len());
        let roots = roots.read_last()?;
        Ok(Self { blocks, roots })
    }

    /// Takes in everything of another mesh, and gives its roots. They are no roots here: whoever calls this hangs them
    /// somewhere. The blocks that were there keep their places.
    pub fn append(&mut self, mut other: Self) -> Vec<Link> {
        let start = self.blocks.len();
        let mut shift = |link: &mut Link| link.0 = link.0.map(|number| number + start);
        other.blocks.iter_mut().for_each(|block| block.each_link(&mut shift));
        other.roots.iter_mut().for_each(shift);
        self.blocks.append(&mut other.blocks);
        other.roots
    }

    /// The block that a link refers to.
    pub fn get(&self, link: Link) -> Option<&Block> {
        self.blocks.get(link.0?)
    }
}

fn sized_text<'a>(reader: &mut Reader<'a>) -> Result<&'a [u8]> {
    let length: u32 = reader.read()?;
    reader.bytes(length as usize)
}

#[cfg(test)]
mod tests {
    use super::{Block, Link, Nif, animation::RotationKeys};
    use crate::Error;

    /// A mesh with blocks of these types and contents, and the first as the root.
    fn mesh(blocks: &[(&str, &[u8])]) -> Vec<u8> {
        let mut data = b"Gamebryo File Format, Version 20.2.0.7\n\x07\0\x02\x14\x01\x0c\0\0\0".to_vec();
        let number = |data: &mut Vec<u8>, number: usize| data.extend((number as u32).to_le_bytes());
        number(&mut data, blocks.len());
        number(&mut data, 130);
        data.extend([0; 4]);
        data.extend((blocks.len() as u16).to_le_bytes());
        for (kind, _) in blocks {
            number(&mut data, kind.len());
            data.extend(kind.as_bytes());
        }
        (0..blocks.len() as u16).for_each(|kind| data.extend(kind.to_le_bytes()));
        blocks.iter().for_each(|(_, contents)| number(&mut data, contents.len()));
        // One name and no groups.
        for value in [1, 4] {
            number(&mut data, value);
        }
        data.extend(b"\x04\0\0\0Root\0\0\0\0");
        blocks.iter().for_each(|(_, contents)| data.extend(*contents));
        data.extend([1, 0, 0, 0, 0, 0, 0, 0]);
        data
    }

    fn numbers(numbers: &[f32]) -> Vec<u8> {
        numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
    }

    #[test]
    fn a_name_and_links() {
        let nif = Nif::read(&mesh(&[("NiExtraData", &[0; 4]), ("BSMultiBound", &[0; 4])])).unwrap();
        assert_eq!(nif.roots, [Link(Some(0))]);
        let Some(Block::NiExtraData(data)) = nif.get(nif.roots[0]) else { panic!("{nif:?}") };
        assert_eq!(&*data.name, "Root");
        assert!(matches!(&nif.blocks[1], Block::BSMultiBound(bound) if bound.shape == Link(Some(0))));
        assert!(nif.get(Link(None)).is_none());
    }

    #[test]
    fn what_is_wrong_in_a_block_is_an_error() {
        for (kind, contents) in [
            ("NiExtraData", &[1, 0, 0, 0][..]),
            ("NiExtraData", &[0; 5]),
            ("NiExtraData", &[0; 3]),
            ("BSMultiBound", &[1, 0, 0, 0]),
            ("NiTriShape", &[]),
        ] {
            assert!(matches!(Nif::read(&mesh(&[(kind, contents)])), Err(Error::Block { index: 0, .. })), "{kind}");
        }
    }

    /// No file of the game has these, but the original reads them.
    #[test]
    fn curved_rotations_have_no_directions() {
        let key = numbers(&[0.5, 1.0, 0.0, 0.0, 0.0]);
        let contents = [&[1, 0, 0, 0, 2, 0, 0, 0], &key[..], &[0; 8]].concat();
        let nif = Nif::read(&mesh(&[("NiTransformData", &contents)])).unwrap();
        let Block::NiTransformData(keys) = &nif.blocks[0] else { panic!("{nif:?}") };
        let RotationKeys::Whole(keys) = &keys.rotations else { panic!("{keys:?}") };
        assert_eq!((keys.keys[0].time, keys.keys[0].value), (0.5, glam::Quat::IDENTITY));
        assert!(keys.keys[0].tangents.is_none());
    }
}
