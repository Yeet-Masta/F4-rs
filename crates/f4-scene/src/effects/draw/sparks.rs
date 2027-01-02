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

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;

    #[test]
    fn sprites_show_particles() {
        let mut particle = Particle::default();
        particle.position = Vec3::X;
        particle.velocity = Vec3::Y;
        particle.color = Vec4::new(1.0, 0.5, 0.0, 0.25);
        particle.radius = 3.0;
        particle.size = 0.5;
        particle.angle = 0.1;
        particle.frame = 7;
        particle.age = 1.0;
        particle.life_span = 4.0;
        let expected = Sprite {
            position: Vec3::X,
            velocity: Vec3::Y,
            color: Vec4::new(1.0, 0.5, 0.0, 0.25),
            size: 1.5,
            angle: 0.1,
            frame: 7,
            part_of_life: 0.25,
        };
        assert_eq!(sprite(&particle, true), expected);
        assert_eq!(sprite(&particle, false), Sprite { color: Vec4::ONE, ..expected });
    }
}
