//! Takes a limb off somebody, and shows it beside the body.

use std::{collections::BTreeMap, io::Write, ops::Range, rc::Rc};

use anyhow::{Context, Result};
use f4_core::{maths::Transform, name::Name};
use f4_formats::{
    body::SegmentBones,
    material::{Common, Surface},
    nif::{
        Block, Nif,
        shape::{SegmentedTriShape, SkinBones, TriShape},
    },
    shader::read_shaders,
};
use f4_forms::{Link, body::BodyPart, form::Form, form::FormId, material::TextureSet, race::Race};
use f4_platform::files::in_folder;
use f4_render::{
    View,
    geometry_pass::{self, Object, Slot},
    limb_cut::{Blade, Cutter, End, EndMesh, Ends, Flesh, Pieces, Section, Side, Source, Wound},
    mesh::{Mesh, Pose},
    shader,
};
use f4_scene::{
    actor::{Actor, Hold},
    limbs::{can_come_off, comes_off_whole, cut, segments::ShownSegments, swap, wound},
};
use wgpu::TextureView;

use super::{
    card::Card,
    draw::{SurfaceLook, Thing, Things},
    find,
    library::Library,
    load::Game,
    mover::Holds,
    shaders,
};

/// A limb that somebody has lost.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lost<'a> {
    /// The bone that is cut, or that of a limb that comes off as a whole.
    pub bone: &'a str,
    /// How far along the bone it was hit, in game units.
    pub offset: f32,
}

/// A part of a mesh that somebody wears, with the file that it is from.
pub struct Shape {
    pub mesh: Rc<Mesh>,
    pub file: Rc<Nif>,
    /// Which block of the file it is.
    pub block: usize,
}

/// An end of a limb that was cut.
pub struct EndThing {
    mesh: EndMesh,
    material: Rc<Surface>,
    look: SurfaceLook,
    /// The textures of the flesh, and of the torn skin around it.
    flesh: [Option<FleshTextures>; 2],
    wound: Wound,
    /// How it hangs on the bones of the actor.
    hold: Hold,
    bones: Vec<Transform>,
    end: End,
}

/// A limb that lies beside the body.
#[derive(Default)]
pub struct Limb {
    /// The meshes that belong to it and not to the body.
    meshes: Vec<*const Mesh>,
    /// The bone where it came off.
    bone: Option<Name>,
}

/// The color of flesh, where it faces, how it shines, and how far it stands out.
struct FleshTextures([TextureView; 4]);

impl FleshTextures {
    fn new(game: &Game, library: &mut Library<'_>, set: Option<Link<TextureSet>>) -> Option<Self> {
        let files = &game.forms.get(set?)?.data.textures;
        let slots = [
            (Slot::Diffuse, &files.color),
            (Slot::Normal, &files.normal),
            (Slot::SmoothSpecular, &files.shine),
            // This has one number for each pixel, like the one before.
            (Slot::SmoothSpecular, &files.height),
        ];
        let texture =
            |(slot, file): (Slot, &Option<String>)| library.surface_texture(slot, file.as_deref().unwrap_or_default());
        Some(Self(slots.map(texture)))
    }

    fn views(&self) -> Flesh<'_> {
        let [color, normal, shine, height] = &self.0;
        Flesh { color, normal, shine, height }
    }
}

impl EndThing {
    /// Makes the end ready for a picture from this camera.
    pub fn prepare<'t>(&'t self, ends: &mut Ends<'_>, view: &View) -> shader::Result<Vec<Object<'t>>> {
        let SurfaceLook { technique, look, textures } = &self.look;
        let Common { tiling, two_sided, .. } = self.material.common;
        let textures = &textures.each_ref().map(|(slot, texture)| (*slot, texture));
        let material = geometry_pass::Material { technique: *technique, look, textures, tiling, two_sided };
        let flesh = self.flesh.each_ref().map(|flesh| flesh.as_ref().map(FleshTextures::views));
        let pose = Pose { place: &Transform::IDENTITY, bones: &self.bones };
        ends.prepare(&self.mesh, &material, flesh, &self.wound, view, [pose; 2])
    }
}

