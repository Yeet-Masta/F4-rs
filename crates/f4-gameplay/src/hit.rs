//! What one hit does: how much damage of which kind, to which limb, how much of it armor and blocking hold off, and
//! whether it kills.
//!
//! A [`Hit`] is the record of it. A [`Bout`] has all that is known about the two people whom it is about, and makes
//! hits out of [blows](Bout::blow), [shots](Bout::shot), [explosions](Bout::explosion), [traps](Bout::trap) and things
//! that [fall on somebody](Bout::collision). The same way tells how much damage something [would do](Bout::predict).
//!
//! The record itself changes nobody. [`taken`] says what it does to whom it hits.

mod adjust;
mod limb;
mod make;
mod outcome;
mod reduce;
pub mod strength;
pub mod striking;
pub mod taken;
#[cfg(test)]
mod tests;

use bitflags::bitflags;
use f4_ai::{perks::Place, values::Known};
use f4_core::{
    formulas::{
        damage::{Blocking, Resistances},
        difficulty::{Difficulty, DifficultyFactors},
        hits::Dismemberment,
    },
    random::Random,
    settings::{Settings, Source, Value, settings},
};
use f4_forms::{
    Any, FormId, Forms, Link, actor_value::ActorValue, body::BodyParts, combat::DamageType, equipment::Ammo,
    instance::MadeWeapon, magic::Spell, person::Attack,
};
use f4_physics::BodyKey;
use f4_world::ReferenceKey;
use glam::Vec3;

pub use self::{
    limb::LimbResistance,
    make::{Blast, Blow, Collision, Meeting, Shot, Touched, Trap},
    strength::Strength,
};

bitflags! {
    /// What is true of a hit. The bits are those of the original, which plugins for the game read.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Marks: u32 {
        /// The target held it off, at least partly.
        const BLOCKED = 1;
        /// The target did that with a weapon.
        const BLOCKED_WITH_WEAPON = 1 << 1;
        /// It hit the shield, and so it can be blocked from any side.
        const MET_SHIELD = 1 << 2;
        /// It is a critical hit.
        const CRITICAL = 1 << 3;
        /// The effect of the critical hit only comes if it kills.
        const CRITICAL_ON_DEATH = 1 << 4;
        /// It kills.
        const FATAL = 1 << 5;
        /// It takes the limb off.
        const SEVERS = 1 << 6;
        /// It bursts the limb.
        const BURSTS = 1 << 7;
        /// It cripples the limb.
        const CRIPPLES = 1 << 8;
        /// The target drops its weapon.
        const DISARMS = 1 << 9;
        /// It breaks the weapon of the target.
        const BREAKS_WEAPON = 1 << 10;
        /// The target did not know of it, and it hurts more for that.
        const SNEAK_ATTACK = 1 << 11;
        /// Chance does not make it critical.
        const NO_CHANCE = 1 << 12;
        /// It did not happen: V.A.T.S. wants to know how much it would do.
        const PREDICTED = 1 << 13;
        /// It did not happen, and only the strength of the weapon counts, whatever people do at the moment.
        const ESTIMATE = 1 << 14;
        /// It is a blow with a gun or a shield.
        const BASH = 1 << 15;
        /// It is such a blow at somebody who strikes at that moment.
        const TIMED_BASH = 1 << 16;
        /// It is a power attack.
        const POWER_ATTACK = 1 << 17;
        /// It is no shot.
        const MELEE = 1 << 18;
        /// Something threw it back.
        const RICOCHET = 1 << 19;
        /// It comes from an explosion.
        const EXPLOSION = 1 << 20;
    }
}

impl Marks {
    /// What a hit loses that does no damage.
    const OF_DAMAGE: Self = Self::CRITICAL
        .union(Self::CRITICAL_ON_DEATH)
        .union(Self::FATAL)
        .union(Self::SEVERS)
        .union(Self::BURSTS)
        .union(Self::CRIPPLES);
}

