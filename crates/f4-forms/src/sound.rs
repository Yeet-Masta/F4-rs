//! What can be heard.

use f4_formats::plugin::Tag;

use crate::{FormType, Forms, Link, acoustics::EffectChain, condition::Conditions, keyword::Keyword, record::Field};

/// How far others hear something. A setting has the distance for each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SoundLevel {
    /// Loud, such as a gun.
    Loud,
    /// As loud as most things.
    #[default]
    Normal,
    /// Nobody hears it.
    Silent,
    /// Even louder.
    VeryLoud,
    /// Quiet.
    Quiet,
}

impl From<u32> for SoundLevel {
    /// For numbers that mean nothing, the original has a distance of 0.
    fn from(number: u32) -> Self {
        match number {
            0 => Self::Loud,
            1 => Self::Normal,
            3 => Self::VeryLoud,
            4 => Self::Quiet,
            _ => Self::Silent,
        }
    }
}

/// Something that can be heard, by what plays it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    /// Whose volume it has.
    pub category: Option<Link<SoundCategory>>,
    /// A number that sounds share which can stand in for each other. 0 means that none can.
    pub alternates: u32,
    /// What is heard.
    pub kind: SoundKind,
}

/// What a [`Sound`] is made of.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SoundKind {
    /// Nothing.
    #[default]
    None,
    /// Files, one of which is played.
    Files(SoundFiles),
    /// Other sounds, all at the same time. None is there twice.
    Together(Vec<Link<Sound>>),
    /// The noise of an automatic weapon.
    Automatic(AutomaticSound),
}

/// Files, one of which is played.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundFiles {
    /// The files, in the folder `Sound`.
    pub files: Vec<String>,
    /// When it can be heard.
    pub conditions: Conditions,
    /// How it gets to the loudspeakers.
    pub output: Option<Link<SoundOutput>>,
    /// See [`SoundFiles::LOOPS`]. Of the other bits, 16 to 23 say how much quieter it makes other sounds, and 24 to
    /// 27 and 28 to 31 how much the small and the big motor of a controller move.
    pub flags: u32,
    /// How much higher it is.
    pub pitch: i8,
    /// How much `pitch` differs from time to time.
    pub pitch_variance: u8,
    /// Which sounds are left out if there are too many.
    pub priority: u8,
    /// How much `attenuation` differs from time to time.
    pub attenuation_variance: u8,
    /// How much quieter it is, in hundredths of a decibel.
    pub attenuation: u16,
}

impl SoundFiles {
    /// The bits of one that begins again at its end. Which of them is set says how it ends.
    pub const LOOPS: u32 = 0x3800;
}

impl Default for SoundFiles {
    fn default() -> Self {
        Self {
            files: Vec::new(),
            conditions: Conditions::default(),
            output: None,
            flags: 0,
            pitch: 0,
            pitch_variance: 0,
            priority: 128,
            attenuation_variance: 0,
            attenuation: 0,
        }
    }
}

/// The noise of an automatic weapon, which depends on how fast it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AutomaticSound {
    /// The sound of a single shot.
    pub shot: Option<Link<Sound>>,
    /// Files for how fast it is, as shots in a minute. They are in the folder `Sound`.
    pub rates: Vec<(u32, String)>,
    /// Whether the last of `rates` is read.
    is_open: bool,
}

impl Sound {
    /// The checksum of `BGSStandardSoundDef`, the name of the class in the original.
    const FILES: u32 = 0x1EEF_540A;
    /// The checksum of `BGSCompoundSoundDef`.
    const TOGETHER: u32 = 0x5465_1A43;
    /// The checksum of `BGSAutoWeaponSoundDef`.
    const AUTOMATIC: u32 = 0xED15_7AE3;
}

impl FormType for Sound {
    const TAG: Tag = Tag(*b"SNDR");