impl Limb {
    /// Moves everything to where the actor is now, and the limb away from the body, so that one sees both ends.
    pub fn follow(&self, actor: &Actor, things: &mut Things<'_>) {
        /// How far, in game units.
        const DISTANCE: f32 = 20.0;
        let Some(bone) = self.bone.and_then(|bone| actor.find(bone)) else { return };
        let away = actor.bone(bone).rotation.x_axis * DISTANCE;
        let move_away = |bones: &mut Vec<Transform>| bones.iter_mut().for_each(|bone| bone.translation += away);
        for thing in things.solid.iter_mut().filter(|thing| self.meshes.contains(&Rc::as_ptr(&thing.mesh))) {
            move_away(&mut thing.bones);
        }
        for end in &mut things.ends {
            end.bones.clear();
            end.bones.extend(actor.places(&end.hold));
            if end.end == End::Limb {
                move_away(&mut end.bones);
            }
        }
    }
}

/// Somebody who loses a limb.
pub struct Victim<'a, 'g> {
    pub game: &'g Game,
    pub card: &'a Card,
    /// Who it is, by name or number.
    pub who: &'a str,
    /// The bones of the skeleton at rest, in the space of the actor.
    pub rest: Vec<(Name, Transform)>,
    pub shapes: &'a [Shape],
}

/// A shape whose limb is cut.
struct Cuttable<'a> {
    shape: &'a Shape,
    triangles: &'a TriShape,
    fitted: &'a SkinBones,
    shown: ShownSegments,
    bones: Option<SegmentBones>,
    /// The names of the bones of its skin.
    names: Vec<Name>,
}

impl Cuttable<'_> {
    fn as_cut(&self) -> cut::Shape<'_> {
        cut::Shape { segments: &self.shown, bones: self.bones.as_ref() }
    }

    /// Which bone of the skin has this name, or is the one that only moves skin there.
    fn bone(&self, name: Name) -> Option<usize> {
        let of_skin = Name::new(&format!("{name}_skin"));
        // A broken mesh can have more names than places.
        let names = &self.names[..self.names.len().min(self.fitted.bones.len())];
        let find = |wanted| names.iter().position(|bone| *bone == wanted);
        find(name).or_else(|| find(of_skin))
    }
}

