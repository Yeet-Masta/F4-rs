//! Material files: how surfaces (`.bgsm`) and effects (`.bgem`) look.
//!
//! Most are binary. The original also reads them as JSON, and some of its own files are that.

mod extra;

use f4_core::name::Name;
use glam::{Vec2, Vec3};
use serde_json::{Map, Value};

use crate::{
    Error, Result,
    reader::{Number, Reader, text},
};

/// Declares structs with where to find each field in JSON, and what it is if it is missing there. In a
/// binary file the fields follow each other in this order.
macro_rules! materials {
    ($($(#[$about:meta])* pub struct $name:ident {
        $($(#[$field_about:meta])* pub $field:ident: $type:ty = $keys:expr, $default:expr;)*
    })*) => {$(
        $(#[$about])*
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name { $($(#[$field_about])* pub $field: $type,)* }

        impl $name {
            fn from_binary(reader: &mut Reader) -> Result<Self> {
                Ok(Self { $($field: <$type as Field>::read(reader)?,)* })
            }

            fn to_binary(&self, file: &mut Vec<u8>) {
                $(extra::Stored::store(&self.$field, file);)*
            }

            fn from_json(json: &Map<String, Value>) -> Result<Self> {
                Ok(Self { $($field: <$type as Field>::find(json, &$keys, $default)?,)* })
            }
        }
    )*};
}

materials! {
    /// What surfaces and effects have in common.
    pub struct Common {
        /// Whether textures repeat.
        pub tiling: Tiling = ["bTileU", "bTileV"], Tiling { u: true, v: true };
        /// Moves the textures.
        pub uv_offset: Vec2 = ["fUOffset", "fVOffset"], Vec2::ZERO;
        /// Stretches the textures.
        pub uv_scale: Vec2 = ["fUScale", "fVScale"], Vec2::ONE;
        /// How solid it is.
        pub alpha: f32 = ["fAlpha"], 1.0;
        /// How to mix it with what is behind.
        pub blend: Option<Blend> = ["eAlphaBlendMode"], None;
        /// Pixels with less alpha than this are left out, if `alpha_test` is on.
        pub alpha_threshold: u8 = ["fAlphaTestRef"], 128;
        /// Whether to leave out pixels.
        pub alpha_test: bool = ["bAlphaTest"], false;
        /// Whether it hides what is drawn later behind it.
        pub depth_write: bool = ["bZBufferWrite"], true;
        /// Whether things in front hide it.
        pub depth_test: bool = ["bZBufferTest"], true;
        /// Whether it reflects what is on the screen.
        pub screen_reflections: bool = ["bScreenSpaceReflections"], false;
        /// The same when it is wet.
        pub wet_screen_reflections: bool = ["bWetnessControl_ScreenSpaceReflections"], false;
        /// Whether it lies on another surface.
        pub decal: bool = ["bDecal"], false;
        /// Whether to draw the back of triangles too.
        pub two_sided: bool = ["bTwoSided"], false;
        /// Whether it stays visible in the distance, if it lies on another surface.
        pub decal_no_fade: bool = ["bDecalNoFade"], false;
        /// Whether nothing counts as hidden behind it.
        pub non_occluder: bool = ["bNonOccluder"], false;
        /// Whether it bends what is behind it.
        pub refraction: bool = ["bRefraction"], false;
        /// Whether it does so less towards the edges.
        pub refraction_falloff: bool = ["bRefractionFalloff"], false;
        /// How much it does so.
        pub refraction_power: f32 = ["fRefractionPower"], 0.0;
        /// Whether it reflects a fixed environment.
        pub environment: bool = ["bEnvironmentMapping"], false;
        /// Strength of that reflection.
        pub environment_scale: f32 = ["fEnvironmentMappingMaskScale"], 1.0;
        /// Whether its colors come from a palette.
        pub palette_color: bool = ["bGrayscaleToPaletteColor"], false;
    }

    /// What only effects have.
    pub struct EffectParts {
        /// File of the color texture.
        pub base_texture: Texture = ["sBaseTexture"], Texture::default();
        /// File of the palette.
        pub palette_texture: Texture = ["sGreyscaleTexture", "sGrayscaleTexture"], Texture::default();
        /// File of the environment to reflect.
        pub environment_texture: Texture = ["sEnvmapTexture"], Texture::default();
        /// File of the normals.
        pub normal_texture: Texture = ["sNormalTexture"], Texture::default();
        /// File that says where it reflects.
        pub environment_mask_texture: Texture = ["sEnvmapMaskTexture"], Texture::default();
        /// Whether it is blood.
        pub blood: bool = ["bBloodEnabled"], false;
        /// Whether light falls on it.
        pub lighting: bool = ["bEffectLightingEnabled"], false;
        /// Whether its alpha depends on the angle.
        pub falloff: bool = ["bFalloffEnabled"], false;
        /// Whether its color depends on the angle.
        pub color_falloff: bool = ["bFalloffColorEnabled"], false;
        /// Whether its alpha comes from a palette.
        pub palette_alpha: bool = ["bGrayscaleToPaletteAlpha"], false;
        /// Whether it is soft where it touches other things.
        pub soft: bool = ["bSoftEnabled"], false;
        /// Factor for the color.
        pub color: Vec3 = ["cBaseColor", "uBaseColor"], Vec3::ONE;
        /// Another factor for the color.
        pub color_scale: f32 = ["fBaseColorScale"], 1.0;
        /// How it depends on the angle.
        pub falloff_range: Falloff = [], Falloff::default();
        /// How much light falls on it.
        pub lighting_influence: f32 = ["fLightingInfluence"], 0.0;
        /// The sharpest version of the environment to reflect.
        pub environment_min_level: u8 = ["iEnvmapMinLOD"], 0;
        /// How deep behind it things must be for it to be fully visible.
        pub soft_depth: f32 = ["fSoftDepth"], 0.0;
    }

    /// What only surfaces have.
    pub struct SurfaceParts {
        /// File of the color texture.
        pub diffuse_texture: Texture = ["sDiffuseTexture"], Texture::default();
        /// File of the normals.
        pub normal_texture: Texture = ["sNormalTexture"], Texture::default();
        /// File with smoothness and strength of reflections.
        pub smooth_specular_texture: Texture = ["sSmoothSpecTexture"], Texture::default();
        /// File of the palette.
        pub palette_texture: Texture = ["sGreyscaleTexture"], Texture::default();
        /// File of the environment to reflect.
        pub environment_texture: Texture = ["sEnvmapTexture"], Texture::default();
        /// File of its own light.
        pub glow_texture: Texture = ["sGlowTexture"], Texture::default();
        /// File of the lower layer.
        pub inner_layer_texture: Texture = ["sInnerLayerTexture"], Texture::default();
        /// File of the wrinkles of a face.
        pub wrinkles_texture: Texture = ["sWrinklesTexture"], Texture::default();
        /// File with the height of the surface.
        pub displacement_texture: Texture = ["sDisplacementTexture"], Texture::default();
        /// Only for the editor.
        pub editor_alpha_threshold: bool = ["bEnableEditorAlphaRef"], false;
        /// Whether its edges are brighter.
        pub rim_lighting: bool = ["bRimLighting"], false;
        /// Falloff of that light.
        pub rim_power: f32 = ["fRimPower"], 2.0;
        /// Strength of light from behind.
        pub back_light_power: f32 = ["fBackLightPower"], 0.0;
        /// Whether light gets through it.
        pub subsurface_lighting: bool = ["bSubsurfaceLighting"], false;
        /// How far it does.
        pub subsurface_rolloff: f32 = ["fSubsurfaceLightingRolloff"], 0.3;
        /// Whether it reflects lights.
        pub specular: bool = ["bSpecularEnabled"], true;
        /// Color of these reflections.
        pub specular_color: Vec3 = ["cSpecularColor"], Vec3::ONE;
        /// Strength of these reflections.
        pub specular_scale: f32 = ["fSpecularMult"], 80.0;
        /// How smooth it is.
        pub smoothness: f32 = ["fSmoothness"], 1.0;
        /// Falloff of reflections towards the edges.
        pub fresnel_power: f32 = ["fFresnelPower"], 5.0;
        /// Strength of reflections when wet. -1 means no change, as in the next five.
        pub wet_specular_scale: f32 = ["fWetnessControl_SpecScale"], -1.0;
        /// How sharp reflections are when wet.
        pub wet_specular_power: f32 = ["fWetnessControl_SpecPowerScale"], -1.0;
        /// The least strength of reflections when wet.
        pub wet_specular_min: f32 = ["fWetnessControl_SpecMin"], -1.0;
        /// Strength of the reflected environment when wet.
        pub wet_environment_scale: f32 = ["fWetnessControl_EnvMapScale"], -1.0;
        /// Falloff of reflections when wet.
        pub wet_fresnel_power: f32 = ["fWetnessControl_FresnelPower"], -1.0;
        /// How metallic it is when wet.
        pub wet_metalness: f32 = ["fWetnessControl_Metalness"], -1.0;
        /// The material that the game takes for wet surfaces.
        pub root_material: Name = ["sRootMaterialPath"], Name::new("");
        /// Whether reflections are stretched, as on hair.
        pub anisotropic: bool = ["bAnisoLighting"], false;
        /// Color of its own light.
        pub emissive_color: Option<Vec3> = ["bEmitEnabled", "cEmittanceColor"], None;
        /// Strength of its own light.
        pub emissive_scale: f32 = ["fEmittanceMult"], 1.0;
        /// Whether normals are relative to the object and not to the surface.
        pub model_space_normals: bool = ["bModelSpaceNormals"], false;
        /// Whether the color of its light comes from the place that it is in.
        pub external_emittance: bool = ["bExternalEmittance"], false;
        /// Whether light from behind is visible.
        pub back_lighting: bool = ["bBackLighting"], false;
        /// Whether shadows fall on it.
        pub receive_shadows: bool = ["bReceiveShadows"], false;
        /// Whether it hides a secret.
        pub hide_secret: bool = ["bHideSecret"], false;
        /// Whether it has a shadow.
        pub cast_shadows: bool = ["bCastShadows"], false;
        /// Whether it dissolves when it fades.
        pub dissolve_fade: bool = ["bDissolveFade"], false;
        /// Whether to take shadows from the mask on the screen.
        pub assume_shadow_mask: bool = ["bAssumeShadowmask"], false;
        /// Whether its own light comes from a texture.
        pub glow_map: bool = ["bGlowmap"], false;
        /// Whether it is a window.
        pub environment_window: bool = ["bEnvironmentMappingWindow"], false;
        /// Whether it is an eye.
        pub environment_eye: bool = ["bEnvironmentMappingEye"], false;
        /// Whether it is hair.
        pub hair: bool = ["bHair"], false;
        /// Color of the hair.
        pub hair_color: Vec3 = ["cHairTintColor"], Vec3::splat(128.0 / 255.0);
        /// Whether it is part of a tree.
        pub tree: bool = ["bTree"], false;
        /// Whether it is a face.
        pub face: bool = ["bFacegen"], false;
        /// Whether it is skin with a tint.
        pub skin_tint: bool = ["bSkinTint"], false;
        /// Whether the graphics card divides its triangles further.
        pub tessellate: bool = ["bTessellate"], false;
        /// Added to the height of the surface.
        pub displacement_bias: f32 = ["fDisplacementTextureBias"], -0.5;
        /// Factor for the height of the surface.
        pub displacement_scale: f32 = ["fDisplacementTextureScale"], 10.0;
        /// How round the divided triangles get.
        pub tessellation_roundness: f32 = ["fTessellationPNScale"], 1.0;
        /// How far to divide triangles.
        pub tessellation_factor: f32 = ["fTessellationBaseFactor"], 1.0;
        /// Where to stop dividing them.
        pub tessellation_distance: f32 = ["fTessellationFadeDistance"], 0.0;
        /// Which line of the palette to use.
        pub palette_scale: f32 = ["fGrayscaleToPaletteScale"], 1.0;
        /// Whether alpha makes reflections weaker.
        pub skew_specular_alpha: bool = ["bSkewSpecularAlpha"], false;
    }
}

/// How a surface looks (`.bgsm`).
#[derive(Clone, Debug, PartialEq)]
pub struct Surface {
    /// What effects have too.
    pub common: Common,
    /// The rest.
    pub parts: SurfaceParts,
}

/// How an effect looks (`.bgem`).
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    /// What surfaces have too.
    pub common: Common,
    /// The rest.
    pub parts: EffectParts,
}

/// Whether textures repeat past their edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tiling {
    /// To the left and right.
    pub u: bool,
    /// To the top and bottom.
    pub v: bool,
}

/// How to mix a color with what is behind it, as numbers of the game's modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blend {
    /// Factor for the color.
    pub source: u32,
    /// Factor for what is behind.
    pub destination: u32,
}

/// How an effect depends on the angle from which one looks at it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Falloff {
    /// Cosine of the angle where the change starts.
    pub start: f32,
    /// Cosine of the angle where the change ends.
    pub stop: f32,
    /// Alpha at the start.
    pub start_alpha: f32,
    /// Alpha at the end.
    pub stop_alpha: f32,
}

/// The path of a texture file below `Textures`, or nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Texture(pub Box<str>);

impl Surface {
    /// Reads a whole file.
    ///
    /// # Errors
    ///
    /// If the data is no such file.
    pub fn read(data: &[u8]) -> Result<Self> {
        let mut material = match json(data)? {
            Some(json) => {
                let mut parts = SurfaceParts::from_json(&json)?;
                parts.glow_map &= !parts.glow_texture.0.is_empty();
                // Nothing shows why, but this is what the original does.
                if !json.contains_key("fGrayscaleToPaletteScale") {
                    parts.palette_scale = parts.hair_color.x;
                }
                Self { common: Common::from_json(&json)?, parts }
            }
            None => {
                let mut reader = open(data, b"BGSM")?;
                let common = Common::from_binary(&mut reader)?;
                let parts = SurfaceParts::from_binary(&mut reader)?;
                reader.finish()?;
                Self { common, parts }
            }
        };
        if material.parts.root_material.is_empty() {
            material.parts.root_material = Name::new(DEFAULT_ROOT);
        }
        Ok(material)
    }
}

impl Effect {
    /// Reads a whole file.
    ///
    /// # Errors
    ///
    /// If the data is no such file.
    pub fn read(data: &[u8]) -> Result<Self> {
        let mut material = match json(data)? {
            Some(json) => {
                let mut common = Common::from_json(&json)?;
                let parts = EffectParts::from_json(&json)?;
                common.environment |= !parts.environment_texture.0.is_empty();
                Self { common, parts }
            }
            None => {
                let mut reader = open(data, b"BGEM")?;
                let common = Common::from_binary(&mut reader)?;
                let parts = EffectParts::from_binary(&mut reader)?;
                reader.finish()?;
                Self { common, parts }
            }
        };
        material.common.non_occluder |= !material.common.depth_write;
        Ok(material)
    }
}

fn open<'a>(data: &'a [u8], signature: &[u8]) -> Result<Reader<'a>> {
    let mut reader = Reader::new(data);
    if reader.bytes(4)? != signature {
        return Err(reader.invalid("this is not a material of this kind"));
    }
    match reader.read()? {
        VERSION => Ok(reader),
        version => Err(reader.invalid(format!("version {version} of materials is not known"))),
    }
}

