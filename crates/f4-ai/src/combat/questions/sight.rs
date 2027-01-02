//! What is between two places: for somebody who looks, who walks, and for a shot.

use std::fmt;

use f4_core::settings::settings;
use f4_forms::projectile::Projectile;
use f4_world::{ReferenceKey, time::Clock};
use glam::{Vec3, Vec3Swizzles};

use super::flight::gravity;
use crate::detection::awareness::Awareness;

/// Kinds of bodies, which the plugins call collision layers. There can be 64.
mod layer {
    pub const CLUTTER: u8 = 4;
    pub const WEAPON: u8 = 5;
    pub const PROJECTILE: u8 = 6;
    pub const BIPED: u8 = 8;
    pub const TRIGGER: u8 = 12;
    pub const TRAP: u8 = 14;
    pub const CLOUD_TRAP: u8 = 16;
    pub const LARGE_DEBRIS: u8 = 20;
    pub const ACTOR_ZONE: u8 = 22;
    pub const PROJECTILE_ZONE: u8 = 23;
    pub const GAS_TRAP: u8 = 24;
    pub const SMALL_TRANSPARENT: u8 = 26;
    pub const SMALL_MOVING_TRANSPARENT: u8 = 28;
    pub const LARGE_CLUTTER: u8 = 29;
    pub const CHARACTER: u8 = 30;
    pub const LINE_OF_SIGHT: u8 = 41;
    /// One more than there can be. The original knows bodies with it that shots go through.
    pub const NONE: u8 = 64;
}

/// One bit for each of these layers.
const fn bits(layers: &[u8]) -> u64 {
    let (mut bits, mut index) = (0, 0);
    while index < layers.len() {
        bits |= 1 << layers[index];
        index += 1;
    }
    bits
}

/// What stops walkers, but not for long: things that they push away or climb over, and people.
const NO_OBSTACLES_FOR_WALKERS: u64 = bits(&[
    layer::CLUTTER,
    layer::WEAPON,
    layer::BIPED,
    layer::TRIGGER,
    layer::TRAP,
    layer::LARGE_DEBRIS,
    layer::ACTOR_ZONE,
    layer::PROJECTILE_ZONE,
    layer::GAS_TRAP,
]);

/// What shots do not mind.
const NO_OBSTACLES_FOR_SHOTS: u64 = bits(&[
    layer::WEAPON,
    layer::PROJECTILE,
    layer::BIPED,
    layer::TRIGGER,
    layer::TRAP,
    layer::CLOUD_TRAP,
    layer::ACTOR_ZONE,
    layer::PROJECTILE_ZONE,
    layer::GAS_TRAP,
]);

/// What a question is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sought {
    /// What a body in this layer would collide with.
    MetBy(u8),
    /// These layers, one bit for each.
    Layers(u64),
}

/// Something in the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstacle {
    /// Its layer.
    pub layer: u8,
    /// How heavy it is. Nothing for what cannot be pushed.
    pub mass: Option<f32>,
}

/// A line that is followed until something is in the way.
#[derive(Clone, Copy)]
pub struct Probe<'a> {
    /// Where it starts.
    pub from: Vec3,
    /// Where it ends at the latest.
    pub to: Vec3,
    /// How thick it is. 0 for a ray.
    pub radius: f32,
    /// Whose body never counts.
    pub besides: Option<ReferenceKey>,
    /// What counts.
    pub sought: Sought,
    /// Says of each thing whether it is ignored.
    pub ignores: &'a dyn Fn(&Obstacle) -> bool,
}

impl fmt::Debug for Probe<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { from, to, radius, besides, sought, ignores: _ } = self;
        let mut probe = formatter.debug_struct("Probe");
        probe.field("from", from).field("to", to).field("radius", radius).field("besides", besides);
        probe.field("sought", sought).finish_non_exhaustive()
    }
}

