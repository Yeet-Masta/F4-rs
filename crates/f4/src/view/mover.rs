//! Somebody or something whose bones move.

use std::{f32::consts::PI, io::Write};

use anyhow::{Context, Result, bail};
use f4_animation::{Animation, Contents, Skeleton};
use f4_core::{
    maths::{AngleOrder, Transform, rotation},
    name::Name,
};
use f4_formats::hkx::Packfile;
use f4_forms::{Link, form::FormId, placed::PlacedObject};
use f4_game::Viewpoint;
use f4_platform::files::{Files, in_folder};
use f4_scene::{
    actor::{Actor, Body, Project, behavior_of},
    model::Appearance,
};
use glam::Vec3;

use super::{
    Guest,
    card::Card,
    draw::{Painter, Things},
    figure::{Dressing, Figure},
    find,
    library::{Library, Model},
    limbs::{Limb, Victim},
    load::Game,
    people,
};

/// Somebody or something with all that one sees of it, while an animation plays.
pub struct Mover<'a> {
    figure: Figure<'a>,
    skeleton: Skeleton,
    animation: Animation,
    /// How long it has played.
    seconds: f32,
    limb: Limb,
}

/// What a guest consists of.
struct Looks<'a> {
    /// The mesh with the bones.
    bones: Model,
    /// The bone for what belongs to no other.
    root: Option<Name>,
    /// What one sees of it.
    shown: Vec<Appearance<'a>>,
    /// Whether that is the mesh with the bones itself.
    is_one_mesh: bool,
    /// The file that says how it behaves.
    behavior: String,
    /// Folders in which its animations can be besides its own.
    animations: Vec<&'a str>,
}

