//! Light and textures that are laid over what an effect is on.

use f4_formats::plugin::Tag;

use crate::{Any, FormType, Forms, Link, light::Color, model::Model, record::Field};

/// How something looks while an effect is on it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EffectShader {
    /// A model that is shown around it.
    pub model: Model,
    /// The texture that is laid over it, in the folder `Textures`, as are the others.
    pub texture: Option<String>,
    /// The texture with the holes that it gets.
    pub holes: Option<String>,
    /// The texture with colors for each brightness.
    pub palette: Option<String>,
    /// How colors are put together, as numbers of Direct3D: the factor for the new color, what is done, and the
    /// factor for the old color.
    pub blend: [u32; 3],
    /// Which of two things at the same place is seen, as a number of Direct3D.
    pub depth_test: u32,
    /// What is seen all over it.
    pub fill: Glow,
    /// The colors of `fill`, one after the other.
    pub fill_colors: [Color; 3],
    /// The factors for `fill_colors`.
    pub fill_scales: [f32; 3],
    /// When each of `fill_colors` is there, in seconds.
    pub fill_times: [f32; 3],
    /// How fast the texture moves.
    pub texture_speed: [f32; 2],
    /// How often the texture is there.
    pub texture_scale: [f32; 2],
    /// What is seen at its edges.
    pub edge: Glow,
    /// The color of `edge`.
    pub edge_color: Color,
    /// How narrow `edge` is.
    pub edge_falloff: f32,
    /// When the holes begin and end to grow, in seconds.
    pub hole_times: [f32; 2],
    /// How large the holes are at these times, from 0 to 255.
    pub hole_sizes: [f32; 2],
    /// The sound.
    pub sound: Option<Link<Any>>,
    /// See the constants.
    pub flags: u32,
    /// How many bones deep it goes.
    pub bone_depth: u8,
}

/// How strong something is seen over time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Glow {
    /// How long it takes to appear, in seconds.
    pub fade_in: f32,
    /// How long it stays, in seconds.
    pub full_time: f32,
    /// How long it takes to go down to `lasting`, in seconds.
    pub fade_out: f32,
    /// How strong it is after that, as a share of 1.
    pub lasting: f32,
    /// How much it goes up and down.
    pub pulse: f32,
    /// How often it goes up and down in a second.
    pub pulse_frequency: f32,
    /// How strong it is while it stays, as a share of 1.
    pub full: f32,
}

impl EffectShader {
    /// The flag of one without `fill` and `edge`.
    pub const NO_TEXTURE: u32 = 1;
    /// The flag of one with colors from `palette`.
    pub const PALETTE_COLOR: u32 = 1 << 1;
    /// The flag of one with how well it covers from `palette`.
    pub const PALETTE_ALPHA: u32 = 1 << 2;
    /// The flag of one without particles.
    pub const NO_PARTICLES: u32 = 1 << 3;
    /// The flag of one whose `edge` makes things darker.
    pub const DARK_EDGE: u32 = 1 << 4;
    /// The flag of one that is only on skin.
    pub const SKIN_ONLY: u32 = 1 << 5;
    /// The flag of one that covers all alike, whatever its texture says.
    pub const IGNORES_ALPHA: u32 = 1 << 6;
    /// The flag of one whose texture is laid on from outside.
    pub const PROJECTS_TEXTURE: u32 = 1 << 7;
    /// The flag of one that is also where the texture below cannot be seen.
    pub const IGNORES_BASE_ALPHA: u32 = 1 << 8;
    /// The flag of one that is lit.
    pub const IS_LIT: u32 = 1 << 9;
    /// The flag of one that is not on weapons.
    pub const NO_WEAPONS: u32 = 1 << 10;
    /// The flag of one that can be seen through.
    pub const HAS_ALPHA: u32 = 1 << 11;
    /// The flag of one that is on limbs that are off if there are any.
    pub const PREFERS_LOST_LIMB: u32 = 1 << 12;
    /// The flag of one that is on blood.
    pub const USES_BLOOD: u32 = 1 << 24;

    /// The first version of the editor's format without what is about particles.
    const NO_OLD_PARTICLES: u16 = 106;
}

impl FormType for EffectShader {
    const TAG: Tag = Tag(*b"EFSH");

    /// The original leaves all but the model and the textures.
    fn again(&self) -> Self {
        Self { model: Model::default(), texture: None, holes: None, palette: None, ..self.clone() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"ICON" => self.texture = Some(field.text()),
            b"NAM7" => self.holes = Some(field.text()),
            b"NAM8" => self.palette = Some(field.text()),
            // The original does nothing with these any more.
            b"ICO2" | b"NAM9" => field.skip(),
            b"DATA" if field.version >= Field::NO_OLD_DATA => field.skip(),
            b"DNAM" => self.read_data(field),
            _ => self.model.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        forms.link_sound(&mut self.sound);
    }
}

impl EffectShader {
    fn read_data(&mut self, field: &mut Field<'_>) {
        let is_old = field.version < Self::NO_OLD_PARTICLES;
        /// Passes over what only old versions have.
        fn pass<const SIZE: usize>(field: &mut Field<'_>, is_old: bool) {
            if is_old {
                let _old: Option<[u8; SIZE]> = field.number();
            }
        }
        pass::<1>(field, is_old);
        field.set(&mut self.blend[0]);
        field.set(&mut self.blend[1]);
        field.set(&mut self.depth_test);
        field.set(&mut self.fill_colors[0]);
        self.fill.read(field);
        field.set(&mut self.texture_speed);
        field.set(&mut self.edge_falloff);
        field.set(&mut self.edge_color);
        self.edge.read(field);
        field.set(&mut self.fill.full);
        field.set(&mut self.edge.full);
        field.set(&mut self.blend[2]);
        pass::<152>(field, is_old);
        field.set(&mut self.hole_times);
        field.set(&mut self.hole_sizes);
        pass::<44>(field, is_old);
        self.sound = field.link();
        field.set(&mut self.fill_colors[1]);
        field.set(&mut self.fill_colors[2]);
        if !is_old {
            field.set(&mut self.bone_depth);
        }
        field.set(&mut self.fill_scales);
        field.set(&mut self.fill_times);
        pass::<40>(field, is_old);
        field.set(&mut self.flags);
        field.set(&mut self.texture_scale);
        pass::<2>(field, is_old);
    }
}

impl Glow {
    /// Reads all but `full`.
    fn read(&mut self, field: &mut Field<'_>) {
        field.set(&mut self.fade_in);
        field.set(&mut self.full_time);
        field.set(&mut self.fade_out);
        field.set(&mut self.lasting);
        field.set(&mut self.pulse);
        field.set(&mut self.pulse_frequency);
    }
}