/// What a line met.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Met {
    /// The thing. Nothing if it is only a part of the cell, such as its ground.
    pub thing: Option<ReferenceKey>,
    /// How far along the line it is, from 0 to 1.
    pub part: f32,
}

/// The world of bodies, as far as these questions need it.
pub trait View {
    /// The first thing that is in the way of a line.
    fn first(&self, probe: &Probe<'_>) -> Option<Met>;
    /// The layers that bodies in a layer collide with, one bit for each.
    fn met_by(&self, layer: u8) -> u64;
    /// How hard something is pushed by something that hits it with a force: this depends on its layer and its mass.
    fn push(&self, obstacle: &Obstacle, force: f32) -> f32;
}

/// What is in the way, and where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blocked {
    /// The thing. Nothing if it is only a part of the cell, such as its ground.
    pub by: Option<ReferenceKey>,
    /// The place.
    pub place: Vec3,
    /// How far along the whole way this is, from 0 to 1.
    pub part: f32,
}

fn along_line(
    view: &impl View,
    besides: Option<ReferenceKey>,
    from: Vec3,
    to: Vec3,
    layers: u64,
) -> Result<(), Blocked> {
    let probe = Probe { from, to, radius: 0.0, besides, sought: Sought::Layers(layers), ignores: &|_| false };
    match view.first(&probe) {
        Some(Met { thing, part }) => Err(Blocked { by: thing, place: from + (to - from) * part, part }),
        None => Ok(()),
    }
}

/// Whether somebody could move along a line. People count as in the way.
///
/// # Errors
///
/// If something is in the way.
pub fn can_move(view: &impl View, walker: Option<ReferenceKey>, from: Vec3, to: Vec3) -> Result<(), Blocked> {
    along_line(view, walker, from, to, view.met_by(layer::CHARACTER) & !NO_OBSTACLES_FOR_WALKERS)
}

/// Whether somebody could move along a line up to a target.
///
/// # Errors
///
/// If something else is in the way.
pub fn can_move_to(
    view: &impl View,
    walker: Option<ReferenceKey>,
    target: ReferenceKey,
    from: Vec3,
    to: Vec3,
) -> Result<(), Blocked> {
    can_move(view, walker, from, to).or_else(|blocked| if blocked.by == Some(target) { Ok(()) } else { Err(blocked) })
}

/// Whether there is no obstacle on a line. People are none.
///
/// # Errors
///
/// If there is one.
pub fn is_free(view: &impl View, from: Vec3, to: Vec3) -> Result<(), Blocked> {
    let ignored = NO_OBSTACLES_FOR_WALKERS | bits(&[layer::CHARACTER]);
    along_line(view, None, from, to, view.met_by(layer::CHARACTER) & !ignored)
}

/// Somebody who looks, or something that is looked at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewpoint {
    /// Who or what it is.
    pub thing: ReferenceKey,
    /// Whether it is a person or creature.
    pub is_actor: bool,
    /// Where it is, or is thought to be.
    pub place: Vec3,
    /// How far from its place its head is, or the middle of a thing.
    pub head: Vec3,
}

/// Whether nothing but the target is between two places.
///
/// `through` is the layer whose obstacles count. Without one, those count that one cannot see through.
pub fn sees_exactly(
    view: &impl View,
    observer: Option<&Viewpoint>,
    target: Option<&Viewpoint>,
    [from, to]: [Vec3; 2],
    through: Option<u8>,
) -> bool {
    let actor = |viewpoint: &&Viewpoint| viewpoint.is_actor;
    let own = observer.or(target.filter(actor)).map(|viewpoint| viewpoint.thing);
    let sought = Sought::MetBy(through.unwrap_or(layer::LINE_OF_SIGHT));
    let met = view.first(&Probe { from, to, radius: 0.0, besides: own, sought, ignores: &|_| false });
    met.is_none_or(|met| met.thing.is_some() && met.thing == target.map(|target| target.thing))
}

