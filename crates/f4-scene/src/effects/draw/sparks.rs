//! Particles of effects, such as the flames of somebody who burns.

use f4_render::effect_pass::Sprite;
use glam::Vec4;

use crate::particles::{Particle, System};

/// What one sees of the particles of a system. Without `have_colors`, all are white, as the mesh says.
///
/// [`BodyParticles::systems`](crate::particles::BodyParticles::systems) has those that come from a skin.
pub fn sprites(system: &System, have_colors: bool) -> Vec<Sprite> {
    system.particles().iter().map(|particle| sprite(particle, have_colors)).collect()
}

fn sprite(particle: &Particle, has_color: bool) -> Sprite {
    let &Particle { position, velocity, color, radius, size, angle, frame, .. } = particle;
    Sprite {
        position,
        velocity,
        color: if has_color { color } else { Vec4::ONE },
        size: radius * size,
        angle,
        frame,
        part_of_life: particle.part_of_life(),
    }
}
