//! One thing that somebody can use in a fight.

use f4_core::settings::settings;
use f4_forms::{
    Any, Forms, Link,
    body::slots::base_slots,
    combat::EquipSlot,
    equipment::{Ammo, WeaponKind},
};

use super::{
    Object, Rules, Wielder,
    magic::Magic,
    rating::{gun_score, melee_score, spell_factor},
    slots::{Hands, Place, Slots},
};
use crate::combat::{formulas::Range, magic::Arms};

/// What something is good for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    /// Hurts the target.
    Offensive,
    /// Heals.
    Restore,
    /// Makes its owner stronger for a while.
    Buff,
    /// Protects.
    Defensive,
    /// Changes the fight for a long time.
    Tactical,
    /// Helps for a moment, as grenades do.
    Support,
    /// Anything else, such as blocking with a weapon.
    Misc,
}

impl Category {
    /// All of them, in the order of saves.
    pub const ALL: [Self; 7] =
        [Self::Offensive, Self::Restore, Self::Buff, Self::Defensive, Self::Tactical, Self::Support, Self::Misc];
}

/// What kind of thing it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Kind {
    /// Fists, and everything to strike with.
    Melee = 1,
    /// Shoots, or is thrown.
    Ranged = 2,
    /// Protects while it is held up.
    Block = 3,
    /// A spell.
    Spell = 4,
    /// A staff.
    Staff = 6,
    /// A potion, or a drug.
    Potion = 7,
    /// A scroll.
    Scroll = 8,
    /// Makes light.
    Torch = 9,
}

impl Kind {
    const ALL: [Self; 8] =
        [Self::Melee, Self::Ranged, Self::Block, Self::Spell, Self::Staff, Self::Potion, Self::Scroll, Self::Torch];

    pub(super) fn from_number(number: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| *kind as u32 == number)
    }
}

/// Something that reaches as far as an arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hand {
    /// Strikes.
    Weapon,
    /// A shield.
    Shield,
    /// Nothing: whoever has only one weapon can block with it.
    WeaponBlock,
    /// A torch.
    Torch,
}

/// How a shot leaves the hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shot {
    /// From a gun or a bow.
    Fired,
    /// It is thrown, and hurts whom it hits.
    Thrown,
    /// It is thrown, and explodes after a while.
    Grenade,
}

/// A weapon that hurts from afar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gun {
    /// How it is used.
    pub shot: Shot,
    /// Its bullets.
    pub ammo: Option<Link<Ammo>>,
    /// How near and how far away the target can be.
    pub range: Range,
    /// At which distance it works best.
    pub optimal: f32,
}

/// What an item does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Use {
    /// It is used within reach of an arm, and reaches so far.
    Near(Hand, f32),
    /// It shoots, or is thrown.
    Far(Gun),
    /// It works by magic.
    Magic(Magic),
}

/// Something that somebody can use in a fight, in one of the places where they can hold it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    /// What it is. Nothing if a save had something that does not exist any more.
    pub object: Option<Object>,
    /// How good it is, in general. Nobody uses what has none.
    pub score: f32,
    /// Where it is held.
    pub place: Place,
    /// What it does.
    pub usage: Use,
    /// What it is good for.
    pub category: Category,
    /// What it counts as in the first and in the second base slot that it is in. Nothing if it has no use there.
    pub roles: [Option<Kind>; 2],
}

