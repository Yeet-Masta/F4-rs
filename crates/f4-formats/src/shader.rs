//! The game's compiled shaders (`Shaders011.fxp`): groups of programs for Direct3D 11.
//!
//! The file does not say what its groups are for. The original reads them in a fixed order.

pub mod extra;

use crate::{Result, reader::Reader};

/// What one part of the renderer draws or computes with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShaderGroup<'a> {
    /// Programs for the corners of triangles.
    pub vertex: Vec<Shader<'a>>,
    /// Programs that say how finely a triangle is divided.
    pub hull: Vec<Shader<'a>>,
    /// Programs for the corners of the parts of a divided triangle.
    pub domain: Vec<Shader<'a>>,
    /// Programs for pixels.
    pub pixel: Vec<Shader<'a>>,
    /// Programs that compute without drawing.
    pub compute: Vec<Shader<'a>>,
}

/// A compiled program.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shader<'a> {
    /// Its number, whose bits say what it can do. What they mean depends on the group.
    pub number: u32,
    /// What it needs of each corner. Programs for pixels do not say it.
    pub input: u64,
    /// Where in its buffers each constant is, in numbers of 4 bytes, or 0xff for constants that it does not use.
    pub constants: [u8; 32],
    /// The sizes of the buffers for constants: of the technique, the material and the geometry.
    /// The last byte is unused.
    pub buffers: [u8; 4],
    /// The program itself, in Microsoft's format `DXBC`.
    pub code: &'a [u8],
}

/// Reads all groups.
///
/// # Errors
///
/// If the data is no such file.
pub fn read_shaders(data: &[u8]) -> Result<Vec<ShaderGroup<'_>>> {
    let mut reader = Reader::new(data);
    let mut groups = Vec::new();
    while reader.left() > 0 {
        let counts: [u32; 5] = reader.read()?;
        let [vertex, hull, domain, pixel, compute] = counts;
        groups.push(ShaderGroup {
            vertex: read_stage(&mut reader, vertex, true)?,
            hull: read_stage(&mut reader, hull, true)?,
            domain: read_stage(&mut reader, domain, true)?,
            pixel: read_stage(&mut reader, pixel, false)?,
            compute: read_stage(&mut reader, compute, true)?,
        });
    }
    Ok(groups)
}

fn read_stage<'a>(reader: &mut Reader<'a>, count: u32, has_input: bool) -> Result<Vec<Shader<'a>>> {
    const SHADER: u32 = 0x1122_3344;
    /// Stands for a program that could not be compiled.
    const NOTHING: u32 = 0x5566_7788;
    let mut shaders = Vec::new();
    for _ in 0..count {
        match reader.read()? {
            SHADER => {
                let size: u32 = reader.read()?;
                shaders.push(Shader {
                    number: reader.read()?,
                    input: if has_input { reader.read()? } else { 0 },
                    constants: reader.read()?,
                    buffers: reader.read()?,
                    code: reader.bytes(size as usize)?,
                });
            }
            NOTHING => {}
            other => return Err(reader.invalid(format!("{other:#x} instead of a shader"))),
        }
    }
    Ok(shaders)
}

#[cfg(test)]
mod tests {
    use super::{Shader, ShaderGroup, read_shaders};

    /// A group with a program for corners, one that is missing, and one for pixels.
    fn group() -> Vec<u8> {
        let numbers = |numbers: &[u32]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>();
        [
            numbers(&[2, 0, 0, 1, 0]),
            numbers(&[0x1122_3344, 3, 7, 0x89, 1]),
            [[1; 32].as_slice(), &[2, 3, 4, 0], b"abc"].concat(),
            numbers(&[0x5566_7788, 0x1122_3344, 2, 8]),
            [[5; 32].as_slice(), &[6, 7, 8, 0], b"de"].concat(),
        ]
        .concat()
    }

    #[test]
    fn reads_a_group() {
        let vertex =
            Shader { number: 7, input: 0x1_0000_0089, constants: [1; 32], buffers: [2, 3, 4, 0], code: b"abc" };
        let pixel = Shader { number: 8, input: 0, constants: [5; 32], buffers: [6, 7, 8, 0], code: b"de" };
        let expected = ShaderGroup { vertex: vec![vertex], pixel: vec![pixel], ..ShaderGroup::default() };
        assert_eq!(read_shaders(&group().repeat(2)).unwrap(), [expected.clone(), expected]);
        assert_eq!(read_shaders(&[]).unwrap(), []);
    }

    #[test]
    fn broken_files_are_errors() {
        let data = group();
        assert!((1..data.len()).all(|length| read_shaders(&data[..length]).is_err()));
        let mut data = data;
        data[20] = 0;
        assert!(read_shaders(&data).is_err());
    }
}
