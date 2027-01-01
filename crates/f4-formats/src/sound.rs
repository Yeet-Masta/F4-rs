//! Sound files: plain samples (`.wav`), and packed ones (`.xwm`), which are also the sound of voices.

use crate::{Result, reader::Reader};

/// A sound file.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound<'a> {
    /// How the samples are stored.
    pub coding: Coding,
    /// One for mono, two for stereo.
    pub channels: u16,
    /// How many samples of each channel there are in a second.
    pub rate: u32,
    /// How many bytes there are in a second on average.
    pub bytes_per_second: u32,
    /// Size of a packet of packed samples, or of one sample for all channels.
    pub block: u16,
    /// The part that repeats, from its first sample to its last.
    pub repeat: Option<[u32; 2]>,
    /// Marked samples. As in the original, one that is not behind the last is the end of the list.
    pub marks: Vec<u32>,
    /// The samples.
    pub data: &'a [u8],
}

/// How samples are stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Coding {
    /// As numbers of this many bits.
    Plain(u16),
    /// Windows Media Audio 2. For each packet, how many bytes there are unpacked up to its end.
    Packed(Vec<u32>),
}

impl<'a> Sound<'a> {
    /// Reads a file.
    ///
    /// The original goes on right behind a part with an odd size, where one byte should be skipped, and so
    /// misses what follows. No file of the game has anything there. Here it is found.
    ///
    /// # Errors
    ///
    /// If the data is no such file.
    pub fn read(data: &'a [u8]) -> Result<Self> {
        let mut reader = Reader::new(data);
        if reader.bytes(4)? != b"RIFF" {
            return Err(reader.invalid("this is not a sound"));
        }
        let size: u32 = reader.read()?;
        if size as usize != reader.left() {
            return Err(reader.invalid(format!("{size} bytes of sound, but {} are left", reader.left())));
        }
        if ![b"WAVE", b"XWMA"].iter().any(|&kind| reader.clone().bytes(4).is_ok_and(|found| found == kind)) {
            return Err(reader.invalid("no such kind of sound"));
        }
        reader.bytes(4)?;

        let mut format = None;
        let mut samples = None;
        let mut packets = Vec::new();
        let mut repeat = None;
        let mut marks = Vec::new();
        while reader.left() > 0 {
            let kind = reader.bytes(4)?;
            let size: u32 = reader.read()?;
            let content = reader.bytes(size as usize)?;
            if size % 2 == 1 {
                reader.bytes(1)?;
            }
            let mut content_reader = Reader::new(content);
            let part = &mut content_reader;
            match kind {
                b"fmt " => format = Some(Format::read(part)?),
                b"data" => samples = Some(content),
                b"dpds" => packets = part.list(content.len() / 4)?,
                b"smpl" => {
                    part.bytes(28)?;
                    let [repeats, _]: [u32; 2] = part.read()?;
                    if repeats > 0 {
                        let [_, _, start, end]: [u32; 4] = part.read()?;
                        repeat = Some([start, end]);
                    }
                }
                b"cue " => {
                    let count: u32 = part.read()?;
                    let points: Vec<[u32; 6]> = part.list(count as usize)?;
                    for [.., sample] in points {
                        if sample <= marks.last().copied().unwrap_or(0) {
                            break;
                        }
                        marks.push(sample);
                    }
                }
                // Notes of the programs that made it.
                _ => {}
            }
        }

        let Format { kind, channels, rate, bytes_per_second, block, bits } =
            format.ok_or_else(|| reader.invalid("the sound does not say what its samples are"))?;
        let coding = match kind {
            1 => Coding::Plain(bits),
            0x161 => Coding::Packed(packets),
            _ => return Err(reader.invalid(format!("samples of kind {kind:#x} are not known"))),
        };
        let data = samples.ok_or_else(|| reader.invalid("the sound has no samples"))?;
        Ok(Self { coding, channels, rate, bytes_per_second, block, repeat, marks, data })
    }
}

struct Format {
    kind: u16,
    channels: u16,
    rate: u32,
    bytes_per_second: u32,
    block: u16,
    bits: u16,
}

impl Format {
    fn read(reader: &mut Reader) -> Result<Self> {
        let [kind, channels] = reader.read()?;
        let [rate, bytes_per_second] = reader.read()?;
        let [block, bits] = reader.read()?;
        Ok(Self { kind, channels, rate, bytes_per_second, block, bits })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(kind: &[u8; 4], content: &[u32]) -> Vec<u8> {
        let content: Vec<u8> = content.iter().flat_map(|number| number.to_le_bytes()).collect();
        [&kind[..], &(content.len() as u32).to_le_bytes(), &content].concat()
    }

    #[test]
    fn repeats_and_marks_are_found() {
        let parts = [
            b"WAVE".to_vec(),
            part(b"fmt ", &[0x1_0001, 44100, 88200, 0x10_0002]),
            // An odd size, and one byte to make it even.
            b"data\x03\0\0\0abc\0".to_vec(),
            part(b"smpl", &[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 5, 9, 0, 0]),
            part(b"cue ", &[3, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 8]),
        ]
        .concat();
        let file = [b"RIFF", &(parts.len() as u32).to_le_bytes()[..], &parts].concat();
        let sound = Sound::read(&file).unwrap();
        assert_eq!((sound.coding, sound.channels, sound.rate, sound.block), (Coding::Plain(16), 1, 44100, 2));
        assert_eq!((sound.data, sound.repeat, &*sound.marks), (&b"abc"[..], Some([5, 9]), &[4, 8][..]));
        assert!(Sound::read(&file[..file.len() - 1]).is_err());
    }
}
