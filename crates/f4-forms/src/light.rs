//! Light and fog in rooms, beams of light, and reflections in the lens of the camera.

use f4_formats::plugin::Tag;

use crate::{
    FormType, Forms, Link, class::Properties, destructible::Destructible, keyword::Keywords, model::SwappedModel,
    record::Field, sound::Sound,
};

/// Red, green, blue, and a fourth byte without a use.
pub type Color = [u8; 4];

/// Light and fog that rooms can share.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LightingTemplate {
    /// The light and the fog.
    pub light: RoomLight,
    /// Light from all sides, which counts and not the one in `light`.
    pub ambient: AmbientLight,
    /// Beams of light.
    pub god_rays: Option<Link<GodRays>>,
}

/// Light and fog in a room.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomLight {
    /// The color of the light that is everywhere.
    pub ambient_color: Color,
    /// The color of the light from one side.
    pub directional_color: Color,
    /// Where that light is from, in degrees around the vertical axis.
    pub direction: i32,
    /// How high that light is from, in degrees.
    pub height: i32,
    /// How much that light counts.
    pub directional_fade: f32,
    /// Light that differs from side to side.
    pub ambient: AmbientLight,
    /// How far away things are not shown any more. 0 means that all are.
    pub clip_distance: f32,
    /// The fog.
    pub fog: Fog,
    /// From where to where lights fade out.
    pub light_fade: [f32; 2],
    /// What a room takes from its template, one bit each.
    pub inherited: u32,
    /// Where the game notes the place of a room in its plugin. No known record has it.
    pub offset: u32,
}

/// Fog in a room, which has two layers.
#[derive(Clone, Debug, PartialEq)]
pub struct Fog {
    /// Where it begins and where it is thickest.
    pub distance: [f32; 2],
    /// How fast it gets thick.
    pub power: f32,
    /// How thick it gets at most.
    pub limit: f32,
    /// The colors near and far.
    pub colors: [Color; 2],
    /// The colors near and far in the upper layer.
    pub high_colors: [Color; 2],
    /// The factors for `colors`.
    pub color_scales: [f32; 2],
    /// The factors for `high_colors`.
    pub high_color_scales: [f32; 2],
    /// The factor for how thick the upper layer is.
    pub high_density: f32,
    /// The middle and the size of the border between the layers near the camera.
    pub border: [f32; 2],
    /// The middle and the size of the border between the layers far away.
    pub far_border: [f32; 2],
}

/// Light that comes from all sides, with a color for each side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AmbientLight {
    /// The colors for the two sides along the X, Y and Z axes.
    pub colors: [[Color; 2]; 3],
    /// The color of what shines.
    pub shine: Color,
    /// How much more shines at flat angles.
    pub fresnel: f32,
}

impl AmbientLight {
    /// Reads the seven colors and the number.
    pub fn read(&mut self, field: &mut Field<'_>) {
        field.set_all(self.colors.as_flattened_mut());
        field.set(&mut self.shine);
        field.set(&mut self.fresnel);
    }
}

impl Default for AmbientLight {
    fn default() -> Self {
        Self { colors: [[[255, 255, 255, 0]; 2]; 3], shine: [0; 4], fresnel: 1.0 }
    }
}

impl Default for RoomLight {
    fn default() -> Self {
        Self {
            ambient_color: [0; 4],
            directional_color: [0; 4],
            direction: 0,
            height: 0,
            directional_fade: 1.0,
            ambient: AmbientLight::default(),
            clip_distance: 0.0,
            fog: Fog::default(),
            light_fade: [0.0; 2],
            inherited: 0x79F,
            offset: 0,
        }
    }
}

impl Default for Fog {
    fn default() -> Self {
        Self {
            distance: [0.0; 2],
            power: 1.0,
            limit: 1.0,
            colors: [[0; 4]; 2],
            high_colors: [[0; 4]; 2],
            color_scales: [1.0; 2],
            high_color_scales: [1.0; 2],
            high_density: 1.0,
            border: [0.0, 10000.0],
            far_border: [0.0; 2],
        }
    }
}