/// The contents of a file that is JSON. What follows the last bracket does not count.
fn json(data: &[u8]) -> Result<Option<Map<String, Value>>> {
    if !data.trim_ascii_start().starts_with(b"{") {
        return Ok(None);
    }
    let end = data.iter().rposition(|&byte| byte == b'}').map_or(0, |end| end + 1);
    let json = serde_json::from_slice(&data[..end]);
    json.map(Some).map_err(|error| wrong(error.to_string()))
}

fn wrong(problem: impl Into<String>) -> Error {
    Error::Invalid { position: 0, problem: problem.into() }
}

/// The only version of binary files.
const VERSION: u32 = 2;
/// The root material that the game takes if a material does not name one.
const DEFAULT_ROOT: &str = r"template\defaultTemplate_wet.bgsm";

/// Something in a material file.
trait Field: Sized {
    /// Reads it from a binary file.
    fn read(reader: &mut Reader) -> Result<Self>;

    /// Finds it in JSON. The first of `keys` that is there counts, unless the type needs several.
    fn find(json: &Map<String, Value>, keys: &[&str], default: Self) -> Result<Self>;
}

/// Finds the first of `keys` that is there and turns it into something else.
fn convert<T>(
    json: &Map<String, Value>,
    keys: &[&str],
    default: T,
    convert: impl FnOnce(&Value) -> Option<T>,
) -> Result<T> {
    let Some((key, value)) = keys.iter().find_map(|key| Some((key, json.get(*key)?))) else { return Ok(default) };
    convert(value).ok_or_else(|| wrong(format!("{key} is {value}")))
}

