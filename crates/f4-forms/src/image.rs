//! What is done to the whole picture before it is shown.

use f4_formats::{plugin::Tag, reader::Number};

use crate::{FormType, record::Field};

/// How bright and colorful the picture of a place is.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageSpace {
    /// How the eye gets used to light.
    pub light: ImageLight,
    /// How strong colors are.
    pub saturation: f32,
    /// How bright all is.
    pub brightness: f32,
    /// How much light and dark differ.
    pub contrast: f32,
    /// How much of the tint there is, and its red, green and blue, all from 0 to 1.
    pub tint: [f32; 4],
    /// What is not sharp.
    pub focus: Focus,
    /// A texture that has another color for each color, in the folder `Textures`.
    pub colors: Option<String>,
}

/// How the eye gets used to light, and how bright light spreads.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageLight {
    /// How fast the eye gets used to light.
    pub adapt_speed: f32,
    /// How far bright light spreads.
    pub bloom_radius: f32,
    /// How bright light must be to spread.
    pub bloom_threshold: f32,
    /// How much light spreads.
    pub bloom_scale: f32,
    /// The least and the greatest brightness that the eye gets used to.
    pub luminance: [f32; 2],
    /// The factor for the sun.
    pub sunlight_scale: f32,
    /// The factor for the sky.
    pub sky_scale: f32,
    /// How much the eye gets used to light.
    pub adapt_strength: f32,
}

/// What is not sharp in the picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Focus {
    /// How much it is blurred.
    pub strength: f32,
    /// How far away things are sharp.
    pub distance: f32,
    /// How deep the sharp part is.
    pub range: f32,
    /// What is blurred, as a number. The original does not give it a value before a record does.
    pub mode: f32,
    /// How far from the middle of the picture the blur at its border begins.
    pub vignette_radius: f32,
    /// How strong the blur at the border is.
    pub vignette_strength: f32,
}

impl Default for ImageLight {
    fn default() -> Self {
        Self {
            adapt_speed: 3.0,
            bloom_radius: 7.0,
            bloom_threshold: 0.6,
            bloom_scale: 0.5,
            luminance: [0.15; 2],
            sunlight_scale: 1.8,
            sky_scale: 1.5,
            adapt_strength: 3.0,
        }
    }
}

impl Default for ImageSpace {
    fn default() -> Self {
        Self {
            light: ImageLight::default(),
            saturation: 0.9,
            brightness: 1.5,
            contrast: 1.1,
            tint: [0.0; 4],
            focus: Focus::default(),
            colors: None,
        }
    }
}

impl FormType for ImageSpace {
    const TAG: Tag = Tag(*b"IMGS");

    /// The original leaves the texture.
    fn again(&self) -> Self {
        Self { colors: self.colors.clone(), ..Self::default() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"HNAM" => {
                let ImageLight {
                    adapt_speed,
                    bloom_radius,
                    bloom_threshold,
                    bloom_scale,
                    luminance: [darkest, brightest],
                    sunlight_scale,
                    sky_scale,
                    adapt_strength,
                } = &mut self.light;
                let eye = [adapt_speed, bloom_radius, bloom_threshold, bloom_scale, darkest, brightest];
                eye.into_iter().chain([sunlight_scale, sky_scale, adapt_strength]).for_each(|value| field.set(value));
            }
            b"CNAM" => self.read_colors(field),
            b"TNAM" => field.set_all(&mut self.tint),
            b"DNAM" => {
                let Focus { strength, distance, range, mode, vignette_radius, vignette_strength } = &mut self.focus;
                let values = [strength, distance, range, mode, vignette_radius, vignette_strength];
                values.into_iter().for_each(|value| field.set(value));
            }
            // Old records have all in one field, with one number for both ends of what the eye gets used to.
            b"ENAM" => {
                let light = &mut self.light;
                field.set(&mut light.adapt_speed);
                field.set(&mut light.bloom_radius);
                field.set(&mut light.bloom_threshold);
                field.set(&mut light.bloom_scale);
                field.set(&mut light.luminance[0]);
                light.luminance[1] = light.luminance[0];
                field.set(&mut light.sunlight_scale);
                field.set(&mut light.sky_scale);
                self.read_colors(field);
                field.set_all(&mut self.tint);
            }
            b"TX00" => self.colors = Some(field.text()),
            _ => {}
        }
    }
}

