//! Kinds of objects that packages are about, such as any bed or any food.

use f4_forms::{FormId, Forms, activator::Furniture, equipment::WeaponKind, magic::Delivery};

/// A kind of objects, by its number in [`PlaceChoice::Kind`](f4_forms::package::PlaceChoice::Kind) and
/// [`TargetChoice::Kind`](f4_forms::package::TargetChoice::Kind).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum ObjectKind {
    Activator,
    Armor,
    Book,
    Container,
    Door,
    Ingredient,
    Light,
    Misc,
    /// Plants and the like from which one can take something.
    Flora,
    Furniture,
    Weapon,
    Ammo,
    Key,
    Ingestible,
    Food,
    /// Armor that does not protect.
    Clothing,
    /// Armor, clothing, weapons and ammunition.
    Equipment,
    /// Nothing is of this kind.
    NoWeapon,
    MeleeWeapon,
    RangedWeapon,
    Spell,
    /// Spells that fly at somebody.
    RangedSpell,
    TouchSpell,
    /// Spells for who casts them.
    SelfSpell,
    Person,
    Bed,
    Chair,
    /// The game has none.
    Shout,
    /// What people look at.
    LookMarker,
}

/// What a form is for a package.
enum Object {
    /// Only of this kind.
    Plain(ObjectKind),
    LookMarker,
    Activator {
        is_look_marker: bool,
    },
    Armor {
        protects: bool,
    },
    Weapon(Option<WeaponKind>),
    Ingestible {
        kind: ObjectKind,
        is_food: bool,
    },
    Furniture {
        is_bed: bool,
        is_chair: bool,
    },
    Spell(Option<Delivery>),
}

impl ObjectKind {
    /// All of them, in the order of their numbers in the game, which begin with 1.
    pub const ALL: [Self; 29] = [
        Self::Activator,
        Self::Armor,
        Self::Book,
        Self::Container,
        Self::Door,
        Self::Ingredient,
        Self::Light,
        Self::Misc,
        Self::Flora,
        Self::Furniture,
        Self::Weapon,
        Self::Ammo,
        Self::Key,
        Self::Ingestible,
        Self::Food,
        Self::Clothing,
        Self::Equipment,
        Self::NoWeapon,
        Self::MeleeWeapon,
        Self::RangedWeapon,
        Self::Spell,
        Self::RangedSpell,
        Self::TouchSpell,
        Self::SelfSpell,
        Self::Person,
        Self::Bed,
        Self::Chair,
        Self::Shout,
        Self::LookMarker,
    ];

    /// The one with this number, if the game knows it.
    pub fn from_number(number: u32) -> Option<Self> {
        Self::ALL.get(usize::try_from(number).ok()?.checked_sub(1)?).copied()
    }

    /// Its number in the game.
    pub const fn number(self) -> u32 {
        self as u32 + 1
    }

    /// The kind that describes an object best, if there is one.
    ///
    /// Clothing counts as armor, and beds and chairs as furniture.
    pub fn of(forms: &Forms, object: FormId) -> Option<Self> {
        Some(match Object::find(forms, object)? {
            Object::Plain(kind) => kind,
            Object::LookMarker => return None,
            Object::Activator { .. } => Self::Activator,
            Object::Armor { .. } => Self::Armor,
            Object::Weapon(kind) if is_melee(kind) => Self::MeleeWeapon,
            Object::Weapon(kind) if is_ranged(kind) => Self::RangedWeapon,
            // Grenades and mines.
            Object::Weapon(_) => Self::Weapon,
            Object::Ingestible { is_food: true, .. } => Self::Food,
            Object::Ingestible { kind, .. } => kind,
            Object::Furniture { .. } => Self::Furniture,
            Object::Spell(_) => Self::Spell,
        })
    }

    /// Whether an object is of this kind. One can be of several.
    pub fn has(self, forms: &Forms, object: FormId) -> bool {
        let Some(object) = Object::find(forms, object) else { return false };
        match object {
            Object::Plain(kind) => self == kind || self == Self::Equipment && kind == Self::Ammo,
            Object::LookMarker => self == Self::LookMarker,
            Object::Activator { is_look_marker } => {
                self == Self::Activator || self == Self::LookMarker && is_look_marker
            }
            Object::Armor { protects } => match self {
                Self::Armor => protects,
                Self::Clothing => !protects,
                _ => self == Self::Equipment,
            },
            Object::Weapon(kind) => match self {
                Self::Weapon | Self::Equipment => true,
                Self::RangedWeapon => is_ranged(kind),
                Self::MeleeWeapon => is_melee(kind),
                _ => false,
            },
            Object::Ingestible { kind, is_food } => self == kind || self == Self::Food && is_food,
            Object::Furniture { is_bed, is_chair } => match self {
                Self::Furniture => true,
                Self::Bed => is_bed,
                Self::Chair => is_chair,
                _ => false,
            },
            Object::Spell(delivery) => match self {
                Self::Spell => true,
                Self::RangedSpell => delivery == Some(Delivery::Aimed),
                Self::TouchSpell => delivery == Some(Delivery::Touched),
                Self::SelfSpell => delivery == Some(Delivery::Caster),
                _ => false,
            },
        }
    }
}

