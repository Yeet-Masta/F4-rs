//! Particles that many things share, such as the small flames of all candles.
//!
//! A mesh has a node with a number for each place where there should be some, and the number leads to an addon node
//! (`ADDN`) with the mesh of the particles. That mesh is there once, and its emitters visit all these places.

use f4_core::{maths::Transform, random::Random};
use f4_formats::nif::{Block, Link, Nif, particles::MultiEmitterController};
use f4_render::View;
use glam::Vec3;

use super::{
    Places, Surroundings, System,
    build::{controllers_of, rate},
    clock::{Rate, value},
};

/// The particle systems of an addon node, for all places that have it.
#[derive(Clone, Debug)]
pub struct Master {
    /// At how many places there can be new particles at once.
    most: usize,
    /// The time of the particles. It stands still while there are none.
    now: f32,
    systems: Vec<Shared>,
}

/// A system whose emitter goes from place to place.
#[derive(Clone, Debug)]
struct Shared {
    system: System,
    visits: Visits,
}

/// When an emitter visits all places.
#[derive(Clone, Debug)]
struct Visits {
    origin: usize,
    /// How many places it visits at most.
    most: usize,
    /// How many particles it makes in a second at each place.
    rate: f32,
    frequency: f32,
    phase: f32,
    /// The time until it starts again.
    duration: f32,
    /// The time of the last look.
    last: Option<f32>,
    passed: f32,
    /// The time of its own at that look.
    last_own: Option<f32>,
}

/// New particles at each place.
#[derive(Clone, Debug, PartialEq)]
struct Visit {
    /// What time it is for them.
    now: f32,
    /// How old each is then.
    ages: Vec<f32>,
}

impl Master {
    /// From the mesh of an addon node, or nothing if its root does not say that it is shared.
    pub fn new(mesh: &Nif) -> Option<Self> {
        let &[root] = &mesh.roots[..] else { return None };
        let Some(Block::BSMasterParticleSystem(master)) = mesh.get(root) else { return None };
        let places = Places::new(mesh, &Transform::IDENTITY);
        let system = |number: usize| {
            let Block::NiParticleSystem(block) = &mesh.blocks[number] else { return None };
            let first = block.geometry.placed.object.controller;
            let (_, controller) = controllers_of(mesh, first).find_map(|(common, block)| match block {
                Block::BSPSysMultiTargetEmitterCtlr(controller) => Some((common, controller)),
                _ => None,
            })?;
            let system = System::shared(mesh, Link(Some(number)), &places)?;
            Some(Shared { visits: Visits::new(mesh, controller, &system)?, system })
        };
        let systems = (0..mesh.blocks.len()).filter_map(system).collect();
        Some(Self { most: master.max_emitters.into(), now: 0.0, systems })
    }

    /// The systems, for drawing them.
    pub fn systems(&self) -> impl Iterator<Item = &System> {
        self.systems.iter().map(|shared| &shared.system)
    }

    /// Says what the camera sees now, as [`System::look_from`] does.
    pub fn look_from(&mut self, camera: &View) {
        self.systems.iter_mut().for_each(|shared| shared.system.look_from(camera));
    }

    /// Lets `seconds` go by. `hosts` are the places that have the addon node now and can be seen, and `camera` is where
    /// the camera is. The nearest ones come first if there are too many.
    pub fn update(
        &mut self,
        seconds: f32,
        hosts: &[Transform],
        camera: Vec3,
        surroundings: &Surroundings,
        random: &mut Random,
    ) {
        if hosts.is_empty() && self.systems.iter().all(|shared| shared.system.cloud.particles.is_empty()) {
            return;
        }
        self.now += seconds;
        let active = hosts.len().min(self.most);
        for Shared { system, visits } in &mut self.systems {
            system.update_with(self.now, surroundings, random, |cloud, random| {
                if let Some(visit) = visits.next(self.now, active, cloud.last) {
                    for host in nearest(hosts, visits.most, camera) {
                        cloud.origins[visits.origin].place = cloud.place.inverse() * host;
                        cloud.emit(visits.origin, visit.now, &visit.ages, host.scale, random);
                    }
                }
            });
        }
    }
}