impl Field for bool {
    fn read(reader: &mut Reader) -> Result<Self> {
        Ok(reader.read::<u8>()? != 0)
    }

    fn find(json: &Map<String, Value>, keys: &[&str], default: Self) -> Result<Self> {
        convert(json, keys, default, Value::as_bool)
    }
}

impl Field for u8 {
    fn read(reader: &mut Reader) -> Result<Self> {
        reader.read()
    }

    fn find(json: &Map<String, Value>, keys: &[&str], default: Self) -> Result<Self> {
        convert(json, keys, default, |value| Some(value.as_f64()? as Self))
    }
}

impl Field for f32 {
    fn read(reader: &mut Reader) -> Result<Self> {
        reader.read()
    }

    fn find(json: &Map<String, Value>, keys: &[&str], default: Self) -> Result<Self> {
        convert(json, keys, default, |value| Some(value.as_f64()? as Self))
    }
}

impl Field for Vec2 {
    fn read(reader: &mut Reader) -> Result<Self> {
        reader.read().map(Self::from_array)
    }

    fn find(json: &Map<String, Value>, keys: &[&str], default: Self) -> Result<Self> {
        let [x, y] = [0, 1].map(|axis| f32::find(json, &keys[axis..=axis], default[axis]));
        Ok(Self::new(x?, y?))
    }
}