impl<'g> Victim<'_, 'g> {
    /// Takes the limb off and changes the things to draw: what is left of the body, the limb, and the ends of both.
    pub fn lose(
        &self,
        out: &mut impl Write,
        lost: Lost<'_>,
        library: &mut Library<'_>,
        things: &mut Things<'_>,
        holds: &mut Holds,
    ) -> Result<Limb> {
        let race = self.race().with_context(|| format!("{} has no race", self.who))?;
        let parts = race.data.body_part_data.and_then(|parts| self.game.forms.get(parts));
        let parts = &parts.with_context(|| format!("{} has no limbs", self.who))?.data.parts;
        let bone = Name::new(lost.bone);
        let mut shapes: Vec<_> = self.shapes.iter().filter_map(|shape| self.cuttable(library, shape)).collect();
        let is_it = |part: &&BodyPart| part.bone.as_deref().is_some_and(|name| Name::new(name) == bone);
        let mut limb = Limb { meshes: Vec::new(), bone: Some(bone) };

        if let Some(part) = parts.iter().find(is_it).filter(|part| comes_off_whole(part)) {
            for shape in &mut shapes {
                let off = swap::sever(&mut shape.shown, usize::from(part.numbers.segment));
                let [body, off] = [&shape.shown, &off].map(|shown| chosen(&shape.triangles.triangles, shown.ranges()));
                limb.meshes.extend(self.replace(shape, things, holds, &body, &off));
            }
            writeln!(out, "{} has lost {}", self.who, title(part))?;
            return Ok(limb);
        }

        let found = parts.iter().filter(|part| can_come_off(part)).find_map(|part| {
            let segment = usize::from(part.numbers.segment);
            let shapes: Vec<_> = shapes.iter().map(Cuttable::as_cut).collect();
            let wanted = cut::wanted_offset(&part.numbers, lost.offset);
            Some((part, segment, cut::find(&shapes, segment, [bone], wanted)?))
        });
        let (part, segment, place) = found.with_context(|| format!("nothing can be cut at {bone}"))?;
        let rest = self.rest_of(bone).with_context(|| format!("the skeleton has no bone {bone}"))?;
        let package = shaders(library)?;
        let cutter = Cutter::new(&self.card.device, &self.card.queue, &read_shaders(&package)?)?;
        let flesh = cut::Flesh::of(part);
        // In the space of the skeleton. The first shape that is cut decides for all.
        let mut section: Option<Section> = None;
        for shape in &shapes {
            if !shape.shown.has_triangles(segment) {
                let triangles = chosen(&shape.triangles.triangles, shape.shown.ranges());
                limb.meshes.extend(self.replace(shape, things, holds, &triangles, &[]));
                continue;
            }
            let Some(origin) = self.origin(shape) else { continue };
            let plane = place.plane(&rest);
            let blade = Blade { place: plane.place, to_body: plane.to_body, bone: rest.rotation }.in_shape(&origin);
            let pieces = divide(&cutter, shape, segment, bone, &blade)?;
            if let Some(own) = pieces.section {
                section.get_or_insert(Section { center: origin.point(own.center), ..own });
            }
            let others =
                shape.shown.ranges().into_iter().flat_map(|range| without(range, shape.shown.triangles(segment)));
            let mut body = chosen(&shape.triangles.triangles, others);
            body.extend(&pieces.body);
            // A glove is not divided by a cut above the elbow. It has no ends, and may not know the bone, but it goes with
            // the limb.
            if let (Some(section), Some(number)) = (section, shape.bone(bone)) {
                let wound = Wound {
                    bone: number,
                    fitted: shape.fitted.bones[number].transform,
                    blade,
                    section: Section { center: origin.inverse().point(section.center), ..section },
                    depth: flesh.radius,
                };
                self.add_ends(library, things, holds, (shape, &pieces), wound, (&race.data, part, flesh.tessellation));
            }
            limb.meshes.extend(self.replace(shape, things, holds, &body, &pieces.limb));
        }
        writeln!(out, "{} has lost {}, cut {} units along {bone}", self.who, title(part), place.offset)?;
        Ok(limb)
    }

    fn race(&self) -> Option<&'g Form<Race>> {
        let (forms, id) = (&self.game.forms, find(self.game, self.who)?);
        let of_person = |id: FormId| forms.get(super::people(self.game).get(id)?.data.race?);
        forms.races.get(id).or_else(|| of_person(id))
    }

    fn rest_of(&self, bone: Name) -> Option<Transform> {
        self.rest.iter().find(|(name, _)| *name == bone).map(|(_, place)| *place)
    }

    /// Where a shape is in the skeleton at rest. The first of its bones that the skeleton has decides.
    fn origin(&self, shape: &Cuttable<'_>) -> Option<Transform> {
        let mut bones = shape.names.iter().zip(&shape.fitted.bones);
        bones.find_map(|(name, bone)| Some(self.rest_of(*name)? * bone.transform))
    }

    /// A shape with segments and a skin, unless its file says that it never loses limbs.
    fn cuttable<'s>(&self, library: &mut Library<'_>, shape: &'s Shape) -> Option<Cuttable<'s>> {
        const STAYS_WHOLE: u32 = 1 << 20;
        let Block::BSSubIndexTriShape(block) = &shape.file.blocks[shape.block] else { return None };
        let SegmentedTriShape { shape: triangles, segments } = &**block;
        if triangles.geometry.placed.flags & STAYS_WHOLE != 0 {
            return None;
        }
        let Some(Block::BSSkinInstance(skin)) = shape.file.get(triangles.geometry.skin) else { return None };
        let Some(Block::BSSkinBoneData(fitted)) = shape.file.get(skin.data) else { return None };
        let name = |bone| shape.file.get(bone).and_then(Block::placed).map(|placed| placed.object.name);
        let mut shown = ShownSegments::new(segments, triangles.triangles.len());
        hide_gore(&mut shown);
        let bones = segment_bones(library, &segments.file, &triangles.geometry.placed.object.name);
        let names = skin.bones.iter().map(|&bone| name(bone).unwrap_or(Name::new(""))).collect();
        Some(Cuttable { shape, triangles, fitted, shown, bones, names })
    }

    /// Puts other triangles in the place of those of a shape, and adds those of the limb. Gives the meshes of the limb.
    fn replace(
        &self,
        shape: &Cuttable<'_>,
        things: &mut Things<'_>,
        holds: &mut Holds,
        body: &[[u16; 3]],
        limb: &[[u16; 3]],
    ) -> Vec<*const Mesh> {
        let old = Rc::as_ptr(&shape.shape.mesh);
        let Some(hold) = holds.get(&old).cloned() else { return Vec::new() };
        let [body, limb] = [body, limb].map(|triangles| {
            let mesh = Rc::new(shape.shape.mesh.with_triangles(&self.card.device, triangles));
            holds.insert(Rc::as_ptr(&mesh), hold.clone());
            mesh
        });
        let mut added = Vec::new();
        for thing in things.solid.iter_mut().filter(|thing| Rc::as_ptr(&thing.mesh) == old) {
            added.push(Thing { mesh: limb.clone(), ..thing.copy() });
            thing.mesh = body.clone();
        }
        things.solid.extend(added);
        vec![Rc::as_ptr(&limb)]
    }

    /// Adds both ends of a shape that was cut.
    fn add_ends(
        &self,
        library: &mut Library<'_>,
        things: &mut Things<'_>,
        holds: &Holds,
        (shape, pieces): (&Cuttable<'_>, &Pieces),
        wound: Wound,
        (race, part, tessellation): (&Race, &BodyPart, f32),
    ) {
        let mesh = Rc::as_ptr(&shape.shape.mesh);
        let Some(hold) = holds.get(&mesh) else { return };
        for thing in things.solid.iter().filter(|thing| Rc::as_ptr(&thing.mesh) == mesh) {
            for end in [End::Body, End::Limb] {
                let sets = [wound::flesh_textures(race, Some(part)), wound::cuff_textures(race, Some(part))];
                let thing = thing.copy();
                things.ends.push(EndThing {
                    mesh: EndMesh::new(&self.card.device, pieces, end, tessellation),
                    material: thing.material,
                    look: thing.look,
                    flesh: sets.map(|set| FleshTextures::new(self.game, library, set)),
                    wound,
                    hold: hold.clone(),
                    bones: Vec::new(),
                    end,
                });
            }
        }
    }
}

