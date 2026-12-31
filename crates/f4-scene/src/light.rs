//! The light in a cell.

use f4_core::maths::{AngleOrder, Transform, rotation};
use f4_forms::{
    Forms,
    cell::{Cell, CellKind},
    light::{Color, Light, RoomLight},
    placed::PlacedObject,
};
use f4_render::light::{Ambient, Lamp, Sun};
use glam::Vec3;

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

/// The light that is everywhere in a room, or nothing if the cell is not a room.
pub fn room(cell: &Cell, forms: &Forms) -> Option<(Sun, Ambient)> {
    /// What a room takes from its template, if it has one.
    mod inherited {
        pub const AMBIENT: u32 = 1;
        pub const COLOR: u32 = 2;
        pub const DIRECTION: u32 = 0x20;
    }
    let Some(CellKind::Room(own)) = &cell.kind else { return None };
    let template = cell.lighting.and_then(|lighting| forms.get(lighting)).map(|form| &form.data);
    let template = |part| template.filter(|_| own.inherited & part != 0);
    let light = |part| template(part).map_or(&**own, |template| &template.light);
    let ambient = template(inherited::AMBIENT).map_or(&own.ambient, |template| &template.ambient);
    let sun = Sun {
        direction: direction(light(inherited::DIRECTION)),
        color: color(light(inherited::COLOR).directional_color),
        strength: 1.0,
        image_strength: 1.0,
        glare: 0.0,
        fog_power: 1.0,
    };
    Some((sun, Ambient { sides: ambient.colors.map(|sides| sides.map(color)) }))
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
}