settings! {
    /// How far from a target somebody is when they take something into their hands.
    pub struct EquipRanges {
        /// Beyond the reach of weapons to strike with.
        melee: f32 = Game("fCombatInventoryMeleeEquipRange", 256.0),
        /// Beyond the range of grenades.
        grenade: f32 = Game("fCombatInventoryGrenadeEquipRange", 512.0),
        /// Beyond the range of what is thrown.
        thrown: f32 = Game("fCombatInventoryThrownEquipRange", 512.0),
        /// Beyond the reach of shields.
        shield: f32 = Game("fCombatInventoryShieldEquipRange", 256.0),
        /// Beyond the reach of torches.
        torch: f32 = Game("fCombatInventoryTorchEquipRange", 256.0),
    }

    /// How long somebody keeps something in their hands at least, in seconds.
    pub struct EquipTimes {
        /// Anything else.
        others: f32 = Game("fCombatInventoryMinEquipTimeDefault", 0.0),
        /// A weapon.
        weapon: f32 = Game("fCombatInventoryMinEquipTimeWeapon", 5.0),
        /// A shield.
        block: f32 = Game("fCombatInventoryMinEquipTimeBlock", 5.0),
        /// A spell.
        magic: f32 = Game("fCombatInventoryMinEquipTimeMagic", 3.0),
        /// A staff.
        staff: f32 = Game("fCombatInventoryMinEquipTimeStaff", 5.0),
        /// A torch.
        torch: f32 = Game("fCombatInventoryMinEquipTimeTorch", 5.0),
    }

    /// At which distance things work best.
    pub struct OptimalRanges {
        /// Which part of the range that is.
        part: f32 = Game("fCombatInventoryOptimalRangePercent", 0.5),
        /// The part of its damage that a gun should still do there.
        damage: f32 = Game("fCombatInventoryOptimalWeaponRangeDamagePercent", 0.75),
        /// The greatest for guns.
        most: f32 = Game("fCombatInventoryOptimalWeaponRangeMax", 3072.0),
        /// The greatest for guns with a scope.
        most_with_scope: f32 = Game("fCombatInventoryOptimalWeaponRangeScopeMax", 4096.0),
    }
}

impl EquipTimes {
    /// How long somebody keeps such a thing at least.
    pub fn of(&self, kind: Kind) -> f32 {
        match kind {
            Kind::Melee | Kind::Ranged => self.weapon,
            Kind::Block => self.block,
            Kind::Spell => self.magic,
            Kind::Staff => self.staff,
            Kind::Torch => self.torch,
            Kind::Potion | Kind::Scroll => self.others,
        }
    }
}

impl OptimalRanges {
    fn within(&self, range: Range) -> f32 {
        (range.max - range.min) * self.part + range.min
    }

    /// The best distance for a gun that reaches over `range`. Its damage falls off between the two distances `falloff`,
    /// to the part `left` of it.
    pub fn of_gun(&self, range: Range, falloff: [f32; 2], left: f32, has_scope: bool) -> f32 {
        let [full, least] = falloff;
        let by_damage = if left >= 1.0 {
            least
        } else {
            let way = (self.damage - left) / (1.0 - left);
            let way = if way > 0.0 { way } else { 0.0 };
            (least - full) * (1.0 - way) + full
        };
        let most = if has_scope { self.most_with_scope } else { self.most };
        let by_damage = if by_damage >= most { most } else { by_damage };
        let by_range = self.within(range);
        if by_range >= by_damage { by_damage } else { by_range }
    }
}

impl Use {
    /// The kind of thing that does this.
    pub fn kind(&self) -> Kind {
        match self {
            Self::Near(Hand::Weapon, _) => Kind::Melee,
            Self::Near(Hand::Shield | Hand::WeaponBlock, _) => Kind::Block,
            Self::Near(Hand::Torch, _) => Kind::Torch,
            Self::Far(_) => Kind::Ranged,
            Self::Magic(magic) => magic.vessel.kind(),
        }
    }
}

impl Item {
    /// Something that is not held anywhere yet. Its category and its roles follow once it is.
    pub(super) fn new(object: Object, score: f32, usage: Use) -> Self {
        Self {
            object: Some(object),
            score,
            place: Place::default(),
            usage,
            category: Category::Offensive,
            roles: [None; 2],
        }
    }

    /// The same in a place, as what it is good for there.
    pub(super) fn held_at(self, place: Place, hands: &Hands<'_>, wielder: &impl Wielder, rules: &Rules) -> Self {
        let category = self.find_category(wielder, rules);
        let roles = [0, 1].map(|hand| self.find_role(hand, &place, hands, wielder));
        Self { place, category, roles, ..self }
    }

