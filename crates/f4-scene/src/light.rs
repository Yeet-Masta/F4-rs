//! The light in a cell.

use std::collections::HashMap;

use f4_core::{
    maths::{AngleOrder, Transform, rotation},
    name::Name,
};
use f4_forms::{
    Forms,
    cell::{Cell, CellKind},
    form::{Form, FormId},
    light::{Color, Light, LightingTemplate, RoomLight},
    placed::PlacedObject,
};
use f4_render::{
    frame::Fog,
    light::{Ambient, Lamp, LampFeatures, LampShape, Sun},
    shadow_pass::Shadow,
};
use glam::{Vec2, Vec3};

pub mod flicker;
pub mod rooms;

/// The box that a lamp only shines in, if it is linked to one. `others` are the things in its cell.
pub fn lamp_box<'a>(
    thing: &PlacedObject,
    forms: &Forms,
    others: &HashMap<FormId, &'a Form<PlacedObject>>,
) -> Option<&'a PlacedObject> {
    let link = forms.default_objects.get(forms.named(Name::new("LightBoxLink_DO"))?)?.data.form?;
    let linked = thing.linked.iter().find(|linked| linked.keyword.is_some_and(|keyword| keyword.id == link.id))?;
    others.get(&linked.object?.id).map(|form| &form.data)
}

