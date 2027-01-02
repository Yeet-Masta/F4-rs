//! The body of the player, as others see it.
//!
//! The behavior graph for how their race moves decides what the body does. It hears how fast the player goes, and a pose
//! comes out of the animations that it plays. So far only the player has such a body. It stands and walks, and it does
//! not show yet that somebody falls, turns in place or holds something.

mod legs;
pub(crate) mod movement;

use std::io;

use f4_animation::{
    Pose,
    graph::{Behavior, Graph, Project},
};
use f4_core::{maths::Transform, name::Name};
use f4_formats::{Error, nif::Nif};
use f4_gameplay::camera::bones::{Bones, Target};
use f4_platform::files::{Files, in_folder};
use f4_scene::actor::{self, Actor, BoneId};
use thiserror::Error as ErrorType;

use self::legs::Legs;
use crate::game::Sources;

/// The person that the player is.
pub const PERSON: f4_forms::FormId = f4_forms::FormId(7);

/// A body that moves.
#[derive(Debug)]
pub struct Body {
    graph: Graph,
    legs: Legs,
    pose: Pose,
    actor: Actor,
}

/// Why somebody has no body.
#[derive(Debug, ErrorType)]
pub enum NoBody {
    /// The plugins do not say who it is, or what they consist of.
    #[error("no plugin says what the player consists of")]
    Unknown,
    /// Their race has no way to move, or none for them.
    #[error("the race of the player has no animations for walking")]
    CannotMove,
    /// The mesh of the skeleton has no nodes.
    #[error("there are no bones in {0}")]
    WithoutBones(String),
    /// One of their files is missing or damaged.
    #[error("{path}: {error}")]
    File {
        /// The file that was wanted. It can name others, and one of those can be the reason.
        path: String,
        /// What is wrong.
        error: Error,
    },
}

impl Body {
    /// The body of the player as the plugins have them, who stands.
    ///
    /// # Errors
    ///
    /// If records or files for it are missing.
    pub fn of_player(Sources { forms, files, .. }: &Sources) -> Result<Self, NoBody> {
        /// Which idles come, and when. The game takes another number each time.
        const SEED: u32 = 1;
        /// Leads into the graph for how somebody moves, without an animation for that.
        const BEGIN: &str = "g_archetypeBaseStateStartInstant";

        let person = forms.people.get(PERSON).ok_or(NoBody::Unknown)?;
        let parts = actor::Body::of_person(&person.data, forms).ok_or(NoBody::Unknown)?;
        let movement = movement::of(&person.data, forms).ok_or(NoBody::CannotMove)?;
        let at = |path: &str| {
            let path = path.to_owned();
            move |error| NoBody::File { path, error }
        };

        let find = &mut |path: &str| found(files, path);
        let project = Project::load(parts.behavior, find).map_err(at(parts.behavior))?;
        let folders: Vec<_> = movement.folders.iter().map(|folder| &**folder).collect();
        let behavior = Behavior::load(&movement.behavior, &folders, find).map_err(at(&movement.behavior))?;
        let mut graph = Graph::new(&project, SEED);
        graph.add(&behavior);
        graph.send(BEGIN);
        let legs = Legs::new(&movement, find).map_err(at(&movement.behavior))?;

        let mesh = files.read(&in_folder(parts.skeleton, MESHES)).and_then(|data| Nif::read(&data));
        let mesh = mesh.map_err(at(parts.skeleton))?;
        let actor = Actor::new(&mesh, project.skeleton(), parts.root);
        let actor = actor.ok_or_else(|| NoBody::WithoutBones(parts.skeleton.to_owned()))?;
        let mut body = Self { graph, legs, pose: project.skeleton().rest_pose(), actor };
        body.go_on(Transform::IDENTITY, 0.0, 0.0);
        Ok(body)
    }

    /// Lets some seconds pass in which the player stands at a place and goes ahead this fast.
    pub fn go_on(&mut self, place: Transform, speed: f32, seconds: f32) {
        self.legs.go(&mut self.graph, speed);
        // The hands move the player, and not the animation.
        self.pose = self.graph.play(seconds).pose;
        self.actor.take(&self.pose);
        self.actor.move_to(place);
    }

    /// How the bones are within each other.
    pub fn pose(&self) -> &Pose {
        &self.pose
    }

    /// The bones where they are in the world. One that wears something can begin as a copy of them.
    pub fn actor(&self) -> &Actor {
        &self.actor
    }

    /// The bones that the camera looks at.
    pub fn for_camera(&self) -> Bones {
        let find = |name| self.actor.find(Name::new(name));
        let inside = |bone: BoneId| self.actor.within_parent(bone);
        let target = find("CamTarget").and_then(|target| {
            let base = self.actor.parent(self.actor.parent(target)?)?;
            Some(Target { place: inside(target), base: self.actor.bone(base) })
        });
        Bones { camera: find("Camera").map(inside), target, ..Bones::default() }
    }
}

/// The folder that has all files of bodies.
const MESHES: &str = r"Meshes\";

/// A file below `Meshes`, if it is there.
fn found(files: &Files, path: &str) -> Result<Option<Vec<u8>>, Error> {
    match files.read(&in_folder(path, MESHES)) {
        Ok(data) => Ok(Some(data)),
        Err(Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}
