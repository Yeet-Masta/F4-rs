//! What hits do to pieces of power armor, and to who is inside.
//!
//! Each limb is hurt by itself. As long as a piece protects it, the piece is damaged. Without one, the limb inside is.

use f4_ai::values::Known;
use f4_core::settings::settings;
use f4_forms::{
    Form, FormId, Link,
    actor_value::ActorValue,
    body::{BodyPart, BodyParts},
    combat::DamageType,
    equipment::Armor,
    instance::{Assembly, MadeArmor},
};

use super::{
    Change, Deed, Notice, ValueChange,
    pieces::{protects, worn},
};
use crate::{
    equipment::{Body, TakeOff},
    inventory::{moving::HolderKind, worth::Carried},
};

settings! {
    /// How much of a hit damages a piece.
    pub struct PieceRules {
        /// The factor for the damage of the hit, where that is compared with the armor.
        damage_factor: f32 = Game("fPowerArmorLimbDamageFactor", 0.25),
        /// What is added to that.
        damage_base: f32 = Game("fPowerArmorLimbDamageBase", 0.0),
        /// The factor for what the armor stops.
        armor_factor: f32 = Game("fPowerArmorLimbArmorFactor", 1.0),
        /// What is added to that.
        armor_base: f32 = Game("fPowerArmorLimbArmorBase", 0.0),
        /// The power to which the quotient of both is raised.
        exponent: f32 = Game("fPowerArmorLimbArmorDmgReductionExp", 0.5),
        /// The least part of the damage that armor stops.
        least: f32 = Game("fPowerArmorLimbMinDamageReduction", 0.01),
        /// The largest part.
        most: f32 = Game("fPowerArmorLimbMaxDamageReduction", 0.85),
        /// The factor for pieces of the player.
        for_player: f32 = Game("fPowerArmorPCArmorDamageMultiplier", 1.0),
        /// The factor for those of everybody else.
        for_others: f32 = Game("fPowerArmorNPCArmorDamageMultiplier", 2.0),
        /// Below this part of its health, in percent, the player hears that a piece is weak.
        weak: f32 = Ini("fPowerArmorCriticalDamagePercent:Interface", 25.0),
    }
}

impl PieceRules {
    /// How much of the `damage` of a hit a piece takes, if it and who wears it stop so much together.
    pub fn taken(&self, damage: f32, stopped: f32) -> f32 {
        if stopped == 0.0 {
            return damage;
        }
        let against = self.armor_factor * stopped + self.armor_base;
        let against = if against == 0.0 { 1.0 } else { against };
        let share = (self.damage_factor * damage + self.damage_base) / against;
        let reduction = 1.0 - share.powf(self.exponent);
        let reduction = if reduction > self.most {
            self.most
        } else if reduction >= self.least {
            reduction
        } else {
            self.least
        };
        (1.0 - reduction) * damage
    }
}

/// How much a piece stops of a hit: its points, and those for each kind of damage that the hit has.
pub fn stopped_by(armor: &MadeArmor<'_>, kinds: &[Link<DamageType>]) -> f32 {
    let against = |kind: &Link<DamageType>| armor.damage_types.iter().find(|(other, _)| other == kind);
    let others = kinds.iter().filter_map(against).map(|(_, points)| *points as f32);
    others.fold(f32::from(armor.rating), |all, points| all + points)
}

/// What a hit means for limbs.
#[derive(Clone, Copy, Debug)]
pub struct Hit<'a> {
    /// The damage before armor stops any.
    pub damage: f32,
    /// How much health it took.
    pub health: f32,
    /// How much the condition of a limb loses that nothing protects.
    pub limb: f32,
    /// The kinds of damage beside the usual one.
    pub kinds: &'a [Link<DamageType>],
    /// Where it hit.
    pub place: Place<'a>,
    /// Whether an actor is behind it.
    pub is_by_actor: bool,
}

