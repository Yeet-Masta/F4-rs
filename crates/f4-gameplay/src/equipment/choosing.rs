//! What people put on by themselves.

use f4_forms::{
    Form, FormId, Forms, Link,
    equipment::{Ammo, Armor, WeaponKind},
    instance::Assembly,
    list::Outfit,
    race::Race,
};

use super::{
    Body, Deed, Dressing, Place, PutOn, is_changed, is_worn, made_weapon, putting_on::Worn, rules, weapon_kind,
};
use crate::{
    inventory::{Held, Inventory, Marks, Particulars, Stack},
    magic::MagicItem,
};

/// What somebody who chooses a weapon needs to know.
pub trait Judge {
    /// How much damage they would do in a second with a weapon.
    fn damage_per_second(&self, weapon: FormId, parts: Option<&Assembly>) -> f32;

    /// Whether their race has animations for a weapon, or has none at all for weapons.
    fn has_animations(&self, weapon: FormId, parts: Option<&Assembly>) -> bool;
}

/// A weapon that somebody chose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    /// Which one.
    pub weapon: FormId,
    /// The place of its first stack.
    pub stack: usize,
    /// How much damage it does in a second.
    pub score: f32,
}

/// The weapon with which somebody does most damage, for which they have ammunition.
///
/// `kind` leaves only one kind. With `keeps_fixed`, a weapon that is in the hand and cannot be put away is the best.
pub fn best_weapon(
    inventory: &Inventory,
    race: &Race,
    kind: Option<WeaponKind>,
    keeps_fixed: bool,
    judge: &(impl Judge + ?Sized),
    forms: &Forms,
) -> Option<Choice> {
    let mut best: Option<Choice> = None;
    for held in inventory.held() {
        let weapon = held.object();
        let Some(form) = forms.weapons.get(weapon) else { continue };
        let stacks = held.stacks();
        let is_fixed = stacks.iter().any(|stack| stack.marks.contains(Marks::IS_FIXED));
        let is_held = stacks.first().is_some_and(Stack::is_worn) && is_on_same_place(form.data.stats.kind, kind);
        let mut seen: Vec<Option<&Assembly>> = Vec::new();
        for (stack, particulars) in stacks.iter().map(|stack| &stack.particulars).enumerate() {
            let parts = is_changed(particulars.assembly.as_ref());
            if seen.contains(&parts) {
                continue;
            }
            seen.push(parts);
            if keeps_fixed && is_fixed && is_held {
                let score = best.map_or(f32::MIN, |best| best.score);
                return Some(Choice { weapon, stack, score });
            }
            let Some(made) = made_weapon(weapon, parts, forms) else { continue };
            let is_kind = kind.is_none() || form.data.stats.kind == kind;
            let has_ammo = made.stats.ammo.is_none_or(|ammo| inventory.get(ammo.id).is_some());
            let can_use = || {
                form.data.stats.kind.is_some_and(|kind| race.can_use(kind))
                    && rules::can_use_weapon((weapon, parts), true, race, || judge.has_animations(weapon, parts), forms)
            };
            if !is_kind || !has_ammo || !can_use() {
                continue;
            }
            let score = judge.damage_per_second(weapon, parts);
            if score > best.map_or(f32::MIN, |best| best.score) {
                best = Some(Choice { weapon, stack, score });
            }
        }
    }
    best
}

/// Whether one sees weapons of two kinds on the same place of the body. Without a kind, all but bows are in the hand.
fn is_on_same_place(kind: Option<WeaponKind>, wanted: Option<WeaponKind>) -> bool {
    use WeaponKind::{TwoHandAxe, TwoHandSword};

    match wanted {
        None => kind != Some(WeaponKind::Bow),
        // Of these, one sees only one.
        Some(TwoHandSword | TwoHandAxe) => matches!(kind, Some(TwoHandSword | TwoHandAxe)),
        Some(WeaponKind::HandToHand) => kind != Some(WeaponKind::Bow),
        wanted => kind == wanted,
    }
}

/// The ammunition that does most damage.
pub fn best_ammo(inventory: &Inventory, forms: &Forms) -> Option<FormId> {
    let mut best: Option<(FormId, f32)> = None;
    for ammo in inventory.held().iter().filter_map(|held| forms.ammo.get(held.object())) {
        let ammo: &Form<Ammo> = ammo;
        // Only whole numbers count here.
        let damage = f32::from(ammo.data.damage as i32 as u16);
        if best.is_none_or(|(_, best)| damage > best) {
            best = Some((ammo.id, damage));
        }
    }
    best.map(|(ammo, _)| ammo)
}