/// Whether somebody could see a target from their place, if they looked there.
pub fn sees(view: &impl View, observer: &Viewpoint, target: &Viewpoint, through: Option<u8>) -> bool {
    let ends = [observer, target].map(|viewpoint| viewpoint.place + viewpoint.head);
    sees_exactly(view, Some(observer), Some(target), ends, through)
}

/// Whether nothing is between somebody and their target, as they know from their last look.
///
/// `look` is asked if that is too long ago, or if there was none.
pub fn has_clear_view(last: Option<&Awareness>, clock: Clock, look: impl FnOnce() -> bool) -> bool {
    /// Seconds after which one has to look again.
    const LONGEST: f32 = 2.0;
    match last {
        Some(last) if last.looked_at.elapsed(clock) < LONGEST => last.unobstructed,
        Some(_) | None => look(),
    }
}

settings! {
    /// How one looks along the way of a shot.
    pub struct ShotSettings {
        /// Projectiles at least so thick are more than a line.
        thick: f32 = Game("fLargeProjectileSize", 5.0),
        /// Things that are lighter than the push that they get, with this factor, are not in the way.
        light: f32 = Game("fProjectileLOSForceMult", 0.75),
        /// Into how many straight parts the way of something is cut that falls.
        parts: i32 = Game("iBallisticProjectilePathPickSegments", 4),
        /// The same for the player.
        player_parts: i32 = Game("iBallisticProjectilePathPickSegmentsPlayer", 32),
    }
}

/// Something that is shot.
#[derive(Clone, Copy, Debug)]
pub struct Shot<'a> {
    /// What kind of projectile it is. Without one, it is thin and goes straight on.
    pub projectile: Option<&'a Projectile>,
    /// The layer that it says it is in.
    pub layer: Option<u8>,
    /// How fast it is.
    pub speed: f32,
    /// Who shoots.
    pub shooter: ReferenceKey,
    /// Whether that is the player.
    pub is_player: bool,
}

impl ShotSettings {
    /// Whether a shot gets from one place to another one, at which it is aimed.
    ///
    /// One that falls is aimed above its target, and hits something below the place `to`. `world_fall` is how fast
    /// things fall.
    ///
    /// # Errors
    ///
    /// If something is in the way.
    pub fn reaches(
        &self,
        view: &impl View,
        shot: &Shot<'_>,
        from: Vec3,
        to: Vec3,
        world_fall: f32,
    ) -> Result<(), Blocked> {
        let force = shot.projectile.map_or(0.0, |projectile| projectile.force);
        let radius = shot.projectile.map_or(0.0, |projectile| projectile.radius);
        let probe = Probe {
            from,
            to,
            radius: if radius >= self.thick { radius } else { 0.0 },
            besides: Some(shot.shooter),
            sought: Sought::Layers(shot.stopped_by(view)),
            ignores: &|obstacle| self.ignores(view, obstacle, force),
        };
        let fall = shot.projectile.map_or(0.0, |projectile| gravity(projectile) * world_fall);
        if fall == 0.0 {
            let met = view.first(&probe);
            return met.map_or(Ok(()), |Met { thing, part }| {
                Err(Blocked { by: thing, place: from + (to - from) * part, part })
            });
        }

        let parts = if shot.is_player { self.player_parts } else { self.parts };
        let parts = u32::try_from(parts).unwrap_or(0);
        let way = to - from;
        let distance = way.xy().length();
        let place = |part: u32| {
            let part = part as f32 / parts as f32;
            // What is shot straight up does not get anywhere here, as in the original.
            let rise = if distance == 0.0 {
                0.0
            } else {
                let speed_on_level = shot.speed * (distance / way.length());
                let seconds = distance * part / speed_on_level;
                way.z * part - seconds * seconds * fall * 0.5
            };
            from + Vec3::new(way.x * part, way.y * part, rise)
        };
        let mut start = from;
        for index in 0..parts {
            let end = place(index + 1);
            if let Some(Met { thing, part }) = view.first(&Probe { from: start, to: end, ..probe }) {
                let whole = (index as f32 + part) / parts as f32;
                return Err(Blocked { by: thing, place: start + (end - start) * part, part: whole });
            }
            start = end;
        }
        Ok(())
    }

