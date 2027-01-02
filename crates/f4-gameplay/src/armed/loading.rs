//! The rounds in a weapon: loading them, and what a shot takes.
//!
//! What is loaded still lies among the things that somebody has. A shot takes it from there, and the magazine only
//! counts how many more there can be without loading again.

use f4_ai::{combat::attacks::EquipIndex, life::Posture};
use f4_core::settings::settings;
use f4_forms::{
    FormId,
    equipment::{Weapon, WeaponKind, WeaponStats},
};

use super::{Action, Deed, Others, has, is_thrown, traits};
use crate::inventory::{Held, Inventory};

settings! {
    /// How the player loads.
    pub struct LoadingRules {
        /// How many seconds pass until an empty weapon with a scope is loaded by itself, so that one sees where the
        /// last shot went.
        scope_delay: f32 = Ini("fPlayerAutoReloadDelaySec:Controls", 0.66),
    }
}

/// What is loaded into a weapon that somebody holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Magazine {
    /// Which ammunition is held for it.
    pub ammo: Option<FormId>,
    /// How many rounds there are until one has to load again.
    pub rounds: u32,
}

/// The ammunition that somebody has for a weapon.
#[derive(Clone, Copy, Debug)]
pub struct Supply<'a> {
    /// Which one. For what one throws, it is the weapon itself.
    pub ammo: FormId,
    /// How many shots are in one thing of it, or 0 if each one is a round. Only cells for power armor and the like have
    /// more.
    pub shots_in_cell: u32,
    /// What perks make of that.
    pub cell_factor: f32,
    /// What somebody has of it.
    pub carried: Option<&'a Held>,
}

/// Who shoots, as far as it says whether shots cost anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shooter {
    /// The player.
    Player {
        /// Whether the ammunition of the weapon only stands for other things that the player puts into it, as for the
        /// Junk Jet.
        loads_things: bool,
    },
    /// Somebody who goes with the player.
    Companion {
        /// Whether they have the label `TeammateDontUseAmmoKeyword`.
        is_spared: bool,
    },
    /// Anybody else.
    Other,
}

/// Somebody who loads or shoots, and everybody who has to do something about it.
#[derive(Debug)]
pub struct Loader<'a, O> {
    /// Who it is.
    pub shooter: Shooter,
    /// Where the weapon is held.
    pub index: EquipIndex,
    /// The weapon as a thing, which is what one throws.
    pub weapon: FormId,
    /// What the weapon can do, with its parts.
    pub stats: &'a WeaponStats,
    /// What is loaded.
    pub magazine: &'a mut Magazine,
    /// What they do with their body.
    pub posture: &'a mut Posture,
    /// Those who act on it.
    pub others: &'a mut O,
}

impl Magazine {
    /// How full it is, from 0 to 1. A weapon without a magazine always is, and so is none at all.
    pub fn fullness(&self, weapon: Option<&WeaponStats>) -> f32 {
        match weapon.map_or(0, |weapon| weapon.capacity) {
            0 => 1.0,
            capacity => self.rounds as f32 / f32::from(capacity),
        }
    }

    /// Whether one sees a round in the weapon, if its model has one that can be seen, as a missile in its launcher. That
    /// is the node `NifRound`.
    pub fn shows_round(&self) -> bool {
        self.ammo.is_some() && self.rounds != 0
    }

    /// Holds other ammunition. The number of rounds stays until somebody loads, unless there is none any more. Returns
    /// whether it is another one.
    pub fn hold(&mut self, ammo: Option<FormId>) -> bool {
        let is_new = self.ammo != ammo;
        if is_new && ammo.is_none() {
            self.rounds = 0;
        }
        self.ammo = ammo;
        is_new
    }
}

impl Shooter {
    /// Whether a shot takes anything from what they have.
    pub fn pays(self, weapon: &WeaponStats) -> bool {
        let is_for_others = has(weapon, Weapon::IS_NOT_PLAYABLE);
        match self {
            Self::Player { loads_things } => !loads_things && !is_for_others,
            _ if has(weapon, Weapon::OTHERS_USE_AMMO) => true,
            Self::Companion { is_spared } => !is_for_others && !is_spared,
            Self::Other => false,
        }
    }
}

impl Supply<'_> {
    fn count(&self) -> u32 {
        self.carried.map_or(0, Held::count)
    }

    /// Whether it is a cell with many shots.
    fn is_cell(&self) -> bool {
        self.shots_in_cell > 0
    }

    /// The stack that is used, and the fullest one with how much is left in it, from 0 to 1.
    fn cells(&self) -> (Option<usize>, usize, f32) {
        let stacks = self.carried.map_or(&[][..], Held::stacks);
        let mut fullest = (0, 0.0);
        for (place, stack) in stacks.iter().enumerate() {
            let left = stack.particulars.item.health().unwrap_or(1.0);
            if left > fullest.1 {
                fullest = (place, left);
            }
        }
        (stacks.iter().rposition(|stack| stack.is_worn()), fullest.0, fullest.1)
    }
}

