//! Somebody who is hit, with everybody who has to do with it. The stand-ins of the game answer from here, and so does our
//! side: both get the same answers, and both write down what they do.

use std::{cell::RefCell, collections::HashMap};

use f4_forms::{
    Link,
    actor_value::ActorValue,
    instance::MadeWeapon,
    magic::Enchantment,
    perk::place::{PerkPlace, Subject},
};
use f4_gameplay::hit::taken::{Cause, Deed, Involved, Question, Remark, Rumble, Skeleton, Stagger};
use f4_world::ReferenceKey;
use glam::{Mat3, Vec3};

use super::{
    mixed, one_of,
    people::{AGGRESSOR, SOURCE, TARGET, key},
};

/// Who is to blame for the source, if that is somebody else than the aggressor.
pub const BLAMED: u32 = 4;

/// Something that a side did, with the numbers that belong to it.
#[derive(Clone, Debug)]
pub struct Note {
    pub what: String,
    pub numbers: Vec<f32>,
}

pub fn note(what: impl Into<String>, numbers: &[f32]) -> Note {
    Note { what: what.into(), numbers: numbers.to_vec() }
}

impl Note {
    /// Directions are worked out in another order of steps, and with the processor's own rough square root.
    pub fn same(&self, other: &Self) -> bool {
        const TOLERANCE: f32 = 2e-4;
        let is_rough = ["bend", "push back", "direction"].iter().any(|what| self.what.starts_with(what));
        let same = |a: f32, b: f32| {
            let close = is_rough && (a - b).abs() <= TOLERANCE * a.abs().max(1.0);
            close || a == b || a.is_nan() && b.is_nan()
        };
        self.what == other.what
            && self.numbers.len() == other.numbers.len()
            && self.numbers.iter().zip(&other.numbers).all(|(&a, &b)| same(a, b))
    }
}

/// What one of the two sides has to know, and what it did.
#[derive(Clone, Debug, Default)]
pub struct Stage {
    pub seed: u32,
    /// Whether the target is dead before the hit.
    pub was_dead: bool,
    /// Whether they already fight.
    pub fights: bool,
    pub enchantments: Vec<Link<Enchantment>>,
    /// How much was added to each value.
    changes: HashMap<u32, f32>,
    limbs_changed: u32,
    has_died: bool,
    was_attacked: bool,
    pub notes: Vec<Note>,
}

thread_local!(static STAGE: RefCell<Stage> = RefCell::default());

pub fn stage<R>(action: impl FnOnce(&mut Stage) -> R) -> R {
    STAGE.with_borrow_mut(action)
}

impl Stage {
    pub fn new(seed: u32, was_dead: bool, fights: bool, enchantments: &[Link<Enchantment>]) -> Self {
        Self { seed, was_dead, fights, enchantments: enchantments.to_vec(), ..Self::default() }
    }

    fn roll(&self, about: &[u32]) -> u32 {
        mixed(&[&[self.seed][..], about].concat())
    }

    pub fn is(&self, question: u32, one_in: u32) -> bool {
        self.roll(&[question]).is_multiple_of(one_in)
    }

    pub fn did(&mut self, what: impl Into<String>, numbers: &[f32]) {
        self.notes.push(note(what, numbers));
    }

    pub fn value_of(&self, value: u32) -> f32 {
        const HEALTH: u32 = 724;
        const INHIBITOR: u32 = 760;
        let roll = self.roll(&[1, value]);
        let base = match value {
            HEALTH => one_of(roll, &[1.0, 20.0, 100.0, 300.0]),
            INHIBITOR => one_of(roll, &[0.0, 0.0, 0.0, 1.0]),
            _ => one_of(roll, &[0.0, 1.0, 20.0, 50.0, 100.0, 100.0, -5.0]),
        };
        base + self.changes.get(&value).copied().unwrap_or(0.0)
    }

    pub fn full_health_of(&self) -> f32 {
        one_of(self.roll(&[2]), &[50.0, 100.0, 335.0, 1000.0])
    }

    pub fn change(&mut self, value: u32, amount: f32, by: Option<u32>) {
        *self.changes.entry(value).or_default() += amount;
        self.limbs_changed += 1;
        self.did(format!("change {value} by {by:?}"), &[amount]);
    }

    pub fn lose(&mut self, amount: f32, by: Option<u32>) -> bool {
        self.did(format!("lose health by {by:?}"), &[amount]);
        self.has_died = self.is(3, 2);
        self.has_died
    }

    pub fn dead(&self) -> bool {
        self.was_dead || self.has_died && !self.is(4, 3)
    }

    pub fn dies_soon(&self) -> bool {
        self.has_died && self.is(4, 3) || self.is(5, 12)
    }

    pub fn killable(&self, by: Option<u32>) -> bool {
        !self.roll(&[6, by.unwrap_or(0)]).is_multiple_of(4)
    }

    /// Some limbs let them fall when they change.
    pub fn lies(&self) -> bool {
        self.is(7, 8) || self.limbs_changed > 0 && self.roll(&[8, self.limbs_changed]).is_multiple_of(3)
    }