    /// Whether a shot with a force does not mind something: what it can push away.
    pub fn ignores(&self, view: &impl View, obstacle: &Obstacle, force: f32) -> bool {
        match obstacle.layer {
            layer::NONE => true,
            layer::CLUTTER | layer::LARGE_CLUTTER if force > 0.0 => {
                obstacle.mass.is_some_and(|mass| mass < view.push(obstacle, force) * self.light)
            }
            _ => false,
        }
    }
}

impl Shot<'_> {
    /// The layers that stop it. People always do.
    fn stopped_by(&self, view: &impl View) -> u64 {
        let met = view.met_by(self.layer.unwrap_or(layer::PROJECTILE)) | bits(&[layer::CHARACTER]);
        let passed = if self.projectile.is_some_and(is_stopped_by_glass) {
            0
        } else {
            bits(&[layer::SMALL_TRANSPARENT, layer::SMALL_MOVING_TRANSPARENT])
        };
        met & !(NO_OBSTACLES_FOR_SHOTS | passed)
    }
}

/// Whether a projectile is stopped by small things that light goes through, such as bottles.
fn is_stopped_by_glass(record: &Projectile) -> bool {
    match record.flags & Projectile::MOTION {
        Projectile::GRENADE => true,
        Projectile::MISSILE => record.flags & (Projectile::HITS_AT_ONCE | Projectile::PASSES_TRANSPARENT) == 0,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use slotmap::KeyData;

    use super::*;

    /// A wall with this height across the way at 100.
    struct Wall(f32);

    impl View for Wall {
        fn first(&self, probe: &Probe<'_>) -> Option<Met> {
            let part = (100.0 - probe.from.y) / (probe.to.y - probe.from.y);
            let is_met = part > 0.0 && part <= 1.0 && probe.from.lerp(probe.to, part).z < self.0;
            is_met.then_some(Met { thing: None, part })
        }
        fn met_by(&self, _: u8) -> u64 {
            u64::MAX
        }
        fn push(&self, _: &Obstacle, force: f32) -> f32 {
            force
        }
    }

    #[test]
    fn what_falls_hits_lower_walls() {
        let record = Projectile { flags: Projectile::GRENADE, gravity: 0.0, ..Projectile::default() };
        let shooter = KeyData::from_ffi(1 << 32 | 1).into();
        let shot = Shot { projectile: Some(&record), layer: None, speed: 200.0, shooter, is_player: false };
        let to = Vec3::Y * 200.0;
        let reaches =
            |wall: f32, shot: &Shot<'_>| ShotSettings::default().reaches(&Wall(wall), shot, Vec3::ZERO, to, 100.0);
        // After half a second it is half-way, and 12.5 lower.
        assert_eq!(reaches(-13.0, &shot), Ok(()));
        let blocked = Blocked { by: None, place: Vec3::new(0.0, 100.0, -12.5), part: 0.5 };
        assert_eq!(reaches(-12.0, &shot), Err(blocked));
        assert_eq!(reaches(-12.0, &Shot { projectile: None, ..shot }), Ok(()));
    }

    #[test]
    fn light_things_are_pushed_away() {
        let ignores = |layer: u8, mass: Option<f32>, force: f32| {
            ShotSettings::default().ignores(&Wall(0.0), &Obstacle { layer, mass }, force)
        };
        // A force of 4 counts as 3.
        assert!(ignores(layer::CLUTTER, Some(2.9), 4.0));
        assert!(!ignores(layer::CLUTTER, Some(3.0), 4.0));
        assert!(!ignores(layer::CLUTTER, None, 4.0));
        assert!(!ignores(layer::BIPED, Some(2.9), 4.0));
        assert!(!ignores(layer::CLUTTER, Some(-1.0), 0.0));
    }
}