/// A color.
impl Field for Vec3 {
    fn read(reader: &mut Reader) -> Result<Self> {
        reader.read().map(Self::from_array)
    }

    fn find(json: &Map<String, Value>, keys: &[&str], default: Self) -> Result<Self> {
        convert(json, keys, default, |value| {
            let text = value.as_str()?;
            let digits = text.strip_prefix('#').unwrap_or(text);
            if digits.eq_ignore_ascii_case("fff") {
                return Some(Self::ONE);
            }
            let digits = if digits == "000" { "000000" } else { digits };
            let part = |start| Some(f32::from(u8::from_str_radix(digits.get(start..start + 2)?, 16).ok()?) / 255.0);
            Some(Self::new(part(0)?, part(2)?, part(4)?))
        })
    }
}

/// The color of light that can be off.
impl Field for Option<Vec3> {
    fn read(reader: &mut Reader) -> Result<Self> {
        bool::read(reader)?.then(|| Vec3::read(reader)).transpose()
    }

    fn find(json: &Map<String, Value>, keys: &[&str], default: Self) -> Result<Self> {
        let on = bool::find(json, &keys[..1], default.is_some())?;
        on.then(|| Vec3::find(json, &keys[1..], Vec3::ONE)).transpose()
    }
}

impl Field for Tiling {
    fn read(reader: &mut Reader) -> Result<Self> {
        match reader.read::<u32>()? {
            mode @ 0..=3 => Ok(Self { u: mode & 2 != 0, v: mode & 1 != 0 }),
            mode => Err(reader.invalid(format!("no such way to repeat a texture: {mode}"))),
        }
    }