/// Where a hit hit. Limbs are named by their [kind](f4_forms::body::BodyPartNumbers::kind).
#[derive(Clone, Copy, Debug)]
pub enum Place<'a> {
    /// A limb, if it was one.
    Limb(Option<u8>),
    /// All limbs that an explosion reached.
    Explosion(&'a [u8]),
}

/// Whose perks change how much a limb is hurt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PerksOf {
    /// Those of who is hit.
    Target,
    /// Those of who is behind the hit.
    Aggressor,
}

/// What else has to be known of who is hit.
pub struct Target<'a> {
    /// Their body, as the race for power armor has it. See [`parts_of`](crate::wounds::limbs::parts_of).
    pub limbs: Option<&'a BodyParts>,
    /// Whether their pieces are never damaged: they have the label
    /// [`keeps_pieces_label`](super::SuitForms::keeps_pieces_label).
    pub keeps_pieces: bool,
    /// Whether they can move.
    pub can_move: bool,
    /// What perks make of the harm.
    pub perks: &'a dyn Fn(PerksOf, f32) -> f32,
}

// Functions cannot be shown, so this cannot be derived.
impl std::fmt::Debug for Target<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { limbs, keeps_pieces, can_move, perks: _ } = self;
        f.debug_struct("Target")
            .field("limbs", limbs)
            .field("keeps_pieces", keeps_pieces)
            .field("can_move", can_move)
            .finish_non_exhaustive()
    }
}

/// The flag of limbs with effects when they are crippled.
const SHOWS_WHEN_CRIPPLED: u8 = 1 << 5;

impl<'b, B: Body> Change<'_, '_, 'b, B> {
    /// Somebody in power armor was hit.
    pub fn hit(&mut self, hit: &Hit<'_>, target: &Target<'_>, rules: &PieceRules) {
        let Some(limbs) = target.limbs.filter(|_| super::is_inside(self.suit.as_ref())) else { return };
        match hit.place {
            Place::Limb(kind) => {
                let Some(limb) = kind.and_then(|kind| limbs.part(kind)) else { return };
                match self.inner_limb(limb) {
                    Some(inner) => self.hurt_inside(inner, hit, hit.limb, target),
                    None if !target.keeps_pieces => self.hurt_outside(limb, hit, target, rules),
                    None => {}
                }
            }
            Place::Explosion(kinds) => {
                for limb in kinds.iter().filter_map(|kind| limbs.part(*kind)) {
                    match self.inner_limb(limb) {
                        Some(inner) => {
                            if hit.health > 0.0 {
                                let whole = self.values.base(Known::Health.link());
                                let part_of_body = f32::from(inner.numbers.health) * 0.01;
                                let percent = hit.health / (whole * part_of_body) * 100.0;
                                self.hurt_inside(inner, hit, percent, target);
                            }
                        }
                        None if !target.keeps_pieces => self.hurt_outside(limb, hit, target, rules),
                        None => {}
                    }
                }
            }
        }
    }

