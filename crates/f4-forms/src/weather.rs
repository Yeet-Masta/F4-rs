//! Weather.

use f4_formats::{plugin::Tag, reader::Number};

use crate::{
    Any, FormType, Forms, Link,
    effect::{Precipitation, ReferenceEffect},
    finish::STATICS,
    furnishing::Static,
    image::ImageSpace,
    light::{AmbientLight, Color, GodRays, LensFlare},
    magic::Spell,
    model::Model,
    record::Field,
    sound::Sound,
};

/// A value for each time of the day: sunrise, day, sunset, night, before sunrise, after sunrise, before sunset, and after
/// sunset.
///
/// Older plugins have only the first four. The others are then in the middle between two of these.
pub type Times<T> = [T; 8];

/// Which color of [`Weather::colors`] is meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say all that is known")]
pub enum SkyColor {
    SkyUpper,
    FogNear,
    Unused,
    Ambient,
    Sunlight,
    Sun,
    Stars,
    SkyLower,
    Horizon,
    EffectLighting,
    CloudsFarAway,
    CloudsFarAwayAmbient,
    FogFar,
    SkyStatics,
    WaterFactor,
    SunGlare,
    MoonGlare,
    HighFogNear,
    HighFogFar,
}

impl SkyColor {
    /// How many there are.
    pub const COUNT: usize = 19;
}

/// A kind of weather.
#[derive(Clone, Debug, PartialEq)]
pub struct Weather {
    /// The layers of clouds. There are always 32.
    pub clouds: Vec<CloudLayer>,
    /// How many layers of clouds are drawn at most.
    pub cloud_count: u32,
    /// A bit for each layer of clouds that is not there.
    pub hidden_clouds: u32,
    /// The colors, which [`SkyColor`] has the names of.
    pub colors: [Times<Color>; SkyColor::COUNT],
    /// The factors for the colors of the fog: near, far, and the same for the upper layer of fog.
    pub fog_color_scales: [Times<f32>; 4],
    /// The fog at day and at night.
    pub fog: [WeatherFog; 2],
    /// Wind, thunder and how the weather changes.
    pub numbers: WeatherNumbers,
    /// Light from all sides.
    pub ambient: Times<AmbientLight>,
    /// How everything looks.
    pub image_spaces: Times<Option<Link<ImageSpace>>>,
    /// Beams of light.
    pub god_rays: Times<Option<Link<GodRays>>>,
    /// Rain or snow.
    pub precipitation: Option<Link<Precipitation>>,
    /// What is seen around the camera.
    pub effect: Option<Link<ReferenceEffect>>,
    /// What the sun does to the lens of the camera.
    pub sun_flare: Option<Link<LensFlare>>,
    /// What can be heard.
    pub sounds: Vec<WeatherSound>,
    /// Objects in the sky.
    pub sky_objects: Vec<Option<Link<Static>>>,
    /// Lights in the sky at night.
    pub aurora: Model,
    /// The spell for those who are hit by lightning, and the one for all while there is this weather.
    pub spells: [WeatherSpell; 2],
    /// The factor for how fast the air changes.
    pub volatility: f32,
    /// The factor for how far one can see.
    pub visibility: f32,
    /// A bit for each layer of clouds that the record has.
    found_clouds: u32,
    /// How many of `ambient` the record has.
    ambient_count: usize,
}

/// A layer of clouds.
#[derive(Clone, Debug, PartialEq)]
pub struct CloudLayer {
    /// The texture.
    pub texture: Option<String>,
    /// How fast it moves along the X and Y axes. 127 is not at all.
    pub speed: [u8; 2],
    /// Its color.
    pub colors: Times<Color>,
    /// How much it hides.
    pub alphas: Times<f32>,
}

/// Fog at day or at night.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeatherFog {
    /// Where it begins and where it ends.
    pub distance: [f32; 2],
    /// How fast it gets thicker.
    pub power: f32,
    /// How thick it can get.
    pub limit: f32,
    /// The middle and the size of the border between the layers near the camera.
    pub border: [f32; 2],
    /// The middle and the size of the border between the layers far away.
    pub far_border: [f32; 2],
    /// The factor for how thick the upper layer is.
    pub high_density: f32,
}

