//! Particle systems: smoke, fire, sparks and so on.
//!
//! An emitter makes particles, and modifiers change them until they are gone.

mod build;
mod change;
mod clock;
mod collide;
mod emit;

use f4_core::{
    maths::{Sphere, Transform},
    random::Random,
};
use f4_formats::nif::{animation::Keys, particles::Emitter};
use glam::{Vec3, Vec4};

use self::{
    change::{Change, Moment},
    clock::{Clock, Schedule},
    emit::{Births, Counter, Share, Source},
};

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
    active: bool,
    change: Change,
}

/// What makes particles.
#[derive(Clone, Debug)]
struct Origin {
    emitter: Emitter,
    source: Source,
    /// Where the source is in the space of the particles.
    place: Transform,
}

/// What a controller changes.
#[derive(Clone, Debug)]
enum Effect {
    /// The particles, all of them.
    Particles,
    /// Makes particles.
    Emission { origin: usize, schedule: Schedule, counter: Counter },
    /// Turns a step on and off.
    Active { step: usize, values: Keys<u8> },
    /// How fast new particles are.
    Speed { origin: usize, values: Keys<f32> },
    /// How strong gravity is.
    Strength { step: usize, values: Keys<f32> },
    /// Whether one can see the particles.
    Shown(Keys<u8>),
}

#[derive(Clone, Debug)]
struct Controller {
    clock: Clock,
    effect: Effect,
}

/// A particle system of a mesh, at a place in the world.
#[derive(Clone, Debug)]
pub struct System {
    controllers: Vec<Controller>,
    /// The longest time that it does not leave out.
    longest_gap: Option<f32>,
    cloud: Cloud,
}

/// The particles and what happens to them.
#[derive(Clone, Debug)]
struct Cloud {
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
    share: Share,
    /// Factor for how large they are, for the same.
    size: f32,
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

    /// Lets time go on until `now`, in seconds.
    ///
    /// This should happen often: a stretch of time that is longer than the life of a particle is left out.
    pub fn update(&mut self, now: f32, surroundings: &Surroundings, random: &mut Random) {
        let Self { controllers, longest_gap, cloud } = self;
        for Controller { clock, effect } in controllers {
            match effect {
                Effect::Particles => {
                    clock.skip_gap(now, *longest_gap);
                    cloud.turn(clock.without_end(now), surroundings, random);
                }
                Effect::Emission { origin, schedule, counter } => {
                    clock.skip_gap(now, *longest_gap);
                    let time = clock.at(now);
                    for burst in schedule.bursts(time, cloud.last.unwrap_or(time), clock.duration()) {
                        cloud.emit(*origin, burst.now, counter.count(&burst, cloud.share), random);
                    }
                }
                Effect::Active { step, values } => {
                    cloud.steps[*step].active = clock::is_on(&values.keys, clock.at(now));
                }
                Effect::Speed { origin, values } => {
                    cloud.origins[*origin].emitter.speed[0] = clock::value(values, clock.at(now));
                }
                Effect::Strength { step, values } => {
                    if let Change::Gravity { strength, .. } = &mut cloud.steps[*step].change {
                        *strength = clock::value(values, clock.at(now));
                    }
                }
                Effect::Shown(values) => cloud.shown = clock::is_on(&values.keys, clock.at(now)),
            }
        }
    }
}

impl Cloud {
    /// Makes particles that are born until `now`, the youngest first.
    fn emit(&mut self, origin: usize, now: f32, births: Births, random: &mut Random) {
        let Origin { emitter, source, place } = &self.origins[origin];
        for index in 0..births.count {
            let age = f32::from(index) * births.interval;
            let life_span = emit::life_span(emitter, random);
            if age > life_span {
                continue;
            }
            if self.particles.len() + self.new.len() >= self.capacity {
                break;
            }
            let mut particle = emit::start(emitter, source, place, self.place.translation, random);
            particle.radius *= self.size;
            particle.frame = random.below(self.frames) as u8;
            particle.age = age;
            particle.life_span = life_span;
            particle.last_update = now - age;
            for step in &self.steps {
                step.change.start(&mut particle, random);
            }
            self.new.push(particle);
        }
    }

    /// Lets all changes happen.
    fn turn(&mut self, now: f32, surroundings: &Surroundings, random: &mut Random) {
        self.particles.append(&mut self.new);
        let moment = Moment { now, last: self.last.unwrap_or(now), wind: surroundings.wind };
        for Step { active, change } in &self.steps {
            match change {
                _ if !active => {}
                Change::Distance { range: [begin, end], number, size } => {
                    /// What counts as a distance of 1.
                    const UNIT: f32 = 7200.0;
                    let part = ((surroundings.distance / UNIT - begin) / (end - begin)).clamp(0.0, 1.0);
                    self.share = Share { before: self.share.now, now: 1.0 + (number - 1.0) * part };
                    self.size = 1.0 + (size - 1.0) * part;
                }
                _ => change.apply(&mut self.particles, &moment, random),
            }
        }
        self.last = Some(now);
    }
}
