//! Draws the meshes that the editor joined from things of a cell, in place of these things.

use std::{collections::HashSet, sync::Arc};

use anyhow::Result;
use f4_formats::nif::Nif;
use f4_forms::{Form, FormId, cell::Cell, placed::PlacedObject};
use f4_scene::{
    cell,
    combined::{
        self,
        history::Standing,
        shapes::{self, JoinedPart, SharedFiles},
    },
    mesh,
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
        return drawn;
    }
    let Some(cell) = cell_at(game, place).filter(|cell| !cell.data.combined.meshes.is_empty()) else { return drawn };
    let standing = Standing::of(game.plugins(), cell.id);
    let Some(standing) = painter.library.noted("joined meshes", standing.map_err(Into::into)) else { return drawn };
    let as_recorded: HashSet<_> = things.iter().filter_map(as_recorded).collect();
    let plugins = game.installed.order.plugins();
    for mesh in combined::usable(cell, &standing, plugins, |thing| as_recorded.contains(&thing)) {
        let added = add_mesh(painter, shared, &mesh.path);
        if painter.library.noted(&mesh.path, added).is_some() {
            drawn.extend(mesh.things);
        }
    }
    drawn
}

/// The number of a thing that stands where its record says.
fn as_recorded(placed: &Placed) -> Option<FormId> {
    let PlacedThing::Object(form) = &*placed.thing else { return None };
    let form: &Form<PlacedObject> = form;
    (placed.place == cell::place(&form.data)).then_some(form.id)
}

fn cell_at(game: &Game, place: Place) -> Option<&Form<Cell>> {
    let cell = match place {
        Place::Room(room) => room,
        Place::Square(world, at) => *game.forms.get(world)?.data.cells.get(&at)?,
    };
    game.forms.get(cell)
}

/// Adds all of a mesh, or nothing if a part of it cannot be read.
fn add_mesh(painter: &mut Painter<'_>, shared: &SharedFiles, path: &str) -> Result<()> {
    let file = Nif::read(&painter.library.files.read(path)?)?;
    for JoinedPart { block, shape, joined, has_palette_lines } in shapes::parts(&file, shared)? {
        // It is the same look for which the things would be left out themselves.
        let Some(look) = painter.library.noted(path, part_look(&file, shape)) else { continue };
        let palette_line = has_palette_lines.then_some(1.0);
        for joined in joined {
            let part = Part {
                block,
                mesh: Arc::new(joined.mesh(painter.library.device())),
                place: mesh::Place::default(),
                bones: Vec::new(),
                look: PartLook { layout: joined.layout, ..look.clone() },
            };
            let place = joined.place();
            if let Some(source) = EffectSource::new(&file, &shape.geometry) {
                painter.add_effect(&part, source, None, &place);
            } else if let Some(surface) = painter.library.surface(&look.material) {
                painter.add_surface(&part, surface, &Changes { palette_line, ..Changes::default() }, &place);
            }
        }
    }
    Ok(())
}