    fn find_category(&self, wielder: &impl Wielder, rules: &Rules) -> Category {
        match &self.usage {
            Use::Near(Hand::Shield | Hand::Torch, _) => Category::Defensive,
            Use::Near(Hand::WeaponBlock, _) => Category::Misc,
            Use::Far(Gun { shot: Shot::Grenade, .. }) => Category::Support,
            Use::Near(Hand::Weapon, _) | Use::Far(_) => {
                let is_second = self.object.is_some_and(|object| wielder.is_secondary(object));
                if is_second { Category::Support } else { Category::Offensive }
            }
            Use::Magic(magic) => {
                let lasts = self.object.is_some_and(|object| wielder.lasts_for_good(object, magic));
                magic.category(lasts, &rules.durations)
            }
        }
    }

    fn find_role(&self, hand: usize, place: &Place, hands: &Hands<'_>, wielder: &impl Wielder) -> Option<Kind> {
        let kind = self.usage.kind();
        let object = self.object?;
        match (&self.usage, hand) {
            (Use::Near(Hand::Weapon, _), 0) => Some(Kind::Melee),
            (Use::Near(Hand::Weapon, _), _) => can_block(object, wielder).then_some(Kind::Block),
            (Use::Near(..), _) => Some(Kind::Block),
            (Use::Far(_), 0) => Some(Kind::Ranged),
            // The other hand strikes with the gun.
            (Use::Far(_), _) => Some(Kind::Melee),
            (Use::Magic(_), 0) => Some(kind),
            (Use::Magic(_), _) => place.slot.is_some_and(|slot| !hands.needs_all(slot)).then_some(kind),
        }
    }

    /// What it counts as in a slot: that in which it is held, or a base slot that this one is made of.
    pub fn role_in(&self, slot: Link<EquipSlot>, forms: &Forms) -> Option<Kind> {
        let own = self.place.slot?;
        let place = if own == slot { 0 } else { base_slots(own, forms).iter().position(|&base| base == slot)? };
        *self.roles.get(place)?
    }

    /// The kind of thing that it is.
    pub fn kind(&self) -> Kind {
        self.usage.kind()
    }

    /// Its bullets.
    pub fn ammo(&self) -> Option<Link<Ammo>> {
        if let Use::Far(gun) = &self.usage { gun.ammo } else { None }
    }

    /// How near the target can be.
    pub fn min_range(&self) -> f32 {
        match &self.usage {
            Use::Near(..) => 0.0,
            Use::Far(gun) => gun.range.min,
            Use::Magic(magic) => magic.range.min,
        }
    }

    /// How far away the target can be.
    pub fn max_range(&self) -> f32 {
        match &self.usage {
            Use::Near(_, reach) => *reach,
            Use::Far(gun) => gun.range.max,
            Use::Magic(magic) => magic.range.max,
        }
    }

    /// At which distance it works best.
    pub fn optimal_range(&self, settings: &OptimalRanges) -> f32 {
        match &self.usage {
            Use::Near(_, reach) => settings.part * reach,
            Use::Far(gun) => gun.optimal,
            Use::Magic(magic) => settings.within(magic.range),
        }
    }

    /// From which distance on somebody takes it into their hands.
    pub fn equip_range(&self, settings: &EquipRanges) -> f32 {
        let range = self.max_range();
        match &self.usage {
            Use::Near(Hand::Weapon, _) => settings.melee + range,
            Use::Near(Hand::Shield | Hand::WeaponBlock, _) => settings.shield + range,
            Use::Near(Hand::Torch, _) => settings.torch + range,
            Use::Far(Gun { shot: Shot::Fired, .. }) => range,
            Use::Far(Gun { shot: Shot::Thrown, .. }) => settings.thrown + range,
            Use::Far(Gun { shot: Shot::Grenade, .. }) => settings.grenade + range,
            Use::Magic(_) => {
                if range > 0.0 {
                    range
                } else {
                    f32::MAX
                }
            }
        }
    }

    /// Whether everything that belongs to it still exists. Otherwise, loading leaves it out.
    ///
    /// As in the original, that is not so for what is thrown, as it has no bullets. Fighters find it again as soon as
    /// something changes in what they have.
    pub fn is_whole(&self) -> bool {
        self.object.is_some()
            && match &self.usage {
                Use::Near(..) => true,
                Use::Far(gun) => gun.ammo.is_some(),
                Use::Magic(magic) => magic.effect.is_some(),
            }
    }

