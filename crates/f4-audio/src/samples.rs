use std::ops::Range;

use f4_formats::sound::{Coding, Sound};

use crate::{Error, Result, packed};

/// A decoded sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Samples {
    rate: u32,
    channels: Vec<Vec<f32>>,
    repeat: Range<usize>,
}

impl Samples {
    /// Decodes all samples of a sound.
    ///
    /// # Errors
    ///
    /// - [`Error::Channels`] or [`Error::Bits`] if the sound has a number of them that is not possible.
    /// - [`Error::Format`], [`Error::Packet`] or [`Error::NotFinite`] if a packed sound is broken.
    pub fn decode(sound: &Sound) -> Result<Self> {
        if sound.channels == 0 {
            return Err(Error::Channels(0));
        }
        let channels = match sound.coding {
            Coding::Plain(bits) => plain(sound.data, sound.channels, bits)?,
            Coding::Packed(_) => packed::decode(sound)?,
        };
        let length = channels.first().map_or(0, Vec::len);
        let repeat = sound
            .repeat
            .map(|[start, end]| start as usize..end as usize)
            .filter(|repeat| !repeat.is_empty() && repeat.end <= length)
            .unwrap_or(0..length);
        Ok(Self { rate: sound.rate, channels, repeat })
    }

    /// How many samples of each channel there are in a second.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// The samples of each channel, from -1 to 1. For stereo, left is first.
    ///
    /// Loud packed sounds go a little beyond. The original cuts that off.
    pub fn channels(&self) -> &[Vec<f32>] {
        &self.channels
    }

    /// How many samples each channel has.
    pub fn len(&self) -> usize {
        self.channels.first().map_or(0, Vec::len)
    }

    /// Whether there are no samples.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The samples that play again and again in a sound that repeats.
    ///
    /// These are the ones between the points for repeating that the file has, or all if it has none that fit.
    /// The file names the last sample that repeats. As in the original, that one is left out.
    pub fn repeat(&self) -> Range<usize> {
        self.repeat.clone()
    }
}

/// How many samples of each channel a file says that it has, without decoding it.
pub fn stated_length(sound: &Sound) -> usize {
    /// Packed sounds count the bytes that they have when unpacked to numbers of 16 bits.
    const UNPACKED_BYTES: usize = 2;

    let (bytes, sample) = match &sound.coding {
        Coding::Plain(_) => (sound.data.len(), usize::from(sound.block)),
        Coding::Packed(packets) => {
            (packets.last().map_or(0, |&end| end as usize), UNPACKED_BYTES * usize::from(sound.channels))
        }
    };
    bytes.checked_div(sample).unwrap_or(0)
}

/// Sorts plain samples by channel. Bytes behind the last whole sample are left out.
fn plain(data: &[u8], channels: u16, bits: u16) -> Result<Vec<Vec<f32>>> {
    Ok(match bits {
        // Only the smallest ones have no sign.
        8 => split(data, channels, |[byte]| (f32::from(byte) - 128.0) / 128.0),
        16 => split(data, channels, |bytes| f32::from(i16::from_le_bytes(bytes)) / -f32::from(i16::MIN)),
        24 => split(data, channels, |[low, middle, high]| from_i32(i32::from_le_bytes([0, low, middle, high]))),
        32 => split(data, channels, |bytes| from_i32(i32::from_le_bytes(bytes))),
        _ => return Err(Error::Bits(bits)),
    })
}

fn from_i32(sample: i32) -> f32 {
    sample as f32 / -(i32::MIN as f32)
}

fn split<const BYTES: usize>(data: &[u8], channels: u16, sample: impl Fn([u8; BYTES]) -> f32) -> Vec<Vec<f32>> {
    let (numbers, _) = data.as_chunks();
    let rows = numbers.chunks_exact(channels.into());
    let mut split: Vec<_> = (0..channels).map(|_| Vec::with_capacity(rows.len())).collect();
    for row in rows {
        for (channel, &bytes) in split.iter_mut().zip(row) {
            channel.push(sample(bytes));
        }
    }
    split
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(bits: u16, channels: u16, data: &[u8]) -> Sound<'_> {
        Sound {
            coding: Coding::Plain(bits),
            channels,
            rate: 48_000,
            bytes_per_second: 48_000 * u32::from(channels * bits / 8),
            block: channels * bits / 8,
            repeat: None,
            marks: Vec::new(),
            data,
        }
    }

    #[test]
    fn plain_samples_of_every_size_go_from_minus_one_to_one() {
        let cases: [(u16, &[u8], [f32; 4]); 4] = [
            (8, &[0, 128, 192, 255], [-1.0, 0.0, 0.5, 127.0 / 128.0]),
            (16, &[0, 0x80, 0, 0, 0, 0x40, 0xff, 0x7f], [-1.0, 0.0, 0.5, 32_767.0 / 32_768.0]),
            (24, &[0, 0, 0x80, 0, 0, 0, 0, 0, 0x40, 0xff, 0xff, 0x7f], [-1.0, 0.0, 0.5, 8_388_607.0 / 8_388_608.0]),
            (32, &[0, 0, 0, 0x80, 0, 0, 0, 0, 0, 0, 0, 0x40, 0, 0, 0, 0xc0], [-1.0, 0.0, 0.5, -0.5]),
        ];
        for (bits, data, expected) in cases {
            let samples = Samples::decode(&sound(bits, 1, data)).unwrap();
            assert_eq!(samples.channels(), [expected], "{bits} bits");
        }
        assert!(matches!(Samples::decode(&sound(12, 1, &[])), Err(Error::Bits(12))));
        assert!(matches!(Samples::decode(&sound(16, 0, &[])), Err(Error::Channels(0))));
    }

    #[test]
    fn channels_are_apart_and_half_a_sample_is_left_out() {
        let data = [0, 0x40, 0, 0xc0, 0, 0x20, 0, 0xe0, 0, 0x10];
        let sound = sound(16, 2, &data);
        let samples = Samples::decode(&sound).unwrap();
        assert_eq!(samples.channels(), [[0.5, 0.25], [-0.5, -0.25]]);
        assert_eq!((samples.len(), stated_length(&sound), samples.rate()), (2, 2, 48_000));
        assert!(!samples.is_empty());
    }

    #[test]
    fn points_for_repeating_leave_out_their_end_and_have_to_fit() {
        let with = |repeat| Samples::decode(&Sound { repeat, ..sound(8, 1, &[128; 4]) }).unwrap().repeat();
        assert_eq!(with(None), 0..4);
        assert_eq!(with(Some([1, 3])), 1..3);
        assert_eq!(with(Some([1, 4])), 1..4);
        assert_eq!(with(Some([0, 5])), 0..4);
        assert_eq!(with(Some([2, 2])), 0..4);
        assert_eq!(with(Some([3, 1])), 0..4);
    }

    #[test]
    fn a_packed_sound_states_its_length_in_bytes_of_16_bits() {
        let packed = |channels, packets| Sound { coding: Coding::Packed(packets), ..sound(16, channels, &[]) };
        assert_eq!(stated_length(&packed(1, vec![28_672, 45_056])), 22_528);
        assert_eq!(stated_length(&packed(2, vec![28_672, 45_056])), 11_264);
        assert_eq!(stated_length(&packed(2, vec![])), 0);
        assert_eq!(stated_length(&packed(0, vec![4])), 0);
    }
}