/// Divides the triangles of a segment.
fn divide(cutter: &Cutter, shape: &Cuttable<'_>, segment: usize, bone: Name, blade: &Blade) -> Result<Pieces> {
    let parts: Vec<_> = cut::sides(&shape.as_cut(), segment, bone)
        .into_iter()
        .map(|(triangles, side)| {
            let side = match side {
                cut::Side::Divided => Side::Divided,
                cut::Side::Sorted => Side::Sorted,
                cut::Side::Body => Side::Body,
                cut::Side::Limb => Side::Limb,
            };
            (triangles, side)
        })
        .collect();
    let TriShape { geometry, vertices, triangles, .. } = shape.triangles;
    Ok(cutter.cut(&Source { layout: geometry.layout, corners: vertices, triangles }, &parts, blade)?)
}

/// The bones of the parts of a shape, from the file that its mesh names.
fn segment_bones(library: &mut Library<'_>, file: &str, shape: &str) -> Option<SegmentBones> {
    if file.is_empty() {
        return None;
    }
    let path = in_folder(file, r"Meshes\");
    let bones = library.files.read(&path).and_then(|data| SegmentBones::read(&data));
    let bones: BTreeMap<_, _> = library.noted(&path, bones.map_err(Into::into))?;
    bones.into_iter().find(|(name, _)| name.eq_ignore_ascii_case(shape)).map(|(_, bones)| bones)
}

/// Hides the ends of limbs and wounds that are in the mesh, as nothing has happened to them yet.
fn hide_gore(shown: &mut ShownSegments) {
    for segment in 0..shown.len() {
        let slots: Vec<_> = shown.slots(segment).collect();
        for (part, slot) in slots.into_iter().enumerate() {
            if slot.is_gore() {
                shown.hide_part(segment, part);
            }
        }
    }
}

/// The triangles in these ranges.
fn chosen(triangles: &[[u16; 3]], ranges: impl IntoIterator<Item = Range<usize>>) -> Vec<[u16; 3]> {
    ranges.into_iter().flat_map(|range| triangles.get(range).unwrap_or_default()).copied().collect()
}

/// What is left of a range without those of another.
fn without(range: Range<usize>, gone: Range<usize>) -> [Range<usize>; 2] {
    let before = range.start..range.end.min(gone.start).max(range.start);
    let after = range.start.max(gone.end).min(range.end)..range.end;
    [before, after]
}

fn title(part: &BodyPart) -> &str {
    part.title.as_deref().unwrap_or("a limb")
}

#[cfg(test)]
mod tests {
    use std::iter;

    use super::*;

    #[test]
    fn ranges_lose_what_is_gone() {
        assert_eq!(without(0..10, 3..5), [0..3, 5..10]);
        assert_eq!(without(3..5, 0..10), [3..3, 5..5]);
        assert_eq!(without(0..3, 5..9), [0..3, 3..3]);
        assert_eq!(without(5..9, 0..3), [5..5, 5..9]);
    }

    #[test]
    fn only_triangles_in_ranges_are_chosen() {
        let triangles = [[0; 3], [1; 3], [2; 3], [3; 3]];
        assert_eq!(chosen(&triangles, [0..1, 2..4]), [[0; 3], [2; 3], [3; 3]]);
        assert!(chosen(&triangles, iter::once(3..9)).is_empty());
    }
}
