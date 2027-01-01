//! Somebody or something whose bones move.

use std::{collections::HashMap, io::Write, rc::Rc};

use anyhow::{Context, Result, bail};
use f4_animation::{Animation, Contents, Skeleton};
use f4_core::maths::{AngleOrder, Transform, rotation};
use f4_formats::hkx::Packfile;
use f4_forms::{Forms, Link, form::FormId, inheritance, placed::PlacedObject};
use f4_platform::files::{Files, in_folder};
use f4_render::mesh::Mesh;
use f4_scene::{
    actor::{Actor, Body, Hold, Project, Worn, behavior_of},
    mesh::Place,
    model::Appearance,
};
use glam::Vec3;

use super::{
    Guest,
    card::Card,
    draw::{Painter, Placed, Thing, Things},
    find,
    library::Model,
    load::Game,
    viewpoint::Viewpoint,
};

/// Somebody with everything that one sees of them, while an animation plays.
pub struct People<'a> {
    /// What there is to draw, where the bones have it now.
    pub things: Things<'a>,
    actor: Actor,
    skeleton: Skeleton,
    animation: Animation,
    holds: Holds,
}

/// How each mesh hangs on the bones.
type Holds = HashMap<*const Mesh, Hold>;

/// What a guest consists of.
struct Looks<'a> {
    /// The mesh with the bones.
    bones: Model,
    /// The bone for what belongs to no other.
    root: Option<f4_core::name::Name>,
    /// What one sees of it, and whether that is the mesh with the bones itself.
    shown: Vec<(Appearance<'a>, bool)>,
    /// The file that says how it behaves.
    behavior: String,
    /// Folders in which its animations can be besides its own.
    animations: Vec<&'a str>,
}

