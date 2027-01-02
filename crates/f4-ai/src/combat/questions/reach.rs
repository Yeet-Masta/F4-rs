//! How far somebody reaches with what they have in their hands.

use f4_core::{
    formulas::{archery::Bow, combat::Reach},
    settings::settings,
};
use f4_forms::{
    equipment::{WeaponKind, WeaponStats},
    explosion::Explosion,
    magic::{Casting, Delivery},
    projectile::Projectile,
};

use super::flight;
use crate::combat::formulas::Range;

/// Something that can be equipped, as far as fights look at it.
#[derive(Clone, Copy, Debug)]
pub enum Item<'a> {
    /// Nothing at all: bare hands, or what else somebody strikes with then.
    Nothing,
    /// A weapon.
    Weapon(Arm<'a>),
    /// A spell or the like.
    Magic(Power<'a>),
    /// Armor or a lamp. One can only strike with it.
    Worn,
    /// Bullets.
    Ammo,
    /// Anything else, with which nobody fights.
    Other,
}

/// A weapon with its parts.
#[derive(Clone, Copy, Debug)]
pub struct Arm<'a> {
    /// How it fights.
    pub stats: &'a WeaponStats,
    /// What flies from it with its bullets, or with those that somebody wants to use.
    pub missile: Option<Missile<'a>>,
    /// The magic of a staff.
    pub power: Option<Power<'a>>,
}

/// What flies from a weapon or a hand.
#[derive(Clone, Copy, Debug)]
pub struct Missile<'a> {
    /// Its record.
    pub record: &'a Projectile,
    /// How it explodes.
    pub explosion: Option<&'a Explosion>,
}

/// A spell or the like.
#[derive(Clone, Copy, Debug)]
pub struct Power<'a> {
    /// Which kind it is.
    pub kind: PowerKind,
    /// Whom it reaches.
    pub delivery: Option<Delivery>,
    /// How long it works.
    pub casting: Option<Casting>,
    /// How long it takes to cast it, in seconds.
    pub charge_seconds: f32,
    /// What flies with its strongest effect.
    pub missile: Option<Missile<'a>>,
    /// Whether one of its effects is hostile.
    pub is_hostile: bool,
    /// How much health it takes.
    pub damage: f32,
}

/// Which kind of magic something is, as far as it matters for who uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerKind {
    /// Somebody casts it.
    Cast,
    /// The enchantment of a thing, which works by itself.
    Enchantment,
}

/// The weapon flag of something that is only used beside another weapon.
pub const IS_SECONDARY: u32 = 1 << 23;

impl Arm<'_> {
    /// Whether one strikes with it. That holds for a weapon of no known kind, too.
    pub fn is_melee(&self) -> bool {
        match self.stats.kind {
            None
            | Some(
                WeaponKind::HandToHand
                | WeaponKind::OneHandSword
                | WeaponKind::Dagger
                | WeaponKind::OneHandAxe
                | WeaponKind::Mace
                | WeaponKind::TwoHandSword
                | WeaponKind::TwoHandAxe,
            ) => true,
            Some(WeaponKind::Bow | WeaponKind::Staff | WeaponKind::Gun | WeaponKind::Grenade | WeaponKind::Mine) => {
                false
            }
        }
    }

    fn is(&self, kind: WeaponKind) -> bool {
        self.stats.kind == Some(kind)
    }

    /// Whether it is thrown.
    fn is_thrown(&self) -> bool {
        self.is(WeaponKind::Grenade) || self.is(WeaponKind::Mine)
    }
}