/// Small numbers of a [`Weather`]. All are parts of 255.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WeatherNumbers {
    /// How fast the wind is.
    pub wind_speed: u8,
    /// The speed of clouds in old plugins, which nothing uses.
    pub old_cloud_speed: [u8; 2],
    /// How fast this weather begins.
    pub transition: u8,
    /// How strong the sun blinds.
    pub sun_glare: u8,
    /// How bright the sun is.
    pub sun_damage: u8,
    /// When rain begins and ends, during the change of the weather.
    pub precipitation: [u8; 2],
    /// When thunder begins and ends, during the change of the weather.
    pub thunder: [u8; 2],
    /// How often it thunders. Less is more often.
    pub thunder_frequency: u8,
    /// Bits for whether it is nice, cloudy, rainy or snowy, and for whether it is always there.
    pub flags: u8,
    /// Red, green and blue of lightning.
    pub lightning: [u8; 3],
    /// When the effect around the camera begins and ends, during the change of the weather.
    pub effect: [u8; 2],
    /// Where the wind blows.
    pub wind_direction: u8,
    /// How much that changes.
    pub wind_direction_range: u8,
    /// How uneven the wind is.
    pub wind_turbulence: u8,
}

/// Something that can be heard in a [`Weather`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeatherSound {
    /// The sound.
    pub sound: Option<Link<Sound>>,
    /// What it is: 0 is anything, 1 is rain, 2 is wind, and 3 is thunder.
    pub kind: u32,
}

/// What a [`Weather`] does to people.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeatherSpell {
    /// The spell.
    pub spell: Option<Link<Any>>,
    /// How strong the weather must be.
    pub threshold: f32,
}

impl Default for CloudLayer {
    fn default() -> Self {
        Self { texture: None, speed: [127; 2], colors: [[0; 4]; 8], alphas: [1.0; 8] }
    }
}

impl Default for Weather {
    fn default() -> Self {
        const WHITE: Color = [255, 255, 255, 0];

        let mut colors = [[[0; 4]; 8]; SkyColor::COUNT];
        for color in [SkyColor::WaterFactor, SkyColor::SunGlare, SkyColor::MoonGlare] {
            colors[color as usize] = [WHITE; 8];
        }
        let fog =
            WeatherFog { power: 1.0, limit: 1.0, border: [0.0, 10000.0], high_density: 1.0, ..WeatherFog::default() };
        Self {
            clouds: vec![CloudLayer::default(); 32],
            cloud_count: 3,
            hidden_clouds: 0,
            colors,
            fog_color_scales: [[1.0; 8]; 4],
            fog: [fog; 2],
            numbers: WeatherNumbers::default(),
            ambient: [AmbientLight::default(); 8],
            image_spaces: [None; 8],
            god_rays: [None; 8],
            precipitation: None,
            effect: None,
            sun_flare: None,
            sounds: Vec::new(),
            sky_objects: Vec::new(),
            aurora: Model::default(),
            spells: [WeatherSpell::default(); 2],
            volatility: 1.0,
            visibility: 1.0,
            found_clouds: 0,
            ambient_count: 0,
        }
    }
}

/// Reads a row for each of `rows`. If `is_old`, only the first four times are there.
fn read_times<'a, T: Number + 'a>(
    field: &mut Field<'_>,
    rows: impl Iterator<Item = &'a mut Times<T>>,
    is_old: bool,
    middle: impl Fn(T, T) -> T,
) {
    for row in rows {
        if is_old {
            field.set_all(&mut row[..4]);
            fill_times(row, &middle);
        } else {
            field.set_all(row);
        }
    }
}

/// Fills the last four times with what is in the middle between two of the first four.
fn fill_times<T: Copy>(row: &mut Times<T>, middle: impl Fn(T, T) -> T) {
    let [sunrise, day, sunset, night, ..] = *row;
    row[4..].copy_from_slice(&[
        middle(night, sunrise),
        middle(sunrise, day),
        middle(day, sunset),
        middle(sunset, night),
    ]);
}

