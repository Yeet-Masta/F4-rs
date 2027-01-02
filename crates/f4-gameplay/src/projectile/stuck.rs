//! Arrows and missiles that stay in something: the limb that one pinned to a wall, how its model wobbles, and what one
//! finds of it later.

use f4_core::{maths::rotation, settings::settings};
use f4_forms::{FormId, projectile::Projectile as Record};
use f4_world::ReferenceKey;
use glam::{Mat3, Vec3};

use super::{Event, Kind, Moment, OnHit, Projectile, Start, State, Struck, Wobble, thrown::Throw};

settings! {
    /// How limbs are pinned to walls.
    pub struct Pins {
        /// How many units behind the tip of what pins it a limb is.
        depth: f32 = Game("fCombatMissileImpaleDepth", -4.0),
        /// How many units farther to the side than its own depth a limb is.
        margin: f32 = Game("fCombatMissileLimbOffset", 4.0),
    }
}

/// How the limb lies that a projectile took along, as its projectile sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pinned {
    /// How it is turned.
    pub rotation: Mat3,
    /// Where it is.
    pub offset: Vec3,
}

impl Default for Pinned {
    fn default() -> Self {
        Self { rotation: Mat3::IDENTITY, offset: Vec3::ZERO }
    }
}

impl Pins {
    /// How a limb lies on the projectile that tore it off, both as they are turned in the world. `thickness` is what
    /// the limb has as its depth.
    pub fn pin(&self, projectile: &Mat3, limb: &Mat3, thickness: f32) -> Pinned {
        let to_projectile = projectile.transpose();
        let offset = to_projectile * (limb.x_axis * (-thickness - self.margin));
        Pinned { rotation: to_projectile * *limb, offset: offset + Vec3::Y * self.depth }
    }
}

impl Wobble {
    /// How the model of an arrow is turned `seconds` after it hit with `power`, if it was turned like `rotation` then.
    /// Nothing once it is still: then it stays as it was in the last moment.
    pub fn turn(&self, seconds: f32, power: f32, rotation: &Mat3) -> Option<Mat3> {
        let angle = self.angle(seconds, power)?;
        Some(*rotation * rotation::from_axis(Vec3::X, angle))
    }
}

/// What a shot was fired with, for whoever works out how much it hurts, which marks it leaves, and for saves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FiredWith {
    /// The weapon.
    pub weapon: Option<FormId>,
    /// Which stack of the shooter's things the weapon is in.
    pub stack: Option<u32>,
    /// The ammunition. One finds it again in some of those who were hit.
    pub ammo: Option<FormId>,
    /// The number of the place where the shooter holds the weapon.
    pub slot: u32,
    /// The spell that it carries.
    pub spell: Option<FormId>,
    /// The poison on an arrow, unless somebody brewed it.
    pub poison: Option<FormId>,
    /// The number of whom to blame for it.
    pub cause: Option<i32>,
}

/// Something that lies where a projectile ended, and belongs to the shooter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeftBehind {
    /// What was shot. It was kept aside while it flew.
    pub thing: ReferenceKey,
    /// Where it lies.
    pub position: Vec3,
    /// The heading and pitch that it has.
    pub angles: [f32; 2],
    /// To whom it belongs from now on.
    pub owner: Option<ReferenceKey>,
}

impl Projectile {
    /// Puts down what was shot with it, such as junk, and ends. Gives whether there was something.
    pub(super) fn leave_cargo(&mut self, moment: &mut Moment<'_>) -> bool {
        let Some(thing) = self.cargo.take() else { return false };
        moment.events.push(Event::Left(LeftBehind {
            thing,
            position: self.position,
            angles: [self.heading, self.pitch],
            owner: self.shooter,
        }));
        self.end(moment.events);
        true
    }

    /// Tells a grenade or a mine that it does not roll any more. A mine is fixed where it lies, and what was shot as
    /// junk can be picked up.
    pub fn come_to_rest(&mut self, moment: &mut Moment<'_>) {
        if let Kind::Grenade { .. } = self.kind {
            if self.design.is_mine() {
                moment.events.push(Event::Fixed);
            }
            self.leave_cargo(moment);
        }
    }

    /// Starts again after a save was [loaded](Self::load), once its model is there.
    ///
    /// As in the original, it flies on with its full speed in the direction that it points in, and the time until it
    /// explodes begins anew unless it waits for somebody. The weapon does not flash again.
    pub fn resume(&mut self, moment: &mut Moment<'_>) {
        self.state -= State::WAITS_FOR_MODEL;
        self.enter_physics(moment);
        moment
            .events
            .push(Event::Started(Start { flashes: false, is_shown: !self.state.contains(State::HAS_NO_MODEL) }));
        self.hide_trail(&moment.rules.flight);
        self.start_timer();
        let is_quiet = matches!(self.kind, Kind::Arrow(_)) && self.state.contains(State::SETTLED);
        if self.makes_sound() && !is_quiet {
            moment.events.push(Event::Sounded);
        }
        self.reset_velocity();
        self.stay_in_hit(moment);
    }

    /// Stays in what it had hit when it was saved, or lies there.
    fn stay_in_hit(&mut self, moment: &mut Moment<'_>) {
        let (Kind::Missile(on_hit) | Kind::Arrow(on_hit)) = self.kind else { return };
        let hit_somebody =
            self.impacts.first().is_some_and(|impact| matches!(impact.contact.struck, Struck::Person(_)));
        let mut on_hit = on_hit;
        if self.design.is(Record::PINS_LIMBS) && hit_somebody && matches!(on_hit, OnHit::Impales | OnHit::Sticks) {
            match self.impacts.first() {
                Some(impact) if moment.surroundings.is_limb_off(impact) => moment.events.push(Event::Impales(*impact)),
                _ => on_hit = OnHit::Sticks,
            }
        }
        if let Kind::Missile(now) | Kind::Arrow(now) = &mut self.kind {
            *now = on_hit;
        }
        match on_hit {
            OnHit::Sticks => {
                let Some(&impact) = self.impacts.last() else { return };
                if impact.contact.body.is_none() {
                    return;
                }
                moment.events.push(Event::Stuck { impact, place: self.position });
                if let Struck::Person(_) = impact.contact.struck {
                    self.end(moment.events);
                }
            }
            OnHit::Bounces => moment.events.push(Event::Dropped(Throw::default())),
            OnHit::Undecided | OnHit::Vanishes | OnHit::Impales => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::{Mat3, Vec3};

    use super::{Pins, Wobble};

    #[test]
    fn limbs_hang_behind_the_tip() {
        // The arrow flies north, and the limb lies along the x axis with a depth of 6.
        let pinned = Pins { depth: -4.0, margin: 4.0 }.pin(&Mat3::IDENTITY, &Mat3::IDENTITY, 6.0);
        assert_eq!(pinned.offset, Vec3::new(-10.0, -4.0, 0.0));
        assert_eq!(pinned.rotation, Mat3::IDENTITY);
    }

    #[test]
    fn arrows_wobble_up_and_down() {
        let turned = Wobble::default().turn(0.0125, 1.0, &Mat3::IDENTITY).unwrap();
        assert_eq!(turned.x_axis, Vec3::X);
        assert!(turned.y_axis.z.abs() > 0.09);
        assert_eq!(Wobble::default().turn(2.0, 1.0, &Mat3::IDENTITY), None);
    }
}