impl Item<'_> {
    /// Whether one can hurt somebody with it.
    pub fn is_offensive(&self) -> bool {
        match self {
            Self::Weapon(arm) if arm.is(WeaponKind::Staff) => arm.power.is_some_and(|power| power.is_hostile),
            Self::Weapon(_) | Self::Ammo => true,
            Self::Magic(power) => power.is_hostile,
            Self::Nothing | Self::Worn | Self::Other => false,
        }
    }

    /// Whether it is a weapon that is only used beside another one.
    pub fn is_secondary(&self) -> bool {
        matches!(self, Self::Weapon(arm) if arm.stats.flags & IS_SECONDARY != 0)
    }

    /// Whether it is a weapon with which one strikes.
    pub fn is_melee(&self) -> bool {
        matches!(self, Self::Weapon(arm) if arm.is_melee())
    }

    /// Whether it is a weapon with which one shoots. Grenades do not count.
    pub fn is_ranged(&self) -> bool {
        matches!(self, Self::Weapon(arm) if !arm.is_melee() && !arm.is_thrown())
    }

    /// Whether it is hostile magic that somebody casts, also with a staff.
    pub fn is_hostile_magic(&self) -> bool {
        self.is_offensive()
            && match self {
                Self::Weapon(arm) => arm.is(WeaponKind::Staff),
                Self::Magic(power) => power.kind == PowerKind::Cast,
                Self::Nothing | Self::Worn | Self::Ammo | Self::Other => false,
            }
    }

    /// The health that it takes in each second. What a weapon does is for others to say.
    pub fn damage_per_second(&self, weapon_damage: impl FnOnce() -> f32) -> f32 {
        match self {
            Self::Nothing => weapon_damage(),
            Self::Weapon(arm) if arm.is(WeaponKind::Staff) => arm.power.map_or(0.0, |power| power.damage_per_second()),
            Self::Weapon(_) => weapon_damage(),
            Self::Magic(power) => power.damage_per_second(),
            Self::Worn | Self::Ammo | Self::Other => 0.0,
        }
    }
}

impl Power<'_> {
    fn damage_per_second(&self) -> f32 {
        if self.damage <= 0.0 {
            0.0
        } else if self.casting == Some(Casting::OnceStarted) {
            self.damage / (self.charge_seconds + 1.0)
        } else {
            self.damage
        }
    }
}

settings! {
    /// From where somebody attacks.
    pub struct RangeSettings {
        /// Nobody fights from farther away.
        max: f32 = Game("fCombatMaximumRange", 6400.0),
        /// Nor shoots from farther away.
        max_shot: f32 = Game("fCombatMaximumProjectileRange", 6400.0),
        /// The part of its way that a shot is good for.
        shot_part: f32 = Game("fCombatProjectileMaxRangeMult", 0.9),
        /// The same for grenades.
        grenade_part: f32 = Game("fCombatProjectileGrenadeMaxRangeMult", 1.0),
        /// What reaches farther than this is better not used from nearby.
        far: f32 = Game("fCombatRangedDistance", 1024.0),
        /// How near that is.
        nearby: f32 = Game("fCombatRangedMinimumRange", 256.0),
        /// The least and the greatest distance are at least so far apart.
        width: f32 = Game("fCombatRangeSize", 256.0),
    }
}

/// How far somebody reaches with what.
#[derive(Clone, Copy, Debug)]
pub struct Ranges<'a> {
    /// The settings for it.
    pub settings: &'a RangeSettings,
    /// How far weapons reach.
    pub reach: &'a Reach,
    /// How bows shoot.
    pub bow: &'a Bow,
    /// How fast things fall in the world.
    pub world_fall: f32,
    /// How large who attacks is compared to others of their kind.
    pub scale: f32,
    /// The reach of the weapon that they have if they have none.
    pub bare_reach: f32,
}

/// Which of the things in somebody's hands count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counting {
    /// Everything with which one can hurt somebody.
    Offensive,
    /// Weapons with which one strikes.
    Melee,
    /// All weapons but staffs.
    Physical,
    /// What is used in the first place: no grenades, no mines, and nothing that is only used beside a weapon.
    Primary,
    /// What is offensive and can be seen in a menu.
    Shown,
}

