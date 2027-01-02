//! Whether somebody would hit what they aim at, from where they stand or from somewhere else.

use f4_core::maths;
use f4_world::{ReferenceKey, time::TimeStamp};
use glam::{Vec2, Vec3};

use super::{Aim, AimFlags, Manner, Moment, Obstacle, Shooting, Surroundings, angles, lead::angle_to_hit, shoot};
use crate::detection::{BodyPart, cones};

/// What has to be hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    /// What the aim is for.
    Target,
    /// The target, if it stands here.
    TargetAt(Vec3),
    /// Somebody or something else.
    Reference(ReferenceKey),
    /// Exactly this place, while the fighter's body is turned in this way.
    Place {
        /// The place.
        place: Vec3,
        /// The angles of the fighter's body about each axis.
        rotation: Vec3,
    },
}

impl Aim {
    /// Whether the target can be hit by somebody who aims up to half of so many degrees away from where they should, to
    /// either side. For a shot, this also looks for what is in the way, and remembers since when that has been so.
    pub fn can_hit<W: Surroundings>(&mut self, degrees: f32, moment: &mut Moment<'_, W>) -> bool {
        if !matches!(self.manner, Manner::Shoot(_)) {
            /// Where somebody has to look who stands at the very place: to the west.
            const HERE: f32 = 1.5 * std::f32::consts::PI;

            self.refresh(moment);
            let world = &*moment.world;
            let actor = moment.aimer.actor;
            let heading = world.direction(actor).x;
            let Some(own_place) = world.place(actor.into()) else { return false };
            let turn = cones::turn(maths::raw_heading(self.place - own_place).unwrap_or(HERE), heading);
            return turn.abs() < (degrees * 0.5).to_radians();
        }
        let mut can_hit = true;
        if let Some(target) = self.target(moment)
            && !self.flags.contains(AimFlags::ALWAYS_HITS)
        {
            can_hit = self.is_in_arc(degrees, moment) && self.is_way_free(target, moment);
        }
        let has_failed = !can_hit && !self.flags.contains(AimFlags::BLOCKED);
        self.flags.set(AimFlags::FAILED, has_failed);
        can_hit
    }

    /// Whether the fighter will be turned to where they have to aim, up to half of so many degrees to either side.
    pub fn is_in_arc<W: Surroundings>(&mut self, degrees: f32, moment: &mut Moment<'_, W>) -> bool {
        /// From here on any direction will do.
        const ALL_AROUND: f32 = std::f32::consts::TAU;

        self.refresh(moment);
        let Manner::Shoot(shooting) = &self.manner else { return true };
        let angle = degrees.to_radians();
        if angle >= ALL_AROUND {
            return true;
        }
        let heading = angles::heading_of(shooting.stand.rotation, shooting.stand.aim);
        let to = maths::heading(maths::direction(self.place - shooting.muzzle)).unwrap_or(0.0);
        cones::turn(heading, to).abs() <= angle * 0.5
    }

    fn is_way_free<W: Surroundings>(&mut self, target: ReferenceKey, moment: &mut Moment<'_, W>) -> bool {
        let Manner::Shoot(shooting) = &self.manner else { return true };
        let miss = if self.flags.contains(AimFlags::FIRING) { Vec3::ZERO } else { shooting.miss };
        let way = [shooting.muzzle, self.place + miss];
        let is_free = self.passes(way, shooting.target_place, target, shooting, moment);
        let is_known_to_be_blocked = self.flags.contains(AimFlags::BLOCKED);
        let Manner::Shoot(shooting) = &mut self.manner else { return true };
        if is_free {
            shooting.blocked_at = TimeStamp::NEVER;
            self.flags.remove(AimFlags::BLOCKED);
        } else if !is_known_to_be_blocked && !shooting.is_blocked() {
            shooting.blocked_at = TimeStamp::now(moment.clock);
        }
        is_free
    }

    /// Whether the target is neither too near nor too far away for the weapon.
    pub fn is_in_range<W: Surroundings>(&mut self, moment: &mut Moment<'_, W>) -> bool {
        self.refresh(moment);
        let Manner::Shoot(shooting) = &self.manner else { return true };
        let extents = moment.world.extents();
        let [near, far] = [shooting.range.min, shooting.range.max].map(|limit| extents + limit);
        let distance = (shooting.stand.place - shooting.target_place).length_squared();
        (near * near..=far * far).contains(&distance)
    }