    fn find(json: &Map<String, Value>, keys: &[&str], default: Self) -> Result<Self> {
        Ok(Self { u: bool::find(json, &keys[..1], default.u)?, v: bool::find(json, &keys[1..], default.v)? })
    }
}

impl Field for Option<Blend> {
    fn read(reader: &mut Reader) -> Result<Self> {
        let on = bool::read(reader)?;
        let [source, destination] = reader.read()?;
        Ok(on.then_some(Blend { source, destination }))
    }

    fn find(json: &Map<String, Value>, keys: &[&str], default: Self) -> Result<Self> {
        convert(json, keys, default, |mode| {
            let blend = |source, destination| Some(Some(Blend { source, destination }));
            match mode.as_str()?.to_ascii_lowercase().as_str() {
                "" | "none" => Some(None),
                "standard" => blend(6, 7),
                "additive" => blend(6, 0),
                "multiplicative" => blend(4, 1),
                _ => None,
            }
        })
    }
}

impl Field for Falloff {
    fn read(reader: &mut Reader) -> Result<Self> {
        let [start, stop, start_alpha, stop_alpha] = reader.read()?;
        Ok(Self { start, stop, start_alpha, stop_alpha })
    }

    fn find(json: &Map<String, Value>, _: &[&str], _: Self) -> Result<Self> {
        let number = |key| f32::find(json, &[key], 0.0);
        Ok(Self {
            start: number("fFalloffStartAngle")?.to_radians().cos(),
            stop: number("fFalloffStopAngle")?.to_radians().cos(),
            start_alpha: number("fFalloffStartOpacity")?,
            stop_alpha: number("fFalloffStopOpacity")?,
        })
    }
}