    pub fn walks(&self) -> bool {
        !self.is(9, 4)
    }

    pub fn out(&self) -> bool {
        self.is(10, 8)
    }

    pub fn talks(&self) -> bool {
        self.roll(&[11, self.was_attacked.into()]).is_multiple_of(5)
    }

    pub fn lost(&self, condition: u32) -> bool {
        self.roll(&[12, condition]).is_multiple_of(3)
    }

    pub fn enchantment(&self, place: i32) -> Option<Link<Enchantment>> {
        let roll = self.roll(&[13, place.cast_unsigned()]);
        (!roll.is_multiple_of(3)).then(|| one_of(roll / 3, &self.enchantments))
    }

    pub fn perks(&mut self, place: u8, whose: u32, mut about: Vec<u32>, number: f32) -> f32 {
        about.sort_unstable();
        self.did(format!("perks {place} of {whose} about {about:?}"), &[number]);
        let roll = self.roll(&[14, place.into(), whose]);
        number * one_of(roll, &[1.0, 1.0, 0.0, 0.5, 2.0]) + one_of(roll / 5, &[0.0, 0.0, 0.5, 7.25, -3.0])
    }

    pub fn attacked(&mut self, by: Option<u32>) -> bool {
        self.did(format!("attacked by {by:?}"), &[]);
        self.was_attacked = true;
        !self.fights && self.is(15, 2)
    }

    /// Bones are numbers below 24. The bone 0 is the root, and each hangs on one with half its number.
    pub fn bone_of(&self, name: &str) -> Option<u32> {
        let letters: Vec<u32> = name.to_lowercase().bytes().map(u32::from).collect();
        let roll = self.roll(&[&[16], &letters[..]].concat());
        (!roll.is_multiple_of(8)).then_some(1 + roll / 8 % 23)
    }

    pub fn nearest_bone(&self, place: Vec3) -> Option<u32> {
        let roll = self.roll(&[17, place.x.to_bits()]);
        (!roll.is_multiple_of(4)).then_some(1 + roll / 4 % 23)
    }

    pub fn place_of(&self, bone: u32) -> (Vec3, Mat3) {
        let number = |about| (self.roll(&[18, bone, about]) % 2001) as f32 * 0.05 - 50.0;
        let axis = Vec3::new(number(3), number(4), number(5) + 0.01).normalize();
        // Less than half a turn, so that both sides take the short way between two of them.
        (Vec3::new(number(0), number(1), number(2)), Mat3::from_axis_angle(axis, number(6) * 0.01))
    }
}

/// The number of a key of ours.
pub fn number_of(whose: ReferenceKey) -> u32 {
    [AGGRESSOR, TARGET, SOURCE, BLAMED].into_iter().find(|&number| key(number) == whose).unwrap()
}

/// Our side of the stage.
pub struct Ours {
    /// Whether the target has a skeleton.
    pub has_skeleton: bool,
}

impl Involved for Ours {
    fn act(&mut self, deed: Deed<'_>) {
        let number = |key: Option<ReferenceKey>| key.map(number_of);
        if let Deed::ChangeValue { value, amount, by } = deed {
            stage(|stage| stage.change(value.id.0, amount, number(by)));
            return;
        }
        stage(|stage| stage.notes.push(written(deed)));
    }

    fn value(&self, value: Link<ActorValue>) -> f32 {
        stage(|stage| stage.value_of(value.id.0))
    }

    fn full_health(&self) -> f32 {
        stage(|stage| stage.full_health_of())
    }

    fn lose_health(&mut self, amount: f32, by: Option<ReferenceKey>) -> bool {
        stage(|stage| stage.lose(amount, by.map(number_of)))
    }

    fn is_dead(&self) -> bool {
        stage(|stage| stage.dead())
    }

    fn is_about_to_die(&self) -> bool {
        stage(|stage| stage.dies_soon())
    }

    fn can_be_killed(&self, by: Option<ReferenceKey>) -> bool {
        stage(|stage| stage.killable(by.map(number_of)))
    }

    fn lies_crippled(&self) -> bool {
        stage(|stage| stage.lies())
    }

    fn is_knocked_out(&self) -> bool {
        stage(|stage| stage.out())
    }

    fn can_move(&self) -> bool {
        stage(|stage| stage.walks())
    }

    fn is_talking(&self) -> bool {
        stage(|stage| stage.talks())
    }

    fn weapon_enchantment(&self, equip_index: Option<u32>) -> Option<Link<Enchantment>> {
        stage(|stage| stage.enchantment(equip_index.map_or(-1, |index| index as i32)))
    }

    fn has_lost_limb(&self, condition: Link<ActorValue>) -> bool {
        stage(|stage| stage.lost(condition.id.0))
    }

    fn ask_perks(&mut self, question: &Question<'_>, number: f32) -> f32 {
        let about = about(question.place.0, question.other, question.weapon);
        stage(|stage| stage.perks(question.place.0, number_of(question.whose), about, number))
    }