impl Counting {
    /// Whether something counts. `is_playable` says whether it can be seen in a menu.
    pub fn includes(self, item: &Item<'_>, is_playable: bool) -> bool {
        match self {
            Self::Offensive => item.is_offensive(),
            Self::Melee => item.is_melee(),
            Self::Physical => matches!(item, Item::Weapon(arm) if !arm.is(WeaponKind::Staff)),
            Self::Primary => {
                item.is_offensive() && !item.is_secondary() && !matches!(item, Item::Weapon(arm) if arm.is_thrown())
            }
            Self::Shown => is_playable && item.is_offensive(),
        }
    }
}

/// What somebody holds.
#[derive(Clone, Copy, Debug)]
pub struct Held<'a> {
    /// The thing.
    pub item: Item<'a>,
    /// Whether it can be seen in a menu.
    pub is_playable: bool,
}

/// What somebody fights with.
#[derive(Clone, Copy, Debug)]
pub struct Hands<'a> {
    /// What they hold.
    pub held: &'a [Held<'a>],
    /// The weapon that they have if they hold none.
    pub bare: Held<'a>,
    /// Whether they [use that](uses_bare_hands) now.
    pub uses_bare: bool,
}

/// Whether somebody fights with their bare hands: they have a slot for that, and nothing is in it.
pub fn uses_bare_hands<S>(slot: Option<S>, is_empty: impl FnOnce(S) -> bool) -> bool {
    slot.is_some_and(is_empty)
}

impl Hands<'_> {
    /// Whether they strike with a weapon or without one.
    pub fn strike(&self) -> bool {
        self.held.iter().any(|held| held.item.is_melee()) || self.uses_bare
    }

    /// Whether they shoot with something.
    pub fn shoot(&self) -> bool {
        self.held.iter().any(|held| held.item.is_ranged())
    }

    /// Whether they cast hostile magic.
    pub fn cast(&self) -> bool {
        self.held.iter().any(|held| held.item.is_hostile_magic())
    }
}

impl Ranges<'_> {
    /// How far somebody reaches with a weapon that they strike with, without the size of their body.
    pub fn of_reach(&self, reach: f32) -> f32 {
        self.reach.distance(reach) * self.scale
    }

    /// From where one can use something.
    pub fn of(&self, item: &Item<'_>) -> Range {
        let mut max = 0.0;
        let missile = match item {
            Item::Nothing => {
                max = self.of_reach(self.bare_reach);
                None
            }
            Item::Worn => {
                max = self.of_reach(1.0);
                None
            }
            Item::Weapon(arm) if arm.is_melee() => {
                max = self.of_reach(arm.stats.reach);
                None
            }
            Item::Weapon(Arm { stats, missile: _, power }) if stats.kind == Some(WeaponKind::Staff) => {
                return power.map_or(Range::default(), |power| self.of(&Item::Magic(power)));
            }
            Item::Weapon(Arm { stats, missile, .. }) => {
                // Without any damage beyond its range, there is no use in shooting farther.
                if stats.out_of_range_factor <= 0.0 {
                    let [_, farthest] = stats.range;
                    max = farthest;
                }
                let factor =
                    if stats.kind == Some(WeaponKind::Bow) { self.bow.speed_from_bow(stats.speed) } else { 1.0 };
                missile.map(|missile| (missile, factor * missile.record.speed))
            }
            Item::Magic(power) => match power.delivery {
                Some(Delivery::Aimed) => power.missile.map(|missile| (missile, 0.0)),
                Some(Delivery::TargetActor | Delivery::TargetLocation) => {
                    max = self.settings.max;
                    None
                }
                Some(Delivery::Caster | Delivery::Touched) | None => None,
            },
            Item::Ammo | Item::Other => None,
        };
        let range = match missile {
            Some((missile, speed)) => self.of_missile(&missile, speed, max),
            None => Range { min: 0.0, max },
        };
        Range { min: range.min.min((range.max - self.settings.width).max(0.0)), ..range }
    }

    fn of_missile(&self, missile: &Missile<'_>, speed: f32, max: f32) -> Range {
        let settings = self.settings;
        let Missile { record, explosion } = missile;
        let farthest = flight::farthest(record, speed, self.world_fall);
        let max = if max > 0.0 && max < farthest { max } else { farthest };
        let is_grenade = record.flags & Projectile::MOTION == Projectile::GRENADE;
        let part = if is_grenade { settings.grenade_part } else { settings.shot_part };
        let max = (part * max).min(settings.max_shot);
        let min = if max > settings.far { settings.nearby.max(0.0) } else { 0.0 };
        // Nobody wants to be in their own explosion.
        let min = explosion.map_or(min, |explosion| min.max(explosion.outer_radius).min(max));
        Range { min, max }
    }

    /// From how far away somebody can attack with what they hold, or 0 if they cannot. `extents` is the size of both
    /// bodies, and `limit` gives for each thing a distance that counts if it is less, such as how far one hits with it.
    pub fn farthest(
        &self,
        hands: &Hands<'_>,
        counting: Counting,
        extents: f32,
        limit: impl Fn(&Item<'_>) -> f32,
    ) -> f32 {
        let range = |item: &Item<'_>| {
            let (limit, max) = (limit(item), self.of(item).max);
            if max < limit { max } else { limit }
        };
        let counts = |held: &&Held<'_>| counting.includes(&held.item, held.is_playable);
        let held = hands.held.iter().filter(counts).map(|held| range(&held.item)).fold(0.0, f32::max);
        let farthest =
            if held == 0.0 && hands.uses_bare && counts(&&hands.bare) { range(&hands.bare.item) } else { held };
        if farthest > 0.0 { farthest + extents } else { farthest }
    }

    /// From how far away somebody attacks who can use all that they hold, in places where no fight goes on yet.
    pub fn wanted(&self, hands: &Hands<'_>, extents: f32) -> f32 {
        let offensive = hands.held.iter().filter(|held| held.item.is_offensive());
        let least = offensive.map(|held| self.of(&held.item).max).fold(f32::MAX, f32::min);
        let least = if least >= f32::MAX { self.of_reach(self.bare_reach) } else { least };
        least.min(self.settings.max) + extents
    }
}