fn middle_color(first: Color, second: Color) -> Color {
    std::array::from_fn(|part| first[part].midpoint(second[part]))
}

fn middle_number(first: f32, second: f32) -> f32 {
    (first + second) * 0.5
}

impl Weather {
    fn read_cloud(&mut self, layer: usize, field: &mut Field<'_>) {
        self.clouds[layer].texture = Some(field.text());
        self.found_clouds |= 1 << layer;
    }

    fn read_colors(&mut self, field: &mut Field<'_>) {
        const ROW: usize = 32;
        const WITHOUT_HIGH_FOG: usize = 17 * ROW;

        let size = field.left();
        self.colors = [[[0; 4]; 8]; SkyColor::COUNT];
        read_times(field, self.colors.iter_mut(), size < WITHOUT_HIGH_FOG, middle_color);
        if size < SkyColor::COUNT * ROW {
            self.colors[SkyColor::HighFogNear as usize] = self.colors[SkyColor::FogNear as usize];
            self.colors[SkyColor::HighFogFar as usize] = self.colors[SkyColor::FogFar as usize];
        }
    }

    fn read_fog(&mut self, field: &mut Field<'_>) {
        let is_old = field.left() != 72;
        let [day, night] = &mut self.fog;
        field.set_all(&mut day.distance);
        field.set_all(&mut night.distance);
        for number in [&mut day.power, &mut night.power, &mut day.limit, &mut night.limit] {
            field.set(number);
        }
        field.set_all(&mut day.border);
        field.set_all(&mut night.border);
        field.set(&mut day.high_density);
        field.set(&mut night.high_density);
        for fog in &mut self.fog {
            field.set_all(&mut fog.far_border);
            if is_old {
                fog.far_border = fog.border;
            }
        }
    }

    fn read_numbers(&mut self, field: &mut Field<'_>) {
        const USUAL_TURBULENCE: u8 = 0x33;

        let size = field.left();
        if !matches!(size, 17 | 19 | 20) {
            return field.reject();
        }
        let numbers = &mut self.numbers;
        field.set(&mut numbers.wind_speed);
        field.set_all(&mut numbers.old_cloud_speed);
        field.set(&mut numbers.transition);
        field.set(&mut numbers.sun_glare);
        field.set(&mut numbers.sun_damage);
        field.set_all(&mut numbers.precipitation);
        field.set_all(&mut numbers.thunder);
        field.set(&mut numbers.thunder_frequency);
        field.set(&mut numbers.flags);
        field.set_all(&mut numbers.lightning);
        field.set_all(&mut numbers.effect);
        numbers.wind_direction = field.number().unwrap_or(0);
        numbers.wind_direction_range = field.number().unwrap_or(0);
        if size == 19 {
            numbers.wind_turbulence = USUAL_TURBULENCE;
        }
        field.set(&mut numbers.wind_turbulence);
    }

    fn read_spells(&mut self, field: &mut Field<'_>) {
        const HAS_TWO_SPELLS: u16 = 130;

        if field.version >= HAS_TWO_SPELLS {
            for spell in &mut self.spells {
                spell.spell = field.link();
                field.set(&mut spell.threshold);
            }
            // What the original does not read.
            field.skip();
        } else {
            self.spells[0].spell = field.link();
            field.bytes(4);
            field.set(&mut self.spells[0].threshold);
        }
    }
}

impl FormType for Weather {
    const TAG: Tag = Tag(*b"WTHR");

    fn again(&self) -> Self {
        let mut new =
            Self { ambient: self.ambient, spells: self.spells, aurora: self.aurora.clone(), ..Self::default() };
        // The textures stay too, but layers that the new record does not have are hidden.
        for (new, old) in new.clouds.iter_mut().zip(&self.clouds) {
            new.texture.clone_from(&old.texture);
        }
        new
    }

