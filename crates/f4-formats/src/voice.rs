//! Spoken lines (`.fuz`): sound, and how the face moves with it.

use crate::{Result, reader::Reader};

/// A spoken line.
#[derive(Clone, Debug)]
pub struct Voice<'a> {
    /// How the face moves, if the line has that.
    pub lips: Option<Lips>,
    /// An `.xwm` file, for [`Sound::read`](crate::sound::Sound::read).
    pub sound: &'a [u8],
}

/// How a face moves while it speaks, 30 times a second.
#[derive(Clone, Debug, PartialEq)]
pub struct Lips {
    /// The number of the first frame. The sound starts with frame 0.
    pub start: i32,
    /// How many shapes of the mouth there are.
    pub mouth_shapes: usize,
    /// Whether each frame has [`Self::GESTURES`] numbers for the rest of the face, behind those for the mouth.
    ///
    /// The original multiplies the ones for looking and for turning the head with its settings
    /// `fDialogue…Exaggeration` when it loads them. Here they are as in the file.
    pub gestures: bool,
    values: Vec<f32>,
}

impl<'a> Voice<'a> {
    /// Reads a `.fuz` file.
    ///
    /// # Errors
    ///
    /// If the data is no such file.
    pub fn read(data: &'a [u8]) -> Result<Self> {
        let mut reader = Reader::new(data);
        if reader.bytes(4)? != b"FUZE" {
            return Err(reader.invalid("this is not a spoken line"));
        }
        let [version, size]: [u32; 2] = reader.read()?;
        if version != 1 {
            return Err(reader.invalid(format!("version {version} of spoken lines is not known")));
        }
        let lips = reader.bytes(size as usize)?;
        let lips = if lips.is_empty() { None } else { Some(Lips::read(lips)?) };
        Ok(Self { lips, sound: reader.bytes(reader.left())? })
    }
}

impl Lips {
    /// How many numbers there are for the face without the mouth.
    pub const GESTURES: usize = 17;

    /// Reads a `.lip` file, which is also the first part of a `.fuz` file.
    ///
    /// # Errors
    ///
    /// If the data is no such file.
    pub fn read(data: &[u8]) -> Result<Self> {
        /// The program that made the first files left this in place of a version.
        const FIRST: u32 = u32::from_le_bytes(*b"TOM3");
        const PACKED: u32 = 1;
        const GESTURES: u32 = 4;
        const COUNTED: u32 = 8;
        /// Shapes of the mouth in files that do not say how many they have.
        const MOUTH_SHAPES: u32 = 43;

        let mut reader = Reader::new(data);
        let [version, size, flags]: [u32; 3] = reader.read()?;
        if ![1, FIRST].contains(&version) {
            return Err(reader.invalid(format!("version {version} of lip movement is not known")));
        }
        let unpacked =
            if version == 1 && flags & PACKED != 0 { Some(unpack(&mut reader, size as usize)?) } else { None };
        let mut reader = unpacked.as_deref().map_or(reader, Reader::new);

        let frames: u32 = reader.read()?;
        let start = reader.read()?;
        let counted = version == FIRST || flags & COUNTED != 0;
        let mouth_shapes: u32 = if counted { reader.read()? } else { MOUTH_SHAPES };
        // The first files have the flag, but no gestures.
        let gestures = version == 1 && (flags & GESTURES != 0 || !counted);
        let row = mouth_shapes as usize + if gestures { Self::GESTURES } else { 0 };
        let values = reader.list((frames as usize).saturating_mul(row))?;
        // The program that packed them counted its own mark too, so there can be a zero byte more.
        if reader.left() == 1 && reader.read::<u8>()? != 0 {
            return Err(reader.invalid("something follows the last frame"));
        }
        reader.finish()?;
        Ok(Self { start, mouth_shapes: mouth_shapes as usize, gestures, values })
    }

    /// The frames, each with the numbers for the mouth and those for the rest of the face.
    pub fn frames(&self) -> impl ExactSizeIterator<Item = (&[f32], &[f32])> {
        let row = self.mouth_shapes + if self.gestures { Self::GESTURES } else { 0 };
        self.values.chunks_exact(row.max(1)).map(|frame| frame.split_at(self.mouth_shapes))
    }
}

/// Unpacks zero bytes, which are stored as one and how many there are. `size` is at least the result's.
fn unpack(reader: &mut Reader, size: usize) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    while reader.left() > 0 {
        match reader.read()? {
            0 => {
                let count: u16 = reader.read()?;
                data.resize(data.len() + usize::from(count), 0);
            }
            byte => data.push(byte),
        }
        if data.len() > size {
            return Err(reader.invalid(format!("lip movement has more than its {size} bytes")));
        }
    }
    Ok(data)
}
