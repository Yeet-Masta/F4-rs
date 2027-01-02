//! Ammunition, grenades and mines: `HUDAmmoCountModel`.

use std::{
    ffi::c_void,
    ptr,
    sync::{LazyLock, Mutex},
};

use f4_forms::equipment::WeaponKind;
use f4_oracle::game::game;
use f4_ui::hud::ammo::{Ammunition, ChosenAmmunition, HeldWeapon, Supply, ThrowableKind, Throwables};
use proptest::prelude::*;

use super::{
    player::Replaced,
    run,
    world::{Address, Given, World, call, get, lock, memory, set, stand_ins},
};

/// In the order of the original's numbers.
const KINDS: [WeaponKind; 12] = [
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

/// What the player has.
#[derive(Clone, Debug)]
struct Things {
    held: Option<HeldWeapon>,
    /// Whether the held weapon was changed, and has data of its own.
    is_changed: bool,
    /// What is ready in other places, each with its stacks: how many, and whether that stack is worn.
    ready: Vec<(WeaponKind, Vec<(u32, bool)>)>,
}

fn any_things() -> impl Strategy<Value = Things> {
    let often = || prop::bool::weighted(0.8);
    let count = || prop_oneof![Just(0), 1..40_u32, Just(3000)];
    let chosen = (count(), count(), prop::bool::weighted(0.2), prop::bool::weighted(0.2)).prop_map(
        |(loaded, carried, has_charge, stays_in_weapon)| ChosenAmmunition {
            loaded,
            carried,
            has_charge,
            stays_in_weapon,
        },
    );
    let kind = prop_oneof![3 => Just(WeaponKind::Gun), 1 => prop::sample::select(KINDS.to_vec())];
    let held =
        (kind, prop::bool::weighted(0.1), prop::option::weighted(0.9, often()), prop::option::weighted(0.9, chosen))
            .prop_map(|(kind, is_endless, takes_playable, chosen)| HeldWeapon {
                kind,
                is_endless,
                takes_playable,
                chosen,
            });
    let thrown = vec![WeaponKind::Grenade, WeaponKind::Mine, WeaponKind::Gun];
    let stacks = prop::collection::vec((0..9_u32, any::<bool>()), 1..4);
    let ready = prop::collection::vec((prop::sample::select(thrown), stacks), 0..4);
    (prop::option::weighted(0.9, held), any::<bool>(), ready).prop_map(|(held, is_changed, ready)| Things {
        held,
        is_changed,
        ready,
    })
}

/// What the game asks.
struct Answers {
    /// The weapon that is held, its data, and the ammunition that is chosen.
    held: [usize; 3],
    loaded: u32,
    carried: u32,
    /// The `BSTArray` of `EquippedItem`.
    ready: usize,
    /// What the HUD was told about grenades and mines.
    told: Vec<[u32; 2]>,
}

static ANSWERS: LazyLock<Mutex<Answers>> =
    LazyLock::new(|| Mutex::new(Answers { held: [0; 3], loaded: 0, carried: 0, ready: 0, told: Vec::new() }));

/// `Actor::GetCurrentWeapon`, whose result is a form with its data.
extern "win64" fn held_weapon(_: Address, result: Address) -> Address {
    let [weapon, data, _] = lock(&ANSWERS).held;
    if data != 0 {
        // The game gives this user back.
        set(data as Address, 8, get::<u32>(data as Address, 8) + 1);
    }
    set(result, 0, [weapon, data]);
    result
}

extern "win64" fn chosen_ammunition() -> usize {
    lock(&ANSWERS).held[2]
}

extern "win64" fn loaded() -> u32 {
    lock(&ANSWERS).loaded
}

extern "win64" fn carried() -> u32 {
    lock(&ANSWERS).carried
}

extern "win64" fn ready_weapons() -> usize {
    lock(&ANSWERS).ready
}

extern "win64" fn nothing() -> usize {
    0
}

/// `BSTEventSource<HUDExplosiveAmmoCounterData>::Notify`
extern "win64" fn hear(_: Address, data: Address) {
    lock(&ANSWERS).told.push(get(data, 0));
}

/// A `TESObjectWEAP` of a kind.
fn weapon(kind: WeaponKind) -> Address {
    const IS_WEAPON: u8 = 0x2b;
    let (weapon, table) = (memory(0x300), memory(0x300));
    // Its own data is not needed, as the form has the same.
    set(table, 0x2b8, nothing as *const c_void);
    set(weapon, 0, table);
    set(weapon, 0x1a, IS_WEAPON);
    set(weapon, 0x2cf, KINDS.iter().position(|other| *other == kind).unwrap() as u8);
    weapon
}

/// Shows the game what the player has.
fn give(things: &Things, world: &mut World) {
    const IS_HIDDEN: u8 = 1 << 1;
    const NEVER_RUNS_OUT: u32 = 1 << 20;
    /// Where `AmmoSyringer` is, which a weapon keeps to itself.
    const SYRINGER: usize = 0x1_458e_32c8;

    let mut answers = lock(&ANSWERS);
    (answers.held, answers.loaded, answers.carried) = ([0; 3], 0, 0);
    if let Some(HeldWeapon { kind, is_endless, takes_playable, chosen }) = things.held {
        let held = weapon(kind);
        let takes = takes_playable.map_or(ptr::null_mut(), |is_playable| {
            let ammunition = memory(0x180);
            set(ammunition, 0x16c, if is_playable { !IS_HIDDEN } else { IS_HIDDEN });
            ammunition
        });
        let flags = if is_endless { NEVER_RUNS_OUT } else { !NEVER_RUNS_OUT };
        let data = if things.is_changed {
            let data = memory(0x140);
            set(data, 8, 1_u32);
            set(data, 0x68, takes);
            set(data, 0x110, flags);
            // What the form says does not count then.
            set(held, 0x2a8, !flags);
            data
        } else {
            set(held, 0x200, takes);
            set(held, 0x2a8, flags);
            ptr::null_mut()
        };
        let ammunition = chosen.map_or(ptr::null_mut(), |chosen| {
            let ammunition = memory(0x180);
            set(ammunition, 0x168, u32::from(chosen.has_charge) * 500);
            (answers.loaded, answers.carried) = (chosen.loaded, chosen.carried);
            if chosen.stays_in_weapon {
                world.set_global(SYRINGER, ammunition as u64);
            }
            ammunition
        });
        answers.held = [held, data, ammunition].map(|object| object as usize);
    }

    // What is ready is also in the inventory, with its stacks.
    let ready: Vec<_> = things.ready.iter().map(|(kind, stacks)| (weapon(*kind), stacks)).collect();
    let (list, items) = (memory(0x20), memory(0x28 * ready.len().max(1)));
    let (inventory, entries) = (memory(0x80), memory(0x10 * ready.len().max(1)));
    for (index, (weapon, stacks)) in ready.iter().enumerate() {
        set(items, index * 0x28, *weapon);
        set(entries, index * 0x10, *weapon);
        let mut next: Address = ptr::null_mut();
        for (count, is_worn) in stacks.iter().rev() {
            let stack = memory(0x30);
            set(stack, 0x10, next);
            set(stack, 0x20, *count);
            set(stack, 0x24, u8::from(*is_worn));
            next = stack;
        }
        set(entries, index * 0x10 + 8, next);
    }
    set(list, 0, items);
    set(list, 0x10, ready.len() as u32);
    set(inventory, 0x58, entries);
    set(inventory, 0x68, ready.len() as u32);
    set(world.player, 0xf8, inventory);
    answers.ready = list as usize;
}

#[test]
#[ignore = "needs the game's executable"]
fn ammunition_is_counted_the_same() {
    let mut game = game();
    let _stand_ins = stand_ins(&mut game);
    // SAFETY: the signatures of the functions, but for what nobody looks at.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                (0x1_40df_fd00, held_weapon as *const c_void),
                (0x1_40db_4ea0, chosen_ammunition as *const _),
                (0x1_40d8_ea40, loaded as *const _),
                (0x1_403f_b480, carried as *const _),
                (0x1_40e7_ace0, nothing as *const _),
                (0x1_40e7_ad00, ready_weapons as *const _),
                (0x1_40a1_add0, hear as *const _),
            ],
        )
    };
    run(2000, &prop::collection::vec(any_things(), 1..12), |series| {
        let mut world = World::new(Given::default());
        lock(&ANSWERS).told.clear();
        // The game has just one, which is never destroyed.
        let model = memory(0x28);
        call!(0x1_40a5_7b50, (Address) -> Address, model);
        let mut supply = Supply::default();
        for things in series {
            give(&things, &mut world);
            call!(0x1_40a1_9bf0, (Address), model);
            let before = supply.throwables.get().copied();
            let ready = things.ready.iter().map(|(kind, stacks)| {
                let is_worn = stacks.first().is_some_and(|(_, is_worn)| *is_worn);
                (*kind, if is_worn { stacks.iter().map(|(count, _)| count).sum() } else { 0 })
            });
            supply.update(things.held.as_ref(), Throwables::first(ready));

            let theirs = get::<bool>(model, 0x10).then(|| {
                let [loaded, reserve] = get(model, 8);
                Ammunition { loaded, reserve }
            });
            prop_assert_eq!(supply.ammunition.get(), theirs.as_ref(), "{:?}", things);
            let now = supply.throwables.get().copied();
            let news = now.filter(|_| now != before).map(|Throwables { kind, count }| {
                let number = match kind {
                    ThrowableKind::Grenade => 1,
                    ThrowableKind::Mine => 2,
                };
                [number, count]
            });
            let told = std::mem::take(&mut lock(&ANSWERS).told);
            prop_assert_eq!(news.into_iter().collect::<Vec<_>>(), told, "{:?}", things);
        }
        // `BSTValueEventSource<PlayerAmmoCountEvent>::~BSTValueEventSource`
        call!(0x1_40a5_96d0, (Address), model);
        Ok(())
    });
}