    fn be_attacked(&mut self, by: Option<ReferenceKey>) -> bool {
        stage(|stage| stage.attacked(by.map(number_of)))
    }

    fn skeleton(&self) -> Option<impl Skeleton + '_> {
        self.has_skeleton.then_some(Bones)
    }
}

/// Whom and what perks look at beside their owner.
pub fn about(place: u8, other: Option<ReferenceKey>, weapon: Option<&MadeWeapon<'_>>) -> Vec<u32> {
    let subjects = PerkPlace::new(place).unwrap().subjects.iter();
    let about = subjects.filter_map(|subject| match subject {
        Subject::Target | Subject::Attacker => other.map(number_of),
        Subject::Weapon | Subject::AttackerWeapon => weapon.map(|weapon| weapon.form.id.0),
        _ => None,
    });
    about.collect()
}

struct Bones;

impl Skeleton for Bones {
    type Bone = u32;

    fn bone(&self, name: &str) -> Option<u32> {
        stage(|stage| stage.bone_of(name))
    }

    fn nearest(&self, place: Vec3) -> Option<u32> {
        stage(|stage| stage.nearest_bone(place))
    }

    fn way_up(&self, bone: u32) -> Vec<u32> {
        std::iter::successors(Some(bone), |bone| Some(bone / 2)).take_while(|&bone| bone != 0).collect()
    }

    fn place(&self, bone: &u32) -> (Vec3, Mat3) {
        stage(|stage| stage.place_of(*bone))
    }
}

/// The words for a deed that the stand-ins of the game use too.
fn written(deed: Deed<'_>) -> Note {
    let who = |key: Option<ReferenceKey>| key.map(number_of);
    match deed {
        Deed::Remember => note("remember", &[]),
        Deed::Announce => note("announce", &[]),
        Deed::CountNukeDeath => note("count nuke", &[]),
        Deed::Say(Remark::Blocked) => note("say blocked to None", &[]),
        Deed::Say(Remark::Hit(to)) => note(format!("say hit to {:?}", who(to)), &[]),
        Deed::NoteDamage { by, damage } => note(format!("note damage by {:?}", who(by)), &[damage]),
        Deed::ChangeValue { .. } => unreachable!("the stage changes them"),
        Deed::RestoreAttackCost(amount) => note("restore", &[amount]),
        Deed::Recharge { equip_index, enchantment } => {
            note(format!("recharge {:?} by {}", equip_index.map_or(-1, |index| index as i32), enchantment.id.0), &[])
        }
        Deed::CastCritical { spell, caster } => note(format!("critical {} by {}", spell.id.0, number_of(caster)), &[]),
        Deed::CastEffect(effect) => note(format!("effect {}", effect.id.0), &[]),
        Deed::SetDirection { turn, quarter } => note(format!("direction {quarter}"), &[turn]),
        Deed::ShowHitPart => note("show part", &[]),
        Deed::SetFallsLimp(falls) => note(format!("limp {falls}"), &[]),
        Deed::LetLegsGiveWay => note("legs", &[]),
        Deed::Stagger { strength, why } => note(
            match why {
                Stagger::Blow => "stagger",
                Stagger::Stumble => "stumble",
                Stagger::CrippledLimb => "stagger crippled",
            },
            &[strength as f32],
        ),
        Deed::Recoil { who, is_large } => note(format!("recoil {} {is_large}", number_of(who)), &[]),
        Deed::Block => note("block", &[]),
        Deed::Flinch => note("flinch", &[]),
        Deed::Bend { variables, axis, angle } => note(format!("bend {variables}{axis}").to_lowercase(), &[angle]),
        Deed::HoldFlinches(seconds) => note("hold", &[seconds]),
        Deed::CrippleLimb(limb) => note(format!("cripple {limb}"), &[]),
        Deed::BreakLimbs(cause) => note(format!("break {}", number_of_cause(cause)), &[]),
        Deed::BreakLimb { limb, marks, cause } => {
            note(format!("break {} limb {limb} {}", number_of_cause(cause), marks.bits()), &[])
        }
        Deed::PushBody { later } => note(format!("push body {later}"), &[]),
        Deed::PushBack { velocity, seconds } => note("push back", &[velocity.x, velocity.y, velocity.z, seconds]),
        Deed::Throw { from, force } => note("throw", &[from.x, from.y, from.z, force]),
        Deed::Bleed => note("bleed", &[]),
        Deed::StainWeapon => note("stain", &[]),
        Deed::ShowPain { strength, from } => note(format!("pain from {:?}", who(from)), &[strength]),
        Deed::Shake { kind, strength, seconds } => note(
            match kind {
                Rumble::Hit => "shake 0",
                Rumble::Block => "shake 1",
            },
            &[strength, seconds],
        ),
    }
}

/// The numbers that the game has for causes of death.
fn number_of_cause(cause: Cause) -> i32 {
    match cause {
        Cause::Explosion => 0,
        Cause::Shot => 1,
        Cause::Blow => 2,
        Cause::Other => 3,
        Cause::Energy => 4,
        Cause::Fire => 5,
        Cause::Beheading => 6,
    }
}
