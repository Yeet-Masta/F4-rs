//! The marks of hits: how they look, and some that an option puts where the camera looks.

use std::collections::HashMap;

use anyhow::{Context, Result, bail};
use f4_core::name::Name;
use f4_forms::{FormId, Forms, Link, impact::Impact, material};
use f4_game::{Game as Running, hits::Flight};
use f4_render::{
    Frame, View,
    geometry_pass::Targets,
    light::Lights,
    mark_pass::{Look, Mark, MarkPass, Material, Moving, Relief, Slot, light_from_lamps},
};
use f4_scene::decals::{self, Decal, marks::Marks};
use f4_world::ReferenceKey;
use glam::{Vec2, Vec3};
use wgpu::{CommandEncoder, TextureView};

use super::{
    canvas::{Shot, SolidThing},
    library::Library,
    scene::Moment,
};

/// How the marks of all impacts look that there were so far. Some leave none that can be drawn.
#[derive(Default)]
pub struct MarkLooks(HashMap<FormId, Option<MarkLook>>);

/// How the marks of an impact look.
struct MarkLook {
    look: Look,
    textures: [(Slot, TextureView); 4],
}

/// The marks that there are, with their looks.
#[derive(Clone, Copy)]
pub struct Marked<'a> {
    pub marks: &'a Marks<ReferenceKey>,
    pub looks: &'a MarkLooks,
}

impl MarkLooks {
    /// Gets the looks of all marks that there are now.
    pub fn follow(&mut self, marks: &Marks<ReferenceKey>, library: &Library<'_>, forms: &Forms) {
        for (mark, _) in marks.iter() {
            self.0.entry(mark.impact.id).or_insert_with(|| MarkLook::new(mark.impact, library, forms));
        }
    }
}

impl MarkLook {
    fn new(impact: Link<Impact>, library: &Library<'_>, forms: &Forms) -> Option<Self> {
        let (set, decal) = decals::look(forms, &forms.get(impact)?.data)?;
        let textures = &set.textures;
        let height = textures.height.as_deref().and_then(|name| library.mask(name));
        let relief = height.as_ref().map(|_| Relief {
            scale: decal.parallax_scale,
            steps: decal.parallax_passes,
            has_shadows: decal.flags & material::Decal::PARALLAX_SHADOWS != 0,
        });
        let color = textures.color.as_deref().and_then(|name| library.sky_texture(name));
        let other = |name: &Option<String>| library.mask(name.as_deref()?);
        let (normal, shine) = (other(&textures.normal), other(&textures.shine));
        let found =
            [(Slot::Color, color), (Slot::Normal, normal), (Slot::Height, height), (Slot::SmoothSpecular, shine)];
        let textures = found.map(|(slot, texture)| {
            (slot, texture.unwrap_or_else(|| library.uploaded(&slot.substitute(), slot.has_colors())))
        });
        Some(Self { look: Look { relief, multiplies: decal.flags & material::Decal::MULTIPLIES != 0 }, textures })
    }
}

impl Marked<'_> {
    /// Draws the marks on what the geometry pass has drawn. They are not on things that move or have bones, which are
    /// these, as nothing there can be hit yet.
    pub fn draw<'t>(
        &self,
        pass: &mut MarkPass<'_>,
        commands: &mut CommandEncoder,
        (targets, frame): (&Targets, &Frame),
        moving: impl Iterator<Item = &'t SolidThing>,
        shot: &Shot<'_>,
    ) -> Result<()> {
        let &Shot { view, moment, lights, seconds, .. } = shot;
        let looks: Vec<_> = self.looks.0.iter().filter_map(|(&id, look)| Some((id, look.as_ref()?))).collect();
        let textures: Vec<_> =
            looks.iter().map(|(_, look)| look.textures.each_ref().map(|(slot, texture)| (*slot, texture))).collect();
        let materials: HashMap<_, _> = looks
            .iter()
            .zip(&textures)
            .map(|(&(id, MarkLook { look, .. }), textures)| (id, Material { look: *look, textures }))
            .collect();
        let marks = self.marks.iter().filter_map(|(mark, visibility)| {
            let &Decal { place, rotation, size, quarter } = &mark.decal;
            let (material, light) = (materials.get(&mark.impact.id)?, light(moment, lights, place));
            let quarter = quarter.map(|quarter| quarter as u8);
            Some(Mark { material, place, rotation, size, quarter, visibility, on: None, light })
        });
        let marks: Vec<_> = marks.collect();
        if marks.is_empty() {
            return Ok(());
        }
        let moving: Vec<_> = moving.map(|thing| (thing, thing.place.seen_from(view))).collect();
        let parts: Vec<_> = moving.iter().map(|(thing, place)| [(&*thing.mesh, thing.pose(place))]).collect();
        let moving: Vec<_> = moving.iter().zip(&parts).map(|((_, place), parts)| Moving { place, parts }).collect();
        Ok(pass.draw(commands, targets, (frame, seconds), &marks, &moving)?)
    }
}

/// Where the light goes at a place.
fn light(moment: &Moment<'_>, lights: &Lights, place: Vec3) -> Vec3 {
    if moment.outside.is_some() { moment.sun.direction } else { light_from_lamps(&lights.lamps, place) }
}

/// Hits what one sees in the middle of a picture, some times and with the impact of a name. Fewer marks are there if
/// there is nothing in some directions.
pub fn hit(running: &mut Running, view: &View, impact: &str) -> Result<()> {
    /// Where they are in the picture, from its middle to its edges.
    const PLACES: [[f32; 2]; 7] =
        [[-0.5, 0.3], [0.0, 0.3], [0.5, 0.3], [-0.25, 0.0], [0.25, 0.0], [-0.3, -0.35], [0.3, -0.35]];
    let forms = &running.engine.forms;
    let found = forms.named(Name::new(impact)).and_then(|id| forms.impacts.get(id));
    let found = found.with_context(|| format!("there is no impact {impact}"))?;
    if decals::look(forms, &found.data).is_none() {
        bail!("{impact} leaves no marks");
    }
    let impact = Link::new(found.id);
    for place in PLACES {
        running.hit(impact, Flight { from: view.position, way: way(view, place.into()) });
    }
    Ok(())
}

/// The direction in which one sees a place in the picture, whose edges are at 1.
fn way(view: &View, place: Vec2) -> Vec3 {
    let edge = Vec2::new(view.projection.x_axis.x, view.projection.y_axis.y);
    view.view.transpose().transform_vector3((place / edge).extend(1.0)).normalize()
}

#[cfg(test)]
mod tests {
    use f4_game::Viewpoint;

    use super::*;
    use crate::view::camera::camera;

    #[test]
    fn one_looks_through_places_in_the_picture() {
        let north = Viewpoint { place: Vec3::ZERO, heading: 0.0, pitch: 0.0 };
        let view = camera(&north, [1000, 500]);
        assert!(way(&view, Vec2::ZERO).abs_diff_eq(Vec3::Y, 1e-6));
        // At the right edge, 40 degrees to the east.
        let east = way(&view, Vec2::X);
        assert!((east.x.atan2(east.y).to_degrees() - 40.0).abs() < 0.01, "{east}");
        assert!(way(&view, Vec2::Y).z > 0.3);
    }
}
