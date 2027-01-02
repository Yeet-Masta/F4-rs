//! Particle systems: smoke, fire, sparks and so on.
//!
//! An emitter makes particles, and modifiers change them until they are gone.

mod body;
mod build;
mod change;
mod clock;
mod collide;
mod emit;
mod look;
mod magic;
mod master;
mod speed;
mod ties;

use f4_core::{
    maths::{Sphere, Transform},
    random::Random,
};
use f4_formats::nif::{Link, animation::Keys, particles::Emitter};
use f4_render::View;
use glam::{Mat3, Vec3, Vec4};

pub use self::{
    body::{Body, BodyPose, ShapePose},
    look::LookChanges,
    magic::BodyParticles,
    master::Master,
    ties::Places,
};
use self::{
    change::{Change, Moment},
    clock::{Clock, OnOff, Timetable},
    emit::{Counter, Source},
    ties::Tie,
};
use crate::moving::{self, Births, Number, Value, changes::ParticleNumber};

/// A bit of smoke, a spark and so on.
#[derive(Clone, Debug, Default)]
pub struct Particle {
    /// Where it is, in the space of its system.
    pub position: Vec3,
    /// How far it moves in a second.
    pub velocity: Vec3,
    /// Its color. The last number is how visible it is.
    pub color: Vec4,
    /// How large it is from the start.
    pub radius: f32,
    /// Factor for that, which changes.
    pub size: f32,
    /// How far it is turned about its axis.
    pub angle: f32,
    /// The axis.
    pub axis: Vec3,
    /// The part of the texture that it shows.
    pub frame: u8,
    /// How long it is there.
    pub age: f32,
    /// How old it gets.
    pub life_span: f32,
    /// How far it turns in a second.
    rotation_speed: f32,
    /// What time it is for it.
    last_update: f32,
    /// How many frames it goes through.
    frame_count: Option<u16>,
    /// How many of them are over.
    frame_step: Option<i32>,
}

impl Particle {
    /// How much of its life is over.
    pub fn part_of_life(&self) -> f32 {
        self.age / self.life_span
    }

    /// The time since its last turn.
    fn since(&self, now: f32) -> f32 {
        (now - self.last_update).max(0.0)
    }
}

/// What is around a particle system and changes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Surroundings {
    /// Where the wind blows, and how far in a second.
    pub wind: Vec3,
    /// How far the camera is from the mesh.
    pub distance: f32,
}

/// A change of all particles, and whether it happens at the moment.
#[derive(Clone, Debug)]
struct Step {
    /// The number of its block.
    block: usize,
    active: bool,
    change: Change,
    /// What it goes by that can move.
    tie: Option<Tie>,
}

/// What makes particles.
#[derive(Clone, Debug)]
struct Origin {
    /// The number of its block.
    block: usize,
    emitter: Emitter,
    source: Source,
    /// The object that it is on, and the shapes that particles come from.
    object: Link,
    shapes: Vec<Link>,
    /// Where the source is in the space of the particles.
    place: Transform,
    counter: Counter,
    timetable: Timetable,
    /// Factor for how many particles there are and for how large they are.
    amount: f32,
    /// What is left of a particle with that factor.
    rest: f32,
}

/// What a controller changes.
#[derive(Clone, Debug)]
enum Effect {
    /// The particles, all of them.
    Particles,
    /// Makes particles, by the keys in two blocks.
    Emission { origin: usize, shown: usize, rate: usize },
    /// Goes to all places that share the system.
    Visits,
    /// Turns a modifier on and off.
    Active { modifier: usize, values: OnOff },
    /// A number of an emitter or of a modifier.
    Number { modifier: usize, number: ParticleNumber, values: Keys<f32> },
    /// Whether one can see the particles.
    Shown(OnOff),
}

#[derive(Clone, Debug)]
struct Controller {
    clock: Clock,
    effect: Effect,
}

/// A particle system of a mesh, at a place in the world.
#[derive(Clone, Debug)]
pub struct System {
    /// What it does by itself. The particles come last.
    controllers: Vec<Controller>,
    /// It leaves out a stretch of time that is longer than the particles of this one live.
    waits_for: Option<usize>,
    cloud: Cloud,
}

