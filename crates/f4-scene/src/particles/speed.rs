//! Particles that take over the speed of something that moves, such as sparks of a falling torch.

use f4_core::random::Random;
use f4_formats::nif::particles::InheritVelocityModifier;
use glam::Vec3;

use super::Particle;

/// Gives new particles a part of the speed of an object.
#[derive(Clone, Debug)]
pub struct Inherited {
    /// How many of a hundred get it.
    chance: f32,
    /// The least and the most of it that one gets.
    shares: [f32; 2],
    /// Where the object is in the world.
    pub place: Vec3,
    /// When the speed was measured, and where the object was then.
    before: Option<(f32, Vec3)>,
    speed: Vec3,
}

impl Inherited {
    /// From what a mesh says. The object stands still at first.
    pub fn new(block: &InheritVelocityModifier, place: Vec3) -> Self {
        let &InheritVelocityModifier { chance, scale, variation, .. } = block;
        let reach = scale * variation;
        let shares = [(scale - reach).max(0.0), scale + reach];
        Self { chance, shares, place, before: None, speed: Vec3::ZERO }
    }

    /// Measures how fast the object is.
    pub fn measure(&mut self, now: f32) {
        if let Some((last, place)) = self.before.replace((now, self.place))
            && last != now
        {
            self.speed = (self.place - place) * (1.0 / (now - last));
        }
    }

    /// Sets up a new particle.
    pub fn start(&self, particle: &mut Particle, random: &mut Random) {
        if random.between(0.0, 100.0) < self.chance {
            let [least, most] = self.shares;
            particle.velocity += self.speed * random.between(least, most);
        }
    }
}

/// Adds the speed of an object to all particles, as if they were in it.
#[derive(Clone, Debug)]
pub struct Carried {
    share: f32,
    /// Where the object is in the world.
    pub place: Vec3,
    /// When the speed was measured, and where the object was then.
    before: Option<(f32, Vec3)>,
    speed: Vec3,
    /// How long it took from the last but one time to the last one.
    duration: f32,
}

impl Carried {
    /// `share` is the part of the speed that they get.
    pub fn new(share: f32, place: Vec3) -> Self {
        Self { share, place, before: None, speed: Vec3::ZERO, duration: 0.0 }
    }

    /// Gives particles what the speed of the object has changed by. It is not measured while there are none.
    pub fn carry(&mut self, particles: &mut [Particle], now: f32) {
        if particles.is_empty() {
            return;
        }
        let (last, place) = self.before.replace((now, self.place)).unwrap_or((now, self.place));
        self.duration = now - last;
        if self.duration != 0.0 {
            let speed = (self.place - place) * self.share / self.duration;
            let change = speed - self.speed;
            particles.iter_mut().for_each(|particle| particle.velocity += change);
            self.speed = speed;
        }
    }

    /// Sets up a new particle. It starts where the object was before.
    pub fn start(&self, particle: &mut Particle) {
        particle.velocity += self.speed;
        particle.position -= self.speed * self.duration;
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use f4_formats::nif::{Link, particles::Modifier};

    use super::*;

    #[test]
    fn new_particles_get_the_speed_of_the_object() {
        let modifier = Modifier { name: Name::new(""), order: 0, target: Link(None), active: true };
        let block = InheritVelocityModifier { modifier, object: Link(None), chance: 100.0, scale: 0.5, variation: 0.0 };
        let mut inherited = Inherited::new(&block, Vec3::ZERO);
        let mut random = Random::new(1);
        let mut speed = |inherited: &Inherited| {
            let mut particle = Particle { velocity: Vec3::Y, ..Particle::default() };
            inherited.start(&mut particle, &mut random);
            particle.velocity
        };
        inherited.measure(1.0);
        assert_eq!(speed(&inherited), Vec3::Y);
        inherited.place = Vec3::X * 10.0;
        inherited.measure(1.25);
        // 40 in a second, of which they get half.
        assert_eq!(speed(&inherited), Vec3::new(20.0, 1.0, 0.0));
        inherited.measure(1.5);
        assert_eq!(speed(&inherited), Vec3::Y);
    }

    #[test]
    fn particles_go_along_with_the_object() {
        let mut carried = Carried::new(0.5, Vec3::ZERO);
        let mut particles = [Particle { velocity: Vec3::Y, ..Particle::default() }];
        let mut speed_after = |x: f32, now: f32| {
            carried.place = Vec3::X * x;
            carried.carry(&mut particles, now);
            particles[0].velocity.x
        };
        // 40 and then 80 in a second, of which they get half, and then it stands still.
        assert_eq!(
            [(0.0, 1.0), (10.0, 1.25), (30.0, 1.5), (30.0, 1.75)].map(|(x, now)| speed_after(x, now)),
            [0.0, 20.0, 40.0, 0.0]
        );
        speed_after(50.0, 2.0);
        let mut new = Particle::default();
        carried.start(&mut new);
        assert_eq!((new.velocity.x, new.position.x), (40.0, -10.0));
    }
}
