//! `f4 view`: draws a cell.

mod draw;
mod library;
mod load;
mod scene;
mod sky;
mod waters;

use std::{collections::HashMap, fs, io::Write, path::Path};

use anyhow::{Context, Result};
use f4_core::{
    maths::{Frustum, Transform},
    name::Name,
};
use f4_forms::form::{Form, FormId};
use f4_render::{
    View,
    light::{Lamp, Lights},
};
use f4_scene::{cell, image, light, mesh, model::Appearance, water};
use glam::{Mat3, Vec3};

use self::{
    draw::{Painter, Picture},
    load::Game,
    scene::Scene,
};

/// Draws a cell into a `.bmp` file. `from` has the place of the camera and then, in degrees, where it looks: clockwise
/// from north, and down. `hour` counts from midnight and is noon if it is not there.
pub fn cell(
    out: &mut impl Write,
    data: &Path,
    cell: &str,
    picture: &Path,
    from: Option<[f32; 5]>,
    hour: Option<f32>,
) -> Result<()> {
    const NOON: f32 = 12.0;
    let game = Game::load(data)?;
    let id = game.forms.named(Name::new(cell)).or_else(|| u32::from_str_radix(cell, 16).ok().map(FormId));
    let cell = id.and_then(|id| game.forms.cells.get(id)).with_context(|| format!("there is no cell {cell}"))?;
    let scene = if cell.data.is_room() {
        Scene::room(&game, cell)?
    } else {
        Scene::outside(&game, cell, hour.unwrap_or(NOON))?
    };
    let [x, y, z, heading, pitch] = match from {
        Some(from) => from,
        None => {
            /// How far the eyes of a person are above the ground, about.
            const EYES: Vec3 = Vec3::new(0.0, 0.0, 120.0);
            let (place, angle) = scene.start.context("the cell is empty")?;
            let Vec3 { x, y, z } = place + EYES;
            [x, y, z, angle.z.to_degrees(), 0.0]
        }
    };

    let camera = camera(Vec3::new(x, y, z), heading.to_radians(), pitch.to_radians());
    let mut painter = Painter::new(&game.files, camera)?;
    let mut lights = Lights { sun: scene.sun, ambient: scene.ambient, lamps: Vec::new(), masks: Vec::new() };
    let count = add_things(&game, &scene, &camera, &mut painter, &mut lights);
    for (place, water) in &scene.waters {
        painter.add_water(water::SQUARE, place, Some(water), scene.outside.as_ref());
    }
    for land in &scene.lands {
        for ground in &land.grounds {
            painter.add_land(&game.forms, ground, &land.place);
        }
    }
    let lamps = lights.lamps.len();
    writeln!(out, "{count} things and {lamps} lamps, seen from {x:.0} {y:.0} {z:.0} {heading:.0} {pitch:.0}")?;
    let space = scene.image_space;
    if let Some(sky) = &scene.sky {
        painter.add_sky(sky, space.light.sky_scale);
    }
    let drawn = painter.draw(&lights, scene.fog, &image::finish(space), space.colors.as_deref())?;
    for (problem, count) in painter.problems() {
        writeln!(out, "  {count} x {problem}")?;
    }
    fs::write(picture, bitmap(&drawn))?;
    Ok(())
}

/// Adds things with their lamps, and says how many of them there are to see.
fn add_things(game: &Game, scene: &Scene<'_>, camera: &View, painter: &mut Painter<'_>, lights: &mut Lights) -> usize {
    let things = &scene.things;
    let others: HashMap<FormId, &Form<_>> = things.iter().map(|thing| (thing.id, thing)).collect();
    let mut count = 0;
    for thing in things.iter().filter(|thing| cell::is_there(thing, &others)) {
        let place = cell::place(&thing.data);
        let look = Appearance::of(&thing.data, &game.forms);
        if let Some(look) = &look {
            painter.add(look, &place);
            let water = thing.data.base.and_then(|base| game.forms.activators.get(base.id)?.data.water);
            let water = water.and_then(|water| game.forms.get(water)).map(|water| &water.data);
            painter.add_water(look.path, &place, water, scene.outside.as_ref());
            count += 1;
        }
        if let Some(lamp) = thing.data.base.and_then(|base| game.forms.lights.get(base.id)) {
            let mesh = look.and_then(|look| painter.mesh(look.path));
            let source = mesh.map_or(place, |mesh| mesh::lamp_place(&mesh).in_world(&place, camera));
            let area = light::lamp_box(&thing.data, &game.forms, &others);
            let Some(found) = light::lamp(&lamp.data, &thing.data, thing.flags, &source, area) else { continue };
            let mask = lamp.data.gobo.as_deref().and_then(|name| painter.mask(name));
            let mask = mask.map(|mask| {
                lights.masks.push(mask);
                lights.masks.len() - 1
            });
            lights.lamps.push(Lamp { mask, ..found });
        }
    }
    count
}