/// The particles and what happens to them.
#[derive(Clone, Debug)]
struct Cloud {
    /// The number of the block.
    block: usize,
    /// Whether particles stay where they are when the system moves.
    world_space: bool,
    place: Transform,
    shown: bool,
    particles: Vec<Particle>,
    /// Those that the next turn starts with.
    new: Vec<Particle>,
    /// The most particles at once.
    capacity: usize,
    /// How many frames the texture has, if each particle chooses one.
    frames: u32,
    origins: Vec<Origin>,
    /// In the order in which they happen.
    steps: Vec<Step>,
    /// The time of the last turn.
    last: Option<f32>,
    /// Factor for how many particles there are, for the distance from the camera.
    share: f32,
    /// Factor for how large they are, for the same.
    size: f32,
    /// The directions of the camera: to the right, up and forward.
    camera: Mat3,
    /// Whether there are no new particles any more.
    has_stopped: bool,
}

impl System {
    /// Where the space of the particles is.
    pub fn place(&self) -> &Transform {
        &self.cloud.place
    }

    /// The particles that one can see.
    pub fn particles(&self) -> &[Particle] {
        if self.cloud.shown { &self.cloud.particles } else { &[] }
    }

    /// The sphere around the particles, in their space.
    pub fn bound(&self) -> Sphere {
        let corners = |side: f32| {
            let reach = move |particle: &Particle| Vec3::splat(particle.radius * particle.size * side);
            self.particles().iter().map(move |particle| particle.position + reach(particle))
        };
        let low = corners(-1.0).reduce(Vec3::min).unwrap_or_default();
        let high = corners(1.0).reduce(Vec3::max).unwrap_or_default();
        Sphere { center: (low + high) / 2.0, radius: low.distance(high) / 2.0 }
    }

    /// Whether there are no particles, not even invisible ones.
    pub fn is_empty(&self) -> bool {
        self.cloud.particles.is_empty() && self.cloud.new.is_empty()
    }

    /// Makes no new particles any more. Those that there are live on.
    pub fn stop(&mut self) {
        self.cloud.has_stopped = true;
    }

    /// Takes the places that the objects of its mesh have now: emitters, forces and what particles bounce off go along.
    /// Particles themselves only do if the mesh says so.
    pub fn move_to(&mut self, places: &Places) {
        self.cloud.renew(places);
    }

    /// Says what the camera sees now. Some particles start turned to where they fly in the picture.
    pub fn look_from(&mut self, camera: &View) {
        let [right, up, forward] = [0, 1, 2].map(|axis| camera.view.row(axis).truncate());
        self.cloud.camera = Mat3::from_cols(right, up, forward);
    }

    /// Takes over what animations of its mesh have changed, and lets emitters work that they have turned on. This comes
    /// before [`Self::update`] for the same time. What belongs to other things in the mesh is left out.
    pub fn follow(&mut self, changes: &[moving::Change], random: &mut Random) {
        let cloud = &mut self.cloud;
        for moving::Change { block, value } in changes {
            match value {
                Value::Births(births) => {
                    if let Some(origin) = cloud.origins.iter().position(|origin| origin.block == *block) {
                        cloud.work(origin, *births, random);
                    }
                }
                Value::Active(is_active) => cloud.set_active(*block, *is_active),
                Value::Number(Number::Particles(number), value) => cloud.set_number(*block, *number, *value),
                Value::Shown(shown) if *block == cloud.block => cloud.shown = *shown,
                _ => {}
            }
        }
    }

    /// Lets time go on until `now`, in seconds.
    ///
    /// This should happen often: a stretch of time that is longer than the life of a particle is left out.
    pub fn update(&mut self, now: f32, surroundings: &Surroundings, random: &mut Random) {
        self.update_with(now, surroundings, random, |_, _| {});
    }

