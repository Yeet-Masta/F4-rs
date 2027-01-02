//! Shaders in files of their own. The original keeps there what it compiled while it was made, in `Data\ShaderCache`.

use std::time::SystemTime;

use super::Shader;

/// What a shader is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The corners of triangles.
    Vertex,
    /// How finely a triangle is divided.
    Hull,
    /// The corners of the parts of a divided triangle.
    Domain,
    /// Pixels.
    Pixel,
    /// Anything that is not drawing.
    Compute,
}

impl Stage {
    /// The file of a shader with a number, which is one of several with a name.
    pub fn file(self, name: &str, number: u32) -> String {
        let end = match self {
            Self::Vertex => "vsc",
            Self::Hull => "hsc",
            Self::Domain => "dsc",
            Self::Pixel => "psc",
            Self::Compute => "csc",
        };
        format!("Data/ShaderCache/{name}{number:X}.{end}")
    }

    /// Where the head of a shader has what: the sizes of its three buffers, what it needs of corners, its constants, and
    /// where the head ends.
    fn places(self) -> Places {
        match self {
            Self::Pixel => Places { buffers: 0x18, input: None, constants: 0x58, end: 0x78 },
            _ => Places { buffers: 0x20, input: Some(0x60), constants: 0x68, end: 0x88 },
        }
    }
}

struct Places {
    buffers: usize,
    input: Option<usize>,
    constants: usize,
    end: usize,
}

/// How far apart the sizes of the three buffers are. Between them are addresses, which mean nothing in a file.
const BUFFER: usize = 0x18;
/// Where the size of the program is, except for pixels.
const SIZE: usize = 0x10;

/// Whether a file still has what was compiled from its source: unless that changed later.
pub fn is_current(file: SystemTime, source: Option<SystemTime>) -> bool {
    source.is_none_or(|source| source <= file)
}

impl<'a> Shader<'a> {
    /// Whether it uses one of its 32 constants.
    pub fn uses(&self, constant: usize) -> bool {
        self.constants.get(constant).is_some_and(|&place| place != u8::MAX)
    }

    /// The shader as a file of its own.
    pub fn write(&self, stage: Stage) -> Vec<u8> {
        let places = stage.places();
        let mut head = vec![0; places.end];
        let mut set = |place: usize, bytes: &[u8]| head[place..place + bytes.len()].copy_from_slice(bytes);
        set(0, &self.number.to_le_bytes());
        set(places.constants, &self.constants);
        for (number, size) in self.buffers.iter().take(3).enumerate() {
            set(places.buffers + number * BUFFER, &u32::from(*size).to_le_bytes());
        }
        let size = self.code.len() as u32;
        if let Some(input) = places.input {
            set(input, &self.input.to_le_bytes());
            set(SIZE, &size.to_le_bytes());
            let all = size + places.end as u32;
            [&all.to_le_bytes()[..], &head, self.code].concat()
        } else {
            [&head[..], &size.to_le_bytes(), self.code].concat()
        }
    }

    /// Reads such a file. Nothing if it is cut off.
    pub fn read_file(file: &'a [u8], stage: Stage) -> Option<Self> {
        let places = stage.places();
        let (head, code) = if stage == Stage::Pixel {
            let (head, rest) = file.split_at_checked(places.end)?;
            let (size, rest) = rest.split_first_chunk()?;
            (head, rest.get(..u32::from_le_bytes(*size) as usize)?)
        } else {
            let (all, rest) = file.split_first_chunk()?;
            let (head, rest) = rest.get(..u32::from_le_bytes(*all) as usize)?.split_at_checked(places.end)?;
            (head, rest.get(..number(head, SIZE)? as usize)?)
        };
        let input = places
            .input
            .map_or(Some(0), |input| Some(u64::from(number(head, input)?) | u64::from(number(head, input + 4)?) << 32));
        let buffer = |index: usize| Some(number(head, places.buffers + index * BUFFER)? as u8);
        Some(Self {
            number: number(head, 0)?,
            input: input?,
            constants: *head.get(places.constants..)?.first_chunk()?,
            buffers: [buffer(0)?, buffer(1)?, buffer(2)?, 0],
            code,
        })
    }
}

fn number(bytes: &[u8], place: usize) -> Option<u32> {
    bytes.get(place..)?.first_chunk().copied().map(u32::from_le_bytes)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn files_with_a_part_missing_are_refused() {
        let shader = Shader { number: 7, input: 1 << 40, constants: [5; 32], buffers: [1, 2, 3, 0], code: b"DXBC" };
        for stage in [Stage::Vertex, Stage::Compute, Stage::Pixel] {
            let file = shader.write(stage);
            let input = if stage == Stage::Pixel { 0 } else { shader.input };
            assert_eq!(Shader::read_file(&file, stage), Some(Shader { input, ..shader }));
            assert!((0..file.len()).all(|end| Shader::read_file(&file[..end], stage).is_none()));
        }
    }

    #[test]
    fn a_newer_source_counts() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
        let later = now + Duration::from_secs(1);
        assert!(is_current(now, None) && is_current(now, Some(now)) && is_current(later, Some(now)));
        assert!(!is_current(now, Some(later)));
    }
}