    fn read(&mut self, field: &mut Field<'_>) {
        match (&mut self.kind, &field.tag.0) {
            // The original reads nothing before it knows the kind.
            (SoundKind::None, b"CNAM") => {
                self.kind = match field.number().unwrap_or(0) {
                    Self::FILES => SoundKind::Files(SoundFiles::default()),
                    Self::TOGETHER => SoundKind::Together(Vec::new()),
                    Self::AUTOMATIC => SoundKind::Automatic(AutomaticSound::default()),
                    _ => SoundKind::None,
                }
            }
            (SoundKind::None, _) => {}
            // All between the start and the end of a rate belongs to it.
            (SoundKind::Automatic(sound @ AutomaticSound { is_open: true, .. }), _) => sound.read(field),
            (_, b"GNAM") => self.category = field.link(),
            (_, b"SNAM") => self.alternates = field.number().unwrap_or(self.alternates),
            (SoundKind::Files(sound), _) => sound.read(field),
            (SoundKind::Together(sounds), b"DNAM") => {
                if let Some(sound) = field.link().filter(|sound| !sounds.contains(sound)) {
                    sounds.push(sound);
                }
            }
            (SoundKind::Together(_), _) => {}
            (SoundKind::Automatic(sound), _) => sound.read(field),
        }
        // The original does nothing with it any more.
        if field.tag.0 == *b"NNAM" {
            field.skip();
        }
    }

    fn finish(&mut self, _: u32) {
        if let SoundKind::Automatic(AutomaticSound { rates, .. }) = &mut self.kind {
            rates.retain(|(rate, file)| *rate > 0 && !file.is_empty());
        }
    }

    fn link(&mut self, forms: &Forms) {
        if let SoundKind::Together(sounds) = &mut self.kind {
            // Those in the world do not count here.
            sounds.retain(|&sound| forms.has(sound));
        }
    }
}

impl SoundFiles {
    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"ANAM" => self.files.push(field.text()),
            b"LNAM" => field.set(&mut self.flags),
            b"FNAM" => {
                field.set(&mut self.flags);
                // Where bits of this older field are now.
                for (old, new) in [(4, 11), (25, 12), (26, 13)] {
                    if self.flags & 1 << old != 0 {
                        self.flags = self.flags & !(1 << old) | 1 << new;
                    }
                }
            }
            b"BNAM" => {
                field.set(&mut self.pitch);
                field.set(&mut self.pitch_variance);
                field.set(&mut self.priority);
                field.set(&mut self.attenuation_variance);
                field.set(&mut self.attenuation);
            }
            b"ONAM" => self.output = field.link(),
            _ => self.conditions.read(field),
        }
    }
}

impl AutomaticSound {
    fn read(&mut self, field: &mut Field<'_>) {
        match (&field.tag.0, self.rates.last_mut()) {
            (b"ITMS", _) if !self.is_open => {
                field.skip();
                self.rates.push((0, String::new()));
                self.is_open = true;
            }
            (b"ITME", _) => {
                field.skip();
                self.is_open = false;
            }
            (b"INTV", Some((rate, _))) if self.is_open => field.set(rate),
            (b"FNAM", Some((_, file))) if self.is_open => *file = field.text(),
            // How many there are, which the fields after it show too.
            (b"ITMC", _) => field.skip(),
            (b"BNAM", _) if !self.is_open => self.shot = field.link(),
            _ => {}
        }
    }
}

/// Sounds with a volume of their own.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundCategory {
    /// The name that players see in the settings.
    pub title: Option<String>,
    /// See the constants.
    pub flags: u32,
    /// The category that this one is a part of.
    pub parent: Option<Link<SoundCategory>>,
    /// The category whose control in the settings changes this one.
    pub slider: Option<Link<SoundCategory>>,
    /// The volume, from 0 to 65535.
    pub volume: u16,
    /// Where the control in the settings is at first, from 0 to 65535.
    pub default_slider: u16,
    /// The factor for the volume while other sounds make it as quiet as they can.
    pub compressed_volume: f32,
    /// How slow it is at least when time goes by slowly.
    pub least_speed: f32,
}

impl SoundCategory {
    /// The flag of one that cannot be heard under water.
    pub const MUTE_UNDER_WATER: u32 = 1;
    /// The flag of one with a control in the settings.
    pub const IS_IN_MENU: u32 = 1 << 1;
    /// The flag of one that is as fast as ever when time goes by slowly.
    pub const KEEPS_SPEED: u32 = 1 << 2;
    /// The flag of one that stops while there is a menu.
    pub const STOPS_IN_MENUS: u32 = 1 << 3;
    /// The flag of one that fades out while there is a menu.
    pub const FADES_IN_MENUS: u32 = 1 << 4;
    /// The flag of one whose sounds always have their own [`SoundOutput`].
    pub const KEEPS_OUTPUT: u32 = 1 << 5;
    /// The flag of one that stops while there is the first menu.
    pub const STOPS_IN_START_MENU: u32 = 1 << 6;
}