/// One hit.
#[derive(Clone, Debug)]
pub struct Hit<'a> {
    /// Who did it.
    pub aggressor: Option<ReferenceKey>,
    /// Whom it hit.
    pub target: Option<ReferenceKey>,
    /// What came from them and hit, such as a projectile, an explosion or a trap.
    pub source: Option<ReferenceKey>,
    /// Where it hit.
    pub touch: Touch,
    /// The attack of the animation, if it was one.
    pub attack: Option<Attack>,
    /// The weapon. Blows with a gun or a shield have none.
    pub weapon: Option<&'a MadeWeapon<'a>>,
    /// The ammunition.
    pub ammo: Option<&'a Ammo>,
    /// What the critical hit does besides.
    pub critical_effect: Option<Link<Spell>>,
    /// What the attack does besides.
    pub effect: Option<Link<Any>>,
    /// The kinds of damage that some value protects from, and how much there was of each before that.
    pub kinds: Vec<(Link<DamageType>, f32)>,
    /// The health that it takes.
    pub health: f32,
    /// The health that it would take without armor and blocking.
    pub total: f32,
    /// The part of the health that bullets, blades and blows take.
    pub physical: f32,
    /// What it takes from the condition of the limb.
    pub limb_damage: f32,
    /// The part of it that was blocked, from 0 to 1.
    pub part_blocked: f32,
    /// How much of the physical damage armor held off.
    pub physical_held_off: f32,
    /// How much of the other kinds of damage was held off.
    pub kinds_held_off: f32,
    /// How much the target staggers, from 0 for not at all to 4.
    pub stagger: u32,
    /// The factor for an attack that nobody expected.
    pub sneak_factor: f32,
    /// A factor that the one who makes the hit can set.
    pub bonus_factor: f32,
    /// How hard it pushes the target back.
    pub push: f32,
    /// How much damage the aggressor gets back.
    pub reflected: f32,
    /// How much more a critical hit does.
    pub critical_factor: f32,
    /// What is true of it.
    pub marks: Marks,
    /// In which of the hands and places the aggressor has the weapon, as a number of the original.
    pub equip_index: Option<u32>,
    /// What the thing is made of that hit, as a number of the original.
    pub material: u32,
    /// Which limb it hit: a [kind](f4_forms::body::BodyPartNumbers::kind) of body parts.
    pub limb: Option<u8>,
}

impl Default for Hit<'_> {
    fn default() -> Self {
        Self {
            aggressor: None,
            target: None,
            source: None,
            touch: Touch::default(),
            attack: None,
            weapon: None,
            ammo: None,
            critical_effect: None,
            effect: None,
            kinds: Vec::new(),
            health: 0.0,
            total: 0.0,
            physical: 0.0,
            limb_damage: 0.0,
            part_blocked: 0.0,
            physical_held_off: 0.0,
            kinds_held_off: 0.0,
            stagger: 0,
            sneak_factor: 1.0,
            bonus_factor: 1.0,
            push: 0.0,
            reflected: 0.0,
            critical_factor: 1.0,
            marks: Marks::default(),
            equip_index: None,
            material: 0,
            limb: None,
        }
    }
}

impl Hit<'_> {
    /// A hit that is not worked out yet, with these marks.
    pub fn marked(marks: Marks) -> Self {
        Self { marks, ..Self::default() }
    }

    /// Takes all damage from it, as if it had not hurt.
    pub fn take_damage_away(&mut self) {
        self.health = 0.0;
        self.total = 0.0;
        self.limb_damage = 0.0;
        self.physical_held_off = 0.0;
        self.kinds_held_off = 0.0;
        self.stagger = 0;
        self.marks -= Marks::OF_DAMAGE;
    }

    /// What a thing that can break takes from the special kinds of damage of the weapon, for each the value that protects
    /// from it. `factor` is for all of them.
    pub fn damage_to_thing(&self, factor: f32, forms: &Forms) -> Vec<(f32, Option<Link<ActorValue>>)> {
        let kinds = self.weapon.map_or(&[][..], |weapon| &weapon.damage_types);
        let counting = kinds.iter().filter(|(_, amount)| *amount != 0);
        counting
            .filter_map(|&(kind, amount)| Some((amount as f32 * factor, forms.get(kind)?.data.resistance)))
            .collect()
    }

    fn is(&self, marks: Marks) -> bool {
        self.marks.intersects(marks)
    }

    /// Whether it did not happen and people do not count either.
    fn is_estimate(&self) -> bool {
        self.is(Marks::ESTIMATE)
    }

    /// Changes both the health that it takes and the physical part of it.
    fn multiply(&mut self, factor: f32) {
        self.health *= factor;
        self.physical *= factor;
    }

    /// Changes all that is counted in damage.
    fn multiply_all(&mut self, factor: f32) {
        self.multiply(factor);
        self.total *= factor;
        self.limb_damage *= factor;
        self.physical_held_off *= factor;
        self.kinds_held_off *= factor;
    }
}