    /// As [`Self::update`], with something that makes particles when it is the turn of [`Effect::Visits`].
    fn update_with(
        &mut self,
        now: f32,
        surroundings: &Surroundings,
        random: &mut Random,
        mut visit: impl FnMut(&mut Cloud, &mut Random),
    ) {
        let Self { controllers, waits_for, cloud } = self;
        for Controller { clock, effect } in controllers {
            let longest_gap = waits_for.map(|origin| cloud.origins[origin].emitter.life_span[0]);
            match effect {
                Effect::Particles => {
                    clock.skip_gap(now, longest_gap);
                    cloud.turn(clock.without_end(now), surroundings, random);
                }
                &mut Effect::Emission { origin, shown, rate } => {
                    clock.skip_gap(now, longest_gap);
                    cloud.work(origin, Some(Births { shown, rate, time: Some(clock.at(now)) }), random);
                }
                Effect::Visits => visit(cloud, random),
                Effect::Active { modifier, values } => {
                    cloud.set_active(*modifier, values.at(clock.at(now)));
                }
                Effect::Number { modifier, number, values } => {
                    cloud.set_number(*modifier, *number, clock::value(values, clock.at(now)));
                }
                Effect::Shown(values) => cloud.shown = values.at(clock.at(now)),
            }
        }
    }
}

impl Cloud {
    fn set_active(&mut self, modifier: usize, is_active: bool) {
        for step in self.steps.iter_mut().filter(|step| step.block == modifier) {
            step.active = is_active;
        }
    }

    fn set_number(&mut self, modifier: usize, number: ParticleNumber, value: f32) {
        for Origin { emitter, .. } in self.origins.iter_mut().filter(|origin| origin.block == modifier) {
            match number {
                ParticleNumber::Speed => emitter.speed[0] = value,
                ParticleNumber::Declination => emitter.declination[0] = value,
                ParticleNumber::DeclinationVariation => emitter.declination[1] = value,
                ParticleNumber::PlanarAngle => emitter.planar_angle[0] = value,
                ParticleNumber::Radius => emitter.radius[0] = value,
                ParticleNumber::LifeSpan => emitter.life_span[0] = value,
                ParticleNumber::Gravity | ParticleNumber::RotationSpeed | ParticleNumber::RotationSpeedVariation => {}
            }
        }
        for step in self.steps.iter_mut().filter(|step| step.block == modifier) {
            match (number, &mut step.change) {
                (ParticleNumber::Gravity, Change::Gravity { strength, .. }) => *strength = value,
                (ParticleNumber::RotationSpeed, Change::Turn { turn, .. }) => turn.speed[0] = value,
                (ParticleNumber::RotationSpeedVariation, Change::Turn { turn, .. }) => turn.speed[1] = value,
                _ => {}
            }
        }
    }

    /// Lets an emitter make the particles that are due.
    fn work(&mut self, origin: usize, births: Option<Births>, random: &mut Random) {
        let time = births.and_then(|births| births.time).unwrap_or_default();
        let share = if self.has_stopped { 0.0 } else { self.share };
        for burst in self.origins[origin].timetable.bursts(births, self.last.unwrap_or(time)) {
            let ages = self.origins[origin].counter.count(&burst, share);
            self.emit(origin, burst.now, &ages, 1.0, random);
        }
    }

    /// Makes particles that are so old at `now`. `size` is a factor for how large they are.
    fn emit(&mut self, origin: usize, now: f32, ages: &[f32], size: f32, random: &mut Random) {
        let Origin { emitter, source, place, amount, rest, .. } = &mut self.origins[origin];
        for age in emit::multiply(ages, *amount, rest) {
            let life_span = emit::life_span(emitter, random);
            if age > life_span {
                continue;
            }
            if self.particles.len() + self.new.len() >= self.capacity {
                break;
            }
            let mut particle = emit::start(emitter, source, place, self.place.translation, random);
            particle.radius *= size * self.size * *amount;
            particle.frame = random.below(self.frames) as u8;
            particle.age = age.max(0.0);
            particle.life_span = life_span;
            particle.last_update = now - particle.age;
            for step in &mut self.steps {
                step.change.start(&mut particle, &self.camera, random);
            }
            self.new.push(particle);
        }
    }