/// The light of a lamp that somebody has placed, or nothing if it is off. `place` is where its light comes from, and
/// `area` a thing that it does not shine out of.
///
/// This has no `mask` yet, as `light` only has the name of its file.
pub fn lamp(
    light: &Light,
    thing: &PlacedObject,
    flags: u32,
    place: &Transform,
    area: Option<&PlacedObject>,
) -> Option<Lamp> {
    const STARTS_OFF: u32 = 0x20;
    /// With a shadow, and without one.
    const CONE: u32 = 0x400 | 0x4000;
    const HALF_BALL: u32 = 0x800;
    /// Things do not reflect it.
    const DULL: u32 = 0x8000;
    const ONLY_DISTANCE: u32 = 0x1_0000;
    const IGNORE_ROUGHNESS: u32 = 0x4_0000;
    const NO_RIM: u32 = 0x8_0000;
    /// In a cone, in half of all directions, and in all.
    const SHADOW: u32 = 0x400 | 0x800 | 0x1000;
    /// Bit of the record of what somebody has placed.
    const NEVER_FADES: u32 = 0x1_0000;
    /// Bit of the record of what somebody has placed.
    const NOT_ON_WATER: u32 = 0x100;
    const LEAST_RADIUS: f32 = 0.1;
    let has = |flag| light.flags & flag != 0;
    if has(STARTS_OFF) {
        return None;
    }
    let changes = thing.light.as_deref();
    let shape = if has(HALF_BALL) {
        LampShape::HalfBall
    } else if has(CONE) {
        LampShape::Cone {
            angle: (light.field_of_view + changes.map_or(0.0, |changes| changes.field_of_view)).to_radians(),
            power: light.falloff_exponent.max(1.0),
        }
    } else if let Some((area, shape)) = area.and_then(|area| Some((area, area.shape.as_ref()?))) {
        let rotation = rotation::from_angles(AngleOrder::Zxy, area.angle);
        LampShape::Box { middle: area.position, half_size: shape.size, rotation }
    } else {
        LampShape::Ball
    };
    let shadow = has(SHADOW).then(|| Shadow {
        near: changes.map(|changes| changes.near_clip).filter(|&near| near != 0.0).unwrap_or(light.near_distance),
        bias: changes.map_or(1.0, |changes| changes.shadow_bias),
        never_fades: flags & NEVER_FADES != 0,
    });
    let mut features = LampFeatures::empty();
    features.set(LampFeatures::ONLY_DISTANCE, has(ONLY_DISTANCE));
    features.set(LampFeatures::SHINE, !has(DULL) && !has(ONLY_DISTANCE));
    features.set(LampFeatures::IGNORE_ROUGHNESS, has(IGNORE_ROUGHNESS));
    features.set(LampFeatures::NO_RIM, has(NO_RIM));
    let radius = light.radius as f32 + thing.radius.unwrap_or(0.0);
    Some(Lamp {
        position: place.translation,
        rotation: place.rotation,
        scale: place.scale,
        radius: if radius > 0.0 { radius } else { LEAST_RADIUS },
        color: color(light.color),
        strength: light.fade + changes.map_or(0.0, |changes| changes.fade),
        fade: 1.0,
        falloff: [light.attenuation_constant, light.attenuation_scalar, light.attenuation_exponent],
        shape,
        features,
        shines_on_water: flags & NOT_ON_WATER == 0,
        mask: None,
        shadow,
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
    const SUN_WITH_SHADOWS: u16 = Cell::SHOWS_SKY | Cell::HAS_SUN_SHADOWS;
    let source = RoomSource::new(cell, forms)?;
    let ambient = source.template(inherited::AMBIENT).map_or(&source.own.ambient, |template| &template.ambient);
    let sun_color = color(source.light(inherited::COLOR).directional_color);
    let sun = Sun {
        direction: direction(source.light(inherited::DIRECTION)),
        color: sun_color,
        effect_color: sun_color,
        strength: 1.0,
        image_strength: 1.0,
        glare: 0.0,
        fog_power: FOG_POWER,
        has_shadows: cell.flags & SUN_WITH_SHADOWS == SUN_WITH_SHADOWS,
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

/// How fast the color of the sun gets weaker in fog away from it.
pub(crate) const FOG_POWER: f32 = 8.0;

/// A color of a record.
pub(crate) fn color([red, green, blue, _]: Color) -> Vec3 {
    Vec3::new(red.into(), green.into(), blue.into()) / 255.0
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use f4_forms::{
        form::{FormId, Link},
        placed::{LightChanges, LinkedObject, Shape, ShapeKind},
    };
    use glam::Vec4;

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
            field_of_view: 90.0,
            near_distance: 6.0,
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
            features: LampFeatures::SHINE,
            ..Lamp::default()
        };
        assert_eq!(lamp(&light, &thing, 0, &place, None), Some(expected));
        thing.radius = Some(-30.0);
        thing.light = Some(Box::new(LightChanges {
            fade: -0.5,
            field_of_view: 60.0,
            shadow_bias: 0.5,
            ..LightChanges::default()
        }));
        let changed = Lamp { radius: 70.0, strength: 1.0, ..expected };
        assert_eq!(lamp(&light, &thing, 0, &place, None), Some(changed));

        let dry = Lamp { shines_on_water: false, ..changed };
        assert_eq!(lamp(&light, &thing, 0x100, &place, None), Some(dry));

        let mut area = PlacedObject::default();
        (area.position, area.angle) = (Vec3::X, Vec3::Z * FRAC_PI_2);
        let kind = |flags| lamp(&Light { flags, ..light.clone() }, &thing, 0, &place, Some(&area));
        assert_eq!(kind(0), Some(changed));
        assert_eq!(kind(0x20), None);
        let cone = LampShape::Cone { angle: 150_f32.to_radians(), power: 1.0 };
        let shadow = Some(Shadow { near: 6.0, bias: 0.5, never_fades: false });
        let ball = LampShape::Ball;
        for (flags, shape, shadow) in
            [(0x400, cone, shadow), (0x4000, cone, None), (0x800, LampShape::HalfBall, shadow), (0x1000, ball, shadow)]
        {
            assert_eq!(kind(flags), Some(Lamp { shape, shadow, ..changed }), "{flags:#x}");
        }
        let with_shadow = Light { flags: 0x1000, ..light.clone() };
        let shadow = |thing, flags| lamp(&with_shadow, thing, flags, &place, None).unwrap().shadow.unwrap();
        assert_eq!(shadow(&thing, 0x1_0000), Shadow { near: 6.0, bias: 0.5, never_fades: true });
        let mut nearer = thing.clone();
        nearer.light.as_mut().unwrap().near_clip = 9.0;
        assert_eq!(shadow(&nearer, 0), Shadow { near: 9.0, bias: 0.5, never_fades: false });
        assert_eq!(shadow(&PlacedObject::default(), 0), Shadow { near: 6.0, bias: 1.0, never_fades: false });
        let none = LampFeatures::empty();
        for (flags, features) in [
            (0x8000, none),
            (0x1_0000, LampFeatures::ONLY_DISTANCE),
            (0x4_0000, LampFeatures::SHINE | LampFeatures::IGNORE_ROUGHNESS),
            (0x8_8000, LampFeatures::NO_RIM),
        ] {
            assert_eq!(kind(flags), Some(Lamp { features, ..changed }), "{flags:#x}");
        }
        assert_eq!(
            lamp(&Light { flags: 0x400, falloff_exponent: 2.5, ..light.clone() }, &thing, 0, &place, None)
                .map(|lamp| lamp.shape),
            Some(LampShape::Cone { angle: 150_f32.to_radians(), power: 2.5 })
        );

        area.shape = Some(Box::new(Shape { kind: ShapeKind::Box, size: Vec3::new(1.0, 2.0, 3.0), color: Vec4::ZERO }));
        let Some(LampShape::Box { middle, half_size, rotation }) =
            lamp(&light, &thing, 0, &place, Some(&area)).map(|lamp| lamp.shape)
        else {
            panic!("a box")
        };
        assert_eq!((middle, half_size), (Vec3::X, Vec3::new(1.0, 2.0, 3.0)));
        assert!(rotation.x_axis.abs_diff_eq(-Vec3::Y, 1e-6), "{rotation}");
        thing.radius = Some(-100.0);
        assert_eq!(lamp(&light, &thing, 0, &place, None).unwrap().radius, 0.1);
    }

    #[test]
    fn lamps_find_their_box() {
        const KEYWORD: u32 = 0x900;
        let forms =
            forms(&[record("DFOB", 0x901, 0, &[("EDID", b"LightBoxLink_DO\0"), ("DATA", &KEYWORD.to_le_bytes())])]);
        let area = Form { id: FormId(0x10), ..Form::default() };
        let others = HashMap::from([(area.id, &area)]);
        let link = |keyword: u32, object: u32| LinkedObject {
            keyword: Some(Link::new(FormId(keyword))),
            object: Some(Link::new(FormId(object))),
        };
        let found = |linked| {
            let mut thing = PlacedObject::default();
            thing.linked = linked;
            lamp_box(&thing, &forms, &others).is_some()
        };
        assert!(found(vec![link(0x902, 0x11), link(KEYWORD, 0x10)]));
        assert!(!found(vec![link(0x902, 0x10)]));
        assert!(!found(vec![link(KEYWORD, 0x11)]));
        assert!(!found(Vec::new()));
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
