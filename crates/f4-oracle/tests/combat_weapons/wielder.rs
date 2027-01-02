//! The scene as the port sees it.

use f4_ai::combat::{
    controller::KeptKey,
    magic::Arms,
    weapons::{
        Appraisal, Item, Object, Price, Purse, Situation, Stack, Wielder,
        magic::{Caster, Magic},
        rating::SpellReach,
    },
};
use f4_forms::{
    Any, FormId, FormType, Forms, Link,
    actor_value::ActorValue,
    combat::{CombatChoices, EquipSlot},
    equipment::{Ammo, Weapon},
    instance::MadeWeapon,
    keyword::Keyword,
    light::Light,
    magic::{Delivery, Ingestible},
};
use f4_world::ActorKey;
use slotmap::SlotMap;

use super::{
    forms::EFFECTS,
    scene::{IS_FIXED, Payment, VALUES, scene},
};

/// Somebody who asks the scene for everything.
pub struct Ours {
    forms: &'static Forms,
    slots: Vec<Link<EquipSlot>>,
    optional: Vec<Link<EquipSlot>>,
    pub keys: SlotMap<KeptKey, ()>,
}

impl Ours {
    pub fn new() -> Self {
        scene(|scene| Self {
            forms: scene.forms(),
            slots: scene.slots.clone(),
            optional: scene.optional.clone(),
            keys: SlotMap::with_key(),
        })
    }

    pub fn reach(&self, magic: FormId) -> SpellReach {
        let spell = self.forms.spells.get(magic).and_then(|spell| spell.data.delivery);
        let delivery = spell.or_else(|| self.forms.enchantments.get(magic).and_then(|it| it.data.delivery));
        match delivery {
            Some(Delivery::Aimed) => SpellReach::Flies(scene(|scene| scene.loaded.projectile_of(magic)).map(Link::new)),
            Some(Delivery::TargetActor | Delivery::TargetLocation) => SpellReach::Aimed,
            _ => SpellReach::Own,
        }
    }
}

fn purse(payment: Payment) -> Purse {
    match payment {
        Payment::Value(index) => Purse::Value(Link::new(FormId(VALUES[index]))),
        Payment::Charge(hand) => Purse::Charge(Link::new(FormId(VALUES[2 + hand]))),
    }
}

impl Wielder for Ours {
    fn new_key(&mut self) -> KeptKey {
        self.keys.insert(())
    }
    fn drop_key(&mut self, key: KeptKey) {
        assert!(self.keys.remove(key).is_some());
    }

    fn forms(&self) -> &Forms {
        self.forms
    }
    fn slots(&self) -> &[Link<EquipSlot>] {
        &self.slots
    }
    fn optional_slots(&self) -> &[Link<EquipSlot>] {
        &self.optional
    }
    fn main_slot(&self) -> Option<Link<EquipSlot>> {
        scene(|scene| scene.main_slot)
    }
    fn block_slot(&self) -> Option<Link<EquipSlot>> {
        scene(|scene| scene.block_slot)
    }
    fn potion_slot(&self) -> Option<Link<EquipSlot>> {
        scene(|scene| scene.potion_slot)
    }
    fn slot_of(&self, object: Object) -> Option<Link<EquipSlot>> {
        let id = object.form.id;
        match self.forms.type_of(id) {
            Some(Weapon::TAG) => self.weapon(object)?.slot,
            Some(Light::TAG) => scene(|scene| scene.light_slot),
            Some(Ingestible::TAG) => self.forms.ingestibles.get(id)?.data.slot,
            _ => match self.forms.armor.get(id) {
                Some(armor) => armor.data.equipment.slot,
                None => self.forms.spells.get(id)?.data.slot,
            },
        }
        .filter(|slot| self.forms.get(*slot).is_some())
    }