impl<'a> Mover<'a> {
    /// A guest who stands before the camera and looks at it. Writes what of them could not be drawn.
    pub fn new(
        out: &mut impl Write,
        game: &'a Game,
        card: &Card,
        guest: &Guest<'_>,
        viewpoint: &Viewpoint,
    ) -> Result<Self> {
        let library = Library::new(&game.installed.files, card);
        let mut painter = Painter::new(library.clone());
        let looks = looks(game, &mut painter, guest.who)?;
        let read = |path: &str| game.installed.files.read(&in_folder(path, r"Meshes\"));
        let project = Project::load(&looks.behavior, read)?;
        let skeleton = contents(&game.installed.files, &project.skeleton)?.skeletons.into_iter().next();
        let skeleton = skeleton.with_context(|| format!("there is no skeleton in {}", project.skeleton))?;
        let animation = animation(&game.installed.files, &project, &looks.animations, guest.animation)?;

        let actor = Actor::new(&looks.bones.file, &skeleton, looks.root);
        let actor = actor.with_context(|| format!("{} has no bones", guest.who))?;
        let rest = actor.bones().collect();
        let (mut dressing, mut shapes) = (Dressing::new(painter, actor), Vec::new());
        for look in &looks.shown {
            if let Some(model) = library.model(look.path) {
                shapes.extend(dressing.put_on(look, &model, looks.is_one_mesh));
            }
        }
        let mut figure = dressing.finish();
        figure.actor.move_to(before(viewpoint, &figure.actor));
        let Figure { things, holds, .. } = &mut figure;
        let parts = things.solid.len() + things.clear.len() + things.effects.len();
        writeln!(out, "{} has {parts} parts, and {} takes {} s", guest.who, guest.animation, animation.duration())?;
        let limb = match guest.lost {
            Some(lost) => {
                let victim = Victim { game, card, who: guest.who, rest, shapes: &shapes };
                victim.lose(out, lost, &library, things, holds)?
            }
            None => Limb::default(),
        };
        library.report(out)?;
        let mut mover = Self { figure, skeleton, animation, seconds: 0.0, limb };
        mover.go_on(guest.seconds);
        Ok(mover)
    }

    /// Lets the animation play for some more seconds, again and again, and moves everything to where it is then.
    ///
    /// The actor stays in place, also if the animation leads away from there.
    pub fn go_on(&mut self, passed: f32) {
        self.seconds += passed;
        let Self { figure, skeleton, animation, seconds, limb } = self;
        let duration = animation.duration();
        // Whoever asks for the end gets it, and not the start again.
        let time = if *seconds > duration && duration > 0.0 { *seconds % duration } else { *seconds };
        let moved = animation.pose(time, skeleton);
        let mut pose = skeleton.rest_pose();
        pose.apply(&moved, animation.layer(), 1.0);
        figure.actor.take(&pose);
        figure.follow();
        limb.follow(&figure.actor, &mut figure.things);
    }

    /// What there is to draw, where the bones have it now.
    pub fn things(&self) -> &Things<'a> {
        &self.figure.things
    }
}

/// What somebody or something looks like, by a name or number.
fn looks<'a>(game: &'a Game, painter: &mut Painter<'a>, who: &str) -> Result<Looks<'a>> {
    let forms = &game.forms;
    let id = find(game, who).with_context(|| format!("there is nobody and nothing called {who}"))?;
    if let Some(body) = body(game, id) {
        let bones = painter.library.model(body.skeleton);
        return Ok(Looks {
            bones: bones.with_context(|| format!("cannot read the skeleton {}", body.skeleton))?,
            root: body.root,
            shown: body.models.iter().filter_map(|look| Appearance::of_model(look, forms)).collect(),
            is_one_mesh: false,
            behavior: body.behavior.to_owned(),
            animations: body.animations,
        });
    }
    let mut thing = PlacedObject::default();
    thing.base = Some(Link::new(id));
    let look = Appearance::of(&thing, forms).with_context(|| format!("{who} has no body and no model"))?;
    let bones = painter.library.model(look.path).with_context(|| format!("cannot read {}", look.path))?;
    let Some(behavior) = behavior_of(&bones.file) else { bail!("{} has no skeleton with animations", look.path) };
    Ok(Looks {
        bones,
        root: None,
        shown: vec![look],
        is_one_mesh: true,
        behavior: behavior.to_string(),
        animations: Vec::new(),
    })
}

/// The body of a person or a race.
fn body(game: &Game, id: FormId) -> Option<Body<'_>> {
    let forms = &game.forms;
    if let Some(race) = forms.races.get(id) {
        return Body::of_race(race, forms);
    }
    forms.people.get(id)?;
    Body::of_person(&people(game).get(id)?.data, forms)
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

/// The place before a camera from which an actor looks into it. Large ones are farther away, so that one sees all of them.
fn before(viewpoint: &Viewpoint, actor: &Actor) -> Transform {
    let size = actor.bones().map(|(_, place)| place.translation.length()).fold(0.0, f32::max);
    place_before(viewpoint, size)
}

/// The same for somebody of this size.
fn place_before(viewpoint: &Viewpoint, size: f32) -> Transform {
    /// How far the camera is above the ground, about.
    const HEIGHT: f32 = 120.0;
    /// How far away the smallest ones are, and how much farther others are for their size.
    const NEAREST: f32 = 100.0;
    const FARTHER: f32 = 1.5;
    let (east, north) = viewpoint.heading.sin_cos();
    let ahead = Vec3::new(east, north, 0.0) * (NEAREST + size * FARTHER);
    Transform {
        rotation: rotation::from_angles(AngleOrder::Xyz, Vec3::Z * (viewpoint.heading + PI)),
        translation: viewpoint.place + ahead - Vec3::Z * HEIGHT,
        scale: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use super::*;

    #[test]
    fn guests_look_into_the_camera() {
        let viewpoint = Viewpoint { place: Vec3::new(10.0, 20.0, 130.0), heading: FRAC_PI_2, pitch: 0.5 };
        let Transform { rotation, translation, scale } = place_before(&viewpoint, 200.0);
        // The camera looks to the east. People look along their y axis.
        assert!(translation.abs_diff_eq(Vec3::new(10.0 + 400.0, 20.0, 10.0), 1e-3), "{translation}");
        assert!((rotation * Vec3::Y).abs_diff_eq(-Vec3::X, 1e-6), "{rotation}");
        assert_eq!(scale, 1.0);
    }
}