impl<'a> People<'a> {
    /// A guest who stands before the camera and looks at it. Writes what of them could not be drawn.
    pub fn new(
        out: &mut impl Write,
        game: &'a Game,
        card: &Card,
        guest: &Guest<'_>,
        viewpoint: &Viewpoint,
    ) -> Result<Self> {
        let mut painter = Painter::new(&game.files, card);
        let looks = looks(game, &mut painter, guest.who)?;
        let read = |path: &str| game.files.read(&in_folder(path, r"Meshes\"));
        let project = Project::load(&looks.behavior, read)?;
        let skeleton = contents(&game.files, &project.skeleton)?.skeletons.into_iter().next();
        let skeleton = skeleton.with_context(|| format!("there is no skeleton in {}", project.skeleton))?;
        let animation = animation(&game.files, &project, &looks.animations, guest.animation)?;

        let actor = Actor::new(&looks.bones.file, &skeleton, looks.root);
        let mut actor = actor.with_context(|| format!("{} has no bones", guest.who))?;
        let mut holds = Holds::new();
        for (look, has_bones) in &looks.shown {
            let Some(model) = painter.library.model(look.path) else { continue };
            let worn = if *has_bones { actor.own(&model.file) } else { actor.wear(&model.file) };
            for Worn { block, hold } in worn {
                let part = model.parts.iter().find(|part| part.block == block);
                holds.extend(part.map(|part| (Rc::as_ptr(&part.mesh), hold)));
            }
            painter.add(look, &Transform::IDENTITY);
        }
        actor.move_to(before(viewpoint, &actor));
        let (library, mut things, _) = painter.finish();
        // What hangs on nothing is not seen in the original either.
        things.solid.retain(|thing| holds.contains_key(&Rc::as_ptr(&thing.mesh)));
        things.clear.retain(|thing| holds.contains_key(&Rc::as_ptr(&thing.mesh)));
        things.effects.retain(|thing| holds.contains_key(&Rc::as_ptr(&thing.mesh)));
        let parts = things.solid.len() + things.clear.len() + things.effects.len();
        writeln!(out, "{} has {parts} parts, and {} takes {} s", guest.who, guest.animation, animation.duration())?;
        library.report(out)?;
        let mut people = Self { things, actor, skeleton, animation, holds };
        people.go_to(guest.seconds);
        Ok(people)
    }

    /// Moves everything to where it is after the animation has played for some seconds, again and again.
    ///
    /// The actor stays in place, also if the animation leads away from there.
    pub fn go_to(&mut self, seconds: f32) {
        let Self { things, actor, skeleton, animation, holds } = self;
        let duration = animation.duration();
        let time = if seconds > duration && duration > 0.0 { seconds % duration } else { seconds };
        let moved = animation.pose(time, skeleton);
        let mut pose = skeleton.rest_pose();
        pose.apply(&moved, animation.layer(), 1.0);
        actor.take(&pose);
        things.solid.iter_mut().for_each(|thing| hang(thing, actor, holds));
        things.clear.iter_mut().for_each(|thing| hang(thing, actor, holds));
        things.effects.iter_mut().for_each(|thing| hang(thing, actor, holds));
    }
}

/// Moves something to where the bones have it.
fn hang<M, L>(thing: &mut Thing<M, L>, actor: &Actor, holds: &Holds) {
    let Some(hold) = holds.get(&Rc::as_ptr(&thing.mesh)) else { return };
    let places = actor.places(hold);
    let mesh = match hold {
        Hold::Fixed(_) => places.last().unwrap_or_default(),
        Hold::Skin(_) => {
            thing.bones.clear();
            thing.bones.extend(places);
            actor.place()
        }
    };
    thing.place = Placed { mesh, part: Place::default() };
}

/// What somebody or something looks like, by a name or number.
fn looks<'a>(game: &'a Game, painter: &mut Painter<'a>, who: &str) -> Result<Looks<'a>> {
    let forms = &game.forms;
    let id = find(game, who).with_context(|| format!("there is nobody and nothing called {who}"))?;
    if let Some(body) = body(forms, id) {
        let bones = painter.library.model(body.skeleton);
        return Ok(Looks {
            bones: bones.with_context(|| format!("cannot read the skeleton {}", body.skeleton))?,
            root: body.root,
            shown: body.models.iter().filter_map(|look| Some((Appearance::of_model(look, forms)?, false))).collect(),
            behavior: body.behavior.to_owned(),
            animations: body.animations,
        });
    }
    let mut thing = PlacedObject::default();
    thing.base = Some(Link::new(id));
    let look = Appearance::of(&thing, forms).with_context(|| format!("{who} has no body and no model"))?;
    let bones = painter.library.model(look.path).with_context(|| format!("cannot read {}", look.path))?;
    let Some(behavior) = behavior_of(&bones.file) else { bail!("{} has no skeleton with animations", look.path) };
    Ok(Looks { bones, root: None, shown: vec![(look, true)], behavior: behavior.to_string(), animations: Vec::new() })
}

/// The body of a person or a race.
fn body(forms: &Forms, id: FormId) -> Option<Body<'_>> {
    if let Some(race) = forms.races.get(id) {
        return Body::of_race(race, forms);
    }
    forms.people.get(id)?;
    Body::of_person(&inheritance::People::new(forms).get(id)?.data, forms)
}

/// Reads a Havok file below `Meshes`.
fn contents(files: &Files, path: &str) -> Result<Contents> {
    let data = files.read(&in_folder(path, r"Meshes\"))?;
    Packfile::read(&data).and_then(|file| Contents::read(&file)).with_context(|| format!("cannot read {path}"))
}

/// The first animation with a name.
fn animation(files: &Files, project: &Project, folders: &[&str], name: &str) -> Result<Animation> {
    let path = project.places_of(name, folders).find(|path| files.exists(&in_folder(path, r"Meshes\")));
    let path = path.with_context(|| format!("there is no animation {name} in the folders for it"))?;
    contents(files, &path)?.animations.into_iter().next().with_context(|| format!("there is no animation in {path}"))
}

/// A place from which one looks into a camera that sees all of an actor, who is at the origin.
fn before(viewpoint: &Viewpoint, actor: &Actor) -> Transform {
    /// How far the camera is from the ground, about, and how far away small things are.
    const HEIGHT: f32 = 120.0;
    const NEAREST: f32 = 100.0;
    let size = actor.bones().map(|(_, place)| place.translation.length()).fold(0.0, f32::max);
    let (east, north) = viewpoint.heading.sin_cos();
    let ahead = Vec3::new(east, north, 0.0) * (size * 1.5 + NEAREST);
    Transform {
        rotation: rotation::from_angles(AngleOrder::Xyz, Vec3::Z * (viewpoint.heading + std::f32::consts::PI)),
        translation: viewpoint.place + ahead - Vec3::Z * HEIGHT,
        scale: 1.0,
    }
}
