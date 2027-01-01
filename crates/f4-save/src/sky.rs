//! What a save says about the sky, the whole picture, and what sounds.

use f4_forms::FormId;

use crate::{
    Reader, Writer,
    fields::{Field, LongList, Result, fields, read_part, write_part},
    reference::Block,
};

fields! {
    /// The sky and the weather, without effects of the weather.
    pub struct Sky {
        /// The climate.
        pub climate: FormId,
        /// The weather.
        pub weather: FormId,
        /// The one before it, as long as it is still seen.
        pub last_weather: FormId,
        /// The weather that it goes back to.
        pub default_weather: FormId,
        /// The weather that a script wants.
        pub forced_weather: FormId,
        /// The region whose weather it is.
        pub region: FormId,
        /// The hour of the day.
        pub hour: f32,
        /// When the weather was chosen last. In which unit is not known yet.
        pub last_update: f32,
        /// How far the weather took over from the last one, from 0 to 1.
        pub transition: f32,
        /// What the running game notes about it. The bits are not known yet.
        pub flags: u32,
        /// How far the weather had come when something made it change faster.
        pub acceleration_start: f32,
        /// The color of fog under water: red, green and blue.
        pub water_fog: [f32; 3],
        /// Up to which height there is fog, in game units.
        pub fog_height: f32,
        /// How fast fog becomes denser.
        pub fog_power: f32,
        /// What is drawn: 0 nothing, 1 what one sees indoors, 2 only the dome of the sky, 3 everything.
        pub mode: u32,
    }

    /// Changes of the whole picture that are going on ([`Part::ScreenEffects`](crate::Part::ScreenEffects)).
    pub struct ScreenEffects {
        /// The changes.
        pub effects: Vec<ScreenEffect>,
        /// How long one change has been taking over from another, in seconds.
        pub fade_age: f32,
        /// How long that takes, in seconds.
        pub fade_duration: f32,
    }

    /// A change of the whole picture.
    pub struct ScreenEffect {
        /// How strong it is.
        pub strength: f32,
        /// How long it has been going on, in seconds.
        pub age: f32,
        /// Whether it takes over from another one, among others. The bits are not known yet.
        pub flags: u32,
        /// Its record.
        pub modifier: FormId,
    }

    /// What sounds ([`Part::Audio`](crate::Part::Audio)).
    pub struct Audio {
        /// What is heard when nothing can be activated.
        pub no_activation: FormId,
        /// Music that scripts added.
        pub script_music: Vec<FormId>,
        /// The music of the cell.
        pub cell_music: FormId,
        /// Changes of how loud whole categories of sounds are. Only the one with the highest priority has an effect.
        pub snapshots: LongList<Snapshot>,
        /// References that the player is inside of, and that change how everything sounds.
        pub acoustic_spaces: Vec<FormId>,
    }

    /// A change of how loud whole categories of sounds are.
    pub struct Snapshot {
        /// Its record.
        pub snapshot: FormId,
        /// How long it takes to come into effect, in seconds.
        pub transition: f32,
    }

    /// A model that is shown for the weather. Times are in seconds.
    pub struct WeatherEffect {
        /// How long it stays.
        pub lifetime: f32,
        /// How long it has been there.
        pub age: f32,
        /// Whether it was begun.
        pub is_begun: bool,
        /// Its number.
        pub number: u32,
        /// Whether it ended.
        pub is_finished: bool,
        /// The reference that it belongs to.
        pub target: FormId,
        /// What leads it, if that is saved with it.
        pub controller: EffectController,
        /// What is shown.
        pub art: FormId,
        /// What its animations do. What is in it is not known yet.
        pub animation: Block,
        /// The bits are not known yet.
        pub flags: u32,
    }

    /// What leads an effect.
    pub struct Controller {
        /// The reference that it belongs to.
        pub target: FormId,
        /// The shader on it.
        pub shader: FormId,
        /// What is shown.
        pub art: FormId,
        /// The reference that it faces.
        pub facing: FormId,
    }
}

/// The sky and the weather ([`Part::Weather`](crate::Part::Weather)).
#[derive(Clone, Debug, PartialEq)]
pub struct Weather {
    /// The sky.
    pub sky: Sky,
    /// What is shown for the weather.
    pub effect: Option<Box<WeatherEffect>>,
    /// The same for the last weather.
    pub last_effect: Option<Box<WeatherEffect>>,
}

impl Weather {
    /// The bits that say which effects there are.
    const EFFECT: u8 = 1;
    const LAST_EFFECT: u8 = 1 << 1;
}

impl Field for Weather {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let sky = Field::read(reader)?;
        let effects: u8 = reader.read()?;
        if effects & !(Self::EFFECT | Self::LAST_EFFECT) != 0 {
            return Err(reader.invalid(format!("the bits {effects:#04x} for effects of the weather")).into());
        }
        Ok(Self {
            sky,
            effect: read_part(reader, effects & Self::EFFECT != 0)?,
            last_effect: read_part(reader, effects & Self::LAST_EFFECT != 0)?,
        })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        let bit = |effect: &Option<_>, bit| if effect.is_some() { bit } else { 0 };
        self.sky.write(writer);
        (bit(&self.effect, Self::EFFECT) | bit(&self.last_effect, Self::LAST_EFFECT)).write(writer);
        write_part(&self.effect, writer);
        write_part(&self.last_effect, writer);
    }
}

/// What leads an effect, as far as a save has it.
#[derive(Clone, Debug, PartialEq)]
pub enum EffectController {
    /// Something that is saved in another place, or nothing.
    Elsewhere,
    /// One of its own.
    Own(Controller),
    /// One of its own that follows the camera.
    Camera {
        /// Whether it turns with the camera.
        turns: bool,
        /// What it shares with others.
        controller: Controller,
    },
}

impl Field for EffectController {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        match reader.read::<u8>()? {
            0 => Ok(Self::Elsewhere),
            1 => Field::read(reader).map(Self::Own),
            2 => Ok(Self::Camera { turns: Field::read(reader)?, controller: Field::read(reader)? }),
            kind => Err(reader.invalid(format!("something of the kind {kind} that leads an effect")).into()),
        }
    }

    fn write(&self, writer: &mut Writer<'_>) {
        match self {
            Self::Elsewhere => 0u8.write(writer),
            Self::Own(controller) => {
                1u8.write(writer);
                controller.write(writer);
            }
            Self::Camera { turns, controller } => {
                2u8.write(writer);
                turns.write(writer);
                controller.write(writer);
            }
        }
    }
}