impl ImageSpace {
    fn read_colors(&mut self, field: &mut Field<'_>) {
        field.set(&mut self.saturation);
        field.set(&mut self.brightness);
        field.set(&mut self.contrast);
    }
}

/// How the picture changes for a time, such as when somebody is hit.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageModifier {
    /// Whether it changes over time. If not, only the first of all keys counts.
    pub is_animated: bool,
    /// How long it takes, in seconds. The times of keys go from 0 to 1.
    pub duration: f32,
    /// Factors for the values of an [`ImageSpace`]: see [`ImageModifier::ADAPT_SPEED`] and the others.
    pub factors: [Keys<f32>; ImageModifier::VALUES],
    /// What is added to these values after that.
    pub additions: [Keys<f32>; ImageModifier::VALUES],
    /// The tint: its red, green and blue, and how much of it there is.
    pub tint: Keys<[f32; 4]>,
    /// The color that the picture fades to, and how much.
    pub fade: Keys<[f32; 4]>,
    /// How much all is blurred.
    pub blur: Keys<f32>,
    /// How far apart things are that are seen twice.
    pub double_vision: Keys<f32>,
    /// How much is blurred away from a point.
    pub radial_blur: RadialBlur,
    /// What is not sharp.
    pub focus: FocusChange,
    /// How much is blurred by movement.
    pub motion_blur: Keys<f32>,
}

/// What something is at some times, from the first to the last. Without any, nothing changes.
pub type Keys<T> = Vec<(f32, T)>;

/// Blur away from a point.
#[derive(Clone, Debug, PartialEq)]
pub struct RadialBlur {
    /// How strong it is.
    pub strength: Keys<f32>,
    /// Over what distance it gets stronger.
    pub ramp_up: Keys<f32>,
    /// How far from the point it begins.
    pub start: Keys<f32>,
    /// Over what distance it gets weaker again.
    pub ramp_down: Keys<f32>,
    /// How far from the point it begins to get weaker.
    pub down_start: Keys<f32>,
    /// Whether the point is where the target is.
    pub is_at_target: bool,
    /// The point. The picture goes from 0 to 1.
    pub center: [f32; 2],
}

/// A change of what is not sharp.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FocusChange {
    /// How much it is blurred.
    pub strength: Keys<f32>,
    /// How far away things are sharp.
    pub distance: Keys<f32>,
    /// How deep the sharp part is.
    pub range: Keys<f32>,
    /// How far from the middle of the picture the blur at its border begins.
    pub vignette_radius: Keys<f32>,
    /// How strong the blur at the border is.
    pub vignette_strength: Keys<f32>,
    /// Whether the target is what is sharp.
    pub is_at_target: bool,
    /// What is blurred, as a number: 0 for what is before and behind the sharp part, and 1 for what is before it.
    pub mode: u8,
}

impl ImageModifier {
    /// How many values there are. Those without a name are not used.
    pub const VALUES: usize = 21;
    /// The place of [`ImageLight::adapt_speed`].
    pub const ADAPT_SPEED: usize = 0;
    /// The place of [`ImageLight::bloom_radius`].
    pub const BLOOM_RADIUS: usize = 1;
    /// The place of [`ImageLight::bloom_threshold`].
    pub const BLOOM_THRESHOLD: usize = 2;
    /// The place of [`ImageLight::bloom_scale`].
    pub const BLOOM_SCALE: usize = 3;
    /// The place of the first of [`ImageLight::luminance`].
    pub const LEAST_LUMINANCE: usize = 4;
    /// The place of the second of [`ImageLight::luminance`].
    pub const GREATEST_LUMINANCE: usize = 5;
    /// The place of [`ImageLight::sunlight_scale`].
    pub const SUNLIGHT_SCALE: usize = 6;
    /// The place of [`ImageLight::sky_scale`].
    pub const SKY_SCALE: usize = 7;
    /// The place of [`ImageSpace::saturation`].
    pub const SATURATION: usize = 17;
    /// The place of [`ImageSpace::brightness`].
    pub const BRIGHTNESS: usize = 18;
    /// The place of [`ImageSpace::contrast`].
    pub const CONTRAST: usize = 19;