/// Whether somebody is near enough to attack from a distance, or will be if they get nearer by `more`.
pub fn is_in_range(distance_squared: f32, range: f32, more: f32) -> bool {
    let range = range + more;
    range * range > distance_squared
}

#[cfg(test)]
mod tests {
    use f4_core::formulas::{archery::Bow, combat::Reach};
    use f4_forms::{
        equipment::{WeaponKind, WeaponStats},
        explosion::Explosion,
        magic::{Casting, Delivery},
        projectile::Projectile,
    };

    use super::{
        Arm, Counting, Hands, Held, IS_SECONDARY, Item, Missile, Power, PowerKind, RangeSettings, Ranges, is_in_range,
    };
    use crate::combat::formulas::Range;

    fn with_ranges<T>(action: impl FnOnce(&Ranges<'_>) -> T) -> T {
        let (settings, reach, bow) = (RangeSettings::default(), Reach::default(), Bow::default());
        let ranges =
            Ranges { settings: &settings, reach: &reach, bow: &bow, world_fall: 600.0, scale: 1.0, bare_reach: 0.5 };
        action(&ranges)
    }

    fn stats(kind: WeaponKind) -> WeaponStats {
        WeaponStats { kind: Some(kind), reach: 1.0, ..WeaponStats::default() }
    }

    fn arm(stats: &WeaponStats) -> Arm<'_> {
        Arm { stats, missile: None, power: None }
    }

    #[test]
    fn guns_reach_farther_than_swords() {
        let (sword, gun) = (stats(WeaponKind::OneHandSword), stats(WeaponKind::Gun));
        let bullet = Projectile { range: 5000.0, ..Projectile::default() };
        let missile = Some(Missile { record: &bullet, explosion: None });
        with_ranges(|ranges| {
            assert_eq!(ranges.of(&Item::Weapon(arm(&sword))), Range { min: 0.0, max: 128.0 });
            assert_eq!(ranges.of(&Item::Weapon(Arm { missile, ..arm(&gun) })), Range { min: 256.0, max: 4500.0 });
            // This one does nothing beyond 2000.
            let short = WeaponStats { out_of_range_factor: 0.0, ..gun };
            assert_eq!(ranges.of(&Item::Weapon(Arm { missile, ..arm(&short) })).max, 1800.0);
        });
    }