/// Whether somebody has anything that they got for an outfit.
pub fn has_outfit(inventory: &Inventory, outfit: FormId) -> bool {
    inventory.held().iter().flat_map(Held::stacks).any(|stack| stack.particulars.item.outfit == Some(outfit))
}

/// What somebody wears if nothing else is said.
#[derive(Clone, Copy, Debug)]
pub struct Usual<'a> {
    /// Their outfit.
    pub outfit: Option<&'a Form<Outfit>>,
    /// Whether they get the outfit if they have nothing of it. The dead do not get it again if somebody took it.
    pub gets_outfit: bool,
    /// What one sees of them from far away, if that is how they are shown.
    pub far_skin: Option<&'a Form<Armor>>,
    /// Whether they also take weapons.
    pub takes_weapon: bool,
    /// What their own parts bring, such as the armor of a robot.
    pub of_parts: &'a [FormId],
}

impl<B: Body> Dressing<'_, '_, B> {
    /// Takes the best weapon into the hand, if it is not there yet.
    pub fn take_best_weapon(&mut self, judge: &(impl Judge + ?Sized)) {
        let best = best_weapon(self.inventory, self.wearer.race, None, false, judge, self.forms());
        if let Some(Choice { weapon, stack, .. }) = best.filter(|best| !is_worn(self.inventory, best.weapon)) {
            self.put_on(&PutOn { is_heard: true, ..PutOn::new(weapon, stack) });
        }
    }

    /// Puts on all that somebody has of an outfit.
    pub fn wear_outfit(&mut self, outfit: FormId, may_wait: bool) {
        let pieces = self.inventory.held().iter().filter_map(|held| {
            let is_of_it = |stack: &Stack| stack.particulars.item.outfit == Some(outfit);
            Some((held.object(), held.stacks().iter().position(is_of_it)?))
        });
        for (object, stack) in pieces.collect::<Vec<_>>() {
            self.put_on(&PutOn { may_wait, ..PutOn::new(object, stack) });
        }
    }

    /// Takes all off, and puts on what somebody wears if nothing else is said: their outfit, and their best weapons, of
    /// which one sees as many as the record says.
    pub fn wear_usual(&mut self, usual: Usual<'_>, judge: &(impl Judge + ?Sized)) {
        let forms = self.forms();
        self.take_all_off();
        if let Some(outfit) = usual.outfit {
            if usual.gets_outfit && !has_outfit(self.inventory, outfit.id) {
                self.inventory.add_outfit(self.wearer.holder, outfit.id, &outfit.data, self.exchange);
            }
            self.wear_outfit(outfit.id, false);
        }
        if self.wearer.is_in_power_armor {
            self.tell(Deed::PowerArmorAgain);
        }
        if let Some(skin) = usual.far_skin {
            let skin = Worn { object: skin.id, count: 1, place: Place::MAIN, is_forced: false };
            self.add_worn(skin, None);
        }
        if usual.takes_weapon && !self.wearer.is_dead() {
            self.take_weapons(judge);
        }
        for &object in usual.of_parts {
            if forms.weapons.get(object).is_none() {
                self.put_on(&PutOn { may_wait: true, is_heard: true, ..PutOn::new(object, 0) });
            }
        }
    }