    /// Reads the keys of one part up to the end of the field. If there are two and both have the value that changes
    /// nothing, there are none.
    ///
    /// The original takes their count from the first field, which always has the one that fits.
    fn keys<T: Number + PartialEq>(&self, field: &mut Field<'_>, unchanged: T) -> Keys<T> {
        let mut keys: Keys<T> = std::iter::from_fn(|| Some((field.number()?, field.number()?))).collect();
        if !self.is_animated {
            keys.truncate(1);
        } else if keys.len() == 2 && keys.iter().all(|(_, value)| *value == unchanged) {
            keys.clear();
        }
        keys
    }

    fn read_data(&mut self, field: &mut Field<'_>) {
        let mut start = [0_u8; 4];
        field.set(&mut start);
        self.is_animated = start[0] != 0;
        field.set(&mut self.duration);
        let _counts: Option<[u32; 48]> = field.number();
        let mut target = [0_u8; 4];
        field.set(&mut target);
        self.radial_blur.is_at_target = target[0] != 0;
        field.set(&mut self.radial_blur.center);
        let _counts: Option<[u32; 3]> = field.number();
        let mut focus = [0_u8; 4];
        field.set(&mut focus);
        self.focus.is_at_target = focus[0] != 0;
        self.focus.mode = focus[1];
        // More counts.
        field.skip();
    }
}

impl Default for ImageModifier {
    fn default() -> Self {
        Self {
            is_animated: false,
            duration: 1.0,
            factors: Default::default(),
            additions: Default::default(),
            tint: Keys::new(),
            fade: Keys::new(),
            blur: Keys::new(),
            double_vision: Keys::new(),
            radial_blur: RadialBlur::default(),
            focus: FocusChange::default(),
            motion_blur: Keys::new(),
        }
    }
}

impl Default for RadialBlur {
    fn default() -> Self {
        Self {
            strength: Keys::new(),
            ramp_up: Keys::new(),
            start: Keys::new(),
            ramp_down: Keys::new(),
            down_start: Keys::new(),
            is_at_target: false,
            center: [0.5; 2],
        }
    }
}

impl FormType for ImageModifier {
    const TAG: Tag = Tag(*b"IMAD");

    fn read(&mut self, field: &mut Field<'_>) {
        /// The color that changes nothing.
        const NO_COLOR: [f32; 4] = [1.0, 1.0, 1.0, 0.0];
        match &field.tag.0 {
            b"DNAM" => self.read_data(field),
            b"TNAM" => self.tint = self.keys(field, NO_COLOR),
            b"BNAM" => self.blur = self.keys(field, 0.0),
            b"VNAM" => self.double_vision = self.keys(field, 0.0),
            b"RNAM" => self.radial_blur.strength = self.keys(field, 0.0),
            b"SNAM" => self.radial_blur.ramp_up = self.keys(field, 0.0),
            b"UNAM" => self.radial_blur.start = self.keys(field, 0.0),
            b"WNAM" => self.focus.strength = self.keys(field, 0.0),
            b"XNAM" => self.focus.distance = self.keys(field, 0.0),
            b"YNAM" => self.focus.range = self.keys(field, 0.0),
            b"NAM1" => self.radial_blur.ramp_down = self.keys(field, 0.0),
            b"NAM2" => self.radial_blur.down_start = self.keys(field, 0.0),
            b"NAM3" => self.fade = self.keys(field, NO_COLOR),
            b"NAM4" => self.motion_blur = self.keys(field, 0.0),
            b"NAM5" => self.focus.vignette_radius = self.keys(field, 0.0),
            b"NAM6" => self.focus.vignette_strength = self.keys(field, 0.0),
            // The first letter says which value it is, and whether it is a factor or added.
            &[letter, b'I', b'A', b'D'] => {
                let value = usize::from(letter & 0x3F);
                match letter >> 6 {
                    0 if value < Self::VALUES => self.factors[value] = self.keys(field, 1.0),
                    1 if value < Self::VALUES => self.additions[value] = self.keys(field, 0.0),
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
