//! Which things the menu of a container shows.

use f4_forms::Forms;

use crate::items::{KnownForms, Object, Thing, card::is_thrown, list::is_listed};

/// What the menu is open for, with the numbers that movies have for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// To take from a container or from somebody dead.
    #[default]
    Loot,
    /// To take from a container of somebody else.
    Steal,
    /// To take from the pockets of somebody who lives.
    Pickpocket,
    /// To trade things with a companion.
    Companion,
    /// To put power armor together.
    PowerArmor,
    /// To load a Junk Jet with things.
    JunkJet,
    /// To use the things of a workbench.
    Workbench,
    /// To load a Syringer with drugs.
    Syringer,
    /// To take power armor of somebody else apart.
    StealPowerArmor,
}

impl Mode {
    /// Whether whoever has the things does not want them to be taken.
    pub fn is_theft(self) -> bool {
        match self {
            Self::Steal | Self::Pickpocket | Self::StealPowerArmor => true,
            Self::Loot | Self::Companion | Self::PowerArmor | Self::JunkJet | Self::Workbench | Self::Syringer => false,
        }
    }

    /// What a container is really opened for, if this is what somebody wants.
    ///
    /// Taking things is stealing if the container belongs to somebody else, unless its owner does not mind
    /// (`is_no_crime`). The dead do not mind either.
    #[must_use]
    pub fn for_container(self, is_actor: bool, is_own: bool, is_no_crime: bool) -> Self {
        if self == Self::Loot && !is_actor && !is_own && !is_no_crime { Self::Steal } else { self }
    }
}

/// One of the two lists of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// What the player has.
    Player,
    /// What the container has, or whoever it is.
    Container,
}

/// What decides about the clothes of a companion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Companion {
    /// The place for clothes on the body of the race, a bit as in `Armor::body_parts`.
    pub body_part: u32,
    /// Whether the player can take clothes off: `ShowWornItemsKeyword_DO`.
    pub shows_worn: bool,
}

/// Whether the player is allowed to see and take things.
pub struct Access<'a> {
    /// What the menu is open for.
    pub mode: Mode,
    /// In which list the things are.
    pub side: Side,
    /// Whether the player is in jail.
    pub is_in_jail: bool,
    /// Whether somebody is aware of the player, who wants to steal.
    pub is_detected: bool,
    /// Whose things they are, if that is an actor and not the player.
    pub companion: Option<Companion>,
    /// Whether perks let the player take something worn out of pockets.
    pub can_steal_worn: &'a dyn Fn(&Thing<'_>) -> bool,
    /// Whether two stacks of one kind look the same.
    pub looks_same: &'a dyn Fn(&Thing<'_>, &Thing<'_>) -> bool,
    /// The labels that decide.
    pub known: &'a KnownForms,
    /// All forms.
    pub forms: &'a Forms,
}

impl Access<'_> {
    /// Whether a list shows a stack, which is one of `things`.
    pub fn shows(&self, thing: &Thing<'_>, things: &[Thing<'_>]) -> bool {
        let object = thing.object;
        // Caps have a place of their own, and keys stay with the player.
        let is_listed = if object.is_money() || matches!(object, Object::Key(_)) {
            self.side == Side::Container
        } else {
            is_listed(thing, self.is_in_jail, self.known, self.forms)
        };
        is_listed && self.fits(thing, things) && (!self.mode.is_theft() || self.can_be_stolen(thing))
    }

    /// Whether the menu is for such things.
    fn fits(&self, thing: &Thing<'_>, things: &[Thing<'_>]) -> bool {
        let object = thing.object;
        let has = |label: Option<_>| label.is_some_and(|label| object.labels().contains(&label));
        let of_same_kind = || things.iter().filter(|other| other.object.id() == object.id());
        match self.mode {
            Mode::PowerArmor | Mode::StealPowerArmor => match object {
                Object::Armor(_) => thing.has_label(self.known.power_armor, self.forms),
                Object::Ammo(_) | Object::Ingestible(_) | Object::Misc(_) => has(self.known.battery),
                _ => false,
            },
            Mode::Syringer => {
                matches!(object, Object::Ingestible(_))
                    && has(self.known.syringer_ammo)
                    && !of_same_kind().any(|other| other.has_reference)
            }
            Mode::JunkJet => {
                !object.components().is_empty()
                    && !has(self.known.not_junk_jet_ammo)
                    && !of_same_kind().any(|other| other.has_reference)
                    && !thing.is_needed_by_quest
            }
            Mode::Companion => !thing.is_needed_by_quest && !self.keeps_on(thing, of_same_kind()),
            Mode::Loot | Mode::Steal | Mode::Pickpocket | Mode::Workbench => true,
        }
    }

    /// Whether a companion wears this on the body, and would be naked without it.
    fn keeps_on<'a, 'b: 'a>(&self, thing: &Thing<'_>, of_same_kind: impl Iterator<Item = &'a Thing<'b>>) -> bool {
        let (Some(companion), Object::Armor(armor)) = (self.companion, thing.object) else { return false };
        let mut of_same_kind = of_same_kind;
        let is_worn = of_same_kind
            .find(|other| other.is_worn())
            .is_some_and(|worn| worn.stack == thing.stack || (self.looks_same)(worn, thing));
        is_worn && !companion.shows_worn && armor.data.body_parts & companion.body_part != 0
    }

    fn can_be_stolen(&self, thing: &Thing<'_>) -> bool {
        let is_worn = self.side == Side::Container && thing.is_worn();
        !thing.is_safe_from_thieves && (!is_worn || !self.is_detected && (self.can_steal_worn)(thing))
    }
}

/// Whether it is a grenade or a mine that explodes, as all real ones do.
pub fn is_explosive(object: Object<'_>, forms: &Forms) -> bool {
    let Object::Weapon(weapon) = object else { return false };
    let own = weapon.data.shooting.and_then(|shooting| shooting.projectile);
    let of_ammo = || forms.get(weapon.data.stats.ammo?)?.data.projectile;
    let projectile = own.and_then(|own| forms.get(own)).or_else(|| forms.get(of_ammo()?));
    is_thrown(object) && projectile.is_some_and(|projectile| projectile.data.explosion.is_some())
}