/// Where something hit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Touch {
    /// The place.
    pub place: Vec3,
    /// The direction in which it went, which others take for that of the surface.
    pub normal: Vec3,
    /// The direction of what hit, or its speed.
    pub velocity: Vec3,
    /// The body that was hit.
    pub body: Option<BodyKey>,
}

/// A shield that somebody holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shield {
    /// How much it protects.
    pub rating: u16,
    /// How much stagger it holds off.
    pub stagger: u32,
}

/// Who attacks, as they are at the moment.
#[derive(Clone, Debug)]
pub struct Aggressor<'a> {
    /// Who it is.
    pub key: ReferenceKey,
    /// Whether that is the player.
    pub is_player: bool,
    /// The level in their record.
    pub level: i32,
    /// Where they stand.
    pub place: Vec3,
    /// Whether they strike with a gun or a shield.
    pub is_bashing: bool,
    /// Whether they sneak.
    pub is_sneaking: bool,
    /// Whether what they do hurts nobody at the moment.
    pub is_harmless: bool,
    /// The attack that they make.
    pub attack: Option<Attack>,
    /// Their fists, or what they have instead.
    pub unarmed: Option<&'a MadeWeapon<'a>>,
    /// Their shield.
    pub shield: Option<Shield>,
    /// The ammunition of the weapon.
    pub ammo: Option<&'a Ammo>,
    /// The condition of the weapon.
    pub weapon_condition: f32,
    /// How many of the limbs are crippled that they attack with, if that makes their race weaker. See
    /// [`crippled_arms`](strength::crippled_arms).
    pub crippled_arms: usize,
}

/// Who is hit, as they are at the moment.
#[derive(Clone, Debug)]
pub struct Target<'a> {
    /// Who it is.
    pub key: ReferenceKey,
    /// Whether that is the player.
    pub is_player: bool,
    /// The level in their record.
    pub level: i32,
    /// Where they stand.
    pub place: Vec3,
    /// How tall they are.
    pub height: f32,
    /// Whether the game thinks for them at all. If it does not, nothing protects them.
    pub is_processed: bool,
    /// Whether they are dead.
    pub is_dead: bool,
    /// Whether they bleed out.
    pub is_bleeding_out: bool,
    /// Whether nothing can hurt them.
    pub is_invulnerable: bool,
    /// Whether they are part of an animation that kills somebody.
    pub is_in_kill_move: bool,
    /// Whether they raise an arm, or are in the middle of a blow.
    pub is_striking: bool,
    /// Whether they block.
    pub is_blocking: bool,
    /// Whether something keeps that from working.
    pub cannot_block: bool,
    /// Their shield.
    pub shield: Option<Shield>,
    /// How much stagger the weapon in their hand holds off, or else their fists.
    pub weapon_stagger: Option<u32>,
    /// Whether they have a weapon in their hand.
    pub has_weapon: bool,
    /// Whether they have drawn it.
    pub is_weapon_drawn: bool,
    /// The parts of their body.
    pub body: Option<&'a BodyParts>,
    /// What they know of those whom they fight.
    pub awareness: Awareness,
}

/// What somebody knows of those whom they fight. It decides who can surprise them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Awareness {
    /// For how many seconds they have been fighting, if they fight the aggressor.
    pub seconds_in_fight: Option<f32>,
    /// What those know who fight on their side, if somebody does.
    pub group: Option<GroupAwareness>,
}

