/// Why a sound could not be decoded or played.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Plain samples are numbers of 8, 16, 24 or 32 bits.
    #[error("samples of {0} bits are not known")]
    Bits(u16),
    /// A sound without channels, or a packed one with more than two.
    #[error("the sound has {0} channels")]
    Channels(u16),
    /// The header of a packed sound describes something that does not exist.
    #[error("no packed sound has {rate} Hz, {bytes_per_second} bytes per second and packets of {packet} bytes")]
    Format {
        /// Samples in a second.
        rate: u32,
        /// Bytes in a second.
        bytes_per_second: u32,
        /// Bytes in a packet.
        packet: u16,
    },
    /// The packed samples are broken.
    #[error("packet {packet} of the sound is broken")]
    Packet {
        /// Which one, counted from 0.
        packet: usize,
        /// What the decoder found.
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    /// The sound decodes to something that is not a number.
    #[error("the sound has samples that are not numbers")]
    NotFinite,
    /// No sound can be played with so few or so many samples in a second.
    #[error("the sound has {0} samples in a second")]
    Rate(u32),
    /// The system does not play sounds.
    #[error("no sound can be played")]
    Output(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// The result of decoding a sound.
pub type Result<T, E = Error> = std::result::Result<T, E>;
