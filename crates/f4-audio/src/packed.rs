//! Windows Media Audio 2, the coding of `.xwm` files and voices.
//!
//! The crate `oxideav-wma` reads the bits and turns them into samples. Its own decoder is not used, because it
//! takes 48,000 Hz for 44,100 and 32,000 for 22,050, which gives noise. This drives its parts instead.

use std::collections::VecDeque;

use f4_formats::sound::Sound;
use oxideav_wma::{
    bitio::BitReader,
    header::Version,
    packet::{PacketAssembler, PacketHeader},
    stream_config::StreamConfig,
    vendor_decode::BlockSynth,
    vendor_frame::{Envelope, FrameParser, ParsedBlock, ParsedFrame},
};

use crate::{Error, Result};

/// Other files with this coding say how they use it. Files for `XAudio2` do not, as all use it in one way:
/// loudness is coded by band (1), frames go on in the next packet (2), and they are cut into blocks of
/// different sizes (4), the smallest of which has a 16th of the frame (8 and 16).
const FLAGS: u16 = 1 | 2 | 4 | 8 | 16;

/// Added to all gains, which are in decibels, and taken from the result.
///
/// Below 18, the crate rounds a gain to a power of two and is wrong by up to 4 dB. That is how it understood
/// Microsoft's decoder, but sounds only go on smoothly from one block to the next without that rounding. With
/// this, it only happens to noise that cannot be heard.
const GAIN_SHIFT: u8 = 40;

/// Sizes of a frame in samples. Only a sound with next to no bytes per second would have a larger one.
const FRAME_SIZES: [u16; 3] = [512, 1024, 2048];

/// Decodes the samples of each channel.
pub(crate) fn decode(sound: &Sound) -> Result<Vec<Vec<f32>>> {
    let mut decoder = Decoder::new(sound)?;
    let mut channels = vec![Vec::new(); sound.channels.into()];
    while let Some(part) = decoder.next_part(sound.data)? {
        for (channel, part) in channels.iter_mut().zip(part) {
            channel.extend(part);
        }
    }
    Ok(channels)
}

/// How many samples of each channel a sound has. Only its last packets are decoded for that.
pub(crate) fn length(sound: &Sound) -> Result<usize> {
    let mut decoder = Decoder::new(sound)?;
    let mut frames = 0;
    for index in 0..decoder.packets(sound.data) {
        frames += usize::from(decoder.header(index, sound.data)?.frame_count);
    }
    let frame = usize::from(decoder.config.frame_length);
    let mut length = (frames * frame).saturating_sub(2 * frame + left_out(&decoder.config));
    decoder.seek(length, sound.data)?;
    while let Some(part) = decoder.next_part(sound.data)? {
        length += part[0].len();
    }
    Ok(length)
}

/// Decodes a sound packet by packet, so that only a little of it is in memory at a time.
pub(crate) struct Decoder {
    config: StreamConfig,
    channels: usize,
    synth: BlockSynth,
    /// The packet that is read next.
    packet: usize,
    /// Frames of the packet before that were read, but are no samples yet. Most of the time goes into that.
    frames: VecDeque<ParsedFrame>,
    /// How many samples of each channel are left out before the next one that counts.
    skip: usize,
    /// How long the end of the last block overlaps with the next.
    overlap: u16,
    /// Whether a block of each channel can use the loudness of the bands from a block before it.
    knows_bands: Vec<bool>,
    is_finished: bool,
}

impl Decoder {
    /// Begins at the start of a sound.
    pub fn new(sound: &Sound) -> Result<Self> {
        let config = configure(sound)?;
        Ok(Self {
            synth: BlockSynth::new(&config),
            channels: sound.channels.into(),
            packet: 0,
            frames: VecDeque::new(),
            skip: left_out(&config),
            overlap: 0,
            knows_bands: vec![true; sound.channels.into()],
            is_finished: false,
            config,
        })
    }

    /// Goes to a sample of the sound in `data`. All packets have to be looked at, but only the last two or so before
    /// that sample are decoded.
    ///
    /// Then, seldom, a few milliseconds are missing that a sound has if it is decoded from its start: a short block can
    /// use the loudness of bands from hundreds of packets before.
    pub fn seek(&mut self, sample: usize, data: &[u8]) -> Result<()> {
        let length = usize::from(self.config.frame_length);
        let wanted = sample + left_out(&self.config);
        // The start of a frame overlaps with the one before.
        let first_frame = (wanted / length).saturating_sub(1);
        let (mut packet, mut before) = (0, 0);
        let mut frames = 0;
        for index in 0..self.packets(data) {
            if frames > first_frame {
                break;
            }
            let count = self.header(index, data)?.frame_count;
            if count > 0 {
                (packet, before) = (index, frames);
            }
            frames += usize::from(count);
        }
        self.synth = BlockSynth::new(&self.config);
        self.packet = packet;
        self.frames.clear();
        self.skip = wanted - before * length;
        self.overlap = 0;
        self.knows_bands.fill(false);
        self.is_finished = false;
        Ok(())
    }