impl Default for SoundCategory {
    fn default() -> Self {
        Self {
            title: None,
            flags: 0,
            parent: None,
            slider: None,
            volume: u16::MAX,
            default_slider: u16::MAX,
            compressed_volume: 1.0,
            least_speed: 0.1,
        }
    }
}

impl FormType for SoundCategory {
    const TAG: Tag = Tag(*b"SNCT");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"FNAM" => field.set(&mut self.flags),
            b"PNAM" => self.parent = field.link(),
            b"ONAM" => self.slider = field.link(),
            b"VNAM" => field.set(&mut self.volume),
            b"SNAM" => {
                // The volume in old records, from 0 to 1. Too large numbers give 0, as in the original.
                let volume = field.number().unwrap_or(0.0) * f32::from(u16::MAX);
                self.volume = i64::try_from(volume as i128).unwrap_or(0) as u16;
            }
            b"UNAM" => field.set(&mut self.default_slider),
            b"CNAM" => field.set(&mut self.compressed_volume),
            b"MNAM" => field.set(&mut self.least_speed),
            _ => {}
        }
    }
}

/// How sounds get to the loudspeakers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoundOutput {
    /// See the constants.
    pub flags: u32,
    /// How much of it echoes, in percent.
    pub reverb: u8,
    /// How it is put on the loudspeakers, as a number: 0 for what two ears would hear, and 1 for `speakers`.
    pub mode: u32,
    /// How loud each of eight loudspeakers is, in percent: for a sound with one channel, and for the left and the
    /// right channel of one with two.
    pub speakers: Option<[[u8; 8]; 3]>,
    /// How much quieter it is, in hundredths of a decibel.
    pub attenuation: u16,
    /// How loud it is far away.
    pub distance: Option<DistanceCurve>,
    /// What changes it before.
    pub effects: Option<Link<EffectChain>>,
}

/// How loud a sound is far away.
#[derive(Clone, Debug, PartialEq)]
pub struct DistanceCurve {
    /// Where it begins to be heard, and where it is as loud as it gets.
    pub fade_in: [f32; 2],
    /// Where it begins to get quieter, and where it is not heard any more.
    pub fade_out: [f32; 2],
    /// How loud it is at four places in `fade_in`, in percent.
    pub fade_in_curve: [u8; 4],
    /// How loud it is at four places in `fade_out`, in percent.
    pub fade_out_curve: [u8; 4],
}

impl SoundOutput {
    /// The flag of one that is quieter far away.
    pub const DEPENDS_ON_DISTANCE: u32 = 1;
    /// The flag of one that is higher when it comes near.
    pub const HAS_DOPPLER: u32 = 1 << 2;
    /// The flag of one that is heard later far away.
    pub const IS_DELAYED: u32 = 1 << 3;
    /// The flag of one that is played by the controller if that can.
    pub const USES_CONTROLLER: u32 = 1 << 5;
}

impl FormType for SoundOutput {
    const TAG: Tag = Tag(*b"SOPM");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"NAM1" | b"FNAM" => {
                let [flags @ .., reverb] = field.number().unwrap_or([0; 4]);
                self.flags = u32::from_le_bytes([flags[0], flags[1], flags[2], 0]);
                // The older field has none.
                self.reverb = if field.tag.0 == *b"FNAM" { 50 } else { reverb };
            }
            b"MNAM" => self.mode = field.number().unwrap_or(0),
            b"VNAM" => field.set(&mut self.attenuation),
            b"ENAM" => self.effects = field.link(),
            b"ONAM" => self.speakers = field.number(),
            b"ATTN" => {
                let [fade_in, fade_out] = field.number().unwrap_or_default();
                let [fade_in_curve, fade_out_curve] = field.number().unwrap_or_default();
                self.distance = Some(DistanceCurve { fade_in, fade_out, fade_in_curve, fade_out_curve });
            }
            _ => {}
        }
    }
}

