//! Makes hits out of blows, shots, explosions and all else that hurts.

use f4_ai::values::Known;
use f4_core::formulas::explosions::Falloff;
use f4_forms::{
    Link,
    actor_value::ActorValue,
    equipment::Ammo,
    instance::MadeWeapon,
    magic::{Archetype, Casting, Delivery, Enchantment},
    projectile::Projectile as ProjectileRecord,
};
use f4_physics::BodyKey;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    Bout, Command, Fighters, Hit, Marks, Side, Touch, Trait, is_gun, places,
    strength::{Bashing, bare_damage},
};
use crate::{
    magic::{EffectFlags, MagicItem},
    projectile,
};

/// The bit of weapons that are wound up, so that one shot fires all bullets that are loaded.
const IS_WOUND_UP: u32 = 1 << 3;

/// An attack of somebody with what they hold, or a shot that is there at once.
#[derive(Clone, Copy, Debug)]
pub struct Blow<'a> {
    /// The weapon. Without one, the [fists](super::Aggressor::unarmed) of the aggressor count.
    pub weapon: Option<&'a MadeWeapon<'a>>,
    /// In which of the hands and places it is.
    pub equip_index: Option<u32>,
    /// Whether it is no shot.
    pub is_melee: bool,
    /// The command for it, if it comes from V.A.T.S.
    pub command: Option<Command>,
}

/// Something that flew, and now hits.
#[derive(Clone, Copy, Debug)]
pub struct Shot<'a> {
    /// The projectile.
    pub source: ReferenceKey,
    /// The weapon that it came from.
    pub weapon: Option<&'a MadeWeapon<'a>>,
    /// In which of the hands and places that is.
    pub equip_index: Option<u32>,
    /// The ammunition that it was.
    pub ammo: Option<&'a Ammo>,
    /// How much it hurts at full power.
    pub damage: f32,
    /// How strong it is, where 1 is a whole shot.
    pub power: f32,
    /// How far it flew, if the distance counts.
    pub distance: Option<f32>,
    /// Whether it is critical in any case.
    pub is_critical: bool,
    /// Whether something threw it back.
    pub is_ricochet: bool,
    /// Whether it hit a shield.
    pub met_shield: bool,
    /// Where it meets the target.
    pub meeting: Meeting,
}

/// How a projectile meets somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meeting {
    /// The direction in which it flies.
    pub direction: Vec3,
    /// The limb that it was meant for. That one counts, whatever it touches.
    pub aimed_limb: Option<u8>,
    /// What it touches, if it touches somebody.
    pub touched: Option<Touched>,
}

/// A part of somebody that a projectile touches.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Touched {
    /// Where.
    pub place: Vec3,
    /// Which limb, if it is one.
    pub limb: Option<u8>,
    /// The body of it.
    pub body: Option<BodyKey>,
}

impl Meeting {
    /// How a projectile meets what it has hit.
    pub fn new(projectile: &projectile::Projectile, hit: &projectile::Hit) -> Self {
        let limb = |limb: Option<u32>| limb.and_then(|limb| u8::try_from(limb).ok());
        let contact = &hit.impact.contact;
        let touched = match contact.struck {
            projectile::Struck::Person(person) => {
                Some(Touched { place: contact.point, limb: limb(person.limb), body: contact.body })
            }
            _ => None,
        };
        Self {
            direction: projectile.direction,
            aimed_limb: projectile.target.and_then(|target| limb(target.limb)),
            touched,
        }
    }
}

/// An explosion that reaches somebody.
#[derive(Clone, Copy, Debug)]
pub struct Blast<'a> {
    /// The explosion, if there is one already.
    pub source: Option<ReferenceKey>,
    /// The weapon that it came from.
    pub weapon: Option<&'a MadeWeapon<'a>>,
    /// How much it hurts in its middle.
    pub damage: f32,
    /// How much of that is left here, from 0 to 1.
    pub power: f32,
    /// How much it makes others stagger.
    pub stagger: u32,
    /// Whether nobody is to blame for it, as it comes from magic that does not harm.
    pub is_nobodys: bool,
}

