//! What actions cost.

use std::ptr;

use f4_ai::{
    perks::Place,
    values::{Action, ActionCosts, Setting},
};
use f4_forms::equipment::{WeaponKind, WeaponStats};
use f4_oracle::{
    assert_same,
    game::game,
    numbers::{many_cases, number},
};
use proptest::prelude::*;

use crate::actor;

/// The actions in the order of the original.
const ACTIONS: [Action; 9] = [
    Action::Unarmed,
    Action::OneHanded,
    Action::TwoHanded,
    Action::Spell,
    Action::Shot,
    Action::Reload,
    Action::SwitchWeapon,
    Action::DrawWeapon,
    Action::Heal,
];

/// The kinds of weapons in the order of their numbers. One more stands for no kind.
const WEAPONS: [WeaponKind; 12] = [
    WeaponKind::HandToHand,
    WeaponKind::OneHandSword,
    WeaponKind::Dagger,
    WeaponKind::OneHandAxe,
    WeaponKind::Mace,
    WeaponKind::TwoHandSword,
    WeaponKind::TwoHandAxe,
    WeaponKind::Bow,
    WeaponKind::Staff,
    WeaponKind::Gun,
    WeaponKind::Grenade,
    WeaponKind::Mine,
];

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn actions(
        seed: u32,
        action in 0..ACTIONS.len(),
        weapon in proptest::option::of(0u8..13),
        cost in number(),
        factor in number(),
        in_vats: bool,
        is_strong: bool,
    ) {
        /// Where the game has the object for V.A.T.S.
        const VATS: usize = 0x1_458e_2a30;
        const NUMBER_OF_KIND: usize = 0x2cf;
        const COST: usize = 0x28c;

        let mut game = game();
        actor::prepare(&mut game);
        actor::world().factor = factor;
        let reload_factor = actor::world().perks(Place::RELOAD_COST_IN_VATS, 1.0);
        let costs: ActionCosts = game.settings(seed);
        let setting = if in_vats { Setting::Vats { reload_factor } } else { Setting::Play };
        let vats = [0usize; 0x200];
        let mut record = vec![0u8; 0x400];
        record[NUMBER_OF_KIND] = weapon.unwrap_or(0);
        record[COST..COST + 4].copy_from_slice(&cost.to_le_bytes());
        // `BGSObjectInstance`, without changes of this one weapon.
        let weapon_object = [weapon.map_or(ptr::null(), |_| record.as_ptr()), ptr::null()];
        // SAFETY: the signatures of `GetActionPoints`, `GetWeaponAttackActionPoints`, `IsAttackAction` and
        // `IsMeleeAttackAction`. The game only looks for the attacker in the object for V.A.T.S.
        unsafe {
            *game.global::<*const usize>(VATS) = vats.as_ptr();
            let of: unsafe extern "win64" fn(u32, bool, bool) -> f32 = game.function(0x140699290);
            let ours = ACTIONS[action];
            assert_same!(costs.of(ours, setting, is_strong), of(action as u32, in_vats, is_strong));
            let of_attack: unsafe extern "win64" fn(&[*const u8; 2], bool, bool) -> f32 = game.function(0x1406992c0);
            let weapon = weapon.map(|number| {
                let kind = WEAPONS.get(usize::from(number)).copied();
                WeaponStats { kind, action_points: cost, ..WeaponStats::default() }
            });
            assert_same!(
                costs.of_attack(weapon.as_ref(), setting, is_strong),
                of_attack(&weapon_object, in_vats, is_strong)
            );
            let is: [unsafe extern "win64" fn(u32) -> bool; 2] =
                [0x140699520, 0x140699530].map(|address| game.function(address));
            prop_assert_eq!([ours.is_attack(), ours.is_blow()], is.map(|is| is(action as u32)));
        }
    }
}