/// What a group in a fight knows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroupAwareness {
    /// Whether it has targets.
    pub has_targets: bool,
    /// Whether somebody in it has seen one of them.
    pub has_seen_any: bool,
}

/// An attack that the player has planned in V.A.T.S.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Command {
    /// The limb that it is meant for.
    pub limb: Option<u8>,
    /// Whether it is no shot.
    pub is_melee: bool,
    /// Whether it hits.
    pub hits: bool,
    /// Whether the player uses a critical hit for it.
    pub is_critical: bool,
    /// Whether it counts as an attack that nobody expects.
    pub is_surprise: bool,
    /// The factor for its damage.
    pub damage_factor: f32,
    /// How many bullets are loaded, for weapons that are wound up shot by shot.
    pub loaded: u32,
    /// How many shots it has.
    pub shots: u8,
}

/// What V.A.T.S. does at the moment, which protects the player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Vats {
    /// It is off.
    #[default]
    Off,
    /// The player chooses targets.
    Choosing,
    /// It runs.
    Running,
}

/// One of the two whom a hit is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Who attacks.
    Aggressor,
    /// Who is hit.
    Target,
}

/// What perks are asked while a hit is worked out. Besides the one who has them, they can look at the other one of the
/// two, at the weapon and at the kind of damage, as [the place](f4_forms::perk::place::PerkPlace::subjects) says.
#[derive(Clone, Copy, Debug)]
pub struct PerkQuestion<'a> {
    /// What they are asked about.
    pub place: Place,
    /// Who has them.
    pub whose: Side,
    /// Whether they know of the other one. If an explosion or a trap makes somebody stagger, nobody is behind it.
    pub knows_other: bool,
    /// The weapon.
    pub weapon: Option<&'a MadeWeapon<'a>>,
    /// The kind of damage.
    pub kind: Option<Link<DamageType>>,
}

/// What a hit asks about the two whom it is about, where that cannot be known before.
///
/// Nothing is asked about somebody who is not there.
pub trait Fighters {
    /// A value of somebody now.
    fn value(&self, whose: Side, value: Link<ActorValue>) -> f32;

    /// The same, between the least and the highest that the value can have.
    fn limited_value(&self, whose: Side, value: Link<ActorValue>) -> f32;

    /// The health of the target without wounds.
    fn full_health(&self) -> f32;

    /// What perks make of a number.
    fn ask_perks(&mut self, question: &PerkQuestion<'_>, number: f32) -> f32;

    /// How well the target sees the aggressor: nothing if it is 0 or less. The answer may be old unless it is `urgent`.
    fn sees_aggressor(&mut self, urgent: bool) -> i32;

    /// Whether a kind of damage does nothing to the target.
    fn is_immune(&self, kind: Link<DamageType>) -> bool;

    /// How much the armor over the limb with this condition protects it.
    fn armor_over(&self, condition: Option<Link<ActorValue>>) -> f32;

    /// Lets a spell work on the target that belongs to a kind of damage. The aggressor casts it, or else the target.
    fn cast(&mut self, spell: Link<Any>);

    /// Whether the target looks so that it can block what comes from the aggressor, or from the source of the hit.
    fn faces_danger(&mut self) -> bool;

    /// Whether the player, who shoots with a bow, looks at the target. The original asks this in place of
    /// [`faces_danger`](Self::faces_danger) then.
    fn is_faced(&mut self) -> bool;

    /// Where the node of a limb is in the model of the target, and its body.
    fn node_of_limb(&self, limb: Option<u8>) -> Option<(Vec3, Option<BodyKey>)>;

    /// How the two stand to each other at a blow. Nothing if one of them has no model.
    fn reach(&mut self) -> Option<Reach>;
}

/// How two people stand to each other when one of them strikes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    /// The middle of the model of who strikes.
    pub aggressor: Vec3,
    /// The middle of the model of whom it is meant for.
    pub target: Vec3,
    /// What the player looks at, if it is the player who strikes, and it is part of the target: where, and which limb.
    pub seen: Option<(Vec3, Option<u8>)>,
    /// Where the weapon moves, if that is known.
    pub swing: Option<Vec3>,
    /// The limb that is nearest to the weapon.
    pub nearest: Option<u8>,
}