impl<O: Others> Loader<'_, O> {
    /// Loads the weapon, as at the end of the animation for it. Returns whether anything is in it then.
    ///
    /// The weapon has to have ammunition by its record, and somebody has to hold some: see [`Deed::TakeAmmo`]. `supply`
    /// is what they have of that, or nothing if they have none.
    pub fn load(&mut self, supply: Option<&Supply<'_>>) -> bool {
        let cell = supply.filter(|supply| supply.is_cell());
        let mut left = 0.0;
        if let Some(cell) = cell
            && cell.carried.is_some()
        {
            let (from, to, fullness) = cell.cells();
            left = fullness;
            if from != Some(to) {
                self.others.act(Deed::ChangeCell { ammo: cell.ammo, from, to });
            }
        }

        let capacity = match self.stats.capacity {
            0 => u32::MAX,
            capacity => u32::from(capacity),
        };
        let carried = supply.map_or(0, Supply::count);
        let available = match cell {
            _ if !self.shooter.pays(self.stats) => {
                if capacity == u32::MAX {
                    carried
                } else {
                    capacity
                }
            }
            Some(cell) => (cell.cell_factor * left * cell.shots_in_cell as f32) as i64 as u32,
            None => carried,
        };
        let loads_one = has(self.stats, traits::LOADS_ROUND_BY_ROUND);
        let wanted = if loads_one { self.magazine.rounds.wrapping_add(1) } else { u32::MAX };
        let rounds = wanted.min(available).min(capacity);

        self.magazine.rounds = rounds;
        self.others.act(Deed::ShowRounds(rounds));
        if loads_one {
            self.others.act(Deed::RenewHum(self.index));
        }
        if rounds == 0 {
            self.others.act(Deed::LayDownAmmo(supply.map(|supply| supply.ammo)));
            self.magazine.hold(None);
            self.others.act(Deed::Disarm);
        }
        rounds != 0
    }

    /// Takes the rounds of some shots from the weapon and from what they have. Returns how many are left in the weapon,
    /// or of what they throw. Without any ammunition nothing happens.
    ///
    /// `is_fed` is for who shoots from something, such as a turret, that has no magazine to change.
    pub fn spend(&mut self, supply: Option<&Supply<'_>>, shots: u32, is_fed: bool) -> u32 {
        let Some(supply) = supply else { return 0 };
        let has_magazine = self.stats.capacity != 0 && !is_fed;
        let pays = self.shooter.pays(self.stats);
        let loaded = self.magazine.rounds;
        let before = if has_magazine { loaded } else { supply.count() };
        let fires_all = has(self.stats, traits::LOADS_ROUND_BY_ROUND);
        let left = if fires_all {
            0
        } else if has_magazine || pays {
            before.saturating_sub(shots)
        } else {
            before
        };

        if supply.ammo != self.weapon {
            self.magazine.rounds = loaded.min(left);
        }
        self.others.act(Deed::ShowRounds(left));
        if fires_all {
            self.others.act(Deed::RenewHum(self.index));
        }
        if left == 0 {
            self.others.act(Deed::StopAttack(self.index));
        } else if has(self.stats, Weapon::HAS_BOLT) {
            self.others.animate(Action::PullBolt, self.posture);
        }

        let count = before - left;
        if pays && count > 0 {
            if supply.is_cell() {
                self.drain(supply, loaded.wrapping_sub(left));
            } else {
                self.others.act(Deed::Spend { what: supply.ammo, count });
            }
        }
        left
    }

    /// Takes some shots from the cell that is used. It is thrown away with its last one.
    fn drain(&mut self, cell: &Supply<'_>, shots: u32) {
        let stacks = cell.carried.map_or(&[][..], Held::stacks);
        let Some((place, stack)) = stacks.iter().enumerate().find(|(_, stack)| stack.is_worn()) else { return };
        let full = stack.particulars.item.health().filter(|&left| left >= 0.0).unwrap_or(1.0);
        let each = 1.0 / (cell.cell_factor * cell.shots_in_cell as f32);
        let left = full - shots as f32 * each;
        self.others.act(if left > each {
            Deed::DrainCell { ammo: cell.ammo, left }
        } else {
            Deed::RemoveCell { ammo: cell.ammo, stack: place }
        });
    }
}

/// What the player's own weapon does beside that of anybody.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayersGun {
    /// How many rounds a weapon had when the player took another one and came back to it. They count once.
    pub kept_rounds: Option<u32>,
    /// What the player threw last, so that the same comes into the hand again.
    pub last_thrown: Option<FormId>,
    /// How many seconds an empty weapon with a scope has waited to be loaded.
    waited: Option<f32>,
}

