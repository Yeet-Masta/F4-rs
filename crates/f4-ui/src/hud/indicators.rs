//! Where hits came from, and what is about to explode.
//!
//! Both are found here in each frame, and told as [`Hits`] and [`Explosives`]. The arrows that show them are
//! [`HitPointers`](super::widgets::HitPointers) and [`ExplosivePointers`](super::widgets::ExplosivePointers).

use f4_core::settings::settings;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    modes::{Mode, Part},
    values::Fact,
    widgets::{Explosive, ExplosiveKind, Explosives, Hit, Hits},
};

settings! {
    /// Which hits and explosives are shown.
    pub struct Warning {
        /// How long an arrow for a hit stays, in milliseconds.
        hit_time: u32 = Game("uDirectionalHitIndicatorLifespan", 1000),
        /// How far beyond the reach of an explosion it is shown, in units of the game.
        margin: f32 = Game("fExplosiveIndicatorRadiusBuffer", 512.0),
        /// Up to which distance cars are looked at.
        car_distance: f32 = Game("fExplosiveIndicatorEvalRange", 1024.0),
        /// From how much damage on an explosion counts.
        least_damage: f32 = Game("fExplosiveIndicatorMinDamage", 0.0001),
        /// Cars that explode in fewer seconds than this are shown.
        car_time: f32 = Game("fExplosiveIndicatorMinTime", 3.0),
    }
}

/// Where the player is and looks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stance {
    /// Where they are.
    pub position: Vec3,
    /// Where they look, in radians. 0 is north, and a quarter turn is east.
    pub heading: f32,
}

impl Stance {
    /// In which direction something is from the player, in radians, as the arrows want it: 0 is to the right, and a quarter
    /// turn is behind. Something at the very same place counts as being to the right.
    fn angle_to(&self, place: Vec3) -> f32 {
        let way = place - self.position;
        if way.x * way.x + way.y * way.y + way.z * way.z == 0.0 { 0.0 } else { -way.y.atan2(way.x) - self.heading }
    }
}

/// A hit, as far as the arrows are concerned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    /// Somebody who caused it. What falls down by itself is nobody, and neither is the player.
    pub attacker: Option<ReferenceKey>,
    /// How much damage it does.
    pub damage: f32,
    /// Whether the attacker is [on the screen](super::markers::View::is_on_screen), also if something is in front of them.
    pub is_on_screen: bool,
}

/// Who has hit the player a moment ago.
#[derive(Clone, Debug, Default)]
pub struct Attackers {
    /// Those of this frame, with the time in milliseconds.
    new: Vec<(ReferenceKey, u64)>,
    shown: Vec<(ReferenceKey, u64)>,
}

impl Attackers {
    /// Takes a hit that the player got. `modes` is what the player does.
    ///
    /// Who can be seen needs no arrow.
    pub fn hit(&mut self, blow: &Blow, modes: &[Mode], milliseconds: u64) {
        if let Some(attacker) = blow.attacker
            && Part::DirectionalHits.shown().is_shown(modes)
            && blow.damage > 0.0
            && !blow.is_on_screen
        {
            self.new.push((attacker, milliseconds));
        }
    }

    /// Tells where the hits came from, seen from where the player is now. `position_of` says where somebody is, if they are
    /// still there.
    pub fn update(
        &mut self,
        fact: &mut Fact<Hits>,
        modes: &[Mode],
        player: &Stance,
        milliseconds: u64,
        warning: &Warning,
        position_of: impl Fn(ReferenceKey) -> Option<Vec3>,
    ) {
        let new = std::mem::take(&mut self.new);
        let is_shown = Part::DirectionalHits.shown().is_shown(modes);
        if !is_shown || (new.is_empty() && fact.get().is_none()) {
            self.shown.clear();
            fact.forget();
            return;
        }
        // Whoever hits again gets a new arrow in place of the old one.
        let old = std::mem::take(&mut self.shown).into_iter().filter(|(attacker, time)| {
            let has_time_left = milliseconds.wrapping_sub(*time) < u64::from(warning.hit_time);
            has_time_left && new.iter().all(|(other, _)| other != attacker)
        });
        let mut hits = Vec::new();
        for (hit, is_new) in old.map(|hit| (hit, false)).chain(new.iter().map(|hit| (*hit, true))) {
            if let Some(position) = position_of(hit.0) {
                self.shown.push(hit);
                hits.push(Hit { angle: player.angle_to(position), is_new });
            }
        }
        fact.tell(Hits(hits));
    }
}

/// Something that flies or lies around and explodes at some time, such as a grenade or a mine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Charge {
    /// Where it is.
    pub position: Vec3,
    /// Whether it is a mine.
    pub is_mine: bool,
    /// How far its explosion reaches, if it has one.
    pub reach: Option<f32>,
    /// In how many seconds it explodes. [`f32::MAX`] is for never, and 0 for something without a clock.
    pub seconds_left: f32,
    /// Whether it is destroyed already, or nobody has to fear it any more.
    pub is_harmless: bool,
}

/// A car, or something else with the keyword that the default object for cars that explode names.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Car {
    /// Which one it is.
    pub reference: ReferenceKey,
    /// Where it is.
    pub position: Vec3,
    /// How much it still takes until it is destroyed.
    pub health: f32,
    /// How much it takes at first.
    pub full_health: u32,
}

