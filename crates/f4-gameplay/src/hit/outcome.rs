//! Whether a hit kills, and what becomes of the limb.

use f4_ai::values::Known;
use f4_core::formulas::hits::{LimbChances, LimbFate};
use f4_forms::{actor_value::ActorValueKind, body::BodyPart};

use super::{Bout, Fighters, Hit, Marks, Side, Trait};

/// The trunk. It is harder to break than limbs.
const TORSO: u8 = 0;

/// What the flags of a body part say about bursting.
struct Bursting {
    /// How likely it is, in percent.
    chance: i32,
    /// Whether that is the chance itself, and not a part of the usual one.
    is_as_is: bool,
}

impl Bursting {
    /// Nothing if the part cannot burst.
    fn of(part: &BodyPart) -> Option<Self> {
        const CAN_BURST: u8 = 1 << 3;
        const CHANCE_IS_AS_IS: u8 = 1 << 6;
        let numbers = &part.numbers;
        (numbers.flags & CAN_BURST != 0).then(|| Self {
            chance: i32::from(numbers.explosion_chance),
            is_as_is: numbers.flags & CHANCE_IS_AS_IS != 0,
        })
    }

    fn is_certain(&self) -> bool {
        self.is_as_is && self.chance >= 100
    }
}

impl<'a, F: Fighters> Bout<'a, '_, F> {
    /// Marks what comes of the hit.
    pub(super) fn decide(&mut self, hit: &mut Hit<'a>) {
        let Some(target) = self.target.filter(|target| !target.is_invulnerable) else { return };
        if hit.is_estimate() {
            return;
        }
        let part = target.body.and_then(|body| body.part(hit.limb?));
        if part.is_some_and(|part| self.cripples(hit, part)) {
            hit.marks |= Marks::CRIPPLES;
        }
        let health = self.fighters.value(Side::Target, Known::Health.link());
        if health - self.by_difficulty(hit.health) > 0.0 && !target.is_dead {
            return;
        }
        hit.marks |= Marks::FATAL;
        let Some(limb) = hit.limb else { return };
        let bursting = part.and_then(Bursting::of);
        if bursting.as_ref().is_some_and(Bursting::is_certain) {
            hit.marks |= Marks::BURSTS;
        } else if limb != TORSO || self.has_bloody_mess() {
            let bursting = bursting.unwrap_or(Bursting { chance: 0, is_as_is: false });
            match self.fate(hit, &bursting) {
                LimbFate::Whole => {}
                LimbFate::Severed => hit.marks |= Marks::SEVERS,
                LimbFate::Exploded => hit.marks |= Marks::BURSTS,
            }
        }
    }

    /// Whether nothing is left of the condition of a limb that had some.
    fn cripples(&self, hit: &Hit<'a>, part: &BodyPart) -> bool {
        let condition = part
            .numbers
            .actor_value
            .filter(|&value| self.forms.get(value).is_some_and(|value| value.data.kind == ActorValueKind::Condition));
        condition.is_some_and(|value| {
            let condition = self.fighters.value(Side::Target, value);
            condition > 0.0 && condition - hit.limb_damage <= 0.0
        })
    }

    fn has_bloody_mess(&self) -> bool {
        self.aggressor.is_some() && self.fighters.value(Side::Aggressor, Trait::BloodyMess.link()) > 0.0
    }

    fn fate(&mut self, hit: &Hit<'a>, bursting: &Bursting) -> LimbFate {
        let insists = hit.weapon.and_then(|weapon| match weapon.stats.hit_behavior {
            1 => Some(LimbFate::Severed),
            2 => Some(LimbFate::Exploded),
            3 => Some(LimbFate::Whole),
            _ => None,
        });
        let chances = LimbChances {
            explode: bursting.chance,
            sever: 0,
            explode_bonus: 0,
            explode_as_is: bursting.is_as_is,
            factor: 1.0,
        };
        self.rules.breaking.decide(chances, insists, self.random)
    }
}
