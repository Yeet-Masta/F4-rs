//! The heads of people where they stand, in the pose of their skeletons.

use std::sync::Arc;

use anyhow::{Context, Result};
use f4_core::maths::Transform;
use f4_formats::{material::Surface, nif::Nif};
use f4_forms::{
    Form, FormId,
    inheritance::People,
    person::{Person, PersonStats},
    race::RaceNumbers,
};
use f4_scene::{
    head::{FinishedHead, HeadMaker, HeadSettings, PieceLook, Source, bones_in_skeleton, face_owner, finished, parts},
    mesh,
};
use glam::Vec4;

use super::{
    draw::{Changes, EffectSource, Painter},
    library::Model,
    load::Game,
};

/// Puts heads on people.
pub struct Heads<'a> {
    game: &'a Game,
    people: &'a People<'a>,
    maker: HeadMaker<'a>,
}

impl<'a> Heads<'a> {
    /// Begins without any files.
    pub fn new(game: &'a Game, people: &'a People<'a>) -> Self {
        let maker = HeadMaker::new(&game.forms, |path| game.installed.files.read(path).ok());
        Self { game, people, maker }
    }

    /// Adds the head of somebody who stands at a place, and says whether they have one.
    ///
    /// Who is chosen from a list when they appear has no head yet.
    pub fn add(&mut self, painter: &mut Painter<'_>, base: FormId, place: &Transform) -> Result<bool> {
        let game = self.game;
        let Some(person) = self.people.get(base) else { return Ok(false) };
        let owner = face_owner(person, self.people);
        let Some(skeleton) = skeleton(game, &owner.data, painter) else { return Ok(false) };
        let mut body = Body { place: *place, skeleton, painter };
        if let Some(head) = finished_head(game, owner)? {
            if !game.installed.files.exists(&head.mesh) {
                body.painter.library.note("person without a finished head, such as one from a list".to_owned());
                return Ok(false);
            }
            body.add_finished(game, &owner.data, &head)?;
        } else {
            for piece in self.maker.make(&owner.data)? {
                for part in mesh::parts(&piece.mesh) {
                    body.add_part(&piece.mesh, part, None, |surface| changes(&piece.look, None, surface));
                }
            }
            body.painter.library.note("face whose tints are not painted yet".to_owned());
        }
        Ok(true)
    }
}

/// The skeleton of somebody whose race has faces.
fn skeleton(game: &Game, person: &Person, painter: &Painter<'_>) -> Option<Arc<Nif>> {
    let race = &game.forms.get(person.race?)?.data;
    let sex = usize::from(person.stats.flags & PersonStats::IS_FEMALE != 0);
    let path = race.skeletons[sex].as_deref().filter(|_| race.numbers.flags & RaceNumbers::HAS_FACE_SKELETON != 0);
    painter.library.model(path?).map(|model| model.file)
}

/// The files of somebody's finished head, if the game takes one. All plugins here are the game's own, so it does not matter
/// which of them changed the person last.
fn finished_head(game: &Game, person: &Form<Person>) -> Result<Option<FinishedHead>> {
    let mut plugins = game.plugins().map(|(plugin, _)| plugin);
    let plugin = plugins.find(|plugin| plugin.slot.form_id(person.id.0) == person.id);
    let plugin = plugin.with_context(|| format!("no plugin has {}", person.id))?;
    let source = Source { made_by: plugin, changed_by: plugin, creations: &[] };
    Ok(finished(person, source, &game.forms, &HeadSettings::default()))
}

/// What a head is put on.
struct Body<'p, 'a> {
    place: Transform,
    skeleton: Arc<Nif>,
    painter: &'p mut Painter<'a>,
}

impl Body<'_, '_> {
    /// Adds a finished head. Its file has the shapes, and the meshes of the parts have the names of the materials.
    fn add_finished(&mut self, game: &Game, person: &Person, head: &FinishedHead) -> Result<()> {
        let file = Nif::read(&game.installed.files.read(&head.mesh)?).with_context(|| head.mesh.clone())?;
        let parts = parts(person, &game.forms);
        for shape in mesh::parts(&file) {
            let name = shape.shape.geometry.placed.object.name;
            let Some(part) = parts.iter().find(|part| part.name == Some(name)) else { continue };
            let path = part.data.model.model.path.as_deref();
            let Some(model) = path.and_then(|path| self.painter.library.model(path)) else { continue };
            let mut look = PieceLook::new(person, &part.data, &game.forms);
            look.skin.tint = person.looks.body_tint;
            self.add_part(&file, shape, Some(&model), |surface| changes(&look, Some(head), surface));
        }
        Ok(())
    }

    /// Adds a part of a head. `model` is its own mesh file, if the materials are only there.
    fn add_part<'c>(
        &mut self,
        file: &Nif,
        mut part: mesh::Part<'_>,
        model: Option<&Model>,
        changes: impl Fn(&Surface) -> Changes<'c>,
    ) {
        part.bones = bones_in_skeleton(file, part.shape, &self.skeleton);
        let (painter, place, geometry) = (&mut *self.painter, &self.place, &part.shape.geometry);
        let source = match model {
            Some(model) => {
                mesh::parts(&model.file).first().and_then(|part| EffectSource::new(&model.file, &part.shape.geometry))
            }
            None => EffectSource::new(file, geometry),
        };
        let Some(part) = painter.library.part(file, part) else { return };
        if part.look.is_effect {
            let Some(source) = source else { return };
            return painter.add_effect(&part, source, None, place);
        }
        let own = model.and_then(|model| model.parts.first()).unwrap_or(&part);
        let Some(surface) = painter.library.surface(&own.look.material) else { return };
        painter.add_surface(&part, surface.clone(), &changes(&surface), place);
    }
}

/// What somebody has on a part instead of what its material says.
fn changes<'a>(look: &PieceLook<'a>, head: Option<&'a FinishedHead>, surface: &Surface) -> Changes<'a> {
    let textures = match head {
        Some(head) if look.is_face && surface.parts.face => head.face.each_ref().map(|file| Some(&**file)),
        _ if surface.parts.skin_tint => [look.color, look.skin.normal, look.skin.shine],
        _ => [look.color, None, None],
    };
    let skin_tint = Vec4::from(look.skin.tint.map(f32::from)) / f32::from(u8::MAX);
    Changes { palette_line: look.palette_line, skin_tint: Some(skin_tint), textures }
}
