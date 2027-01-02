//! Water.

use f4_formats::plugin::Tag;

use crate::{
    FormId, FormType, Forms, Link, image::ImageSpace, light::Color, magic::Spell, physics::MaterialType, record::Field,
    sound::Sound,
};

/// A kind of water.
#[derive(Clone, Debug, PartialEq)]
pub struct Water {
    /// The name that players see.
    pub title: Option<String>,
    /// How much it hides what is behind it.
    pub opacity: u8,
    /// Bits for whether it is dangerous and how it is lit.
    pub flags: u8,
    /// What it sounds like when something hits it.
    pub material: Option<Link<MaterialType>>,
    /// What is heard near it.
    pub sound: Option<Link<Sound>>,
    /// What happens to those who drink it.
    pub drink_effect: Option<Link<Spell>>,
    /// What happens to those who touch it.
    pub touch_effect: Option<Link<Spell>>,
    /// How everything looks from below.
    pub image_space: Option<Link<ImageSpace>>,
    /// How fast it flows.
    pub velocity: [f32; 3],
    /// How fast it turns.
    pub angular_velocity: [f32; 3],
    /// The textures of its three layers of waves.
    pub textures: [Option<String>; 3],
    /// What it is instead in three kinds of weather.
    pub weather_waters: [Option<Link<Water>>; 3],
    /// What it looks like.
    pub look: WaterLook,
}

/// What water looks like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterLook {
    /// How deep it must be for the colors of deep water.
    pub depth: f32,
    /// Its color where it is shallow.
    pub shallow_color: Color,
    /// Its color where it is deep.
    pub deep_color: Color,
    /// Where the shallow color ends, as a part of `depth`.
    pub shallow_color_range: f32,
    /// Where the deep color begins, as a part of `depth`.
    pub deep_color_range: f32,
    /// How much it hides where it is shallow.
    pub shallow_alpha: f32,
    /// How much it hides where it is deep.
    pub deep_alpha: f32,
    /// Where `shallow_alpha` ends, as a part of `depth`.
    pub shallow_alpha_range: f32,
    /// Where `deep_alpha` begins, as a part of `depth`.
    pub deep_alpha_range: f32,
    /// The color of the fog below its surface.
    pub underwater_color: Color,
    /// How strong that fog is.
    pub underwater_amount: f32,
    /// Where that fog begins.
    pub underwater_near: f32,
    /// Where that fog is as strong as it gets.
    pub underwater_far: f32,
    /// How strong its waves look.
    pub wave_strength: f32,
    /// How much weaker waves are where it is shallow.
    pub shallow_wave_falloff: f32,
    /// How much weaker waves are where it is deep.
    pub deep_wave_falloff: f32,
    /// How much it reflects.
    pub reflection: f32,
    /// How much less it reflects if one looks straight down.
    pub fresnel: f32,
    /// How much weaker the effects on its surface are far away.
    pub surface_effect_falloff: f32,
    /// How strong the rings are when something falls into it.
    pub displacement_force: f32,
    /// How fast they get larger.
    pub displacement_velocity: f32,
    /// How fast they get weaker.
    pub displacement_falloff: f32,
    /// How much they are held back.
    pub displacement_dampener: f32,
    /// How large they are at first.
    pub displacement_size: f32,
    /// The color of what it reflects.
    pub reflection_color: Color,
    /// How small the reflection of the sun is.
    pub sun_specular_power: f32,
    /// How bright the reflection of the sun is.
    pub sun_specular_strength: f32,
    /// How small the sparkles of the sun are.
    pub sun_sparkle_power: f32,
    /// How bright the sparkles of the sun are.
    pub sun_sparkle_strength: f32,
    /// How far away lights are reflected.
    pub light_radius: f32,
    /// How bright the reflections of lights are.
    pub light_brightness: f32,
    /// How small the reflections of lights are.
    pub shininess: f32,
    /// Where the waves of each layer go, in degrees.
    pub wind_directions: [f32; 3],
    /// How fast the waves of each layer are.
    pub wind_speeds: [f32; 3],
    /// How high the waves of each layer are.
    pub amplitudes: [f32; 3],
    /// How large the texture of each layer is.
    pub scales: [f32; 3],
    /// How far away the waves of each layer end.
    pub falloffs: [f32; 3],
    /// How much dirt is in it. Older versions do not have this and what follows.
    pub silt_amount: f32,
    /// The color of light dirt.
    pub light_silt_color: Color,
    /// The color of dark dirt.
    pub dark_silt_color: Color,
    /// Whether it reflects what is on the screen.
    pub has_reflections: bool,
}

