//! The light in a cell.

use f4_core::maths::{AngleOrder, Transform, rotation};
use f4_forms::{
    Forms,
    cell::{Cell, CellKind},
    light::{Color, Light, LightingTemplate, RoomLight},
    placed::PlacedObject,
};
use f4_render::{
    frame::Fog,
    light::{Ambient, Lamp, Sun},
};
use glam::{Vec2, Vec3};

/// The light of a lamp that somebody has placed, or nothing if it is off. `place` is where its light comes from.
///
/// All lamps shine in all directions here, also those that the original gives a cone or half a sphere.
pub fn lamp(light: &Light, thing: &PlacedObject, place: &Transform) -> Option<Lamp> {
    const STARTS_OFF: u32 = 0x20;
    const LEAST_RADIUS: f32 = 0.1;
    if light.flags & STARTS_OFF != 0 {
        return None;
    }
    let radius = light.radius as f32 + thing.radius.unwrap_or(0.0);
    Some(Lamp {
        position: place.translation,
        radius: if radius > 0.0 { radius } else { LEAST_RADIUS },
        color: color(light.color),
        strength: light.fade + thing.light.as_ref().map_or(0.0, |changes| changes.fade),
        fade: 1.0,
        falloff: [light.attenuation_constant, light.attenuation_scalar, light.attenuation_exponent],
    })
}

/// What a room takes from its template, if it has one.
mod inherited {
    pub const AMBIENT: u32 = 1;
    pub const COLOR: u32 = 2;
    pub const FOG_LAYERS: u32 = 4;
    pub const FOG_START: u32 = 8;
    pub const FOG_END: u32 = 0x10;
    pub const DIRECTION: u32 = 0x20;
    pub const FOG_POWER: u32 = 0x100;
    pub const FOG_LIMIT: u32 = 0x200;
}

/// The light of a room itself, and its template.
struct RoomSource<'a> {
    own: &'a RoomLight,
    template: Option<&'a LightingTemplate>,
}

impl<'a> RoomSource<'a> {
    fn new(cell: &'a Cell, forms: &'a Forms) -> Option<Self> {
        let Some(CellKind::Room(own)) = &cell.kind else { return None };
        let template = cell.lighting.and_then(|lighting| forms.get(lighting)).map(|form| &form.data);
        Some(Self { own, template })
    }

    /// The template, if the room takes this from it.
    fn template(&self, part: u32) -> Option<&'a LightingTemplate> {
        self.template.filter(|_| self.own.inherited & part != 0)
    }

    /// Where the room has this from.
    fn light(&self, part: u32) -> &'a RoomLight {
        self.template(part).map_or(self.own, |template| &template.light)
    }
}

/// The light that is everywhere in a room, or nothing if the cell is not a room.
pub fn room(cell: &Cell, forms: &Forms) -> Option<(Sun, Ambient)> {
    let source = RoomSource::new(cell, forms)?;
    let ambient = source.template(inherited::AMBIENT).map_or(&source.own.ambient, |template| &template.ambient);
    let sun = Sun {
        direction: direction(source.light(inherited::DIRECTION)),
        color: color(source.light(inherited::COLOR).directional_color),
        strength: 1.0,
        image_strength: 1.0,
        glare: 0.0,
        fog_power: 1.0,
    };
    Some((sun, Ambient { sides: ambient.colors.map(|sides| sides.map(color)) }))
}

/// The fog in a room, or nothing if the cell is not a room.
pub fn fog(cell: &Cell, forms: &Forms) -> Option<Fog> {
    const FARTHEST: f32 = 163_840.0;
    /// Where fog begins that does not say it, as part of where it ends.
    const START: f32 = 0.17;
    let source = RoomSource::new(cell, forms)?;
    let fog = |part| &source.light(part).fog;
    let [_, end] = fog(inherited::FOG_END).distance;
    let end = if end > 0.0 && end <= FARTHEST { end } else { FARTHEST };
    let [start, _] = fog(inherited::FOG_START).distance;
    let start = if start > 0.0 && start <= end { start } else { end * START };
    let layers = fog(inherited::FOG_LAYERS);
    let [near_low, far_low] = [0, 1].map(|end| color(layers.colors[end]) * layers.color_scales[end]);
    let [near_high, far_high] = [0, 1].map(|end| color(layers.high_colors[end]) * layers.high_color_scales[end]);
    Some(Fog {
        range: Vec2::new(start, end),
        near_low,
        near_high,
        far_low,
        far_high,
        power: fog(inherited::FOG_POWER).power,
        limit: fog(inherited::FOG_LIMIT).limit,
        high_density: layers.high_density,
        near_height: layers.border.into(),
        far_height: layers.far_border.into(),
    })
}

/// Where the light from one side goes.
pub fn direction(light: &RoomLight) -> Vec3 {
    let [height, direction] = [light.height, light.direction].map(|angle| (angle as f32).to_radians());
    rotation::from_angles(AngleOrder::Zyx, Vec3::new(0.0, height, direction)).x_axis
}

fn color([red, green, blue, _]: Color) -> Vec3 {
    Vec3::new(red.into(), green.into(), blue.into()) / 255.0
}

#[cfg(test)]
mod tests {
    use f4_forms::{
        form::{FormId, Link},
        placed::LightChanges,
    };

    use super::*;
    use crate::testing::{forms, record};

