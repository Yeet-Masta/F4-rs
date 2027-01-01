//! Plays samples on the loudspeakers of the computer.
//!
//! On Linux they go to `PulseAudio` or `PipeWire`, in a protocol that both understand. So no C library is needed, as it
//! would be for the sound devices of the system themselves.

use crate::{Result, Speakers};

/// Makes the samples that are played next, as [`Mixer::render`](crate::Mixer::render) does. Another thread calls it.
pub type Source = Box<dyn FnMut(&mut [f32]) + Send>;

/// Something that plays samples.
pub trait Output {
    /// The loudspeakers that there are.
    fn speakers(&self) -> Speakers;

    /// Asks a source for samples at [`RATE`](crate::RATE) again and again and plays them, until this is dropped. It
    /// takes the place of the source before.
    ///
    /// # Errors
    ///
    /// [`Error::Output`](crate::Error::Output) if the system refuses.
    fn play(&mut self, source: Source) -> Result<()>;
}

/// The loudspeakers that the system uses.
///
/// # Errors
///
/// [`Error::Output`](crate::Error::Output) if there are none.
pub fn open() -> Result<Box<dyn Output>> {
    Ok(Box::new(system::System::open()?))
}

#[cfg(unix)]
mod system {
    use futures_executor::block_on;
    use pulseaudio::{
        AsPlaybackSource, Client, ClientError, PlaybackStream,
        protocol::{
            ChannelMap, ChannelPosition, DEFAULT_SINK, PlaybackStreamParams, SampleFormat, SampleSpec,
            stream::{BufferAttr, StreamFlags},
        },
    };

    use super::{Output, Source};
    use crate::{Error, RATE, Result, Speakers};

    const SAMPLE_SIZE: usize = size_of::<f32>();

    /// The server for sounds.
    pub struct System {
        client: Client,
        speakers: Speakers,
        stream: Option<PlaybackStream>,
    }

    impl From<ClientError> for Error {
        fn from(error: ClientError) -> Self {
            Self::Output(Box::new(error))
        }
    }

    impl System {
        pub fn open() -> Result<Self> {
            let client = Client::from_env(c"Fallout 4")?;
            let sink = block_on(client.sink_info_by_name(DEFAULT_SINK.to_owned()))?;
            // The server puts stereo on loudspeakers that we do not know.
            let speakers = Speakers::with_count(sink.channel_map.num_channels().into()).unwrap_or_default();
            Ok(Self { client, speakers, stream: None })
        }
    }

    impl Output for System {
        fn speakers(&self) -> Speakers {
            self.speakers
        }

        fn play(&mut self, mut source: Source) -> Result<()> {
            /// How long samples wait until they are heard, in milliseconds.
            const LATENCY: u32 = 40;

            self.stream = None;
            let channels = self.speakers.count();
            let second = RATE * (channels * SAMPLE_SIZE) as u32;
            let parameters = PlaybackStreamParams {
                sample_spec: SampleSpec {
                    format: SampleFormat::Float32Le,
                    channels: channels as u8,
                    sample_rate: RATE,
                },
                channel_map: ChannelMap::new(positions(self.speakers).iter().copied()),
                sink_name: Some(DEFAULT_SINK.to_owned()),
                buffer_attr: BufferAttr { target_length: second / 1000 * LATENCY, ..BufferAttr::default() },
                flags: StreamFlags { adjust_latency: true, ..StreamFlags::default() },
                ..PlaybackStreamParams::default()
            };
            let mut samples = Vec::new();
            let fill = move |bytes: &mut [u8]| {
                let (places, _) = bytes.as_chunks_mut::<SAMPLE_SIZE>();
                samples.resize(places.len(), 0.0);
                source(&mut samples);
                for (place, sample) in places.iter_mut().zip(&samples) {
                    *place = sample.to_le_bytes();
                }
                places.len() * SAMPLE_SIZE
            };
            let stream = block_on(self.client.create_playback_stream(parameters, fill.as_playback_source()))?;
            self.stream = Some(stream);
            Ok(())
        }
    }

    fn positions(speakers: Speakers) -> &'static [ChannelPosition] {
        use ChannelPosition::{
            FrontCenter, FrontLeft, FrontRight, Lfe, Mono, RearLeft, RearRight, SideLeft, SideRight,
        };
        match speakers {
            Speakers::Mono => &[Mono],
            Speakers::Stereo => &[FrontLeft, FrontRight],
            Speakers::Quad => &[FrontLeft, FrontRight, RearLeft, RearRight],
            Speakers::FivePointOne => &[FrontLeft, FrontRight, FrontCenter, Lfe, SideLeft, SideRight],
            Speakers::SevenPointOne => {
                &[FrontLeft, FrontRight, FrontCenter, Lfe, RearLeft, RearRight, SideLeft, SideRight]
            }
        }
    }
}

#[cfg(windows)]
mod system {
    use cpal::{
        BufferSize, Device, Stream, StreamConfig,
        traits::{DeviceTrait, HostTrait, StreamTrait},
    };

    use super::{Output, Source};
    use crate::{Error, RATE, Result, Speakers};

    /// The device that Windows uses.
    pub struct System {
        device: Device,
        speakers: Speakers,
        stream: Option<Stream>,
    }

    impl From<cpal::Error> for Error {
        fn from(error: cpal::Error) -> Self {
            Self::Output(Box::new(error))
        }
    }

    impl System {
        pub fn open() -> Result<Self> {
            let device = cpal::default_host()
                .default_output_device()
                .ok_or_else(|| Error::Output("there is no device for sounds".into()))?;
            let channels = device.default_output_config()?.channels();
            Ok(Self { device, speakers: Speakers::with_count(channels.into()).unwrap_or_default(), stream: None })
        }
    }

    impl Output for System {
        fn speakers(&self) -> Speakers {
            self.speakers
        }

        fn play(&mut self, mut source: Source) -> Result<()> {
            self.stream = None;
            let config = StreamConfig {
                channels: self.speakers.count() as u16,
                sample_rate: RATE,
                buffer_size: BufferSize::Default,
            };
            let stream = self.device.build_output_stream(
                config,
                move |samples: &mut [f32], _| source(samples),
                // If the device is gone, nobody asks for samples any more.
                |_| {},
                None,
            )?;
            stream.play()?;
            self.stream = Some(stream);
            Ok(())
        }
    }
}