impl Default for WaterLook {
    fn default() -> Self {
        Self {
            depth: 8192.0,
            shallow_color: [0, 128, 128, 0],
            deep_color: [0, 0, 25, 0],
            shallow_color_range: 0.6,
            deep_color_range: 0.3,
            shallow_alpha: 0.0,
            deep_alpha: 1.0,
            shallow_alpha_range: 1.0,
            deep_alpha_range: 0.5,
            underwater_color: [0, 128, 128, 0],
            underwater_amount: 1.0,
            underwater_near: 0.0,
            underwater_far: 1000.0,
            wave_strength: 0.5,
            shallow_wave_falloff: 1.0,
            deep_wave_falloff: 0.75,
            reflection: 0.5,
            fresnel: 0.025,
            surface_effect_falloff: 0.9,
            displacement_force: 0.4,
            displacement_velocity: 0.6,
            displacement_falloff: 0.985,
            displacement_dampener: 10.0,
            displacement_size: 0.05,
            reflection_color: [255, 255, 255, 0],
            sun_specular_power: 50.0,
            sun_specular_strength: 1.0,
            sun_sparkle_power: 1.0,
            sun_sparkle_strength: 1.0,
            light_radius: 100000.0,
            light_brightness: 1.0,
            shininess: 100.0,
            wind_directions: [0.0; 3],
            wind_speeds: [0.0; 3],
            amplitudes: [0.0; 3],
            scales: [100.0; 3],
            falloffs: [300.0; 3],
            silt_amount: 0.0,
            light_silt_color: [255; 4],
            dark_silt_color: [0; 4],
            has_reflections: true,
        }
    }
}

impl WaterLook {
    fn read(&mut self, field: &mut Field<'_>) {
        field.set(&mut self.depth);
        field.set(&mut self.shallow_color);
        field.set(&mut self.deep_color);
        field.set(&mut self.shallow_color_range);
        field.set(&mut self.deep_color_range);
        field.set(&mut self.shallow_alpha);
        field.set(&mut self.deep_alpha);
        field.set(&mut self.shallow_alpha_range);
        field.set(&mut self.deep_alpha_range);
        field.set(&mut self.underwater_color);
        field.set(&mut self.underwater_amount);
        field.set(&mut self.underwater_near);
        field.set(&mut self.underwater_far);
        field.set(&mut self.wave_strength);
        field.set(&mut self.shallow_wave_falloff);
        field.set(&mut self.deep_wave_falloff);
        field.set(&mut self.reflection);
        field.set(&mut self.fresnel);
        field.set(&mut self.surface_effect_falloff);
        field.set(&mut self.displacement_force);
        field.set(&mut self.displacement_velocity);
        field.set(&mut self.displacement_falloff);
        field.set(&mut self.displacement_dampener);
        field.set(&mut self.displacement_size);
        field.set(&mut self.reflection_color);
        field.set(&mut self.sun_specular_power);
        field.set(&mut self.sun_specular_strength);
        field.set(&mut self.sun_sparkle_power);
        field.set(&mut self.sun_sparkle_strength);
        field.set(&mut self.light_radius);
        field.set(&mut self.light_brightness);
        field.set(&mut self.shininess);
        field.set_all(&mut self.wind_directions);
        field.set_all(&mut self.wind_speeds);
        field.set_all(&mut self.amplitudes);
        field.set_all(&mut self.scales);
        field.set_all(&mut self.falloffs);
        field.set(&mut self.silt_amount);
        field.set(&mut self.light_silt_color);
        field.set(&mut self.dark_silt_color);
        field.set_bool(&mut self.has_reflections);
    }
}

impl Default for Water {
    fn default() -> Self {
        Self {
            title: None,
            opacity: 75,
            flags: 0,
            material: None,
            sound: None,
            drink_effect: None,
            touch_effect: None,
            image_space: None,
            velocity: [0.0; 3],
            angular_velocity: [0.0; 3],
            textures: Default::default(),
            weather_waters: [None; 3],
            look: WaterLook::default(),
        }
    }
}

impl FormType for Water {
    const TAG: Tag = Tag(*b"WATR");

    fn again(&self) -> Self {
        Self {
            drink_effect: self.drink_effect,
            touch_effect: self.touch_effect,
            textures: self.textures.clone(),
            ..Self::default()
        }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"ANAM" => field.set(&mut self.opacity),
            b"FNAM" => field.set(&mut self.flags),
            b"TNAM" => self.material = field.link(),
            b"SNAM" => self.sound = field.link(),
            b"XNAM" => self.drink_effect = field.link(),
            b"YNAM" => self.touch_effect = field.link(),
            b"INAM" => self.image_space = field.link(),
            b"NAM0" => field.set_all(&mut self.velocity),
            b"NAM1" => field.set_all(&mut self.angular_velocity),
            b"NAM2" => self.textures[0] = Some(field.text()),
            b"NAM3" => self.textures[1] = Some(field.text()),
            b"NAM4" => self.textures[2] = Some(field.text()),
            b"DATA" if field.left() <= 2 => field.skip(),
            // Older versions have them in another order, which is not ported.
            b"DATA" | b"DNAM" if field.version >= 120 && field.left() > 2 => self.look.read(field),
            b"GNAM" => self.weather_waters = [(); 3].map(|()| field.link()),
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        forms.link_sound(&mut self.sound);
        // What the original takes for water without one.
        const USUAL: FormId = FormId(0x167);
        self.image_space = self.image_space.filter(|&space| forms.has(space)).or_else(|| USUAL.link());
    }
}