    /// Whether the fighter could hit something if they stood at `place`. Without a stance, they stand as they do now.
    pub fn can_hit_from<W: Surroundings>(
        &mut self,
        place: Vec3,
        stance: Option<W::Stance>,
        goal: Goal,
        moment: &mut Moment<'_, W>,
    ) -> bool {
        match &self.manner {
            Manner::Fixed | Manner::Follow(_) | Manner::Disable | Manner::Copy => true,
            Manner::Strike(..) => {
                let world = &*moment.world;
                let to = match goal {
                    Goal::Target => {
                        let target = self.target(moment).filter(|&target| world.person(target).is_some());
                        target.and_then(|target| world.place(target))
                    }
                    Goal::Reference(reference) => world.place(reference),
                    Goal::TargetAt(place) | Goal::Place { place, .. } => Some(place),
                };
                to.is_none_or(|to| world.can_walk([place, to]))
            }
            Manner::Shoot(shooting) => {
                // This is from before the aim is brought up to date.
                let offset = shooting.target_offset;
                let target = match goal {
                    Goal::Reference(reference) => Some(reference),
                    Goal::Target | Goal::TargetAt(_) | Goal::Place { .. } => self.target(moment),
                };
                let Some(target) = target else { return true };
                self.refresh(moment);
                let Manner::Shoot(shooting) = &self.manner else { return true };
                let (to, rotation) = match goal {
                    Goal::Target => (shooting.target_place, None),
                    Goal::TargetAt(place) => (place + offset, None),
                    Goal::Reference(reference) => {
                        let stands = moment.world.place(reference).unwrap_or_default();
                        (stands + moment.world.spot(reference, Some(BodyPart::Head)), None)
                    }
                    Goal::Place { place, rotation } => (place, Some(rotation)),
                };
                let stance = stance.unwrap_or_else(|| moment.world.stance());
                let muzzle = muzzle_from(&*moment.world, place, stance, self.purpose.slot(), to, rotation);
                let way = [muzzle, shooting.raised(muzzle, to, &*moment.world)];
                self.passes(way, to, target, shooting, moment)
            }
        }
    }

    /// Whether a shot gets to its target, or to something that is just as good.
    fn passes<W: Surroundings>(
        &self,
        way: [Vec3; 2],
        goal: Vec3,
        target: ReferenceKey,
        shooting: &Shooting,
        moment: &mut Moment<'_, W>,
    ) -> bool {
        let Some(obstacle) = moment.world.obstacle(shooting.projectile, shooting.speed, way) else { return true };
        let Obstacle { reference, place, part } = obstacle;
        if reference == Some(target) {
            return true;
        }
        let target = moment.world.person(target);
        if let Some(person) = reference.and_then(|reference| moment.world.person(reference)) {
            // Another opponent is as good as the target.
            return target.is_some() && self.flags.contains(AimFlags::OFFENSIVE) && moment.world.is_opponent(person);
        }
        if let Some(target) = target
            && shooting.blast_radius > 0.0
            && (place - goal).length_squared() < shooting.blast_radius * shooting.blast_radius
        {
            /// The explosion is so much before the place, as a part of the way. Otherwise it would be in the wall.
            const PULLBACK: f32 = 0.0001;
            if moment.world.blast_reaches(place - (place - way[0]) * PULLBACK, target) {
                return true;
            }
        }
        let covers = self.flags.intersects(AimFlags::COVERING_FIRE | AimFlags::ONLY_COVERING_FIRE);
        if covers && part > moment.settings.covering_part && !self.is_seen(moment) {
            return true;
        }
        reference.is_some_and(|reference| breaks_safely(reference, way[0], goal, moment))
    }
}

impl Shooting {
    /// Where somebody has to aim who shoots from `muzzle` at a place, as the projectile falls on its way.
    fn raised(&self, muzzle: Vec3, place: Vec3, world: &impl Surroundings) -> Vec3 {
        let fall = self.fall(world);
        if fall <= 0.0 {
            return place;
        }
        let way = place - muzzle;
        let distance = angles::ground_length(way);
        let angle = angle_to_hit(distance, way.z, self.speed, fall);
        // The original adds the height of where the fighter stands now, and not of the place that is asked about.
        place.with_z(angle.tan() * distance + self.muzzle.z)
    }
}

/// Whether something can be shot to pieces without much harm to the fighter and to what is behind it.
fn breaks_safely<W: Surroundings>(reference: ReferenceKey, muzzle: Vec3, goal: Vec3, moment: &Moment<'_, W>) -> bool {
    let settings = moment.settings;
    let Some(place) = moment.world.place(reference) else { return false };
    let limit = settings.breakable_distance;
    if (place - muzzle).length_squared() <= limit * limit {
        return false;
    }
    let distance = (place - goal).length();
    let damage = moment.world.breaking_damage(reference, distance, settings.least_explosion);
    damage.is_some_and(|damage| settings.breakable_damage > damage)
}

/// Where a shot would leave the weapon of somebody who stands at `place` and aims at `to`. Without a rotation, their
/// body is turned there.
fn muzzle_from<W: Surroundings>(
    world: &W,
    place: Vec3,
    stance: W::Stance,
    slot: u8,
    to: Vec3,
    rotation: Option<Vec3>,
) -> Vec3 {
    let mut way = to - place;
    way.z -= world.eye_level_in(stance);
    let (rotation, aim) = match rotation {
        Some(rotation) => (rotation, angles::aim_from_body(rotation, way)),
        None => {
            let Vec2 { x: heading, y: down } = angles::aim_along(way);
            (Vec3::Z * heading, Vec2 { x: 0.0, y: down })
        }
    };
    angles::with_body(rotation, shoot::muzzle_offset(world, stance, slot, aim)) + place
}