settings! {
    /// What hits do besides their damage.
    pub struct HitSettings {
        /// How much more damage the player takes while bleeding out.
        bleedout_factor: f32 = Game("fCombatPlayerBleedoutHealthDamageMult", 1.0),
        /// The most that somebody can block, in percent.
        most_blocked: f32 = Game("fPlayerMaxBlockResistance", 100.0),
        /// How much a shield or weapon holds off of stagger besides its own.
        block_stagger: i32 = Game("iStaggerBlockOffset", 1),
        /// The power that an explosion must have to make somebody stagger.
        least_explosion_power: f32 = Game("fCombatExplosionStaggerPowerThreshold", 0.25),
        /// The factor for hits in an animation that kills somebody.
        kill_move_factor: f32 = Game("fCombatKillMoveDamageMult", 10.0),
        /// For how many seconds a fight must go on before nobody in it can be surprised.
        surprise_seconds: f32 = Game("fCombatSneakAttackCombatTimeThreshold", 0.25),
        /// The factor for damage to the limbs of the player.
        player_limb_factor: f32 = Game("fCombatPlayerBodyPartDamageMult", 1.0),
        /// The factor for what the player loses of the condition of a limb.
        player_condition_factor: f32 = Game("fCombatPlayerLimbDamageMult", 1.0),
        /// The factor for damage to the player while V.A.T.S. runs.
        vats_factor: f32 = Game("fVATSPlayerDamageMult", 0.1),
        /// The factor while the player chooses targets in it.
        vats_menu_factor: f32 = Game("fVATSPlayerMenuDamageMult", 1.0),
        /// What something does that somebody threw with their mind, before its speed counts.
        thrown_base: f32 = Game("fMagicTelekinesisDamageBase", 5.0),
        /// How far away an explosion is taken to be when damage is only estimated, in game units.
        explosion_distance: f32 = Game("fCombatPredictDamageExplosionDistance", 64.0),
        /// The same for what explodes before it hits.
        early_explosion_distance: f32 = Game("fCombatPredictDamageExplosionAltDistance", 192.0),
    }
}

/// The settings for hits.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rules {
    /// How much each weapon does.
    pub strength: Strength,
    /// What armor and values hold off.
    pub resistances: Resistances,
    /// What blocking holds off.
    pub blocking: Blocking,
    /// What limbs lose.
    pub limbs: LimbResistance,
    /// Which limbs deadly hits break.
    pub breaking: Dismemberment,
    /// What the difficulty changes.
    pub difficulty: DifficultyFactors,
    /// The rest.
    pub others: HitSettings,
}

impl Settings for Rules {
    fn visit(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>)) {
        self.strength.visit(visit);
        self.resistances.visit(visit);
        self.blocking.visit(visit);
        self.limbs.visit(visit);
        self.breaking.visit(visit);
        self.difficulty.visit(visit);
        self.others.visit(visit);
    }
}

/// Two people, one of whom may hit the other, and all that counts for it.
pub struct Bout<'a, 'b, F> {
    /// The records.
    pub forms: &'a Forms,
    /// The settings.
    pub rules: &'b Rules,
    /// How hard the game is.
    pub difficulty: Difficulty,
    /// What V.A.T.S. does.
    pub vats: Vats,
    /// At whom the player aims in V.A.T.S.
    pub vats_target: Option<ReferenceKey>,
    /// Who attacks.
    pub aggressor: Option<&'b Aggressor<'a>>,
    /// Who is hit.
    pub target: Option<&'b Target<'a>>,
    /// What else has to be asked.
    pub fighters: &'b mut F,
    /// Where chance comes from.
    pub random: &'b mut Random,
}

/// The values that hits look at and [`Known`] does not have, by their old numbers.
#[derive(Clone, Copy, Debug)]
enum Trait {
    CriticalChance = 33,
    BloodyMess = 49,
    ShieldPerks = 67,
    AttackDamageFactor = 155,
    Block = 189,
}