fn sized_text(reader: &mut Reader) -> Result<Box<str>> {
    let length = u32::read(reader)?;
    Ok(text(reader.bytes(length as usize)?).into())
}

impl Field for Name {
    fn read(reader: &mut Reader) -> Result<Self> {
        Ok(Self::new(&sized_text(reader)?))
    }

    fn find(json: &Map<String, Value>, keys: &[&str], default: Self) -> Result<Self> {
        convert(json, keys, default, |value| value.as_str().map(Self::new))
    }
}

impl Field for Texture {
    fn read(reader: &mut Reader) -> Result<Self> {
        sized_text(reader).map(Self)
    }

    fn find(json: &Map<String, Value>, keys: &[&str], default: Self) -> Result<Self> {
        convert(json, keys, default, |value| {
            let path = value.as_str()?;
            let path = path.strip_prefix(['\\', '/']).unwrap_or(path);
            Some(Self(path.replace(r"\\", r"\").into()))
        })
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::{Blend, Effect, Surface};

    #[test]
    fn json_has_other_values_for_what_is_missing() {
        let surface =
            Surface::read(b" { \"cHairTintColor\": \"#ff8000\", \"bGlowmap\": true, \"bEmitEnabled\": true } rest");
        let surface = surface.unwrap();
        assert!(surface.common.tiling.u && surface.common.depth_write && !surface.parts.glow_map);
        assert_eq!(surface.parts.hair_color, Vec3::new(1.0, 128.0 / 255.0, 0.0));
        assert_eq!(surface.parts.palette_scale, 1.0);
        assert_eq!(surface.parts.emissive_color, Some(Vec3::ONE));
        assert_eq!(&*surface.parts.root_material, r"template\defaultTemplate_wet.bgsm");
    }

    #[test]
    fn json_of_an_effect() {
        let effect = br##"{ "eAlphaBlendMode": "Additive", "sEnvmapTexture": "\\a\\\\b.dds", "uBaseColor": "000",
            "bZBufferWrite": false, "fFalloffStopAngle": 60 }"##;
        let effect = Effect::read(effect).unwrap();
        assert_eq!(effect.common.blend, Some(Blend { source: 6, destination: 0 }));
        assert!(effect.common.environment && effect.common.non_occluder);
        assert_eq!(&*effect.parts.environment_texture.0, r"a\b.dds");
        assert_eq!(effect.parts.color, Vec3::ZERO);
        assert!((effect.parts.falloff_range.stop - 0.5).abs() < 1e-6);
        assert_eq!(effect.parts.falloff_range.start, 1.0);
    }

    #[test]
    fn what_is_wrong_is_an_error() {
        for data in [&b"BGSM\x03\0\0\0"[..], b"BGEM\x02\0\0\0", b"{ \"fAlpha\": \"x\" }", b"{ \"fAlpha\": 1", b""] {
            assert!(Surface::read(data).is_err(), "{data:?}");
        }
    }
}