/// What [`find_explosives`] asks about a [`Car`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Danger {
    /// Which one.
    pub car: ReferenceKey,
    /// How much of its health it has, in percent, with the rest cut off.
    pub health: i32,
    /// How far away the explosion has to do damage.
    pub distance: f32,
    /// How much damage at least.
    pub least_damage: f32,
}

/// Tells which explosives are near the player, the nearest one first.
///
/// `seconds_left` answers in how many seconds a car explodes, if it burns already. Less than 0 stands for never.
pub fn find_explosives(
    fact: &mut Fact<Explosives>,
    modes: &[Mode],
    player: &Stance,
    charges: impl IntoIterator<Item = Charge>,
    cars: impl IntoIterator<Item = Car>,
    warning: &Warning,
    mut seconds_left: impl FnMut(&Danger) -> Option<f32>,
) {
    if !Part::Explosives.shown().is_shown(modes) {
        fact.forget();
        return;
    }
    let distance_squared = |place: Vec3| (place - player.position).length_squared();
    let mut found: Vec<(f32, Explosive)> = Vec::new();
    for charge in charges {
        let Some(reach) = charge.reach else { continue };
        let will_explode = charge.seconds_left > 0.0 && charge.seconds_left < f32::MAX && !charge.is_harmless;
        let (distance, reach) = (distance_squared(charge.position), reach + warning.margin);
        if will_explode && distance <= reach * reach {
            let kind = if charge.is_mine { ExplosiveKind::Mine } else { ExplosiveKind::Grenade };
            found.push((distance, Explosive { kind, angle: player.angle_to(charge.position) }));
        }
    }
    for car in cars {
        let distance = distance_squared(car.position);
        if distance >= warning.car_distance * warning.car_distance {
            continue;
        }
        let health = car.health / car.full_health as f32 * 100.0;
        let danger = Danger {
            car: car.reference,
            // What does not fit, as without any health, is the lowest number.
            health: if health.abs() < 2_147_483_648.0 { health as i32 } else { i32::MIN },
            distance: (distance.sqrt() - warning.margin).max(0.0),
            least_damage: warning.least_damage,
        };
        if seconds_left(&danger).is_some_and(|seconds| (0.0..warning.car_time).contains(&seconds)) {
            found.push((distance, Explosive { kind: ExplosiveKind::Car, angle: player.angle_to(car.position) }));
        }
    }
    found.sort_by(|(one, _), (other, _)| one.total_cmp(other));
    fact.update(Explosives(found.into_iter().map(|(_, explosive)| explosive).collect()));
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use f4_forms::FormId;
    use f4_world::{Reference, References};
    use glam::Vec3;

    use super::{Attackers, Blow, Charge, ExplosiveKind, Fact, Stance, Warning, find_explosives};
    use crate::hud::{modes::Mode, widgets::Hits};

    #[test]
    fn an_arrow_stays_for_a_second() {
        let attacker = References::default().add(Reference::object(FormId(1))).unwrap();
        let (mut attackers, mut fact, warning) = (Attackers::default(), Fact::default(), Warning::default());
        let blow = Blow { attacker: Some(attacker), damage: 5.0, is_on_screen: false };
        let mut count = |attackers: &mut Attackers, time| {
            attackers.update(&mut fact, &[], &Stance::default(), time, &warning, |_| Some(Vec3::NEG_Y));
            fact.get().map(|Hits(hits)| hits.iter().map(|hit| (hit.angle, hit.is_new)).collect::<Vec<_>>())
        };
        assert_eq!(count(&mut attackers, 0), None);
        attackers.hit(&Blow { is_on_screen: true, ..blow }, &[], 0);
        attackers.hit(&Blow { damage: 0.0, ..blow }, &[], 0);
        attackers.hit(&blow, &[Mode::Pipboy], 0);
        assert_eq!(count(&mut attackers, 0), None);
        attackers.hit(&blow, &[], 10);
        assert_eq!(count(&mut attackers, 20), Some(vec![(FRAC_PI_2, true)]));
        assert_eq!(count(&mut attackers, 1_009), Some(vec![(FRAC_PI_2, false)]));
        assert_eq!(count(&mut attackers, 1_010), Some(vec![]));
    }

    #[test]
    fn what_explodes_first_is_not_what_counts() {
        let charge = |x, seconds_left| Charge {
            position: Vec3::X * x,
            is_mine: x > 300.0,
            reach: Some(100.0),
            seconds_left,
            is_harmless: false,
        };
        let charges =
            [charge(612.0, 1.0), charge(613.0, 1.0), charge(50.0, 9.0), charge(40.0, 0.0), charge(40.0, f32::MAX)];
        let mut fact = Fact::default();
        find_explosives(&mut fact, &[], &Stance::default(), charges, [], &Warning::default(), |_| None);
        let kinds: Vec<_> = fact.get().unwrap().0.iter().map(|explosive| explosive.kind).collect();
        assert_eq!(kinds, [ExplosiveKind::Grenade, ExplosiveKind::Mine]);
    }
}