    fn read(&mut self, field: &mut Field<'_>) {
        let size = field.left();
        match &field.tag.0 {
            // The first letter counts the layers from `0`.
            &[layer @ b'0'..b'P', b'0', b'T', b'X'] => self.read_cloud(usize::from(layer - b'0'), field),
            b"DNAM" => self.read_cloud(0, field),
            b"CNAM" => self.read_cloud(1, field),
            b"ANAM" => self.read_cloud(2, field),
            b"BNAM" => self.read_cloud(3, field),
            b"ENAM" => self.read_cloud(4, field),
            b"QNAM" => self.clouds.iter_mut().for_each(|layer| field.set(&mut layer.speed[0])),
            b"RNAM" => self.clouds.iter_mut().for_each(|layer| field.set(&mut layer.speed[1])),
            b"ONAM" => {
                self.clouds.iter_mut().for_each(|layer| field.set(&mut layer.speed[1]));
                // Old plugins have only four layers, whose speed begins at 0.
                self.clouds[..4].iter_mut().for_each(|layer| layer.speed[1] = layer.speed[1] / 2 + 127);
            }
            b"PNAM" => {
                read_times(field, self.clouds.iter_mut().map(|layer| &mut layer.colors), size != 1024, middle_color);
            }
            b"JNAM" => {
                read_times(field, self.clouds.iter_mut().map(|layer| &mut layer.alphas), size != 1024, middle_number);
            }
            b"LNAM" => field.set(&mut self.cloud_count),
            b"NAM0" => self.read_colors(field),
            b"NAM1" => field.set(&mut self.hidden_clouds),
            b"NAM2" => field.set_all(&mut self.colors[SkyColor::MoonGlare as usize]),
            b"NAM3" => field.set_all(&mut self.colors[SkyColor::SunGlare as usize]),
            b"NAM4" => field.set_all(self.fog_color_scales.as_flattened_mut()),
            b"FNAM" => self.read_fog(field),
            b"DATA" => self.read_numbers(field),
            b"DALC" => match self.ambient.get_mut(self.ambient_count) {
                Some(light) => {
                    light.read(field);
                    self.ambient_count += 1;
                }
                // The original writes behind them.
                None => field.reject(),
            },
            b"IMSP" => {
                self.image_spaces = [(); 8].map(|()| field.link());
                if size != 32 {
                    let [sunrise, _, sunset, ..] = self.image_spaces;
                    self.image_spaces[4..].copy_from_slice(&[sunrise, sunrise, sunset, sunset]);
                }
            }
            b"WGDR" => self.god_rays = [(); 8].map(|()| field.link()),
            b"MNAM" => self.precipitation = field.link(),
            b"NNAM" => self.effect = field.link(),
            b"GNAM" => self.sun_flare = field.link(),
            b"SNAM" => {
                self.sounds.push(WeatherSound { sound: field.link(), kind: field.number().unwrap_or_default() });
            }
            b"TNAM" => self.sky_objects.push(field.link()),
            b"UNAM" => self.read_spells(field),
            b"VNAM" => field.set(&mut self.volatility),
            b"WNAM" => field.set(&mut self.visibility),
            _ => self.aurora.read(field),
        }
    }

    fn finish(&mut self, _: u32) {
        self.hidden_clouds |= !self.found_clouds;
        if self.ambient_count < self.ambient.len() {
            for (axis, side) in [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (2, 1)] {
                let mut colors = self.ambient.map(|light| light.colors[axis][side]);
                fill_times(&mut colors, middle_color);
                self.ambient.iter_mut().zip(colors).for_each(|(light, color)| light.colors[axis][side] = color);
            }
            let mut colors = self.ambient.map(|light| light.shine);
            fill_times(&mut colors, middle_color);
            self.ambient.iter_mut().zip(colors).for_each(|(light, color)| light.shine = color);
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.sky_objects.retain(|object| object.is_some_and(|object| forms.is_any(object.id, &STATICS)));
        self.sounds.iter_mut().for_each(|sound| forms.link_sound(&mut sound.sound));
        self.spells.iter_mut().for_each(|spell| forms.only(&mut spell.spell, &[Spell::TAG]));
    }
}