    /// Decodes the next samples of each channel, or gives nothing at the end.
    pub fn next_part(&mut self, data: &[u8]) -> Result<Option<Vec<Vec<f32>>>> {
        if self.is_finished {
            return Ok(None);
        }
        while self.frames.is_empty() && self.packet < self.packets(data) {
            self.read_packet(data)?;
            self.packet += 1;
        }
        let mut part = vec![Vec::new(); self.channels];
        if let Some(mut frame) = self.frames.pop_front() {
            for block in &mut frame.blocks {
                raise_gains(block);
                self.silence_unknown(block);
                append(&mut part, self.synth.block(block));
                self.overlap = block.next_size.map_or(block.block_size, |next| next.min(block.block_size));
            }
        } else {
            self.is_finished = true;
            append(&mut part, self.synth.flush());
            // The second half of the last overlap would need the block that does not come.
            let end = part[0].len().saturating_sub(usize::from(self.overlap / 2));
            part.iter_mut().for_each(|channel| channel.truncate(end));
        }
        let skipped = self.skip.min(part[0].len());
        self.skip -= skipped;
        for channel in &mut part {
            channel.drain(..skipped);
            if !channel.iter().all(|sample| sample.is_finite()) {
                return Err(Error::NotFinite);
            }
        }
        Ok(Some(part))
    }

    /// Silences channels that need the loudness of bands from before the packet where decoding began. Without it, the
    /// crate would make all bands as loud as the loudest.
    fn silence_unknown(&mut self, block: &mut ParsedBlock) {
        for (channel, knows_bands) in block.channels.iter_mut().zip(&mut self.knows_bands) {
            match channel.envelope {
                Some(Envelope::Exponents(_) | Envelope::LspIndices(_)) => *knows_bands = true,
                Some(Envelope::Reused) if !*knows_bands => channel.coded = false,
                Some(Envelope::Reused) | None => {}
            }
        }
    }

    /// Reads the frames that begin in the next packet.
    fn read_packet(&mut self, data: &[u8]) -> Result<()> {
        let count = self.header(self.packet, data)?.frame_count;
        if count == 0 {
            return Ok(());
        }
        // The last frame ends in the next packet, which says where.
        let mut assembler = PacketAssembler::new(&self.config);
        let mut push =
            |index| assembler.push_packet(packet(index, data, &self.config)).map_err(|error| broken(index, error));
        let first = push(self.packet)?;
        let next = self.packet + 1;
        let end = if next < self.packets(data) { Some(push(next)?.frames_start_bit()) } else { None };

        let mut reader = assembler.reader_at(first.frames_start_bit());
        // Frames depend on those before only inside a packet.
        let mut parser = FrameParser::new(&self.config, &[0]);
        for _ in 0..count {
            let frame = parser.parse_frame(&mut reader).map_err(|error| broken(self.packet, error))?;
            self.frames.push_back(frame);
        }
        // Packets can end with unused bits.
        if end.is_some_and(|end| reader.position() as u64 > end) {
            return Err(broken(next, Overrun));
        }
        Ok(())
    }

    fn packets(&self, data: &[u8]) -> usize {
        data.len().div_ceil(self.config.block_align.into())
    }

    fn header(&self, index: usize, data: &[u8]) -> Result<PacketHeader> {
        PacketHeader::parse(&self.config, &mut BitReader::new(packet(index, data, &self.config)))
            .map_err(|error| broken(index, error))
    }
}

/// The bytes of a packet. The last one may be too short.
fn packet<'a>(index: usize, data: &'a [u8], config: &StreamConfig) -> &'a [u8] {
    let size = usize::from(config.block_align);
    &data[index * size..data.len().min((index + 1) * size)]
}

/// How many samples at the start are not part of the sound. Half a frame of silence comes from the decoder, and one
/// and a half are left from packing.
fn left_out(config: &StreamConfig) -> usize {
    2 * usize::from(config.frame_length)
}

fn append(channels: &mut [Vec<f32>], blocks: Vec<Vec<f64>>) {
    let scale = 10_f64.powf(f64::from(GAIN_SHIFT) / -20.0);
    for (channel, block) in channels.iter_mut().zip(blocks) {
        channel.extend(block.into_iter().map(|sample| (sample * scale) as f32));
    }
}