impl Object {
    /// The flag of records of activators and statics that people look at.
    const IS_LOOK_MARKER: u32 = 1 << 10;
    /// The flags of furniture with places to sit and to lie. The others are in [`Furniture`].
    const HAS_CHAIR: u32 = 1 << 30;
    const HAS_BED: u32 = 1 << 31;
    /// The flags of food, and of poison, which is no food even if it says so.
    const IS_FOOD: u32 = 1 << 1;
    const IS_POISON: u32 = 1 << 17;

    /// What an object is, if packages can be about it.
    fn find(forms: &Forms, id: FormId) -> Option<Self> {
        Some(match &forms.type_of(id)?.0 {
            b"ACTI" => Self::Activator { is_look_marker: forms.activators.get(id)?.flags & Self::IS_LOOK_MARKER != 0 },
            b"STAT" if forms.statics.get(id)?.flags & Self::IS_LOOK_MARKER != 0 => Self::LookMarker,
            b"ARMO" => Self::Armor { protects: forms.armor.get(id)?.data.rating > 0 },
            b"WEAP" => Self::Weapon(forms.weapons.get(id)?.data.stats.kind),
            b"ALCH" => {
                let flags = forms.ingestibles.get(id)?.data.flags;
                let is_food = flags & Self::IS_FOOD != 0 && flags & Self::IS_POISON == 0;
                Self::Ingestible { kind: ObjectKind::Ingestible, is_food }
            }
            b"INGR" => {
                let is_food = forms.ingredients.get(id)?.data.flags & Self::IS_FOOD != 0;
                Self::Ingestible { kind: ObjectKind::Ingredient, is_food }
            }
            b"FURN" => Self::furniture(&forms.furniture.get(id)?.data),
            b"TERM" => Self::furniture(&forms.terminals.get(id)?.data.furniture),
            b"SPEL" => Self::Spell(forms.spells.get(id)?.data.delivery),
            b"TREE" => Self::Plain(forms.trees.get(id)?.data.product.map(|_| ObjectKind::Flora)?),
            b"FLOR" => Self::Plain(ObjectKind::Flora),
            b"BOOK" => Self::Plain(ObjectKind::Book),
            b"CONT" => Self::Plain(ObjectKind::Container),
            b"DOOR" => Self::Plain(ObjectKind::Door),
            b"LIGH" => Self::Plain(ObjectKind::Light),
            b"MISC" | b"COBJ" => Self::Plain(ObjectKind::Misc),
            b"AMMO" => Self::Plain(ObjectKind::Ammo),
            b"KEYM" => Self::Plain(ObjectKind::Key),
            b"NPC_" => Self::Plain(ObjectKind::Person),
            _ => return None,
        })
    }

    fn furniture(furniture: &Furniture) -> Self {
        Self::Furniture {
            is_bed: furniture.flags & Self::HAS_BED != 0,
            is_chair: furniture.flags & Self::HAS_CHAIR != 0,
        }
    }
}

/// Whether a weapon is for fighting close to the enemy.
fn is_melee(kind: Option<WeaponKind>) -> bool {
    match kind {
        Some(
            WeaponKind::HandToHand
            | WeaponKind::OneHandSword
            | WeaponKind::Dagger
            | WeaponKind::OneHandAxe
            | WeaponKind::Mace
            | WeaponKind::TwoHandSword
            | WeaponKind::TwoHandAxe,
        ) => true,
        Some(WeaponKind::Bow | WeaponKind::Staff | WeaponKind::Gun | WeaponKind::Grenade | WeaponKind::Mine) | None => {
            false
        }
    }
}

/// Whether a weapon shoots. Grenades and mines do not count.
fn is_ranged(kind: Option<WeaponKind>) -> bool {
    matches!(kind, Some(WeaponKind::Bow | WeaponKind::Staff | WeaponKind::Gun))
}

#[cfg(test)]
mod tests {
    use super::ObjectKind;

    #[test]
    fn numbers_are_those_of_the_game() {
        assert_eq!(ObjectKind::from_number(0), None);
        assert_eq!(ObjectKind::from_number(1), Some(ObjectKind::Activator));
        assert_eq!(ObjectKind::from_number(25), Some(ObjectKind::Person));
        for kind in ObjectKind::ALL {
            assert_eq!(ObjectKind::from_number(kind.number()), Some(kind));
        }
        assert_eq!(ObjectKind::from_number(29), Some(ObjectKind::LookMarker));
        assert_eq!(ObjectKind::from_number(30), None);
    }
}
