//! Draws the meshes that the editor joined from things of a cell, in place of these things.
//!
//! What looks the same in them is joined once more. The editor's groups are smaller than they need to be: a cell outside
//! has several hundred shapes in them, of only about two hundred looks.

use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
};

use anyhow::Result;
use f4_formats::nif::Nif;
use f4_forms::{Form, FormId, cell::Cell, placed::PlacedObject};
use f4_render::{
    Features,
    batch::{self, Joined},
};
use f4_scene::{
    cell,
    combined::{
        self,
        history::Standing,
        shapes::{self, JoinedPart, SharedFiles},
    },
    mesh, visibility,
};
use f4_world::cells::{Place, PlacedThing};

use super::{
    cells::Placed,
    draw::{Changes, EffectSource, Painter},
    library::{Part, PartLook, part_look},
    load::Game,
};

/// Adds the joined meshes of a cell that show what is there now, and gives the things that are in them.
pub fn add(
    painter: &mut Painter<'_>,
    (game, shared): (&Game, &SharedFiles),
    place: Place,
    things: &[Placed],
) -> HashSet<FormId> {
    let mut drawn = HashSet::new();
    let Some(cell) = cell_at(game, place).filter(|cell| !cell.data.combined.meshes.is_empty()) else { return drawn };
    let standing = Standing::of(game.plugins(), cell.id);
    let Some(standing) = painter.library.noted("joined meshes", standing.map_err(Into::into)) else { return drawn };
    let as_recorded: HashSet<_> = things.iter().filter_map(as_recorded).collect();
    let plugins = game.installed.order.plugins();
    let mut alike = BTreeMap::new();
    for mesh in combined::usable(cell, &standing, plugins, |thing| as_recorded.contains(&thing)) {
        let added = add_mesh(painter, shared, &mesh.path, &mut alike);
        if painter.library.noted(&mesh.path, added).is_some() {
            drawn.extend(mesh.things);
        }
    }
    for (alike, pieces) in alike {
        add_surface(painter, &alike, &pieces);
    }
    drawn
}

/// What surfaces have to have in common to be drawn at once.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Alike {
    material: String,
    features: u64,
    has_face_data: bool,
    layout: u64,
    has_palette_lines: bool,
}

/// Adds all surfaces that are alike. Those that one sees through stay as they are, as the nearest have to be drawn last.
fn add_surface(painter: &mut Painter<'_>, alike: &Alike, pieces: &[Joined]) {
    let Some(surface) = painter.library.surface(&alike.material) else { return };
    let palette_line = alike.has_palette_lines.then_some(1.0);
    let is_see_through = surface.common.blend.is_some() && !surface.common.decal;
    let joined = if is_see_through { None } else { batch::join_again(pieces) };
    for joined in joined.unwrap_or_else(|| pieces.to_vec()) {
        let look = PartLook {
            is_effect: false,
            features: Features::from_bits_retain(alike.features),
            material: alike.material.clone(),
            has_bones: false,
            has_face_data: alike.has_face_data,
            layout: joined.layout,
        };
        let changes = Changes { palette_line, ..Changes::default() };
        painter.add_surface(&part(painter, &joined, look), surface.clone(), &changes, &joined.place());
    }
}

/// A joined mesh on the graphics card.
fn part(painter: &Painter<'_>, joined: &Joined, look: PartLook) -> Part {
    let mesh = Arc::new(joined.mesh(painter.library.device()));
    let bounds = visibility::bounds_of(joined.layout, &joined.corners);
    Part { block: 0, mesh, bounds, place: mesh::Place::default(), bones: Vec::new(), look }
}

/// The number of a thing that stands where its record says, and is closed as in the editor.
fn as_recorded(placed: &Placed) -> Option<FormId> {
    let PlacedThing::Object(form) = &*placed.thing else { return None };
    let form: &Form<PlacedObject> = form;
    (!placed.is_open && placed.place == cell::place(&form.data)).then_some(form.id)
}

fn cell_at(game: &Game, place: Place) -> Option<&Form<Cell>> {
    let cell = match place {
        Place::Room(room) => room,
        Place::Square(world, at) => *game.forms.get(world)?.data.cells.get(&at)?,
    };
    game.forms.get(cell)
}

/// Adds the effects of a mesh, and collects its surfaces, or does nothing if a part of it cannot be read.
fn add_mesh(
    painter: &mut Painter<'_>,
    shared: &SharedFiles,
    path: &str,
    alike: &mut BTreeMap<Alike, Vec<Joined>>,
) -> Result<()> {
    let file = Nif::read(&painter.library.files.read(path)?)?;
    for JoinedPart { shape, joined, has_palette_lines, .. } in shapes::parts(&file, shared)? {
        // For the same look, the things would be left out themselves.
        let Some(look) = painter.library.noted(path, part_look(&file, shape)) else { continue };
        if let Some(source) = EffectSource::new(&file, &shape.geometry) {
            for joined in joined {
                let look = PartLook { layout: joined.layout, ..look.clone() };
                painter.add_effect(&part(painter, &joined, look), source, None, &joined.place());
            }
            continue;
        }
        for joined in joined {
            let key = Alike {
                material: look.material.to_ascii_lowercase(),
                features: look.features.bits(),
                has_face_data: look.has_face_data,
                layout: joined.layout.bits,
                has_palette_lines,
            };
            alike.entry(key).or_default().push(joined);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