/// A sound that can be put into the world.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlacedSound {
    /// The sound.
    pub sound: Option<Link<Sound>>,
    /// The least and the longest time in seconds until it is heard again.
    pub delays: [f32; 2],
    /// Whether it can begin again before it ends.
    pub can_overlap: bool,
}

impl FormType for PlacedSound {
    const TAG: Tag = Tag(*b"SOUN");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"SDSC" => self.sound = field.link(),
            b"REPT" => {
                field.set_all(&mut self.delays);
                if field.version >= 113 {
                    field.set_bool(&mut self.can_overlap);
                }
            }
            _ => {}
        }
    }
}

/// Sounds of weapons with some labels.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundMapping {
    /// The labels. None is there twice.
    pub keywords: Vec<Option<Link<Keyword>>>,
    /// The sound.
    pub sound: Option<Link<Sound>>,
    /// What is heard after it outside.
    pub outdoor_tail: Option<Link<Sound>>,
    /// What is heard after it inside, by the kind of echo of the place.
    pub indoor_tails: Vec<(u32, Option<Link<Sound>>)>,
    /// The sound in V.A.T.S.
    pub vats_sound: Option<Link<Sound>>,
    /// How slow the time must be for `vats_sound`.
    pub vats_threshold: f32,
}

impl Default for SoundMapping {
    fn default() -> Self {
        Self {
            keywords: Vec::new(),
            sound: None,
            outdoor_tail: None,
            indoor_tails: Vec::new(),
            vats_sound: None,
            // What the setting `fDefaultVATSDescriptorThreshold` says if no file changes it.
            vats_threshold: 0.3,
        }
    }
}

impl FormType for SoundMapping {
    const TAG: Tag = Tag(*b"KSSM");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"KNAM" => {
                let keyword = field.link();
                if !self.keywords.contains(&keyword) {
                    self.keywords.push(keyword);
                }
            }
            b"DNAM" => self.sound = field.link(),
            b"ENAM" => self.outdoor_tail = field.link(),
            b"VNAM" => self.vats_sound = field.link(),
            b"TNAM" => field.set(&mut self.vats_threshold),
            b"RNAM" => {
                let (kind, sound) = (field.number().unwrap_or(0), field.link());
                match self.indoor_tails.iter_mut().find(|(other, _)| *other == kind) {
                    Some((_, old)) => *old = sound,
                    None => self.indoor_tails.push((kind, sound)),
                }
            }
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        for sound in [&mut self.sound, &mut self.outdoor_tail, &mut self.vats_sound] {
            forms.link_sound(sound);
        }
        // The original has the other two for kinds of keywords.
        let types = [Keyword::TAG, Action::TAG, LocationRefType::TAG];
        self.keywords.retain(|label| label.is_some_and(|label| forms.is_any(label.id, &types)));
        // A kind of echo without a sound stays, but not one whose sound does not exist.
        self.indoor_tails.retain_mut(|(_, sound)| {
            let had_sound = sound.is_some();
            forms.link_sound(sound);
            sound.is_some() || !had_sound
        });
    }
}

/// Sounds for what animations say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoundTags {
    /// The sounds, by the names that animations use. Their case does not matter.
    pub sounds: Vec<(String, Option<Link<Sound>>)>,
}

impl FormType for SoundTags {
    const TAG: Tag = Tag(*b"STAG");

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 == *b"TNAM" {
            let (sound, name) = (field.link(), field.text());
            match self.sounds.iter_mut().find(|(other, _)| other.eq_ignore_ascii_case(&name)) {
                Some((_, old)) => *old = sound,
                None => self.sounds.push((name, sound)),
            }
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.sounds.retain_mut(|(_, sound)| {
            let had_sound = sound.is_some();
            forms.link_sound(sound);
            sound.is_some() || !had_sound
        });
    }
}

#[cfg(test)]
mod tests {
    use f4_core::crc::crc32;

    use super::*;

    #[test]
    fn kinds_are_checksums_of_names() {
        for (name, kind) in [
            ("BGSStandardSoundDef", Sound::FILES),
            ("BGSCompoundSoundDef", Sound::TOGETHER),
            ("BGSAutoWeaponSoundDef", Sound::AUTOMATIC),
        ] {
            assert_eq!(crc32(0, name.bytes()), kind, "{name}");
        }
    }
}