impl Fog {
    /// Gives colors and a border that are 0 the values of others.
    pub(crate) fn complete(&mut self) {
        let or = |color: Color, other| if color == [0; 4] { other } else { color };
        let [near, far] = self.colors;
        let far = or(far, near);
        let [high_near, high_far] = self.high_colors;
        self.colors = [near, far];
        self.high_colors = [or(high_near, near), or(high_far, far)];
        if self.far_border == [0.0; 2] {
            self.far_border = self.border;
        }
    }
}

impl RoomLight {
    /// Reads all of it. Old records end earlier.
    pub fn read(&mut self, field: &mut Field<'_>) {
        let Fog {
            distance,
            power,
            limit,
            colors,
            high_colors,
            color_scales,
            high_color_scales,
            high_density,
            border,
            far_border,
        } = &mut self.fog;
        field.set(&mut self.ambient_color);
        field.set(&mut self.directional_color);
        field.set(&mut colors[0]);
        field.set_all(distance);
        field.set(&mut self.direction);
        field.set(&mut self.height);
        field.set(&mut self.directional_fade);
        field.set(&mut self.clip_distance);
        field.set(power);
        self.ambient.read(field);
        field.set(&mut colors[1]);
        field.set(limit);
        field.set_all(&mut self.light_fade);
        field.set(&mut self.inherited);
        field.set_all(border);
        field.set_all(high_colors);
        field.set(high_density);
        field.set_all(color_scales);
        field.set_all(high_color_scales);
        field.set_all(far_border);
        field.set(&mut self.offset);
    }
}

impl FormType for LightingTemplate {
    const TAG: Tag = Tag(*b"LGTM");

    /// The original only takes away the beams of light.
    fn again(&self) -> Self {
        Self { god_rays: None, ..self.clone() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"DATA" => self.light.read(field),
            b"DALC" => self.ambient.read(field),
            b"WGDR" => self.god_rays = field.link(),
            _ => {}
        }
    }

    fn finish(&mut self, _: u32) {
        self.light.fog.complete();
    }
}

/// Beams of light in dusty air.
#[derive(Clone, Debug, PartialEq)]
pub struct GodRays {
    /// The color of the air. Red, green and blue go from 0 to 1.
    pub air: [f32; 3],
    /// The color of light that goes back to where it came from.
    pub back: [f32; 3],
    /// The color of light that goes on.
    pub forward: [f32; 3],
    /// How bright they are.
    pub intensity: f32,
    /// How much light the air, light that goes back and light that goes on have.
    pub scatter: [f32; 3],
    /// How narrow the light that goes back is.
    pub back_phase: f32,
    /// How narrow the light that goes on is.
    pub forward_phase: f32,
}

impl Default for GodRays {
    fn default() -> Self {
        Self {
            air: [0.18, 0.46, 1.0],
            back: [1.0; 3],
            forward: [1.0, 0.5, 0.25],
            intensity: 1.0,
            scatter: [3.0, 2.0, 4.0],
            back_phase: 0.0,
            forward_phase: 0.75,
        }
    }
}

impl FormType for GodRays {
    const TAG: Tag = Tag(*b"GDRY");

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 == *b"DATA" {
            field.set(&mut self.back);
            field.set(&mut self.forward);
            field.set(&mut self.intensity);
            field.set(&mut self.scatter);
            field.set(&mut self.back_phase);
            field.set(&mut self.air);
            field.set(&mut self.forward_phase);
        }
    }
}

/// Reflections of a bright light in the lens of the camera.
#[derive(Clone, Debug, PartialEq)]
pub struct LensFlare {
    /// How much the color of the light counts.
    pub color_influence: f32,
    /// The factor for how far away they are still seen.
    pub fade_distance: f32,
    /// The pictures.
    pub sprites: Vec<LensSprite>,
    /// The last field of a picture that was read, as a number. There is none before the pictures begin.
    last_part: Option<u8>,
}