fn broken(packet: usize, source: impl std::error::Error + Send + Sync + 'static) -> Error {
    Error::Packet { packet, source: Box::new(source) }
}

/// The frames of one packet go on where those of the next begin.
#[derive(Debug, thiserror::Error)]
#[error("the frames before it go on for too long")]
struct Overrun;

/// Makes a block louder by [`GAIN_SHIFT`].
fn raise_gains(block: &mut ParsedBlock) {
    block.total_gain += u32::from(GAIN_SHIFT);
    for gain in block.channels.iter_mut().flat_map(|channel| &mut channel.noise_gains) {
        *gain += i32::from(GAIN_SHIFT);
    }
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

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use f4_formats::sound::Coding;

    use super::*;

    const PACKET: u16 = 1487;
    const FRAME: usize = 2048;

    fn voice(data: &[u8]) -> Sound<'_> {
        Sound {
            coding: Coding::Packed(Vec::new()),
            channels: 1,
            rate: 44_100,
            bytes_per_second: 4_000,
            block: PACKET,
            repeat: None,
            marks: Vec::new(),
            data,
        }
    }

    /// Fills a packet with the digits in `bits`, and zeros behind them.
    fn packet(bits: &str) -> Vec<u8> {
        let mut packet = vec![0; PACKET.into()];
        for (index, _) in
            bits.bytes().filter(|digit| digit.is_ascii_digit()).enumerate().filter(|(_, bit)| *bit == b'1')
        {
            packet[index / 8] |= 0x80 >> (index % 8);
        }
        packet
    }

    /// Decodes a sound that has to be silent, and gives the length of each channel.
    fn silence(sound: &Sound) -> Vec<usize> {
        let channels = decode(sound).unwrap();
        assert!(channels.iter().flatten().all(|&sample| sample == 0.0));
        channels.iter().map(Vec::len).collect()
    }

    #[test]
    fn silence_has_the_length_of_its_frames_without_the_start() {
        // Number of the packet, five frames, no bits from before. Then all frames are zeros.
        assert_eq!(silence(&voice(&packet("0000 0101 000000000000"))), [3 * FRAME]);
        // In two packets, of which the first has unused bits.
        let two = [packet("0000 0011 000000000000"), packet("0001 0010 000000000000")].concat();
        assert_eq!(silence(&voice(&two)), [3 * FRAME]);
        // The first frame says how long the blocks before, in and after it are, the others only the last. That
        // after the third would have 512 samples. So the third is ready up to 256 samples before its end.
        let ready = 3 * FRAME - 3 * FRAME / 2 - 256;
        let shorter = packet("0000 0011 000000000000  000 000 000 0  000 0  010 0");
        assert_eq!(silence(&voice(&shorter)), [ready]);
        // Stereo has one bit in a frame for each channel and one for how they belong together. With fewer
        // bytes for each channel than a voice, the lengths still have three bits.
        let shorter = packet("0000 0011 000000000000  000 000 000 000  000 000  010 000");
        let stereo = Sound { channels: 2, bytes_per_second: 6_000, ..voice(&shorter) };
        assert_eq!(silence(&stereo), [ready; 2]);
        // Less than what is left out at the start.
        assert_eq!(silence(&voice(&packet("0000 0001 000000000000"))), [0]);
        assert_eq!(silence(&voice(&[])), [0]);
    }

    /// A wave of half a turn in a block, once as loud as most sounds are and once as quiet as the crate gets wrong.
    #[test]
    fn a_wave_is_as_loud_as_its_gain_says() {
        for (gain_bits, gain) in [("0111111", 64.0), ("0001001", 10.0)] {
            let loudness = "0".repeat(25); // The same for each of the 25 bands.
            let first_is_one = "00 1";
            let end = "011110110";
            let data = packet(&format!(
                "0000 0100 000000000000  000 000 000 0  000 0  000 1 {gain_bits} {loudness} {first_is_one} {end}  000 0"
            ));
            let [samples] = &decode(&voice(&data)).unwrap()[..] else { panic!("one channel") };
            assert_eq!(samples.len(), 2 * FRAME);
            // In the middle of the third frame, no other block is heard.
            let turn: f64 = (1.5 * FRAME as f64 + 0.5) * 0.5 / FRAME as f64;
            let expected = -2.0 / FRAME as f64 * 10_f64.powf(gain / 20.0) / 32_768.0 * (turn * PI).cos();
            let sample = f64::from(samples[FRAME]);
            assert!((sample / expected - 1.0).abs() < 1e-5, "{sample:e}, not {expected:e}");
        }
    }

    #[test]
    fn a_block_is_silent_if_what_it_needs_was_not_decoded() {
        let loudness = "0".repeat(25);
        let end = "011110110";
        let wave =
            packet(&format!("0000 0011 000000000000  000 000 000 0  000 1 0111111 {loudness} 00 1 {end}  000 0"));
        // The second frame has two blocks. The first has a wave too, with the loudness of the bands from the packet before.
        let same_bands =
            packet(&format!("0001 0011 000000000000  000 000 001 0  001 1 0111111 0 00 1 {end}  000 0  000 0"));
        let data = [wave, same_bands].concat();
        let sound = voice(&data);

        let all = decode(&sound).unwrap().remove(0);
        let place = 3 * FRAME - 1;
        assert!(all[place..].iter().any(|&sample| sample != 0.0));
        let mut decoder = Decoder::new(&sound).unwrap();
        decoder.seek(place, &data).unwrap();
        let mut rest = Vec::new();
        while let Some(part) = decoder.next_part(&data).unwrap() {
            rest.extend_from_slice(&part[0]);
        }
        assert_eq!(rest, vec![0.0; all.len() - place]);
    }

    /// With few bytes per second, a band of high sound can be noise of which only the loudness is known.
    #[test]
    fn noise_is_as_loud_as_its_gain_says() {
        for (gain_bits, gain) in [("1010011", 64.0), ("0011011", 8.0)] {
            // Of the four bands that can be noise, the third is, from 12,000 to 15,500 Hz. Nothing else is heard.
            let gains = format!("0000000 0010 {gain_bits}");
            let loudness = "0".repeat(25);
            let end = "111101";
            let data =
                packet(&format!("0000 0100 00000000000  000 000 000 0  000 0  000 1 {gains} {loudness} {end}  000 0"));
            let sound = Sound { bytes_per_second: 2_500, ..voice(&data) };
            let [samples] = &decode(&sound).unwrap()[..] else { panic!("one channel") };
            // Each wave has half the energy of its largest sample, and the window lets half of two frames through.
            let waves = (15_500.0 - 12_000.0) / 44_100.0 * 2.0 * FRAME as f64;
            let largest = 2.0 / FRAME as f64 * 10_f64.powf(gain / 20.0) / 32_768.0;
            let expected = (waves * largest.powi(2) / 2.0 * FRAME as f64).sqrt();
            let heard = samples.iter().map(|&sample| f64::from(sample).powi(2)).sum::<f64>().sqrt();
            assert!((heard / expected - 1.0).abs() < 0.15, "{heard:e}, not {expected:e}");
        }
    }

    #[test]
    fn broken_sounds_are_errors() {
        let error = |sound: &Sound| decode(sound).unwrap_err();
        // No block can be a 32nd of a frame.
        let size = packet("0000 0011 000000000000  000 101 000 0");
        assert!(matches!(error(&voice(&size)), Error::Packet { packet: 0, .. }));
        // The sound ends inside its second packet, and inside a frame.
        let silence = packet("0000 0011 000000000000");
        let short = [&silence[..], &silence[..9]].concat();
        assert!(matches!(error(&voice(&short)), Error::Packet { packet: 1, .. }));
        // The second packet says that its first frame starts at once, when one from before still goes on: its
        // gain is 127 and more for 1,700 steps of 7 bits.
        let long =
            [packet(&format!("0000 0001 000000000000  000 000 000 {}", "1".repeat(11_867))), packet("1")].concat();
        assert!(matches!(error(&voice(&long)), Error::Packet { packet: 1, .. }));
    }

    #[test]
    fn headers_without_sense_are_errors() {
        let header = |change: fn(&mut Sound)| {
            let mut sound = voice(&[0; 64]);
            change(&mut sound);
            decode(&sound).unwrap_err()
        };
        assert!(matches!(header(|sound| sound.channels = 3), Error::Channels(3)));
        assert!(matches!(header(|sound| sound.rate = 0), Error::Format { rate: 0, .. }));
        assert!(matches!(header(|sound| sound.rate = 96_000), Error::Format { rate: 96_000, .. }));
        assert!(matches!(header(|sound| sound.bytes_per_second = 0), Error::Format { bytes_per_second: 0, .. }));
        assert!(matches!(header(|sound| sound.bytes_per_second = 1), Error::Format { bytes_per_second: 1, .. }));
        assert!(matches!(header(|sound| sound.block = 0), Error::Format { packet: 0, .. }));
        assert!(matches!(header(|sound| sound.block = 2), Error::Format { packet: 2, .. }));
    }
}
