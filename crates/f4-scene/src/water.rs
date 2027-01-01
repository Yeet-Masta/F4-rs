//! Water, and where it is outside.

use std::array;

use f4_core::maths::Transform;
use f4_forms::{
    Forms,
    cell::{Cell, CellKind},
    form::FormId,
    light::Color,
    water::{Water, WaterLook},
    weather::SkyColor,
};
use f4_render::{frame::linear, water_pass::Look};
use glam::{Vec2, Vec3, Vec4};

use crate::{light::color, sky::Sky};

/// The mesh of the water of a square of land. Its water has the look of a record, as all water has.
pub const SQUARE: &str = r"Water\DefaultProceduralWater.nif";

/// What water outside takes its colors from.
#[derive(Clone, Copy, Debug)]
pub struct Outside<'a> {
    /// The sky, which it reflects.
    pub sky: Sky<'a>,
    /// A factor for how bright the sky is.
    pub strength: f32,
    /// The usual water of the world, which all water looks like far away.
    pub usual: &'a Water,
}

/// How water looks when its waves have moved for so many seconds, in a room if there is nothing outside of it.
pub fn look(water: &Water, outside: Option<&Outside<'_>>, seconds: f32) -> Look {
    /// A number that the original never changes, and does not say what it is for.
    const ALWAYS: [f32; 2] = [250.0, 0.5];
    /// The least and the most for where waves end.
    const END: [f32; 2] = [1.0, 8191.0];
    const PERCENT: f32 = 0.01;
    let look = &water.look;
    let factor = outside.map_or(Vec3::ONE, |outside| outside.sky.color(SkyColor::WaterFactor));
    let own = |color: Color, other| (shaded(color) * factor).extend(other);
    let reflected = match outside {
        Some(Outside { sky, strength, .. }) => [SkyColor::Horizon, SkyColor::SkyLower, SkyColor::SkyUpper]
            .map(|which| (linear(sky.color(which)) * *strength).extend(1.0)),
        None => [own(look.reflection_color, 0.0); 3],
    };
    let far = outside.map_or(Vec4::W, |Outside { usual, .. }| own(usual.look.deep_color, usual.look.reflection));
    let [end, ..] = look.falloffs;
    let [least, most] = END;
    Look {
        shallow: own(look.shallow_color, look.sun_sparkle_power),
        deep: own(look.deep_color, look.sun_specular_strength),
        far,
        reflected,
        light_silt: own(look.light_silt_color, look.silt_amount),
        dark_silt: own(look.dark_silt_color, 0.0),
        surface: Vec4::new(look.sun_specular_power, look.reflection, f32::from(water.opacity) * PERCENT, ALWAYS[0]),
        distances: Vec4::new(end.clamp(least, most), ALWAYS[1], look.sun_sparkle_strength, look.depth.max(1.0)),
        waves: Vec4::new(
            look.surface_effect_falloff,
            look.wave_strength,
            look.shallow_wave_falloff,
            look.deep_wave_falloff,
        ),
        alpha: Vec4::new(look.shallow_alpha_range, look.deep_alpha_range, look.shallow_alpha, look.deep_alpha),
        colors: Vec4::new(look.shallow_color_range, look.deep_color_range, look.fresnel, look.shininess),
        amplitudes: Vec3::from(look.amplitudes).extend(look.displacement_dampener),
        scales: look.scales.into(),
        offsets: offsets(look, seconds),
    }
}

/// A color of a record as shaders compute with it.
fn shaded(shown: Color) -> Vec3 {
    linear(color(shown))
}

/// How far each layer of waves has moved after so many seconds, from 0 to 1.
fn offsets(look: &WaterLook, seconds: f32) -> [Vec2; 3] {
    array::from_fn(|layer| {
        let direction = Vec2::from(look.wind_directions[layer].to_radians().sin_cos());
        (direction * look.wind_speeds[layer] * seconds).map(|part| part.rem_euclid(1.0))
    })
}

/// Where the water of a cell outside is, if there is any above the `lowest` point of its land. `usual` is the height of
/// the water of its world.
pub fn place(cell: &Cell, lowest: f32, usual: f32) -> Option<Transform> {
    /// Cells with a height above this say that they have that of the world.
    const NO_HEIGHT: f32 = 2_147_483_648.0;
    let Some(CellKind::Land(own)) = &cell.kind else { return None };
    let height = if cell.water_height < NO_HEIGHT { cell.water_height } else { usual };
    let [x, y] = own.position.map(|place| place as f32 * Cell::SIZE + Cell::SIZE / 2.0);
    let place = Transform { translation: Vec3::new(x, y, height), ..Transform::IDENTITY };
    (cell.flags & Cell::HAS_WATER != 0 && lowest < height).then_some(place)
}

/// The water that is where nothing says which it is.
pub fn usual(forms: &Forms) -> Option<&Water> {
    const USUAL: FormId = FormId(0x18);
    forms.waters.get(USUAL).map(|form| &form.data)
}

#[cfg(test)]
mod tests {
    use f4_forms::cell::LandCell;

    use super::*;

    #[test]
    fn water_is_only_above_land_that_is_lower() {
        let cell = |flags, water_height| {
            let mut cell = Cell::default();
            (cell.flags, cell.water_height) = (flags, water_height);
            cell.kind = Some(CellKind::Land(LandCell { position: [-2, 1], ..LandCell::default() }));
            cell
        };
        let at = |height| Some(Transform { translation: Vec3::new(-6144.0, 6144.0, height), ..Transform::IDENTITY });
        let wet = Cell::HAS_WATER;
        assert_eq!(place(&cell(wet, 30.0), 29.0, 50.0), at(30.0));
        assert_eq!(place(&cell(wet, 30.0), 30.0, 50.0), None);
        assert_eq!(place(&cell(0, 30.0), 29.0, 50.0), None);
        // It does not say how high, or has the number that says so in files.
        assert_eq!(place(&cell(wet, f32::MAX), 49.0, 50.0), at(50.0));
        assert_eq!(place(&cell(wet, 2_147_483_648.0), 50.0, 50.0), None);
        let mut room = cell(wet, 30.0);
        room.kind = None;
        assert_eq!(place(&room, 29.0, 50.0), None);
    }
}