/// The places that are not too far away: all of them, or so many of the nearest ones.
///
/// The original stops at the first one that is too far away, also if nearer ones come after it.
fn nearest(hosts: &[Transform], most: usize, camera: Vec3) -> Vec<Transform> {
    const FARTHEST: f32 = 10_000.0;
    let mut hosts = hosts.to_vec();
    let distance = |host: &Transform| host.translation.distance_squared(camera);
    if hosts.len() > most {
        hosts.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
        hosts.truncate(most);
    }
    hosts.retain(|host| distance(host) <= FARTHEST * FARTHEST);
    hosts
}

impl Visits {
    fn new(mesh: &Nif, controller: &MultiEmitterController, system: &System) -> Option<Self> {
        let emitter = &controller.controller.controller;
        let common = &emitter.controller.controller;
        let is_it =
            |link: usize| mesh.blocks[link].modifier().is_some_and(|modifier| modifier.name == emitter.modifier);
        let rate = match rate(mesh, emitter.controller.interpolator)? {
            Rate::Fixed(rate) => rate,
            Rate::Keys(keys) => value(&keys, 0.0),
        };
        Some(Self {
            origin: system.cloud.origins.iter().position(|origin| is_it(origin.block))?,
            most: controller.max_emitters.into(),
            rate,
            frequency: common.frequency,
            phase: common.phase,
            duration: common.end,
            last: None,
            passed: 0.0,
            last_own: None,
        })
    }

    /// The particles that are due at each place, if any are. `active` is how many places there are, and `system_time` is
    /// when the particles moved for the last time.
    fn next(&mut self, now: f32, active: usize, system_time: Option<f32>) -> Option<Visit> {
        let last = self.last.replace(now);
        if active == 0 || last == Some(now) {
            return None;
        }
        self.passed += last.map_or(0.0, |last| now - last) * self.frequency;
        let passed = self.passed + self.phase;
        let own = if self.duration == 0.0 { 0.0 } else { passed.rem_euclid(self.duration) };
        let from = self.last_own.replace(own).or((own > 0.0).then_some(0.0))?;
        let started_again = own <= from;
        let (until, elapsed) =
            if started_again { (self.duration, self.duration - from + own) } else { (own, own - from) };
        let ages = self.ages(from, until, active);
        // Before the first turn of the particles, no time is known. The original makes some that are far too old then, which
        // are gone in the same turn.
        let now = system_time.map_or(f32::NEG_INFINITY, |time| time + elapsed);
        (!ages.is_empty()).then_some(Visit { now, ages })
    }

    /// How old the particles are at the end of a stretch of its own time.
    fn ages(&self, from: f32, until: f32, active: usize) -> Vec<f32> {
        const MOST_AT_ONE_PLACE: usize = 100;
        if self.rate <= 0.0 || until <= 0.0 || from >= self.duration {
            return Vec::new();
        }
        let until = until.min(self.duration);
        let (before, after) = ((self.rate * from) as usize, (self.rate * until) as usize);
        let due = after.saturating_sub(before);
        if due == 0 {
            return Vec::new();
        }
        // If there are more places than it can visit, each gets fewer.
        let at_each = (self.most.min(active) * due / active).clamp(1, MOST_AT_ONE_PLACE);
        let interval = 1.0 / self.rate;
        (1..=at_each).map(|number| until - (before + number) as f32 * interval).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_far_away_does_not_hide_others() {
        let at = |x: f32| Transform { translation: Vec3::X * x, ..Transform::IDENTITY };
        let found = |hosts: &[f32], most| {
            let hosts: Vec<_> = hosts.iter().map(|&x| at(x)).collect();
            nearest(&hosts, most, Vec3::X * 100.0).iter().map(|host| host.translation.x).collect::<Vec<_>>()
        };
        // The original finds only the first one, as the second one is too far away.
        assert_eq!(found(&[300.0, 20_000.0, 200.0], 3), [300.0, 200.0]);
        // If there are too many, both take the nearest ones.
        assert_eq!(found(&[300.0, 20_000.0, 200.0, 150.0], 2), [150.0, 200.0]);
    }
}
