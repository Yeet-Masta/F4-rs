//! Particles of magic and of other effects on somebody, such as fire or frost on the skin.

use std::sync::Arc;

use f4_core::{maths::Transform, random::Random};
use f4_formats::nif::{Block, Link, Nif};
use f4_render::View;

use super::{
    Places, Surroundings, System,
    body::{Body, BodyPose},
    build::BodySource,
    change::Change,
    emit::Source,
};

/// The particles of an effect shader (`EFSH`) on somebody.
///
/// They come from the whole skin and take over its speed, whatever the mesh of the effect has for both.
#[derive(Clone, Debug)]
pub struct BodyParticles {
    mesh: Nif,
    systems: Vec<System>,
}

impl BodyParticles {
    /// The particles in the mesh of an effect, on somebody who is there now.
    ///
    /// `by_size` is whether there are more and larger ones on a large body, which is a flag of the effect.
    pub fn new(mesh: Nif, body: &Arc<Body>, pose: &Arc<BodyPose>, by_size: bool) -> Self {
        let places = places(&mesh, pose);
        let source = BodySource { body: body.clone(), pose: pose.clone(), by_size };
        let is_system = |number: &usize| matches!(mesh.blocks[*number], Block::NiParticleSystem(_));
        let systems = (0..mesh.blocks.len())
            .filter(is_system)
            .filter_map(|number| System::on_body(&mesh, Link(Some(number)), &source, &places))
            .collect();
        let mut particles = Self { mesh, systems };
        particles.move_to(pose);
        particles
    }

    /// The systems, for drawing them.
    pub fn systems(&self) -> &[System] {
        &self.systems
    }

    /// Takes the places that the body has now.
    pub fn move_to(&mut self, pose: &Arc<BodyPose>) {
        let places = places(&self.mesh, pose);
        for system in &mut self.systems {
            system.move_to(&places);
            for origin in &mut system.cloud.origins {
                if let Source::Body(surface) = &mut origin.source {
                    surface.pose = pose.clone();
                }
            }
            for step in &mut system.cloud.steps {
                if let Change::Inherit(speed) = &mut step.change {
                    speed.place = pose.root.translation;
                }
            }
        }
    }

    /// Says what the camera sees now, as [`System::look_from`] does.
    pub fn look_from(&mut self, camera: &View) {
        self.systems.iter_mut().for_each(|system| system.look_from(camera));
    }

    /// Lets time go on until `now`, in seconds.
    pub fn update(&mut self, now: f32, surroundings: &Surroundings, random: &mut Random) {
        self.systems.iter_mut().for_each(|system| system.update(now, surroundings, random));
    }

    /// The effect ends: there are no new particles, and those that there are live on.
    pub fn stop(&mut self) {
        self.systems.iter_mut().for_each(System::stop);
    }

    /// Whether all particles are gone.
    pub fn is_empty(&self) -> bool {
        self.systems.iter().all(System::is_empty)
    }
}

/// Where the objects of an effect are. They go along with the root of the body, but are as large on every body.
fn places(mesh: &Nif, pose: &BodyPose) -> Places {
    Places::new(mesh, &Transform { scale: 1.0, ..pose.root })
}