fn camera(place: Vec3, heading: f32, pitch: f32) -> View {
    /// Half the width of the picture at a distance of 1, and the same for its height: 80 degrees from side to side.
    const HALF: [f32; 2] = [0.839_1, 0.839_1 * Picture::SIZE[1] as f32 / Picture::SIZE[0] as f32];
    const NEAR: f32 = 5.0;
    const FAR: f32 = 50_000.0;
    let forward = Vec3::new(heading.sin() * pitch.cos(), heading.cos() * pitch.cos(), -pitch.sin());
    let right = Vec3::new(heading.cos(), -heading.sin(), 0.0);
    let rotation = Mat3::from_cols(forward, right.cross(forward), right);
    let [right, top] = HALF;
    View::new(
        &Transform { rotation, translation: place, scale: 1.0 },
        &Frustum { left: -right, right, top, bottom: -top, near: NEAR, far: FAR, orthographic: false },
    )
}

/// The contents of a `.bmp` file with 24 bits for each pixel.
fn bitmap(picture: &Picture) -> Vec<u8> {
    const HEAD: u32 = 54;
    const INFO: u32 = 40;
    const PLANES_AND_BITS: u32 = 24 << 16 | 1;
    let [width, height] = Picture::SIZE;
    let row = (width * 3).next_multiple_of(4);
    let numbers = [HEAD + row * height, 0, HEAD, INFO, width, height, PLANES_AND_BITS, 0, row * height, 0, 0, 0, 0];
    let mut file = b"BM".to_vec();
    file.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
    // The lowest row comes first.
    for pixels in picture.pixels.chunks_exact(width as usize).rev() {
        let start = file.len();
        file.extend(pixels.iter().flat_map(|&[red, green, blue]| [blue, green, red]));
        file.resize(start + row as usize, 0);
    }
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_looks_where_it_should() {
        let place = Vec3::new(100.0, 200.0, 300.0);
        let seen = |heading: f32, pitch: f32, direction: Vec3| {
            let view = camera(place, heading.to_radians(), pitch.to_radians());
            let point = view.combined() * (direction * 50.0).extend(1.0);
            assert!(point.w > 0.0, "it is behind the camera");
            [point.x / point.w, point.y / point.w].map(|value| (value * 1000.0).round() / 1000.0 + 0.0)
        };
        assert_eq!(seen(0.0, 0.0, Vec3::Y), [0.0; 2]);
        assert_eq!(seen(90.0, 0.0, Vec3::X), [0.0; 2]);
        assert_eq!(seen(0.0, 90.0, -Vec3::Z), [0.0; 2]);
        // What is east is on the right when one looks north, and what is above is above.
        let [x, y] = seen(0.0, 0.0, Vec3::new(0.2, 1.0, 0.1));
        assert!(x > 0.0 && y > 0.0, "{x} {y}");
    }

    #[test]
    fn bitmaps_have_their_rows_from_below() {
        let [width, height] = Picture::SIZE;
        let mut picture = Picture { pixels: vec![[0; 3]; (width * height) as usize] };
        picture.pixels[0] = [1, 2, 3];
        let file = bitmap(&picture);
        assert_eq!(file.len(), 54 + (width * height * 3) as usize);
        assert_eq!(file[2..6], (file.len() as u32).to_le_bytes());
        assert_eq!(file[file.len() - width as usize * 3..][..4], [3, 2, 1, 0]);
    }
}