/// One picture of a [`LensFlare`].
#[derive(Clone, Debug, PartialEq)]
pub struct LensSprite {
    /// The file with its texture, in the folder `Textures`.
    pub texture: Option<String>,
    /// Its color. Red, green and blue go from 0 to 1.
    pub tint: [f32; 3],
    /// Its width and height.
    pub size: [f32; 2],
    /// Where it is on the line from the light through the middle of the picture.
    pub position: f32,
    /// How fast it fades when the light is not in the middle.
    pub angular_fade: f32,
    /// How well it covers what is behind it.
    pub opacity: f32,
    /// What nothing is known to use yet.
    pub flags: u32,
}

impl Default for LensFlare {
    fn default() -> Self {
        Self { color_influence: 0.0, fade_distance: 1.0, sprites: Vec::new(), last_part: None }
    }
}

impl Default for LensSprite {
    fn default() -> Self {
        Self { texture: None, tint: [1.0; 3], size: [0.1; 2], position: 1.0, angular_fade: 0.0, opacity: 1.0, flags: 1 }
    }
}

impl FormType for LensFlare {
    const TAG: Tag = Tag(*b"LENS");

    /// The original only takes away the pictures.
    fn again(&self) -> Self {
        Self { sprites: Vec::new(), last_part: None, ..*self }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"CNAM" => field.set(&mut self.color_influence),
            b"DNAM" if self.last_part.is_none() => field.set(&mut self.fade_distance),
            // How many pictures there are, which the fields after it show too.
            b"LFSP" => {
                field.skip();
                self.last_part = Some(u8::MAX);
            }
            b"DNAM" => {
                // Its name for the editor.
                self.sprite(0);
                field.skip();
            }
            b"FNAM" => self.sprite(1).texture = Some(field.text()),
            b"LFSD" => {
                let sprite = self.sprite(2);
                field.set(&mut sprite.tint);
                field.set(&mut sprite.size);
                field.set(&mut sprite.position);
                field.set(&mut sprite.angular_fade);
                field.set(&mut sprite.opacity);
                field.set(&mut sprite.flags);
            }
            _ => {}
        }
    }
}

impl LensFlare {
    /// Gives the picture that the next field is about. Each has up to three fields, which are always in the same
    /// order: with one that is not behind the last one, another picture begins.
    fn sprite(&mut self, part: u8) -> &mut LensSprite {
        let last = self.last_part.replace(part);
        if self.sprites.is_empty() || last.is_none_or(|last| part <= last) {
            self.sprites.push(LensSprite::default());
        }
        let last = self.sprites.len() - 1;
        &mut self.sprites[last]
    }
}

/// Something that gives light, such as a lamp.
#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    /// The name that players see.
    pub title: Option<String>,
    /// What it looks like, if it can be seen.
    pub model: SwappedModel,
    /// What happens when it is damaged.
    pub destructible: Option<Destructible>,
    /// Its actor values.
    pub properties: Properties,
    /// Its labels.
    pub keywords: Keywords,
    /// How long somebody can carry it, in seconds. -1 for ever.
    pub time: i32,
    /// How far the light goes.
    pub radius: u32,
    /// Red, green, blue and a byte without a meaning.
    pub color: Color,
    /// Bits for its kind, whether it flickers and whether it has shadows.
    pub flags: u32,
    /// How fast it gets darker towards the border of a beam.
    pub falloff_exponent: f32,
    /// How wide a beam is, in degrees.
    pub field_of_view: f32,
    /// Where shadows begin.
    pub near_distance: f32,
    /// One divided by how long it takes until the flicker begins again.
    pub flicker_rate: f32,
    /// How much its strength changes while it flickers.
    pub flicker_strength: f32,
    /// How far it moves while it flickers.
    pub flicker_movement: f32,
    /// How much light is lost everywhere.
    pub attenuation_constant: f32,
    /// How much light is lost far away.
    pub attenuation_scalar: f32,
    /// How fast light is lost far away.
    pub attenuation_exponent: f32,
    /// Where its rays in the air begin.
    pub god_rays_near: f32,
    /// What it costs.
    pub value: i32,
    /// What it weighs.
    pub weight: f32,
    /// How bright it is.
    pub fade: f32,
    /// What is heard near it.
    pub sound: Option<Link<Sound>>,
    /// A picture that is put before the light.
    pub gobo: Option<String>,
    /// What cameras see around it.
    pub lens_flare: Option<Link<LensFlare>>,
    /// Its rays in the air.
    pub god_rays: Option<Link<GodRays>>,
}