    /// Lets all changes happen.
    fn turn(&mut self, now: f32, surroundings: &Surroundings, random: &mut Random) {
        self.particles.append(&mut self.new);
        let moment = Moment { now, last: self.last.unwrap_or(now), wind: surroundings.wind };
        for Step { active, change, .. } in &mut self.steps {
            match change {
                _ if !*active => {}
                Change::Rest if self.particles.is_empty() => break,
                &mut Change::Distance { range: [begin, end], number, size } => {
                    /// What counts as a distance of 1.
                    const UNIT: f32 = 7200.0;
                    let part = ((surroundings.distance / UNIT - begin) / (end - begin)).clamp(0.0, 1.0);
                    self.share = 1.0 + (number - 1.0) * part;
                    self.size = 1.0 + (size - 1.0) * part;
                }
                _ => change.apply(&mut self.particles, &moment, random),
            }
        }
        self.last = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use f4_formats::nif::particles::{Modifier, RotationModifier};

    use super::{change::Axis, *};

    fn modifier() -> Modifier {
        Modifier { name: Name::new(""), order: 0, target: Link(None), active: true }
    }

    /// Particles with an emitter in block 1, a turn in block 2 and gravity in block 3. All numbers are 0.
    fn cloud() -> Cloud {
        let none = [0.0; 2];
        let emitter = Emitter {
            modifier: modifier(),
            speed: none,
            declination: none,
            planar_angle: none,
            color: Vec4::ONE,
            radius: none,
            life_span: none,
        };
        let origin = Origin {
            block: 1,
            emitter,
            source: Source::Sphere { radius: 1.0 },
            object: Link(None),
            shapes: Vec::new(),
            place: Transform::IDENTITY,
            counter: Counter::default(),
            timetable: Timetable::default(),
            amount: 1.0,
            rest: 0.0,
        };
        let turn = RotationModifier {
            modifier: modifier(),
            speed: none,
            angle: none,
            random_direction: false,
            random_axis: false,
            axis: Vec3::Z,
        };
        let axis = Axis { origin: Vec3::ZERO, direction: Vec3::Z };
        let gravity = Change::Gravity { axis, to_point: false, strength: 0.0, turbulence: 0.0, decay: 0.0 };
        let step = |block, change| Step { block, active: true, change, tie: None };
        Cloud {
            block: 0,
            world_space: true,
            place: Transform::IDENTITY,
            shown: true,
            particles: Vec::new(),
            new: Vec::new(),
            capacity: 10,
            frames: 0,
            origins: vec![origin],
            steps: vec![step(2, Change::Turn { turn, has_axes: false, follows_flight: false }), step(3, gravity)],
            last: None,
            share: 1.0,
            size: 1.0,
            camera: Mat3::IDENTITY,
            has_stopped: false,
        }
    }

    #[test]
    fn animations_change_the_number_that_they_mean() {
        let mut cloud = cloud();
        let numbers = [
            (1, ParticleNumber::Speed),
            (1, ParticleNumber::Declination),
            (1, ParticleNumber::DeclinationVariation),
            (1, ParticleNumber::PlanarAngle),
            (1, ParticleNumber::Radius),
            (1, ParticleNumber::LifeSpan),
            (2, ParticleNumber::RotationSpeed),
            (2, ParticleNumber::RotationSpeedVariation),
            (3, ParticleNumber::Gravity),
        ];
        for ((block, number), value) in numbers.into_iter().zip(1_u8..) {
            cloud.set_number(block, number, value.into());
            // There is no such modifier.
            cloud.set_number(4, number, 100.0);
        }
        let Emitter { speed, declination, planar_angle, radius, life_span, .. } = &cloud.origins[0].emitter;
        let found = [speed, declination, planar_angle, radius, life_span].map(|numbers| *numbers);
        assert_eq!(found, [[1.0, 0.0], [2.0, 3.0], [4.0, 0.0], [5.0, 0.0], [6.0, 0.0]]);
        let [turn, gravity] = &cloud.steps[..] else { panic!("other steps") };
        let (Change::Turn { turn, .. }, Change::Gravity { strength, .. }) = (&turn.change, &gravity.change) else {
            panic!("other changes")
        };
        assert_eq!((turn.speed, *strength), ([7.0, 8.0], 9.0));
    }

    #[test]
    fn animations_hide_particles_and_stop_modifiers() {
        let mut cloud = cloud();
        cloud.particles.push(Particle::default());
        let mut system = System { controllers: Vec::new(), waits_for: None, cloud };
        let mut after = |block, value| {
            system.follow(&[moving::Change { block, value }], &mut Random::new(1));
            (system.particles().len(), system.cloud.steps[1].active)
        };
        // Something else in the mesh is hidden, and then the system.
        assert_eq!(after(7, Value::Shown(false)), (1, true));
        assert_eq!(after(0, Value::Shown(false)), (0, true));
        assert_eq!(after(0, Value::Shown(true)), (1, true));
        assert_eq!(after(3, Value::Active(false)), (1, false));
    }
}
