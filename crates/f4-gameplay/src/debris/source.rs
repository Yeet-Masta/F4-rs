//! Who makes debris: bullets and blows, explosions, and weapons of creatures.

use f4_core::random::Random;
use f4_physics::{Filter, Ray, Sought};
use glam::{Quat, Vec3};

use super::{
    Kind,
    list::{List, Shower},
};

/// Something hit a surface.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// What flies off.
    pub kind: Kind,
    /// How many pieces fly off.
    pub count: u32,
    /// How large the mark is that it leaves. Large ones come with rarer pieces.
    pub mark: f32,
    /// Where it hit.
    pub place: Vec3,
    /// Where pieces fly to, as a unit vector.
    pub direction: Vec3,
}

/// An explosion, as debris feels it.
#[derive(Clone, Debug, PartialEq)]
pub struct Explosion {
    /// By which name the [list](List) knows it, see [`weapon_of`](Self::weapon_of).
    pub weapon: String,
    /// Where it is.
    pub place: Vec3,
    /// How far it reaches.
    pub radius: f32,
    /// How hard it pushes.
    pub force: f32,
    /// How much it lifts things (`fExplosionForceClutterUpBias`).
    pub lift: f32,
}

/// Somebody fired a weapon that debris may come out of.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    /// The name of their class.
    pub class: String,
    /// The number of the projectile.
    pub projectile: u32,
    /// Where it leaves the weapon.
    pub place: Vec3,
    /// How fast and where it flies.
    pub velocity: Vec3,
}

/// A piece that is to be made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    /// Its place in [`List::pieces`].
    pub design: usize,
    /// Where it begins.
    pub place: Vec3,
    /// How it flies.
    pub velocity: Vec3,
}

/// Something in the way of a [`ray`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstruction {
    /// Which part of the ray is before it.
    pub fraction: f32,
    /// Where its surface faces.
    pub normal: Vec3,
}

/// Where pieces begin, along each axis around the place that is asked for.
const AROUND: f32 = 10.0;

impl Hit {
    /// A hit of a projectile with a force, or nothing if nothing flies off what it hit.
    ///
    /// `effect`, `material` and `thing` are as for [`Kind::of_hit`]. `direction` is that of the effect, which a shot from
    /// behind turns around.
    pub fn by_projectile(
        [effect, material, thing]: [&str; 3],
        force: f32,
        mark: f32,
        place: Vec3,
        direction: Vec3,
        is_from_behind: bool,
    ) -> Option<Self> {
        let kind = Kind::of_hit(effect, material, thing)?;
        let direction = if is_from_behind { -direction } else { direction };
        // The force can be anything that a mod says. There is always one piece, and no more if it is out of range.
        const TOO_MUCH: f32 = 2_147_483_648.0;
        let count = if (1.0..TOO_MUCH).contains(&force) { force as u32 } else { 1 };
        Some(Self { kind, count, mark, place, direction })
    }

    /// A blow with a weapon. `weapon` is the word for what it is, such as `WEAP`.
    pub fn by_blow([effect, material, weapon]: [&str; 3], mark: f32, place: Vec3, normal: Vec3) -> Option<Self> {
        let count = if mark == 0.0 { 2 } else { 6 };
        Some(Self { kind: Kind::of_hit(effect, material, weapon)?, count, mark, place, direction: normal })
    }

    /// Makes the next piece. `look` says what is in the way of a ray, for which [`ray`] has the right filter.
    pub(super) fn start(
        &self,
        list: &List,
        random: &mut Random,
        look: impl Fn(Vec3, Vec3) -> Option<Obstruction>,
    ) -> Option<Start> {
        /// How far from the surface pieces begin.
        const BEFORE: f32 = 20.0;

        let range = match self.mark {
            mark if mark > 30.0 => 2.0,
            mark if mark > 20.0 => 1.5,
            _ => 1.0,
        };
        let design = list.any(self.kind, range, random)?;
        let piece = &list.pieces[design];
        let wanted = scattered(self.place + self.direction * BEFORE, AROUND, random);
        let (place, direction) = match look(self.place + self.direction, wanted) {
            Some(obstruction) => self.reflected(wanted, obstruction),
            None => (wanted, self.direction),
        };
        Some(Start { design, place, velocity: scattered(direction * piece.speed, piece.spread, random) })
    }

    /// Where a piece begins, and where it flies to, if a wall is between the surface and its place.
    fn reflected(&self, wanted: Vec3, Obstruction { fraction, normal }: Obstruction) -> (Vec3, Vec3) {
        /// It is not farther away from the wall than this part of the whole way.
        const FARTHEST: f32 = 0.25;
        /// What would fly along the wall flies away from it.
        const STEEPEST: f64 = 0.2;

        let way = wanted - self.place;
        let rest = if fraction > 0.75 { way * FARTHEST } else { way * (1.0 - fraction) };
        let rest = rest - normal * (2.0 * normal.dot(rest));
        let direction = rest.normalize_or_zero();
        let direction = if f64::from(normal.dot(direction)) < STEEPEST { normal } else { direction };
        (self.place + way * fraction + rest, direction)
    }
}

impl Explosion {
    /// The name under which the list has an explosion: that of the weapon, if one made it.
    pub fn weapon_of(weapon: Option<&str>, is_of_power_armor: bool) -> &str {
        weapon.unwrap_or(if is_of_power_armor { "Power Armor" } else { "Non Weapon" })
    }
}

