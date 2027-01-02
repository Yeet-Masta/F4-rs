//! When which music is played.

use f4_formats::plugin::Tag;

use crate::{FormType, Forms, Link, condition::CountedConditions, record::Field};

/// Music for places or situations.
#[derive(Clone, Debug, PartialEq)]
pub struct MusicType {
    /// Bits for how one track follows another.
    pub flags: u32,
    /// Which one is played if several could be. The least number wins.
    pub priority: u8,
    /// How much quieter other music is meanwhile, in hundredths of a decibel.
    pub ducking: u16,
    /// How long it takes until it is as loud as it should be, in seconds.
    pub fade: f32,
    /// Its tracks.
    pub tracks: Vec<Option<Link<MusicTrack>>>,
}

impl Default for MusicType {
    fn default() -> Self {
        Self { flags: 0, priority: 50, ducking: 0, fade: 0.0, tracks: Vec::new() }
    }
}

impl FormType for MusicType {
    const TAG: Tag = Tag(*b"MUSC");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FNAM" => field.set(&mut self.flags),
            b"PNAM" => {
                // The original only keeps the lowest byte of the first half.
                self.priority = field.number::<u16>().unwrap_or(0) as u8;
                self.ducking = field.number().unwrap_or(0);
            }
            b"WNAM" => field.set(&mut self.fade),
            b"TNAM" => self.tracks = field.links(),
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        forms.keep(&mut self.tracks);
    }
}

/// Something that music is made of.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MusicTrack {
    /// When it can be played.
    pub conditions: CountedConditions,
    /// What it is.
    pub kind: MusicTrackKind,
}

/// What a [`MusicTrack`] is.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum MusicTrackKind {
    /// Nothing.
    #[default]
    None,
    /// A file.
    File(MusicFile),
    /// Other tracks, one of each layer at the same time.
    Palette {
        /// The tracks of each layer.
        layers: [Vec<Link<MusicTrack>>; 3],
        /// How long it is, in seconds.
        duration: f32,
        /// How long it takes until it cannot be heard at the end, in seconds.
        fade_out: f32,
    },
    /// Silence of this many seconds.
    Silence(f32),
}

/// A file with music.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MusicFile {
    /// The file, in the folder for music.
    pub file: Option<String>,
    /// A file that is played at the end, in the folder for music.
    pub finale: Option<String>,
    /// When other music can begin, in seconds and from the first to the last.
    pub cues: Vec<f32>,
    /// What is repeated.
    pub repeated: Option<Repetition>,
}

/// A part of a [`MusicFile`] that is repeated.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Repetition {
    /// Where it begins, in seconds.
    pub begin: f32,
    /// Where it ends, in seconds.
    pub end: f32,
    /// How often it is played.
    pub count: u32,
}

impl FormType for MusicTrack {
    const TAG: Tag = Tag(*b"MUST");

    fn read(&mut self, field: &mut Field<'_>) {
        // The checksums of the names that the original has for the kinds.
        const FILE: u32 = 0x6ed7_e048;
        const PALETTE: u32 = 0x23f6_78c3;
        const SILENCE: u32 = 0xa1a9_c4d5;

        match (&field.tag.0, &mut self.kind) {
            (b"CNAM", MusicTrackKind::None) => {
                self.kind = match field.number() {
                    Some(FILE) => MusicTrackKind::File(MusicFile::default()),
                    Some(PALETTE) => {
                        MusicTrackKind::Palette { layers: Default::default(), duration: 0.0, fade_out: 0.0 }
                    }
                    Some(SILENCE) => MusicTrackKind::Silence(0.0),
                    _ => return field.reject(),
                };
            }
            // The original ignores what comes before the kind.
            (_, MusicTrackKind::None) => {}
            (b"CITC", _) => {
                // Unlike others, music starts over with another number of conditions.
                self.conditions = CountedConditions::default();
                self.conditions.read(field);
            }
            (b"CTDA" | b"CIS1" | b"CIS2", _) => self.conditions.read(field),
            (b"ANAM", MusicTrackKind::File(track)) => track.file = Some(field.text()),
            (b"BNAM", MusicTrackKind::File(track)) => track.finale = Some(field.text()),
            (b"FNAM", MusicTrackKind::File(track)) => {
                track.cues = vec![0.0; field.left() / 4];
                field.set_all(&mut track.cues);
                track.cues.sort_by(f32::total_cmp);
            }
            (b"LNAM", MusicTrackKind::File(track)) => {
                let mut repeated = Repetition::default();
                field.set(&mut repeated.begin);
                field.set(&mut repeated.end);
                field.set(&mut repeated.count);
                track.repeated = Some(repeated);
            }
            (b"SNAM", MusicTrackKind::Palette { layers, .. }) => {
                let mut layer = 0;
                for track in field.links() {
                    match (track, layers.get_mut(layer)) {
                        // An empty one is between two layers.
                        (None, _) => layer += 1,
                        (Some(track), Some(tracks)) => tracks.push(track),
                        // The original writes behind them.
                        (Some(_), None) => return field.reject(),
                    }
                }
            }
            (b"DNAM", MusicTrackKind::Palette { fade_out, .. }) => field.set(fade_out),
            (b"FLTV", MusicTrackKind::Palette { duration, .. } | MusicTrackKind::Silence(duration)) => {
                field.set(duration);
            }
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        if let MusicTrackKind::Palette { layers, duration, fade_out } = &mut self.kind {
            layers.iter_mut().for_each(|layer| layer.retain(|&track| forms.has(track)));
            if *duration < *fade_out {
                *fade_out = *duration;
            }
        }
    }
}