impl Trait {
    fn link(self) -> Link<ActorValue> {
        /// The form of the value with the number 0.
        const FIRST: u32 = 700;
        Link::new(FormId(FIRST + self as u32))
    }
}

/// The places where hits ask perks.
mod places {
    use f4_ai::perks::Place;

    pub(super) const CRITICAL_CHANCE: Place = Place(1);
    pub(super) const CRITICAL_DAMAGE: Place = Place(2);
    pub(super) const ENEMY_CRITICAL_CHANCE: Place = Place(17);
    pub(super) const SNEAK_ATTACK: Place = Place(18);
    pub(super) const TELEKINESIS: Place = Place(25);
    pub(super) const BASH: Place = Place(26);
    pub(super) const POWER_ATTACK: Place = Place(28);
    pub(super) const INCOMING_STAGGER: Place = Place(33);
    pub(super) const STAGGER: Place = Place(34);
    pub(super) const ATTACK: Place = Place(35);
    pub(super) const INCOMING: Place = Place(36);
    pub(super) const ARMOR: Place = Place(37);
    pub(super) const PART_BLOCKED: Place = Place(39);
    pub(super) const RICOCHET: Place = Place(45);
    pub(super) const REFLECTED: Place = Place(80);
    pub(super) const KIND: Place = Place(93);
    pub(super) const INCOMING_KIND: Place = Place(94);
    pub(super) const PLAYER_EXPLOSION: Place = Place(99);
    pub(super) const RANGE: Place = Place(141);
    pub(super) const INCOMING_EXPLOSION: Place = Place(124);
    pub(super) const BASHED_LIMB: Place = Place(130);
    pub(super) const BLOW_CRITICAL_CHANCE: Place = Place(154);
}

impl<'a, F: Fighters> Bout<'a, '_, F> {
    /// What perks of one side make of a number, or the number itself if nobody is there.
    fn ask(&mut self, place: Place, whose: Side, hit: &Hit<'a>, number: f32) -> f32 {
        self.ask_about(PerkQuestion { place, whose, knows_other: true, weapon: hit.weapon, kind: None }, number)
    }

    fn ask_about(&mut self, question: PerkQuestion<'_>, number: f32) -> f32 {
        let is_there = match question.whose {
            Side::Aggressor => self.aggressor.is_some(),
            Side::Target => self.target.is_some(),
        };
        if is_there { self.fighters.ask_perks(&question, number) } else { number }
    }

    /// Whether it is the player who attacks.
    fn is_by_player(&self) -> bool {
        self.aggressor.is_some_and(|aggressor| aggressor.is_player)
    }

    /// What the difficulty makes of damage to the target. It counts if the player is one of the two.
    fn by_difficulty(&self, damage: f32) -> f32 {
        let is_to_player = self.target.is_some_and(|target| target.is_player);
        if is_to_player || self.is_by_player() {
            self.rules.difficulty.damage(self.difficulty, is_to_player) * damage
        } else {
            damage
        }
    }

    /// The part of the damage that a value of this strength lets through.
    fn part_let_through(&self, value: Link<ActorValue>, damage: f32, strength: f32) -> f32 {
        strength::part_let_through(&self.rules.resistances, self.forms.get(value), damage, strength)
    }
}

/// Whether a hit with this weapon is a blow, as with fists and blades.
fn is_blow(weapon: Option<&MadeWeapon<'_>>) -> bool {
    use f4_forms::equipment::WeaponKind::{Bow, Grenade, Gun, Mine, Staff};
    !weapon.is_some_and(|weapon| matches!(weapon.stats.kind, Some(Bow | Staff | Gun | Grenade | Mine)))
}

/// Cuts off what is behind the point. What does not fit becomes the lowest number, as in the original.
pub(crate) fn whole(number: f32) -> i32 {
    if number.abs() < 2_147_483_648.0 { number as i32 } else { i32::MIN }
}

/// Whether the weapon is a gun.
fn is_gun(weapon: Option<&MadeWeapon<'_>>) -> bool {
    weapon.is_some_and(|weapon| weapon.stats.kind == Some(f4_forms::equipment::WeaponKind::Gun))
}

const PHYSICAL: Known = Known::DamageResistance;