impl Shot {
    /// The velocity of a projectile by its heading, clockwise from north, and how far it points up, in radians.
    pub fn velocity(heading: f32, pitch: f32, speed: f32) -> Vec3 {
        let level = pitch.cos() * speed;
        Vec3::new(heading.sin() * level, heading.cos() * level, pitch.sin() * speed)
    }

    /// What comes out of the weapon, if the list has something for it.
    pub(super) fn shower<'a>(&self, list: &'a List) -> Option<&'a Shower> {
        list.shower(&self.class).filter(|shower| shower.projectile == 0 || shower.projectile == self.projectile)
    }

    /// Makes the next piece.
    pub(super) fn start(&self, shower: &Shower, list: &List, random: &mut Random) -> Option<Start> {
        let design = list.any(shower.kind, 1.0, random)?;
        let place = scattered(self.place, AROUND, random);
        let [slowest, fastest] = shower.speeds;
        let velocity = self.velocity * random.between(slowest, fastest);
        Some(Start { design, place, velocity: scattered(velocity, list.pieces[design].spread, random) })
    }
}

/// The ray that says whether something is between a surface and the place where a piece wants to begin.
pub fn ray(from: Vec3, to: Vec3) -> Ray {
    /// Walls, things that move on their own, trees and props.
    const LAYERS: u64 = 1 << 1 | 1 << 2 | 1 << 9 | 1 << 10;
    /// Nothing that belongs to somebody is in it.
    const GROUP: u16 = 6;
    Ray { from, to, sought: Sought { filter: Filter { group: GROUP, ..Filter::default() }, layers: Some(LAYERS) } }
}

/// A vector that is up to `by` longer or shorter along each axis.
fn scattered(vector: Vec3, by: f32, random: &mut Random) -> Vec3 {
    let [x, y, z] = [(); 3].map(|()| random.signed_unit() * by);
    vector + Vec3::new(x, y, z)
}

/// How pieces are turned when they begin, and how they spin.
pub(super) fn any_motion(random: &mut Random) -> (Quat, Vec3) {
    /// The fastest spin around each axis.
    const SPIN: f32 = 100.0;

    let share = random.unit();
    let (high, low) = (share.sqrt(), (1.0 - share).sqrt());
    let [first, second] = [(); 2].map(|()| random.angle());
    let rotation = Quat::from_xyzw(first.sin() * low, first.cos() * low, second.sin() * high, second.cos() * high);
    // The last one is chosen first.
    let [z, y, x] = [(); 3].map(|()| random.signed_unit() * SPIN);
    (rotation, Vec3::new(x, y, z))
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;
    use glam::Vec3;

    use super::{super::Kind, Hit, List, Obstruction};

    /// Shoots at a wall at x = 500, in front of which another one stands, 10 away.
    fn start(obstruction: Option<Obstruction>) -> (Vec3, Vec3) {
        let list = List::read("DT_STONE, a.nif, 1, 1, 100, 0");
        let place = Vec3::new(500.0, 0.0, 0.0);
        let hit = Hit { kind: Kind::Stone, count: 1, mark: 0.0, place, direction: -Vec3::X };
        let start = hit.start(&list, &mut Random::new(4), |_, _| obstruction).unwrap();
        (start.place, start.velocity)
    }

    #[test]
    fn pieces_begin_before_a_wall_that_is_near() {
        let (free, velocity) = start(None);
        assert!((465.0..=495.0).contains(&free.x) && velocity == -Vec3::X * 100.0);
        // They come back from it. The original forgot where the hit was, so that they began near the middle of the world,
        // at -10 for example, where nobody saw them.
        let (behind, velocity) = start(Some(Obstruction { fraction: 0.5, normal: Vec3::X }));
        assert!((behind.x - 500.0).abs() < 1e-3, "{behind}");
        assert!(velocity.x > 20.0, "{velocity}");
        let (place, _) = start(Some(Obstruction { fraction: 0.9, normal: Vec3::X }));
        assert!(place.x > 480.0 && place.x < 500.0, "{place}");
    }

    #[test]
    fn a_force_says_how_many_pieces_there_are() {
        let count = |force| {
            let words = ["Effects\\ImpactBallisticStone01.nif", "", ""];
            Hit::by_projectile(words, force, 0.0, Vec3::ZERO, Vec3::Z, false).unwrap().count
        };
        assert_eq!([0.0, 1.9, 7.5, 2e9].map(count), [1, 1, 7, 2_000_000_000]);
        assert_eq!([-3.0, 3e9, f32::NAN, f32::INFINITY].map(count), [1; 4]);
    }

    #[test]
    fn a_blow_makes_more_if_it_leaves_a_mark() {
        let blow = |effect, mark| Hit::by_blow([effect, "", "WEAP"], mark, Vec3::ONE, Vec3::Y);
        let wood = r"Effects\ImpactBallisticWood01.nif";
        let hit = blow(wood, 0.5).unwrap();
        assert_eq!((hit.kind, hit.count, hit.place, hit.direction), (Kind::Wood, 6, Vec3::ONE, Vec3::Y));
        assert_eq!(blow(wood, 0.0).unwrap().count, 2);
        assert_eq!(blow(r"Effects\ImpactBlade01.nif", 0.5), None);
    }

    #[test]
    fn what_flies_along_a_wall_leaves_it() {
        let (_, velocity) = start(Some(Obstruction { fraction: 0.5, normal: Vec3::Y }));
        assert!(velocity.y > 99.0 || velocity.x.abs() > 1.0 && velocity.y / velocity.length() >= 0.2, "{velocity}");
    }
}