    /// Whether the slots that it takes are still good for something, and `healthy` says which are.
    pub(super) fn fits(&self, hands: &Hands<'_>, healthy: Slots) -> bool {
        hands.can_hold(&self.place, healthy)
    }

    /// How good it is now.
    pub fn rate(&self, hands: &Hands<'_>, wielder: &impl Wielder, rules: &Rules) -> f32 {
        let Some(object) = self.object else { return self.score };
        match &self.usage {
            Use::Near(Hand::Weapon, _) => {
                // A second weapon is a little worse than the same in the main hand.
                let is_second =
                    self.place.slot.is_some_and(|slot| hands.is_base(slot)) && self.place.slot != wielder.main_slot();
                let penalty = if is_second { rules.rating.second_hand_penalty } else { 0.0 };
                melee_score(object, wielder, rules) - penalty
            }
            Use::Near(Hand::Shield, _) => wielder.armor_rating(object).into(),
            Use::Near(Hand::WeaponBlock, _) => self.score,
            Use::Near(Hand::Torch, _) => torch_score(wielder),
            Use::Far(gun) => gun_score(object, gun.ammo, gun.range.max, wielder, rules),
            Use::Magic(magic) => match wielder.appraise(object) {
                Some(appraisal) => {
                    spell_factor(magic.vessel, magic.range.max, &wielder.style(), &rules.rating) * appraisal.worth
                }
                None => -1.0,
            },
        }
    }

    /// Whether somebody should use it at this moment. `chosen` is what they have chosen for their main hand, and `arms`
    /// gives what they know of their weapons.
    pub fn is_called_for(&self, chosen: Option<&Self>, arms: impl FnOnce() -> Arms, wielder: &impl Wielder) -> bool {
        match (&self.usage, self.object) {
            (Use::Magic(_), Some(_)) => wielder.should_cast(self, &arms()),
            _ if wielder.is_fleeing() => false,
            (Use::Near(Hand::WeaponBlock, _), _) => {
                // Only if the other hand has something to block with.
                let weapon = chosen.filter(|item| item.kind() == Kind::Melee).and_then(|item| item.object);
                weapon.and_then(|weapon| wielder.weapon(weapon)).is_some_and(|weapon| {
                    !matches!(weapon.stats.kind, Some(WeaponKind::HandToHand | WeaponKind::Dagger))
                })
            }
            (Use::Near(Hand::Torch, _), _) => {
                let held = self.place.slot.and_then(|slot| wielder.held_in(slot));
                held == self.object || wielder.is_dark()
            }
            _ => true,
        }
    }

    /// Whether somebody is in the middle of something with it, so that they cannot put it away.
    pub fn is_busy(&self, wielder: &impl Wielder) -> bool {
        let attacks = || self.place.slot.is_some_and(|slot| wielder.is_attacking_with(slot));
        match &self.usage {
            Use::Near(Hand::Weapon, _) | Use::Far(Gun { shot: Shot::Fired, .. }) => attacks() || wielder.is_blocking(),
            Use::Far(Gun { shot: Shot::Thrown | Shot::Grenade, .. }) => attacks(),
            Use::Near(Hand::Shield | Hand::WeaponBlock | Hand::Torch, _) => {
                wielder.is_bashing() || wielder.is_blocking()
            }
            Use::Magic(magic) => {
                magic.vessel.kind() != Kind::Potion && self.place.slot.is_some_and(|slot| wielder.is_casting_with(slot))
            }
        }
    }

    /// The form that it is.
    pub fn form(&self) -> Option<Link<Any>> {
        self.object.map(|object| object.form)
    }
}

/// Whether a weapon to strike with can block as well. Fists need a label for it.
fn can_block(object: Object, wielder: &impl Wielder) -> bool {
    wielder.weapon(object).is_some_and(|weapon| {
        let has_label = |label| weapon.additions.keywords.as_slice().contains(&label);
        weapon.stats.kind != Some(WeaponKind::HandToHand) || wielder.blocking_fists().is_some_and(has_label)
    })
}

/// How good a torch is for somebody: it depends on how well they block.
pub(super) fn torch_score(wielder: &impl Wielder) -> f32 {
    const PART: f32 = 0.01;
    wielder.blocking_skill() * PART
}