    /// The limb inside that is hurt if a limb of the armor is hit: nothing protects it, as the piece is gone.
    fn inner_limb(&self, outer: &BodyPart) -> Option<&'b BodyPart> {
        let forms = self.forms();
        let condition = outer.numbers.actor_value.filter(|_| outer.can_be_crippled(forms))?;
        if self.now(condition) > 0.0 {
            return None;
        }
        self.own_race.parts(forms)?.data.part(outer.numbers.kind)
    }

    /// Hurts a limb of who is inside.
    fn hurt_inside(&mut self, limb: &BodyPart, hit: &Hit<'_>, harm: f32, target: &Target<'_>) {
        let forms = self.forms();
        let Some(condition) = limb.numbers.actor_value.filter(|_| limb.can_be_crippled(forms)) else { return };
        let harm = (target.perks)(PerksOf::Target, harm);
        let harm = if hit.is_by_actor { (target.perks)(PerksOf::Aggressor, harm) } else { harm };
        self.change(condition, ValueChange::Damage(-harm));
    }

    /// Damages the piece on a limb. If there is no such limb inside, the limb of the armor itself is hurt.
    fn hurt_outside(&mut self, limb: &BodyPart, hit: &Hit<'_>, target: &Target<'_>, rules: &PieceRules) {
        let forms = self.forms();
        let inner = self.own_race.parts(forms).and_then(|parts| parts.data.part(limb.numbers.kind));
        if let Some(inner) = inner.and_then(|inner| inner.numbers.actor_value) {
            if let Some(piece) = self.piece_on(inner) {
                self.damage_piece(piece, limb, hit, target, rules);
            }
            return;
        }
        let Some(condition) = limb.numbers.actor_value.filter(|_| limb.can_be_crippled(forms)) else { return };
        let harm = if hit.is_by_actor { (target.perks)(PerksOf::Aggressor, hit.limb) } else { hit.limb };
        let before = self.now(condition);
        if before > 0.0 && before - harm <= 0.0 {
            self.tell(Deed::Crippled(limb.numbers.kind));
            self.tell(Deed::CrippleTold(condition));
        }
        self.change(condition, ValueChange::Damage(-harm));
    }

    /// The first piece that is worn and protects the limb with this condition.
    fn piece_on(&self, condition: Link<ActorValue>) -> Option<&'b Form<Armor>> {
        let forms = self.forms();
        let armor = worn(self.dressing.inventory).filter_map(|(object, _)| forms.armor.get(object));
        armor.filter(|armor| self.known.is_piece(armor)).find(|armor| protects(&armor.data, condition, forms))
    }

    /// Damages a piece. If nothing is left of it, it comes off, and who wears it staggers.
    fn damage_piece(
        &mut self,
        piece: &Form<Armor>,
        limb: &BodyPart,
        hit: &Hit<'_>,
        target: &Target<'_>,
        rules: &PieceRules,
    ) {
        // What is worn is always in the first stack.
        const WORN: usize = 0;
        let forms = self.forms();
        let inventory = &*self.dressing.inventory;
        let Some(own) = inventory.get(piece.id).and_then(|held| held.stacks().get(WORN)) else { return };
        let none = Assembly::default();
        let made = MadeArmor::new(piece, own.particulars.assembly.as_ref().unwrap_or(&none), forms);
        let full = Carried::Armor(piece).full_health();
        let Some(before) = own.particulars.item.health_points(full) else { return };
        let stopped = self.now(Known::DamageResistance.link()) + stopped_by(&made, hit.kinds);
        let factor = if self.is_player() { rules.for_player } else { rules.for_others };
        let taken = (rules.taken(hit.damage, stopped) * factor).min(before);
        let part_of_one = 1.0 / full as f32;
        // As in the original, pieces only have whole points of health.
        let left = ((before - taken) as u32) as f32 * part_of_one;
        self.dressing.inventory.change_one(piece.id, WORN, forms, |stack| stack.particulars.item.set_health(left));
        self.take_over();
        if left <= 0.0 {
            self.lose_piece(piece.id, limb, target);
        } else if self.is_player() {
            let weak = rules.weak * 0.01;
            if before * part_of_one > weak && left < weak {
                self.tell(Deed::Noticed(Notice::PieceIsWeak));
            }
        }
        if let Some(condition) = limb.numbers.actor_value {
            self.change(condition, ValueChange::Set(left * 100.0));
        }
    }

    /// A piece broke.
    fn lose_piece(&mut self, piece: FormId, limb: &BodyPart, target: &Target<'_>) {
        self.dressing.take_off(&TakeOff { stack: Some(0), is_forced: true, ..TakeOff::new(piece) });
        if self.dressing.wearer.holder.kind != HolderKind::Dead {
            if target.can_move {
                self.tell(Deed::Staggered);
            }
            if limb.numbers.flags & SHOWS_WHEN_CRIPPLED != 0 {
                self.tell(Deed::Crippled(limb.numbers.kind));
            }
            if let Some(condition) = limb.numbers.actor_value {
                self.tell(Deed::CrippleTold(condition));
            }
        }
        if self.is_player() {
            self.tell(Deed::Noticed(Notice::PieceBroke));
        }
    }
}