/// Something that was built to hurt whoever comes near.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Trap {
    /// The trap.
    pub source: Option<ReferenceKey>,
    /// How much it hurts.
    pub damage: f32,
    /// Where it hit.
    pub place: Vec3,
    /// Where it pushes.
    pub direction: Vec3,
    /// How hard it pushes.
    pub push: f32,
    /// How much it makes others stagger.
    pub stagger: i32,
    /// What it is made of, as a number of the original.
    pub material: u32,
}

/// A thing that fell on somebody, or that was thrown at them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Collision {
    /// How much it hurts.
    pub damage: f32,
    /// Where it hit.
    pub touch: Touch,
    /// How strongly the player threw it with their mind, if they did.
    pub thrown_by_mind: Option<f32>,
    /// Whether the target threw it. It does not hurt them then.
    pub is_own: bool,
    /// The bone that is nearest, and the limb that it belongs to.
    pub bone: Option<(Vec3, Option<u8>)>,
}

/// What critical hits and special kinds of damage add, which perks and surprise do not change.
#[derive(Clone, Copy, Debug, Default)]
struct Bonus {
    health: f32,
    physical: f32,
}

impl Bonus {
    /// A critical hit also makes the special kinds of damage stronger, which are all that came after `before`.
    fn new<'a>(critical: f32, before: f32, hit: &Hit<'a>) -> Self {
        let factor = hit.critical_factor - 1.0;
        Self {
            health: critical + (hit.health - before) * factor,
            physical: critical + (hit.physical - before) * factor,
        }
    }

    fn add_to(self, hit: &mut Hit<'_>) {
        hit.health += self.health;
        hit.physical += self.physical;
    }
}