    fn stacks(&self) -> Vec<Stack> {
        scene(|scene| {
            let stack = |pile: &super::scene::Pile| Stack {
                object: pile.object,
                count: pile.count,
                is_fixed: pile.flags & IS_FIXED != 0,
                charge: pile.charge,
                is_needed: scene.is_needed(pile.object.form.id),
            };
            scene.piles.iter().map(stack).collect()
        })
    }
    fn spells(&self) -> Vec<Link<Any>> {
        scene(|scene| scene.spells.clone())
    }
    fn unarmed(&self) -> Object {
        scene(|scene| Object::plain(scene.unarmed))
    }
    fn weapon(&self, object: Object) -> Option<MadeWeapon<'_>> {
        scene(|scene| scene.weapon(object))
    }
    fn can_use(&self, weapon: Object) -> bool {
        scene(|scene| scene.can_use(weapon.form.id))
    }
    fn can_hold_weapons(&self) -> bool {
        scene(|scene| scene.can_hold_weapons)
    }
    fn blocking_fists(&self) -> Option<Link<Keyword>> {
        scene(|scene| Some(scene.label))
    }
    fn is_shield(&self, armor: Object) -> bool {
        scene(|scene| scene.is_shield(armor.form.id))
    }
    fn armor_rating(&self, armor: Object) -> u16 {
        scene(|scene| scene.rating(armor))
    }
    fn charge_cost(&self, staff: Object) -> f32 {
        scene(|scene| scene.charge_cost(scene.magic_in(staff.form.id)))
    }

    fn scale(&self) -> f32 {
        scene(|scene| scene.scale)
    }
    fn blocking_skill(&self) -> f32 {
        scene(|scene| scene.blocking_skill())
    }
    fn style(&self) -> CombatChoices {
        scene(|scene| scene.style)
    }
    fn predicted_damage(&self, weapon: Object, ammo: Option<Link<Ammo>>) -> f32 {
        scene(|scene| scene.damage(weapon, ammo.map_or(FormId(0), |ammo| ammo.id)))
    }
    fn damage_per_second(&self, object: Object, ammo: Option<Link<Ammo>>, target: Option<ActorKey>) -> f32 {
        scene(|scene| scene.damage_per_second(object, ammo.map_or(FormId(0), |ammo| ammo.id), target.is_some()))
    }
    fn situation(&self) -> Situation {
        scene(|scene| {
            let it = &scene.moment;
            Situation {
                body: it.body,
                can_move: it.can_move,
                lost: it.lost,
                extent: it.extent,
                collision_extent: it.collision_extent,
                distance: it.distance,
                needed_range: it.needed_range,
                range_factor: it.range_factor,
                sight: it.sight,
                target_range: it.target_range,
                range_preference: it.range_preference,
            }
        })
    }

    fn appraise(&self, object: Object) -> Option<Appraisal> {
        let magic = scene(|scene| scene.magic_in(object.form.id));
        let reach = self.reach(magic);
        scene(|scene| {
            let worth = scene.worth(magic)?;
            let cost = scene.cost(magic);
            let is_affordable = match scene.payment(magic, 0) {
                Some(Payment::Value(index)) if cost > 0.0 => scene.permanent_value(VALUES[index]) >= cost,
                _ => true,
            };
            Some(Appraisal {
                caster: worth.caster,
                effect: worth.effect as u32,
                duration: worth.duration,
                magnitude: worth.magnitude,
                cost,
                is_affordable,
                worth: worth.score,
                reach,
            })
        })
    }
    fn knows_enough(&self, spell: Link<Any>) -> bool {
        scene(|scene| scene.knows_enough(spell.id))
    }
    fn lasts_for_good(&self, _: Object, magic: &Magic) -> bool {
        magic.caster == Caster::Reanimate && magic.effect == Some(EFFECTS as u32 - 1)
    }
    fn should_cast(&self, item: &Item, arms: &Arms) -> bool {
        let slot = item.place.slot.map_or(FormId(0), |slot| slot.id);
        let (ranges, best) = ([arms.nearest, arms.farthest], arms.best.map_or(0, |kind| kind as u32));
        scene(|scene| scene.should_cast(item.form().unwrap().id, slot, ranges, best, arms.best_score))
    }
    fn price(&self, item: &Item) -> Option<Price> {
        scene(|scene| {
            let magic = scene.magic_in(item.form()?.id);
            let source = item.place.slot.map_or(0, |slot| scene.source(slot.id));
            let f4_ai::combat::weapons::Use::Magic(own) = item.usage else { return None };
            Some(Price { from: purse(scene.payment(magic, source)?), amount: own.cost })
        })
    }
    fn value(&self, value: Link<ActorValue>) -> f32 {
        scene(|scene| scene.value(value.id.0))
    }
    fn recovery(&self, value: Link<ActorValue>) -> f32 {
        scene(|scene| scene.recovery(value.id.0))
    }
    fn charge_in_other_hand(&self, value: Link<ActorValue>) -> f32 {
        let other = if value.id.0 == VALUES[2] { VALUES[3] } else { VALUES[2] };
        scene(|scene| scene.value(other))
    }

    fn is_fleeing(&self) -> bool {
        scene(|scene| scene.moment.is_fleeing)
    }
    fn is_dark(&self) -> bool {
        scene(|scene| scene.moment.is_dark)
    }
    fn can_change_weapons(&self) -> bool {
        scene(|scene| scene.moment.can_change)
    }
    fn has_drawn(&self) -> bool {
        scene(|scene| scene.moment.has_drawn)
    }
    fn is_attacking_with(&self, slot: Link<EquipSlot>) -> bool {
        scene(|scene| scene.attacks_with(scene.source(slot.id)))
    }
    fn is_casting_with(&self, slot: Link<EquipSlot>) -> bool {
        scene(|scene| scene.casts_with(scene.source(slot.id)))
    }
    fn is_blocking(&self) -> bool {
        scene(|scene| scene.moment.is_blocking)
    }
    fn is_bashing(&self) -> bool {
        scene(|scene| scene.moment.is_bashing)
    }
    fn held_in(&self, slot: Link<EquipSlot>) -> Option<Object> {
        scene(|scene| scene.held_in(slot.id))
    }

    fn lay_down(&mut self, item: &Item) {
        // Only for this kind does the original do something.
        if let f4_ai::combat::weapons::Use::Magic(Magic { caster: Caster::Restore, .. }) = item.usage {
            let form = item.form().unwrap().id;
            scene(|scene| scene.log.push(format!("laid down {form}")));
        }
    }
    fn unlock(&mut self, object: Link<Any>) {
        scene(|scene| scene.log.push(format!("unlocked {}", object.id)));
    }
}
