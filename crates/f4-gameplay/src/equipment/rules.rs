//! What somebody may put on.

use f4_forms::{
    FormId, Forms, Link,
    equipment::{Armor, Weapon, WeaponKind},
    instance::Assembly,
    keyword::Keyword,
    race::Race,
};

use super::{Body, Dressing, made_weapon};
use crate::inventory::{Marks, Stack, worth::Carried};

/// Why something cannot be put on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstacle {
    /// It is no longer there, or is for somebody else, as a repair kit is for robots.
    Useless,
    /// It is a loose part.
    IsLoosePart,
    /// It is a piece of power armor, and they are not in power armor.
    NeedsPowerArmor,
    /// They are in power armor.
    IsInPowerArmor,
    /// It has a label that says that the player cannot put it on.
    NotForPlayer,
    /// It is broken.
    IsBroken,
    /// Whoever wears it cannot take it off.
    IsFixed,
}

/// The flag of races that only use what is not for the player.
const USES_OWN_WEAPONS: u32 = 1 << 22;
/// The flag of a weapon that only the player uses.
const ONLY_FOR_PLAYER: u32 = 1 << 0;

/// Whether somebody can use a weapon. `is_had` says that they already have it, and `has_animations` whether their race
/// has animations for it, or has none at all for weapons.
pub fn can_use_weapon(
    weapon: (FormId, Option<&Assembly>),
    is_had: bool,
    race: &Race,
    has_animations: impl FnOnce() -> bool,
    forms: &Forms,
) -> bool {
    let Some(made) = made_weapon(weapon.0, weapon.1, forms) else { return false };
    let is_playable = made.stats.flags & Weapon::IS_NOT_PLAYABLE == 0;
    if made.stats.flags & ONLY_FOR_PLAYER != 0
        || (!is_had && !is_playable)
        || (is_playable && race.numbers.flags & USES_OWN_WEAPONS != 0)
    {
        return false;
    }
    let kind = made.form.data.stats.kind;
    let is_unarmed = race.unarmed.is_some_and(|own| own.id == weapon.0) && super::is_changed(weapon.1).is_none();
    if !kind.is_some_and(|kind| race.can_use(kind)) && !is_unarmed {
        return false;
    }
    matches!(kind, Some(WeaponKind::Grenade | WeaponKind::Mine)) || has_animations()
}

impl<B: Body> Dressing<'_, '_, B> {
    /// What keeps somebody from putting on something from a stack. What is asked last counts, so that in power armor,
    /// armor for the head under the helmet can be put on even if it is broken.
    pub fn obstacle(&self, object: FormId, stack: usize) -> Option<Obstacle> {
        let forms = self.forms();
        let found = self.inventory.get(object).and_then(|held| held.stacks().get(stack));
        let (Some(stack), Some(thing)) = (found, Carried::find(forms, object)) else { return Some(Obstacle::Useless) };
        if matches!(thing, Carried::Ammo(_)) {
            return Some(Obstacle::Useless);
        }
        let has = |label: Option<Link<Keyword>>| label.is_some_and(|label| has_label(stack, thing, label, forms));
        let own = if stack.marks.contains(Marks::IS_FIXED) {
            Some(Obstacle::IsFixed)
        } else if stack.particulars.item.health().is_some_and(|health| health <= 0.0) {
            Some(Obstacle::IsBroken)
        } else if self.wearer.is_player() && has(self.special.not_for_player) {
            Some(Obstacle::NotForPlayer)
        } else {
            None
        };
        let is_inside = self.wearer.is_in_power_armor;
        match thing {
            Carried::Armor(armor) => match (is_inside, has(self.special.power_armor)) {
                (false, true) => Some(Obstacle::NeedsPowerArmor),
                (true, false) if self.is_for_head(&armor.data) => None,
                (true, false) => Some(Obstacle::IsInPowerArmor),
                (false, false) | (true, true) => own,
            },
            Carried::Misc(item) if item.flags & IS_LOOSE_PART != 0 => Some(Obstacle::IsLoosePart),
            Carried::Weapon(weapon) => match weapon.data.stats.kind {
                None | Some(WeaponKind::HandToHand) if is_inside => Some(Obstacle::IsInPowerArmor),
                _ => own,
            },
            Carried::Ingestible(_) if self.is_wrong_medicine(object) => Some(Obstacle::Useless),
            _ => own,
        }
    }

    /// Whether armor only covers the head.
    fn is_for_head(&self, armor: &Armor) -> bool {
        /// The number of the head among the parts of the body.
        const HEAD: u8 = 1;
        let forms = self.forms();
        let parts = self.wearer.race.parts(forms).map(|parts| &parts.data);
        let condition = parts.and_then(|parts| parts.part(HEAD)?.numbers.actor_value);
        let race = armor.race.and_then(|race| forms.get(race));
        let (Some(head), Some(race)) = (condition, race) else { return false };
        let covered = (0..32_usize).filter(|part| armor.body_parts & 1 << part != 0);
        let mut values = covered.filter_map(|part| race.data.part_values.get(part).copied().flatten()).peekable();
        values.peek().is_some() && values.all(|value| value == head)
    }

    /// Whether something heals, but not them: stimpaks are for people, and repair kits for robots.
    fn is_wrong_medicine(&self, object: FormId) -> bool {
        let is = |form: Option<Link<_>>| form.is_some_and(|form| form.id == object);
        if is(self.special.stimpak) {
            !self.wearer.is_player() && !self.wearer.takes_stimpaks
        } else {
            is(self.special.repair_kit) && !self.wearer.is_robot
        }
    }
}

/// The flag of the record of a loose part.
const IS_LOOSE_PART: u32 = 1 << 7;

fn has_label(stack: &Stack, thing: Carried<'_>, label: Link<Keyword>, forms: &Forms) -> bool {
    let own = &stack.particulars;
    own.aliases.iter().any(|alias| alias.gives_label(label, forms))
        || thing.labels(own.assembly.as_ref(), forms).contains(&label)
}