    /// Takes the best weapon of all kinds into the hand, and the next ones onto the back and the belt.
    fn take_weapons(&mut self, judge: &(impl Judge + ?Sized)) {
        use WeaponKind::{
            Bow, Dagger, Grenade, Gun, Mace, Mine, OneHandAxe, OneHandSword, Staff, TwoHandAxe, TwoHandSword,
        };
        /// The kinds that are looked at. Fists and what is thrown are not.
        const KINDS: [WeaponKind; 9] =
            [OneHandSword, Dagger, OneHandAxe, Mace, TwoHandSword, TwoHandAxe, Bow, Staff, Gun];
        debug_assert!(!KINDS.contains(&Grenade) && !KINDS.contains(&Mine));

        let forms = self.forms();
        let (inventory, race) = (&*self.inventory, self.wearer.race);
        let best = KINDS.map(|kind| best_weapon(inventory, race, Some(kind), true, judge, forms));
        // One sees only one of the two kinds for both hands.
        let score = |kind: WeaponKind| {
            let place = KINDS.iter().position(|other| *other == kind);
            place.and_then(|place| best[place]).map(|best| best.score)
        };
        let worse = match (score(TwoHandSword), score(TwoHandAxe)) {
            (Some(sword), Some(axe)) => Some(if sword > axe { TwoHandAxe } else { TwoHandSword }),
            _ => None,
        };
        let others = KINDS.iter().zip(best).filter(|(kind, _)| Some(**kind) != worse).filter_map(|(_, best)| best);
        let mut others: Vec<Choice> = others.collect();
        others.sort_by(|one, other| other.score.total_cmp(&one.score));
        let limit = if self.wearer.wears_weapons { self.wearer.shown_weapons.into() } else { 1 };
        let mut left: usize = limit;
        let mut has_one = false;
        for Choice { weapon, .. } in others {
            if left == 0 {
                break;
            }
            if is_worn(self.inventory, weapon) {
                continue;
            }
            if weapon_kind(weapon, forms) == Some(Bow)
                && let Some(ammo) = best_ammo(self.inventory, forms)
            {
                let count = self.inventory.count(ammo);
                self.add_worn(Worn { object: ammo, count, place: Place::MAIN, is_forced: false }, None);
            }
            let count = self.inventory.count(weapon);
            if has_one {
                self.add_worn(Worn { object: weapon, count, place: Place::MAIN, is_forced: false }, None);
            } else {
                let stack = best.iter().flatten().find(|best| best.weapon == weapon).map_or(0, |best| best.stack);
                self.put_on(&PutOn { count, ..PutOn::new(weapon, stack) });
                has_one = true;
                if self.wearer.is_player() {
                    break;
                }
            }
            left -= 1;
        }
    }

    /// Puts on again what was taken off only for now, such as before somebody got into power armor.
    pub fn wear_again(&mut self) {
        let held = self.inventory.take_to_wear_again();
        let objects: Vec<(FormId, usize)> = held
            .into_iter()
            .filter_map(|(kind, stack)| Some((self.inventory.held().get(kind)?.object(), stack)))
            .collect();
        for (object, stack) in objects {
            self.toggle(super::Toggle { object, stack, slot: None, can_take_off: true, is_forced: false });
        }
    }

    /// Puts something on because a script or the console wants it. Who has none gets one. If it is on already, this only
    /// says whether it can be taken off.
    pub fn obey_script(&mut self, object: FormId, is_fixed: bool, is_heard: bool) {
        let forms = self.forms();
        let found = self.inventory.get(object).map(|held| (held.count(), is_worn(self.inventory, object)));
        let mut count = 1;
        match found {
            Some((_, true)) => {
                self.inventory.set_fixed(object, is_fixed, forms);
                return;
            }
            // As in the original, only two bytes of the number are kept.
            Some((all, false)) if forms.ammo.get(object).is_some() => count = u32::from(all as u16),
            Some(_) => {}
            None => {
                let one = crate::inventory::moving::Delivery::new(object, 1);
                self.inventory.receive(self.wearer.holder, one, self.exchange);
            }
        }
        let on = PutOn { count, may_wait: true, is_forced: is_fixed, is_heard, is_fixed, ..PutOn::new(object, 0) };
        self.put_on(&on);
        if is_heard && self.wearer.is_player() {
            self.tell(Deed::SaidPutOn(object));
        }
    }
}

/// What somebody would eat first: the first food that they have.
pub fn first_food(inventory: &Inventory, forms: &Forms) -> Option<FormId> {
    let is_food = |object| {
        let chem = forms.ingestibles.get(object).map(|form| MagicItem::new(&form.data, forms));
        let item = chem.or_else(|| Some(MagicItem::new(&forms.ingredients.get(object)?.data, forms)));
        item.is_some_and(|item| item.is_food())
    };
    inventory.held().iter().map(Held::object).find(|object| is_food(*object))
}

/// The link from a stack to the particulars that make it what it is.
pub fn particulars_of<'a>(inventory: &'a Inventory, choice: &Choice) -> Option<&'a Particulars> {
    Some(&inventory.get(choice.weapon)?.stacks().get(choice.stack)?.particulars)
}

/// The weapon that somebody of a race fights with if they have no other, or that of everybody.
pub fn unarmed(race: &Race, usual: Option<Link<f4_forms::equipment::Weapon>>) -> Option<FormId> {
    race.unarmed.or(usual).map(|weapon| weapon.id)
}