    #[test]
    fn placed_lamps_differ_from_their_kind() {
        let light = Light {
            radius: 100,
            color: [255, 51, 0, 9],
            fade: 1.5,
            attenuation_constant: 0.1,
            attenuation_scalar: 0.2,
            attenuation_exponent: 3.0,
            ..Light::default()
        };
        let place = Transform { translation: Vec3::ONE, ..Transform::IDENTITY };
        let mut thing = PlacedObject::default();
        let expected = Lamp {
            position: Vec3::ONE,
            radius: 100.0,
            color: Vec3::new(1.0, 0.2, 0.0),
            strength: 1.5,
            fade: 1.0,
            falloff: [0.1, 0.2, 3.0],
        };
        assert_eq!(lamp(&light, &thing, &place), Some(expected));
        thing.radius = Some(-30.0);
        thing.light = Some(Box::new(LightChanges { fade: -0.5, ..LightChanges::default() }));
        assert_eq!(lamp(&light, &thing, &place), Some(Lamp { radius: 70.0, strength: 1.0, ..expected }));
        thing.radius = Some(-100.0);
        assert_eq!(lamp(&light, &thing, &place).unwrap().radius, 0.1);
        assert_eq!(lamp(&Light { flags: 0x20, ..light }, &thing, &place), None);
    }

    #[test]
    fn rooms_take_light_from_their_template() {
        /// Where the color of the light from one side is, and its two angles.
        const COLOR: usize = 4;
        const ANGLES: usize = 20;
        let mut data = [0; 72];
        data[COLOR..COLOR + 4].copy_from_slice(&[0, 255, 0, 0]);
        data[ANGLES..ANGLES + 4].copy_from_slice(&90_i32.to_le_bytes());
        let sides = [51; 32];
        let forms = forms(&[record("LGTM", 0x900, 0, &[("DATA", &data), ("DALC", &sides)])]);
        let light = |inherited, template: Option<u32>| {
            let own = RoomLight { directional_color: [255, 0, 0, 0], inherited, ..RoomLight::default() };
            let mut cell = Cell::default();
            cell.kind = Some(CellKind::Room(Box::new(own)));
            cell.lighting = template.map(|id| Link::new(FormId(id)));
            let (sun, ambient) = room(&cell, &forms).unwrap();
            (sun.color, sun.direction.round(), ambient.sides[1][1])
        };
        let gray = Vec3::splat(0.2);
        assert_eq!(light(0, Some(0x900)), (Vec3::X, Vec3::X, Vec3::ONE));
        assert_eq!(light(1, Some(0x900)), (Vec3::X, Vec3::X, gray));
        assert_eq!(light(2, Some(0x900)), (Vec3::Y, Vec3::X, Vec3::ONE));
        assert_eq!(light(0x20, Some(0x900)), (Vec3::X, -Vec3::Y, Vec3::ONE));
        assert_eq!(light(0xffff, None), (Vec3::X, Vec3::X, Vec3::ONE));
        assert_eq!(light(0xffff, Some(0x901)), (Vec3::X, Vec3::X, Vec3::ONE));
        assert!(room(&Cell::default(), &forms).is_none());
    }

    #[test]
    fn rooms_take_fog_from_their_template() {
        let form = |light: RoomLight| {
            let mut cell = Cell::default();
            cell.kind = Some(CellKind::Room(Box::new(light)));
            cell.lighting = Some(Link::new(FormId(0x900)));
            cell
        };
        // Where it begins and ends, and its power, limit, first color with its factor, and middle between its layers.
        let mut data = [0; 140];
        let mut set = |place: usize, value: [u8; 4]| data[place..place + 4].copy_from_slice(&value);
        for (place, value) in [(12, 50.0), (16, 500.0), (36, 3.0), (76, 0.75), (92, 40.0_f32), (108, 0.5), (112, 2.0)] {
            set(place, value.to_le_bytes());
        }
        set(8, [51, 102, 0, 0]);
        let forms = forms(&[record("LGTM", 0x900, 0, &[("DATA", &data)])]);
        let own = f4_forms::light::Fog {
            distance: [100.0, 200.0],
            colors: [[0, 0, 255, 0]; 2],
            ..f4_forms::light::Fog::default()
        };
        let light = |inherited, own: &f4_forms::light::Fog| {
            fog(&form(RoomLight { fog: own.clone(), inherited, ..RoomLight::default() }), &forms).unwrap()
        };
        let numbers = |fog: Fog| (fog.range.to_array(), fog.power, fog.limit, fog.near_height.x, fog.high_density);
        assert_eq!(numbers(light(0, &own)), ([100.0, 200.0], 1.0, 1.0, 0.0, 1.0));
        assert_eq!(numbers(light(4, &own)), ([100.0, 200.0], 1.0, 1.0, 40.0, 0.5));
        assert_eq!(numbers(light(8, &own)), ([50.0, 200.0], 1.0, 1.0, 0.0, 1.0));
        assert_eq!(numbers(light(0x10, &own)), ([100.0, 500.0], 1.0, 1.0, 0.0, 1.0));
        assert_eq!(numbers(light(0x100, &own)), ([100.0, 200.0], 3.0, 1.0, 0.0, 1.0));
        assert_eq!(numbers(light(0x200, &own)), ([100.0, 200.0], 1.0, 0.75, 0.0, 1.0));
        assert_eq!(light(0, &own).near_low, Vec3::Z);
        assert!(light(4, &own).near_low.abs_diff_eq(Vec3::new(0.4, 0.8, 0.0), 1e-6));

        // Without distances, and with some that make no sense.
        for (distance, expected) in [
            ([0.0; 2], [163_840.0 * 0.17, 163_840.0]),
            ([5.0, 1e6], [5.0, 163_840.0]),
            ([300.0, 200.0], [200.0 * 0.17, 200.0]),
        ] {
            let own = f4_forms::light::Fog { distance, ..own.clone() };
            assert_eq!(light(0, &own).range.to_array(), expected);
        }
        assert!(fog(&Cell::default(), &forms).is_none());
    }
}