impl Default for Light {
    fn default() -> Self {
        Self {
            title: None,
            model: SwappedModel::default(),
            destructible: None,
            properties: Properties::default(),
            keywords: Keywords::default(),
            time: 0,
            radius: 0,
            color: [0; 4],
            flags: 0,
            falloff_exponent: 0.0,
            // The original sets this to 90 at first, but to 0 before it reads a record.
            field_of_view: 0.0,
            near_distance: 0.001,
            flicker_rate: 0.0,
            flicker_strength: 0.0,
            flicker_movement: 0.0,
            attenuation_constant: 0.0,
            attenuation_scalar: 1.0,
            // The original sets this before it reads a record, and only corrects it after `DATA`.
            attenuation_exponent: -1.0,
            god_rays_near: 10.0,
            value: 0,
            weight: 0.0,
            fade: 1.0,
            sound: None,
            gobo: None,
            lens_flare: None,
            god_rays: None,
        }
    }
}

impl Light {
    fn read_numbers(&mut self, field: &mut Field<'_>) {
        field.set(&mut self.time);
        field.set(&mut self.radius);
        field.set(&mut self.color);
        field.set(&mut self.flags);
        for number in [
            &mut self.falloff_exponent,
            &mut self.field_of_view,
            &mut self.near_distance,
            &mut self.flicker_rate,
            &mut self.flicker_strength,
            &mut self.flicker_movement,
            &mut self.attenuation_constant,
            &mut self.attenuation_scalar,
            &mut self.attenuation_exponent,
            &mut self.god_rays_near,
        ] {
            field.set(number);
        }
        // Older versions have neither.
        field.set(&mut self.value);
        field.set(&mut self.weight);

        // For the original, what is not a number is 0 too.
        if self.field_of_view == 0.0 || self.field_of_view.is_nan() {
            self.field_of_view = 90.0;
        }
        if self.falloff_exponent == 0.0 || self.falloff_exponent.is_nan() {
            self.falloff_exponent = 1.0;
        }
        if self.attenuation_exponent == -1.0 || self.attenuation_exponent.is_nan() {
            self.attenuation_constant = 0.0;
            self.attenuation_scalar = 1.0;
            self.attenuation_exponent = 2.0;
        }
        if self.flicker_rate > 1.0 {
            self.flicker_rate = 1.0;
        } else if self.flicker_rate < 0.0 || self.flicker_rate.is_nan() {
            self.flicker_rate = 0.0;
        }
    }
}

impl FormType for Light {
    const TAG: Tag = Tag(*b"LIGH");

    fn again(&self) -> Self {
        Self { gobo: self.gobo.clone(), ..Self::default() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        if Destructible::read(&mut self.destructible, field) {
            return;
        }
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"PRPS" => self.properties = Properties::read(field),
            b"DATA" => self.read_numbers(field),
            b"FNAM" => field.set(&mut self.fade),
            b"NAM0" => self.gobo = Some(field.text()),
            b"SNAM" => self.sound = field.link(),
            b"LNAM" => self.lens_flare = field.link(),
            b"WGDR" => self.god_rays = field.link(),
            _ => self.model.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.keywords.link(forms);
        self.properties.link(forms);
        if let Some(destructible) = &mut self.destructible {
            destructible.link(forms);
        }
        forms.link_sound(&mut self.sound);
    }
}