/// What the player wants and can, as far as it changes how their weapon is loaded.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[expect(clippy::struct_excessive_bools, reason = "each of them is a fact of its own")]
pub struct Habits {
    /// Whether the command `tgm` is on, so that nothing is used up.
    pub is_immortal: bool,
    /// Whether an empty weapon is loaded by itself.
    pub loads_by_itself: bool,
    /// Whether they look through a scope that fills the screen.
    pub looks_through_scope: bool,
    /// Whether perks find new ammunition with the last shot.
    pub is_lucky: bool,
    /// Whether V.A.T.S. is open, and still chooses.
    pub chooses_in_vats: bool,
    /// Whether the weapon is made for ammunition with many shots in each.
    pub uses_cells: bool,
}

impl PlayersGun {
    /// As [`Loader::load`], for the player. `supply` is what they have of the ammunition that they hold.
    pub fn load<O: Others>(&mut self, loader: &mut Loader<'_, O>, supply: Option<&Supply<'_>>, habits: Habits) -> bool {
        let is_loaded = if matches!(loader.shooter, Shooter::Player { loads_things: true }) {
            if !habits.chooses_in_vats {
                loader.others.act(Deed::OpenAmmoMenu);
            }
            !habits.chooses_in_vats
        } else {
            let is_loaded = loader.load(supply);
            if !habits.uses_cells
                && let Some(kept) = self.kept_rounds.take()
            {
                loader.magazine.rounds = loader.magazine.rounds.min(kept);
            }
            is_loaded
        };
        loader.others.act(Deed::TellReloaded);
        is_loaded
    }

    /// As [`Loader::spend`], for the player. Without an end to their rounds there are always 100.
    pub fn spend<O: Others>(
        &mut self,
        loader: &mut Loader<'_, O>,
        supply: Option<&Supply<'_>>,
        shots: u32,
        is_fed: bool,
        habits: Habits,
    ) -> u32 {
        /// What is left if nothing is used up.
        const ENDLESS: u32 = 100;
        if habits.is_immortal {
            return ENDLESS;
        }
        let left = loader.spend(supply, shots, is_fed);
        if is_thrown(loader.stats) {
            if left == 0 {
                self.last_thrown = Some(loader.weapon);
            }
            return left;
        }
        loader.others.act(Deed::TakeAmmo(loader.index));
        loader.magazine.rounds = left;
        let loads_things = matches!(loader.shooter, Shooter::Player { loads_things: true });
        if loads_things {
            loader.others.act(Deed::TellInventory);
        }
        if left == 0
            && !loads_things
            && habits.is_lucky
            && let Some(ammo) = loader.magazine.ammo
            && supply.is_some_and(|supply| !supply.is_cell())
        {
            loader.others.act(Deed::Give { ammo, count: loader.stats.capacity.into() });
        }
        if left == 0 && habits.loads_by_itself && !has(loader.stats, traits::LOADS_ROUND_BY_ROUND) {
            if habits.looks_through_scope {
                self.waited = Some(0.0);
            } else {
                loader.others.animate(Action::Reload, loader.posture);
            }
        }
        left
    }

    /// Lets the seconds of a frame pass, as the player feels them. Returns whether the empty weapon has to be loaded
    /// now, by [`Action::Reload`].
    pub fn wait(&mut self, rules: &LoadingRules, seconds: f32) -> bool {
        let Some(waited) = &mut self.waited else { return false };
        *waited += seconds;
        let is_over = *waited >= rules.scope_delay;
        if is_over {
            self.waited = None;
        }
        is_over
    }
}

/// How many rounds the things make that the player has put into a weapon such as the Junk Jet. `is_taken` says which
/// kind of things it takes: junk, or chems for the Syringer.
pub fn rounds_of_things(store: &Inventory, is_taken: impl Fn(FormId) -> bool) -> u32 {
    let things = store.held().iter().filter(|held| is_taken(held.object()));
    things.map(Held::count).fold(0, u32::wrapping_add)
}

/// Which animation shows how somebody begins to shoot or strike with a weapon.
pub fn attack_with(weapon: Option<&WeaponStats>) -> Action {
    let Some(weapon) = weapon else { return Action::Strike };
    match weapon.kind {
        None
        | Some(
            WeaponKind::HandToHand
            | WeaponKind::OneHandSword
            | WeaponKind::Dagger
            | WeaponKind::OneHandAxe
            | WeaponKind::Mace
            | WeaponKind::TwoHandSword
            | WeaponKind::TwoHandAxe,
        ) => Action::Strike,
        Some(
            kind @ (WeaponKind::Bow | WeaponKind::Staff | WeaponKind::Gun | WeaponKind::Grenade | WeaponKind::Mine),
        ) => {
            if has(weapon, Weapon::HOLD_FOR_POWER) {
                Action::FireWhileHeld
            } else if has(weapon, traits::CHARGES_BEFORE_SHOT) {
                Action::FireCharged
            } else if has(weapon, Weapon::IS_AUTOMATIC) {
                Action::FireAutomatic
            } else if kind == WeaponKind::Gun {
                Action::FireOnce
            } else {
                Action::Strike
            }
        }
    }
}