impl<'a, F: Fighters> Bout<'a, '_, F> {
    /// An attack with what the aggressor holds. `hit` has what is known before, such as [its marks](Hit::marked).
    pub fn blow(&mut self, hit: Hit<'a>, blow: &Blow<'a>) -> Hit<'a> {
        let mut hit = self.begin(hit);
        let command = blow.command.as_ref();
        let aggressor = self.aggressor;
        hit.marks.set(Marks::MELEE, blow.is_melee);
        if aggressor.is_some_and(|aggressor| aggressor.is_bashing) {
            hit.marks |= Marks::BASH;
            if self.target.is_some_and(|target| target.is_striking) {
                hit.marks |= Marks::TIMED_BASH;
            }
        } else {
            hit.weapon = blow.weapon.or_else(|| aggressor?.unarmed);
            hit.equip_index = blow.equip_index;
        }
        if hit.attack.is_none() && !hit.is_estimate() {
            hit.attack = aggressor.and_then(|aggressor| aggressor.attack);
        }

        let mut bonus = Bonus::default();
        if let Some(weapon) = hit.weapon {
            bonus = self.strike_with(&mut hit, weapon, blow);
        } else if aggressor.is_some_and(|aggressor| aggressor.is_bashing) {
            self.bash(&mut hit, blow);
        }
        hit.stagger = self.stagger_of_attack(&hit);
        if let Some(attack) = hit.attack {
            const IS_POWER_ATTACK: u32 = 1 << 2;
            hit.effect = attack.spell;
            hit.marks.set(Marks::POWER_ATTACK, attack.flags & IS_POWER_ATTACK != 0);
            if hit.is(Marks::POWER_ATTACK) {
                hit.health = self.ask(places::POWER_ATTACK, Side::Aggressor, &hit, hit.health);
            }
        }
        self.adjust(&mut hit, command);
        if let Some(attack) = hit.attack.filter(|_| hit.weapon.is_some()) {
            hit.multiply(attack.damage_factor);
        }
        bonus.add_to(&mut hit);
        self.meet_limb(&mut hit, command, None);
        self.reduce(&mut hit, true);
        self.count_limb(&mut hit);
        if let Some(command) = command.filter(|command| hit.is(Marks::PREDICTED) && command.shots > 1) {
            hit.multiply_all(f32::from(command.shots));
        }
        self.decide(&mut hit);
        hit
    }

    /// The damage of a weapon that is meant for it.
    fn strike_with(&mut self, hit: &mut Hit<'a>, weapon: &'a MadeWeapon<'a>, blow: &Blow<'a>) -> Bonus {
        let (mut condition, mut part_left) = (1.0, 1.0);
        if !hit.is_estimate() {
            hit.ammo = self.aggressor.filter(|_| !blow.is_melee).and_then(|aggressor| aggressor.ammo);
            if let Some(aggressor) = self.aggressor {
                condition = aggressor.weapon_condition;
                if let Some(target) = self.target.filter(|_| !blow.is_melee) {
                    part_left = self.part_at_distance(hit, target.place.distance(aggressor.place));
                }
            }
        }
        hit.health = self.damage_of(weapon, hit.ammo, condition, part_left);
        let is_blow_with_gun = blow.is_melee && is_gun(hit.weapon);
        if is_blow_with_gun {
            hit.health = self.ask(places::BASH, Side::Aggressor, hit, hit.health);
        }
        let critical = self.critical_damage(hit, blow.command.as_ref(), false);
        let before = hit.health;
        hit.physical = before;
        let bonus = if is_blow_with_gun {
            Bonus { health: critical, physical: critical }
        } else {
            self.add_kinds(hit, part_left);
            Bonus::new(critical, before, hit)
        };
        if let Some(command) = blow.command.filter(|command| command.loaded != 0)
            && !hit.is_estimate()
            && hit.ammo.is_some()
            && weapon.stats.flags & IS_WOUND_UP != 0
        {
            // The physical part stays that of one bullet.
            hit.health *= command.loaded as f32;
        }
        bonus
    }

    /// The damage of a blow with a shield, or else with the weapon in the hand. What its parts change does not count, as
    /// in the original.
    fn bash(&mut self, hit: &mut Hit<'a>, blow: &Blow<'a>) {
        let Some(aggressor) = self.aggressor else { return };
        let with = aggressor
            .shield
            .map(Bashing::Shield)
            .or_else(|| blow.weapon.map(|weapon| Bashing::Weapon(bare_damage(&weapon.form.data.stats, None))));
        let skill = self.fighters.value(Side::Aggressor, Trait::Block.link());
        let damage = with.map_or(0.0, |with| self.rules.strength.body.bash(with, skill, aggressor.is_player));
        let factor = hit.attack.map_or(1.0, |attack| attack.damage_factor);
        hit.health = self.ask(places::BASH, Side::Aggressor, hit, damage * factor);
        hit.physical = hit.health;
    }

    /// Something that flew to the target. Each pellet of a shot is a hit of its own, but armor protects as if all of
    /// them had hit together.
    pub fn shot(&mut self, hit: Hit<'a>, shot: &Shot<'a>) -> Hit<'a> {
        let mut hit = self.begin(hit);
        hit.marks.set(Marks::RICOCHET, shot.is_ricochet);
        hit.source = Some(shot.source);
        (hit.weapon, hit.equip_index, hit.ammo) = (shot.weapon, shot.equip_index, shot.ammo);
        let pellets =
            shot.weapon.map_or(1.0, |weapon| weapon.shooting.map_or(1.0, |shooting| f32::from(shooting.projectiles)));
        let power = if shot.power >= 0.0 { shot.power } else { 0.0 };
        let part_left = shot.distance.map_or(1.0, |distance| self.part_at_distance(&hit, distance));
        let factor = part_left * power * pellets;
        hit.health = shot.damage * factor;
        let critical = self.critical_damage(&mut hit, None, shot.is_critical);
        let before = hit.health;
        hit.physical = before;
        self.add_kinds(&mut hit, factor);
        let bonus = Bonus::new(critical, before, &hit);
        hit.total = hit.health;
        self.adjust(&mut hit, None);
        hit.marks.set(Marks::MET_SHIELD, shot.met_shield);
        bonus.add_to(&mut hit);
        self.meet_limb(&mut hit, None, Some(&shot.meeting));
        self.reduce(&mut hit, shot.met_shield);
        if pellets > 1.0 {
            hit.multiply_all(1.0 / pellets);
        }
        self.count_limb(&mut hit);
        self.decide(&mut hit);
        hit
    }

    /// An explosion that reaches the target. It meets no limb in particular.
    pub fn explosion(&mut self, hit: Hit<'a>, blast: &Blast<'a>) -> Hit<'a> {
        let mut hit = self.begin(hit);
        hit.marks |= Marks::EXPLOSION;
        hit.weapon = blast.weapon;
        hit.health = blast.damage * blast.power;
        let critical = self.critical_damage(&mut hit, None, false);
        let before = hit.health;
        hit.physical = before;
        self.add_kinds(&mut hit, blast.power);
        let bonus = Bonus::new(critical, before, &hit);
        let staggers = blast.stagger != 0 && blast.power > self.rules.others.least_explosion_power;
        hit.stagger = if staggers && !hit.is_estimate() { self.stagger(false, blast.stagger.cast_signed()) } else { 0 };
        if self.is_by_player() {
            hit.health = self.ask(places::PLAYER_EXPLOSION, Side::Aggressor, &hit, hit.health);
        }
        hit.health = self.ask(places::INCOMING_EXPLOSION, Side::Target, &hit, hit.health);
        self.adjust(&mut hit, None);
        bonus.add_to(&mut hit);
        self.reduce(&mut hit, false);
        self.decide(&mut hit);
        hit.source = blast.source;
        if blast.is_nobodys {
            hit.aggressor = None;
        }
        hit
    }

    /// A trap that hits the target. Nobody is to blame for it.
    pub fn trap(&mut self, trap: &Trap) -> Hit<'a> {
        self.without_aggressor(|bout| {
            let mut hit = bout.begin(Hit::default());
            (hit.health, hit.total) = (trap.damage, trap.damage);
            bout.reduce(&mut hit, true);
            bout.decide(&mut hit);
            hit.source = trap.source;
            hit.touch = Touch { place: trap.place, normal: trap.direction, velocity: trap.direction, body: None };
            hit.push = trap.push;
            hit.stagger = bout.stagger(false, trap.stagger);
            hit.material = trap.material;
            hit
        })
    }

    /// Damage that is not from a weapon, such as what a script wants.
    pub fn harm(&mut self, damage: f32) -> Hit<'a> {
        let mut hit = self.begin(Hit::default());
        hit.source = hit.aggressor;
        (hit.health, hit.total) = (damage, damage);
        self.reduce(&mut hit, true);
        self.decide(&mut hit);
        hit
    }

    /// A thing that falls on the target, or that the player threw at them with their mind. Only then the aggressor
    /// counts.
    pub fn collision(&mut self, collision: &Collision) -> Hit<'a> {
        if collision.thrown_by_mind.is_none() {
            return self.without_aggressor(|bout| bout.collide(collision));
        }
        self.collide(collision)
    }

    fn collide(&mut self, collision: &Collision) -> Hit<'a> {
        let mut hit = self.begin(Hit::default());
        hit.health = collision.damage;
        if let Some(strength) = collision.thrown_by_mind {
            hit.health = (hit.health + self.rules.others.thrown_base) * strength;
            hit.health = self.ask(places::TELEKINESIS, Side::Aggressor, &hit, hit.health);
        }
        if collision.is_own && self.target.is_some() {
            hit.health = 0.0;
        }
        hit.total = hit.health;
        hit.touch = Touch { place: Vec3::ZERO, ..collision.touch };
        if let Some(target) = self.target {
            /// How far from the middle of the target the place is, where no bone is near: a part of the way.
            const PART_OF_WAY: f32 = 0.25;
            let place = collision.touch.place;
            hit.touch.place = (target.place + (place - target.place) * PART_OF_WAY).with_z(place.z);
            if let Some((bone, limb)) = collision.bone {
                (hit.touch.place, hit.limb) = (bone, limb);
            }
        }
        self.reduce(&mut hit, false);
        self.decide(&mut hit);
        hit
    }

    /// How much health a command in V.A.T.S. will take. `may_be_critical` says whether perks can make it critical.
    pub fn predict_command(&mut self, weapon: Option<&'a MadeWeapon<'a>>, command: Command, marks: Marks) -> f32 {
        let hit = Hit::marked(marks | Marks::PREDICTED);
        self.command(hit, weapon, command).health
    }

    /// An attack that the player planned in V.A.T.S. If it misses, it does nothing.
    pub fn command(&mut self, hit: Hit<'a>, weapon: Option<&'a MadeWeapon<'a>>, command: Command) -> Hit<'a> {
        let blow = Blow { weapon, equip_index: Some(0), is_melee: command.is_melee, command: Some(command) };
        let mut hit = self.blow(hit, &blow);
        if !command.hits {
            hit.take_damage_away();
        }
        hit
    }

    /// How strong a weapon is, whatever people do at the moment: what a shot takes, with the explosion of the projectile
    /// and the magic on the weapon. Weapons that are wound up count as half full.
    pub fn predict(&mut self, weapon: Option<&'a MadeWeapon<'a>>, ammo: Option<&'a Ammo>) -> f32 {
        let estimate = || Hit { ammo, ..Hit::marked(Marks::ESTIMATE) };
        let blow = Blow { weapon, equip_index: Some(0), is_melee: false, command: None };
        let damage = self.blow(estimate(), &blow).health;
        let Some(weapon) = weapon else { return damage };
        let shots = if weapon.stats.flags & IS_WOUND_UP != 0 { f32::from(weapon.stats.capacity) * 0.5 } else { 1.0 };
        let projectile = weapon.shooting.and_then(|shooting| shooting.projectile).or_else(|| ammo?.projectile);
        let projectile = projectile.and_then(|projectile| self.forms.get(projectile)).map(|form| &form.data);
        let mut others = 0.0;
        if let Some(projectile) = projectile.filter(|projectile| projectile.flags & ProjectileRecord::EXPLODES != 0)
            && let Some(explosion) = projectile.explosion.and_then(|explosion| self.forms.get(explosion))
        {
            let explosion = &explosion.data;
            let falloff = Falloff { inner_radius: explosion.inner_radius, outer_radius: explosion.outer_radius };
            let is_early = projectile.flags & ProjectileRecord::HAS_OTHER_TRIGGER != 0;
            let rules = &self.rules.others;
            let distance = if is_early { rules.early_explosion_distance } else { rules.explosion_distance };
            let blast = Blast {
                source: None,
                weapon: Some(weapon),
                damage: explosion.damage,
                power: falloff.power(distance),
                stagger: explosion.stagger,
                is_nobodys: false,
            };
            others = self.explosion(Hit::marked(Marks::ESTIMATE), &blast).health;
        }
        let enchantments = weapon.additions.enchantments.iter().copied();
        let others = enchantments
            .chain(weapon.form.data.equipment.enchantment)
            .fold(others, |sum, enchantment| self.add_enchantment(sum, enchantment));
        damage * shots + others
    }

    /// Adds the health that an enchantment takes from whom the weapon hits.
    fn add_enchantment(&self, sum: f32, enchantment: Link<Enchantment>) -> f32 {
        let Some(enchantment) = self.forms.get(enchantment) else { return sum };
        let magic = MagicItem::new(&enchantment.data, self.forms);
        if magic.casting() != Some(Casting::OnceStarted) || magic.delivery() != Some(Delivery::Touched) {
            return sum;
        }
        let hurts =
            |value: Option<Link<ActorValue>>| value == Some(Known::Health.link()) || value == Some(Known::Rads.link());
        magic.effects.iter().fold(sum, |sum, effect| {
            let base = &effect.base.data;
            let counts = base.archetype == Some(Archetype::ValueModifier)
                && effect.flags().contains(EffectFlags::DETRIMENTAL)
                && hurts(effect.value.map(|value| Link::new(value.id)));
            if counts { effect.magnitude() * effect.duration().max(1) as f32 + sum } else { sum }
        })
    }

    /// Notes whom a hit is about.
    fn begin(&self, mut hit: Hit<'a>) -> Hit<'a> {
        hit.aggressor = self.aggressor.map_or(hit.aggressor, |aggressor| Some(aggressor.key));
        hit.target = self.target.map_or(hit.target, |target| Some(target.key));
        hit
    }

    /// Does something as if nobody attacked.
    fn without_aggressor<T>(&mut self, action: impl FnOnce(&mut Self) -> T) -> T {
        let aggressor = self.aggressor.take();
        let result = action(self);
        self.aggressor = aggressor;
        result
    }
}
