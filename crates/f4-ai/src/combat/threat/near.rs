//! Which threats reach somebody or a place.

use f4_core::maths::Sphere;
use f4_navigation::{Hazard, HazardKind};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use glam::Vec3;

use super::{Kind, Threat, ThreatSettings, Threats};
use crate::combat::{
    controller::DangerReport,
    shapes::{Body, CapsuleSizes, Shape, Solid},
    state::Danger,
};

/// Somebody who looks where they will be soon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mover {
    /// The space that they take up now.
    pub body: Body,
    /// Where they will be from there when they have walked as long as they look ahead.
    pub path: Vec3,
}

/// A fighter who looks for threats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Watcher {
    /// Who it is.
    pub person: ActorKey,
    /// Where they stand.
    pub place: Vec3,
    /// The compass heading in which their eyes look.
    pub heading: f32,
    /// Their health.
    pub health: f32,
    /// Where they will be after [`ThreatSettings::look_ahead`].
    pub mover: Mover,
}

/// How bad some threats are together for somebody with so much health: 1 if they could kill them.
pub fn score(threats: &[&Threat], health: f32) -> f32 {
    if threats.is_empty() { 0.0 } else { threats.iter().fold(0.0, |sum, threat| sum + threat.damage) / health }
}

/// The worst first, and otherwise in the order in which they are.
fn worst_first(mut threats: Vec<&Threat>) -> Vec<&Threat> {
    threats.sort_by(|one, other| other.damage.total_cmp(&one.damage));
    threats
}

impl Threats {
    /// The threats that somebody has to fear whose body, or whatever else the shape is, they reach between so many
    /// seconds from now. The worst is the first.
    pub fn reaching(
        &self,
        person: ReferenceKey,
        shape: &Shape,
        seconds: [f32; 2],
        settings: &ThreatSettings,
        clock: Clock,
    ) -> Vec<&Threat> {
        worst_first(self.iter().filter(|threat| threat.reaches(person, shape, seconds, settings, clock)).collect())
    }

    /// The threats that a fighter notices and that will reach them if they go on as they do. The worst is the first.
    pub fn expected(
        &self,
        watcher: &Watcher,
        sizes: &CapsuleSizes,
        settings: &ThreatSettings,
        clock: Clock,
    ) -> Vec<&Threat> {
        let Mover { body, path } = &watcher.mover;
        let shape = Shape::moving(Solid::Capsule(body.capsule(sizes, 0.0)), *path);
        let seconds = [0.0, settings.look_ahead];
        let is_expected = |threat: &&Threat| {
            threat.is_noticed(watcher.place, watcher.heading, settings, clock)
                && threat.reaches(watcher.person.into(), &shape, seconds, settings, clock)
        };
        worst_first(self.iter().filter(is_expected).collect())
    }

    /// Whether somebody would be in danger who comes to a place after so many seconds.
    pub fn threaten_place(
        &self,
        person: ReferenceKey,
        place: Sphere,
        seconds: f32,
        settings: &ThreatSettings,
        clock: Clock,
    ) -> bool {
        let shape = Solid::Ball(place).into();
        let seconds = [seconds, settings.place_time + seconds];
        self.iter().any(|threat| threat.reaches(person, &shape, seconds, settings, clock))
    }

    /// The explosions that somebody should walk around.
    pub fn hazards(&self, person: ReferenceKey, settings: &ThreatSettings, clock: Clock) -> Vec<Hazard> {
        let seconds = [settings.way_start, settings.way_end];
        self.iter()
            .filter(|threat| {
                threat.kind == Kind::Explosion && threat.concerns(person) && threat.is_within(seconds, clock)
            })
            .map(|threat| Hazard {
                position: threat.velocity * settings.way_look_ahead + threat.place,
                radius: threat.radius,
                cost: settings.way_cost,
                kind: HazardKind::Sphere,
            })
            .collect()
    }

    /// What a fighter finds who looks for threats: those that will reach them, and who only just misses them.
    ///
    /// `opponent` gives somebody who attacks if the fighter fights them, by what the threat belongs to.
    pub fn report(
        &self,
        watcher: &Watcher,
        opponent: impl FnMut(ReferenceKey) -> Option<ActorKey>,
        sizes: &CapsuleSizes,
        settings: &ThreatSettings,
        clock: Clock,
    ) -> DangerReport {
        let expected = self.expected(watcher, sizes, settings, clock);
        let wider = Solid::Capsule(watcher.mover.body.capsule(sizes, settings.miss_radius)).into();
        let misses = self.reaching(watcher.person.into(), &wider, [0.0, settings.miss_time], settings, clock);
        let hurts = score(&misses, watcher.health) > 0.0;
        DangerReport {
            dangers: expected.iter().map(|threat| Danger { id: threat.id, began_at: threat.begins_at }).collect(),
            score: score(&expected, watcher.health),
            near_misses: misses
                .iter()
                .filter(|_| hurts)
                .filter_map(|threat| threat.owner)
                .filter_map(opponent)
                .collect(),
        }
    }
}

impl Threat {
    /// Whether it reaches a shape between so many seconds from now, and somebody has to fear it.
    pub fn reaches(
        &self,
        person: ReferenceKey,
        shape: &Shape,
        seconds: [f32; 2],
        settings: &ThreatSettings,
        clock: Clock,
    ) -> bool {
        self.concerns(person) && self.is_within(seconds, clock) && self.shape(seconds, settings, clock).overlaps(shape)
    }
}