    #[test]
    fn nobody_wants_to_be_in_their_own_explosion() {
        let grenade = stats(WeaponKind::Grenade);
        let record = Projectile { flags: Projectile::GRENADE, speed: 900.0, ..Projectile::default() };
        let explosion = Explosion { outer_radius: 400.0, ..Explosion::default() };
        let missile = Some(Missile { record: &record, explosion: Some(&explosion) });
        with_ranges(|ranges| {
            assert_eq!(ranges.of(&Item::Weapon(Arm { missile, ..arm(&grenade) })), Range { min: 400.0, max: 1350.0 });
        });
    }

    #[test]
    fn the_farthest_thing_counts_and_bare_hands_last() {
        let (sword, knife) = (stats(WeaponKind::OneHandSword), stats(WeaponKind::Dagger));
        let held = |item| Held { item, is_playable: true };
        let knife = WeaponStats { reach: 0.5, ..knife };
        let both = [held(Item::Weapon(arm(&sword))), held(Item::Weapon(arm(&knife)))];
        let fists = stats(WeaponKind::HandToHand);
        let hands = Hands { held: &both, bare: held(Item::Weapon(arm(&fists))), uses_bare: true };
        with_ranges(|ranges| {
            let farthest = |hands: &Hands<'_>, counting| ranges.farthest(hands, counting, 50.0, |_| f32::MAX);
            assert_eq!(farthest(&hands, Counting::Melee), 178.0);
            assert_eq!(ranges.farthest(&hands, Counting::Melee, 50.0, |_| 100.0), 150.0);
            assert_eq!(farthest(&Hands { held: &[], ..hands }, Counting::Melee), 178.0);
            assert_eq!(farthest(&Hands { held: &[], uses_bare: false, ..hands }, Counting::Melee), 0.0);
            assert_eq!(ranges.wanted(&hands, 50.0), 114.0);
            assert!(hands.strike() && !hands.shoot() && !hands.cast());
            assert_eq!(ranges.wanted(&Hands { held: &[], ..hands }, 50.0), 114.0);
        });
        assert!(is_in_range(99.0, 5.0, 5.0) && !is_in_range(100.0, 5.0, 5.0));
    }

    #[test]
    fn what_counts_as_what() {
        let power = Power {
            kind: PowerKind::Cast,
            delivery: Some(Delivery::TargetActor),
            casting: Some(Casting::OnceStarted),
            charge_seconds: 1.0,
            missile: None,
            is_hostile: true,
            damage: 30.0,
        };
        let (staff, mine, pistol) = (stats(WeaponKind::Staff), stats(WeaponKind::Mine), stats(WeaponKind::Gun));
        let pistol = WeaponStats { flags: IS_SECONDARY, ..pistol };
        let staff = Item::Weapon(Arm { power: Some(power), ..arm(&staff) });
        let (mine, pistol) = (Item::Weapon(arm(&mine)), Item::Weapon(arm(&pistol)));
        assert!(staff.is_hostile_magic() && staff.is_ranged() && !mine.is_ranged());
        assert!(!Counting::Primary.includes(&mine, true) && !Counting::Primary.includes(&pistol, true));
        assert!(Counting::Physical.includes(&mine, true) && !Counting::Physical.includes(&staff, true));
        assert!(!Counting::Shown.includes(&pistol, false));
        assert_eq!([staff, mine, Item::Worn].map(|item| item.damage_per_second(|| 7.0)), [15.0, 7.0, 0.0]);
        with_ranges(|ranges| assert_eq!(ranges.of(&staff).max, 6400.0));
    }
}
