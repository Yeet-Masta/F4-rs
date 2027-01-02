//! How places and situations change what is heard.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link,
    record::Field,
    region::Region,
    sound::{Sound, SoundCategory},
};

/// How loud sounds are in a situation, such as in a menu.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundSnapshot {
    /// What the volumes of some categories are multiplied by. No category is there twice.
    pub volumes: Vec<(Option<Link<SoundCategory>>, f32)>,
    /// Which one is used if several could be.
    pub priority: u8,
}

impl Default for SoundSnapshot {
    fn default() -> Self {
        Self { volumes: Vec::new(), priority: 50 }
    }
}

impl FormType for SoundSnapshot {
    const TAG: Tag = Tag(*b"SCSN");

    fn again(&self) -> Self {
        Self { priority: self.priority, ..Self::default() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"CNAM" => {
                let (category, volume) = (field.link(), field.number().unwrap_or(1.0));
                match self.volumes.iter_mut().find(|(other, _)| *other == category) {
                    Some((_, old)) => *old = volume,
                    None => self.volumes.push((category, volume)),
                }
            }
            // The original keeps only the lower half.
            b"PNAM" => self.priority = field.number::<u16>().unwrap_or(0) as u8,
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.volumes.retain(|&(category, _)| category.is_some_and(|category| forms.has(category)));
    }
}

/// The echo of a place.
#[derive(Clone, Debug, PartialEq)]
pub struct Reverb {
    /// How long it takes until the echo is gone, in milliseconds.
    pub decay_time: u16,
    /// The frequency from which `high_filter` is for, in hertz.
    pub high_frequency: u16,
    /// How much the echo is dampened.
    pub filter: i8,
    /// How much high frequencies of the echo are dampened.
    pub high_filter: i8,
    /// How loud the first echoes are.
    pub reflections: i8,
    /// How loud the later echoes are.
    pub reverb: i8,
    /// How much sooner high frequencies are gone, in percent.
    pub high_decay: u8,
    /// How long the first echo takes.
    pub reflection_delay: u8,
    /// How long the later echoes take.
    pub reverb_delay: u8,
    /// How many echoes there are, in percent.
    pub diffusion: u8,
    /// How dense the echoes are, in percent.
    pub density: u8,
    /// The kind of echo, by which sounds of weapons are chosen.
    pub kind: u32,
}

impl Default for Reverb {
    fn default() -> Self {
        Self {
            decay_time: 1250,
            high_frequency: 800,
            filter: 100,
            high_filter: 100,
            reflections: 0,
            reverb: 0,
            high_decay: 100,
            reflection_delay: 0,
            reverb_delay: 0,
            diffusion: 100,
            density: 100,
            kind: 0,
        }
    }
}

impl FormType for Reverb {
    const TAG: Tag = Tag(*b"REVB");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"DATA" => {
                field.set(&mut self.decay_time);
                field.set(&mut self.high_frequency);
                for value in [&mut self.filter, &mut self.high_filter, &mut self.reflections, &mut self.reverb] {
                    field.set(value);
                }
                let last = [&mut self.high_decay, &mut self.reflection_delay, &mut self.reverb_delay];
                for value in last.into_iter().chain([&mut self.diffusion, &mut self.density]) {
                    field.set(value);
                }
                field.skip();
                self.decay_time = self.decay_time.clamp(100, 20_000);
                self.high_frequency = self.high_frequency.clamp(20, 20_000);
            }
            b"ANAM" => field.set(&mut self.kind),
            _ => {}
        }
    }

    fn link(&mut self, _forms: &Forms) {
        /// How many kinds there are, as the setting `uiReverbClassCount` says.
        const KINDS: u32 = 6;
        if self.kind >= KINDS {
            self.kind = 0;
        }
    }
}

/// How a place sounds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AcousticSpace {
    /// What is always heard there.
    pub sound: Option<Link<Sound>>,
    /// The region whose sounds are heard there.
    pub region: Option<Link<Any>>,
    /// Its echo.
    pub reverb: Option<Link<Reverb>>,
    /// How much quieter the weather is, in hundredths of a decibel.
    pub weather_attenuation: u16,
    /// Whether it is inside.
    pub is_interior: bool,
}

impl FormType for AcousticSpace {
    const TAG: Tag = Tag(*b"ASPC");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"SNAM" => self.sound = field.link(),
            b"RDAT" => self.region = field.link(),
            b"BNAM" => self.reverb = field.link(),
            b"WNAM" => field.set(&mut self.weather_attenuation),
            b"XTRI" => self.is_interior = field.number::<u8>().unwrap_or(0) != 0,
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        forms.link_sound(&mut self.sound);
        forms.only(&mut self.region, &[Region::TAG]);
    }
}

/// Changes to a sound, one after the other.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EffectChain {
    /// The changes.
    pub effects: Vec<SoundEffect>,
    /// The number of the kind of the next one.
    kind: Option<u32>,
}

/// A change to a sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SoundEffect {
    /// Makes it rough, as if it were too loud.
    Overdrive {
        /// What the volume is multiplied by before.
        gain_before: f32,
        /// What the volume is multiplied by afterwards.
        gain_after: f32,
        /// Where the change begins.
        low_threshold: f32,
        /// Where the change is strongest.
        high_threshold: f32,
    },
    /// Removes frequencies.
    Filter {
        /// The frequency that decides, in hertz.
        frequency: f32,
        /// How sharp the border is.
        sharpness: f32,
        /// What is removed: 0 for what is lower, 1 for what is higher, 2 for all but `frequency`, 3 for `frequency`.
        mode: u32,
    },
    /// Repeats it.
    Delay {
        /// How much of the result is repeated, in percent.
        wet: f32,
        /// How much of the result is repeated again, in percent.
        feedback: f32,
        /// How much later it is repeated, in milliseconds.
        delay: u32,
    },
}

impl SoundEffect {
    /// Reads one if the field has exactly what it needs.
    fn read(kind: u32, field: &mut Field<'_>) -> Option<Self> {
        // The checksums of the effects' names, such as `BSOverdrive`.
        const OVERDRIVE: u32 = 0x8648_04be;
        const FILTER: u32 = 0xef57_5f7f;
        const DELAY: u32 = 0x1883_7b4f;

        let size = match kind {
            OVERDRIVE => 20,
            FILTER | DELAY => 16,
            _ => return None,
        };
        // The first number is the version.
        if field.left() != size || field.number::<u32>()? != 1 {
            return None;
        }
        let mut number = || field.number::<f32>();
        Some(match kind {
            OVERDRIVE => {
                let (gain_before, gain_after, high_threshold) = (number()?, number()?, number()?);
                Self::Overdrive { gain_before, gain_after, low_threshold: number()?, high_threshold }
            }
            FILTER => Self::Filter { frequency: number()?, sharpness: number()?, mode: field.number()? },
            _ => Self::Delay { wet: number()?, feedback: number()?, delay: field.number()? },
        })
    }
}

impl FormType for EffectChain {
    const TAG: Tag = Tag(*b"AECH");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"KNAM" => self.kind = field.number(),
            b"DNAM" => {
                let effect = self.kind.take().and_then(|kind| SoundEffect::read(kind, field));
                self.effects.extend(effect);
            }
            _ => {}
        }
    }
}
