//! Windows Media Audio 2, the coding of `.xwm` files and voices.
//!
//! The crate `oxideav-wma` reads the bits and turns them into samples. Its own decoder is not used, because it
//! takes 48,000 Hz for 44,100 and 32,000 for 22,050, which gives noise. This drives its parts instead.

use f4_formats::sound::Sound;
use oxideav_wma::{
    bitio::{BitReader, BitstreamEnd},
    header::Version,
    packet::PacketAssembler,
    stream_config::StreamConfig,
    vendor_decode::BlockSynth,
    vendor_frame::FrameParser,
};

use crate::{Error, Result};

/// Other files with this coding say how they use it. Files for `XAudio2` do not, as all use it in one way:
/// loudness is coded by band (1), frames go on in the next packet (2), and they are cut into blocks of
/// different sizes (4), the smallest of which has a 16th of the frame (8 and 16).
const FLAGS: u16 = 1 | 2 | 4 | 8 | 16;

/// Added to all gains, which are in decibels, and taken from the result.
///
/// Below 18, the crate rounds a gain to a power of two and is wrong by up to 4 dB. That is how it understood
/// Microsoft's decoder, but sounds only go on smoothly from one block to the next without that rounding. No
/// gain is below -19.
const GAIN_SHIFT: u8 = 40;

/// Sizes of a frame in samples. Only a sound with next to no bytes per second would have a larger one.
const FRAME_SIZES: [u16; 3] = [512, 1024, 2048];

/// Decodes the samples of each channel.
pub(crate) fn decode(sound: &Sound) -> Result<Vec<Vec<f32>>> {
    let config = configure(sound)?;
    let broken = |packet, source: Box<dyn std::error::Error + Send + Sync>| Error::Packet { packet, source };

    let mut assembler = PacketAssembler::new(&config);
    for (index, packet) in sound.data.chunks(sound.block.into()).enumerate() {
        assembler.push_packet(packet).map_err(|error| broken(index, error.into()))?;
    }
    let stream = assembler.finish();
    let starts: Vec<_> = stream.packets.iter().map(|packet| packet.body_start_bit).collect();
    let mut parser = FrameParser::new(&config, &starts);
    let mut synth = BlockSynth::new(&config);
    let mut reader = stream.reader_at(0);

    let mut channels = vec![Vec::new(); sound.channels.into()];
    let scale = 10_f64.powf(f64::from(GAIN_SHIFT) / -20.0);
    let mut append = |blocks: Vec<Vec<f64>>| {
        for (channel, block) in channels.iter_mut().zip(blocks) {
            channel.extend(block.into_iter().map(|sample| (sample * scale) as f32));
        }
    };
    // How long the end of the last block overlaps with the next.
    let mut overlap = 0;
    for (index, packet) in stream.packets.iter().enumerate() {
        skip_to(&mut reader, packet.frames_start_bit()).map_err(|error| broken(index, error.into()))?;
        for _ in 0..packet.header.frame_count {
            let mut frame = parser.parse_frame(&mut reader).map_err(|error| broken(index, error.into()))?;
            for block in &mut frame.blocks {
                block.total_gain += u32::from(GAIN_SHIFT);
                for gain in block.channels.iter_mut().flat_map(|channel| &mut channel.noise_gains) {
                    *gain += i32::from(GAIN_SHIFT);
                }
                append(synth.block(block));
                overlap = block.next_size.map_or(block.block_size, |next| next.min(block.block_size));
            }
        }
    }
    append(synth.flush());

    // Half a frame of silence comes from the decoder, and one and a half are left from packing.
    let start = 2 * usize::from(config.frame_length);
    for channel in &mut channels {
        // The second half of the last overlap would need the block that does not come.
        channel.truncate(channel.len().saturating_sub(usize::from(overlap / 2)));
        channel.drain(..start.min(channel.len()));
        if !channel.iter().all(|sample| sample.is_finite()) {
            return Err(Error::NotFinite);
        }
    }
    Ok(channels)
}

/// Works out from the header how the bits are arranged.
fn configure(sound: &Sound) -> Result<StreamConfig> {
    let &Sound { channels, rate, bytes_per_second, block, .. } = sound;
    let count @ 1..=2 = channels else { return Err(Error::Channels(channels)) };
    StreamConfig::derive(Version::V2, rate, count as u8, bytes_per_second, block, FLAGS)
        .ok()
        .filter(|config| {
            FRAME_SIZES.contains(&config.frame_length) && u32::from(block) * 8 > config.packet_header_bits()
        })
        .ok_or(Error::Format { rate, bytes_per_second, packet: block })
}

/// Goes on to the first frame that starts in a packet. Packets can end with unused bits.
fn skip_to(reader: &mut BitReader, start: u64) -> Result<(), SkipError> {
    /// More than one call of the reader can take.
    const STEP: u64 = 32;

    let position = reader.position() as u64;
    let mut left = start.checked_sub(position).ok_or(SkipError::Overrun)?;
    while left > 0 {
        let step = left.min(STEP);
        reader.read_bits(step as u8)?;
        left -= step;
    }
    Ok(())
}

#[derive(Debug, thiserror::Error)]
enum SkipError {
    #[error("the frames before it go on for too long")]
    Overrun,
    #[error(transparent)]
    End(#[from] BitstreamEnd),
}
