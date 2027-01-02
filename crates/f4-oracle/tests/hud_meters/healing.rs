//! Health that effects still give back: `UIUtils::GetPlayerHPGain` with `UIUtils::GetEffectHPGain`.

use std::{ffi::c_void, sync::LazyLock};

use f4_forms::{
    FormId, Link,
    magic::{Archetype, MagicEffect},
};
use f4_oracle::game::game;
use f4_ui::hud::healing::{Healing, coming_health};
use proptest::prelude::*;

use super::{
    player::Replaced,
    run,
    world::{Address, Given, World, call, get, memory, set, stand_ins},
};

const HEALTH: FormId = FormId(0x2d4);
const ACTION_POINTS: FormId = FormId(0x2d5);

/// An effect of the player. The numbers of the archetypes are those of the game.
#[derive(Clone, Debug)]
struct Effect {
    archetype: (u32, Archetype),
    changes_health: bool,
    flags: u32,
    strength: [f32; 2],
    elapsed: f32,
    /// Whether the conditions of its magic are true, and its own.
    conditions: [bool; 2],
}

fn any_effect() -> impl Strategy<Value = Effect> {
    let archetype = prop::sample::select(vec![
        (0, Archetype::ValueModifier),
        (0, Archetype::ValueModifier),
        (0x1f, Archetype::Stimpak),
        (1, Archetype::Script),
    ]);
    // That it is undone when it ends, and that menus do not show it.
    let flags = prop::sample::select(vec![0, 0, 0, 1 << 1, 1 << 15, 1 << 2, 1 << 14, 1 << 16]);
    let seconds = prop::sample::select(vec![0.0, 1.0, 5.0, 12.5, 60.0, -3.0]);
    let strength = (-5.0..40.0_f32, seconds).prop_map(|(magnitude, seconds)| [magnitude, seconds]);
    let conditions = prop::array::uniform2(prop::bool::weighted(0.85));
    (archetype, prop::bool::weighted(0.75), flags, strength, 0.0..14.0_f32, conditions).prop_map(
        |(archetype, changes_health, flags, strength, elapsed, conditions)| Effect {
            archetype,
            changes_health,
            flags,
            strength,
            elapsed,
            conditions,
        },
    )
}

/// The `ActorValue` with health, and another actor value.
static VALUES: LazyLock<[usize; 3]> = LazyLock::new(|| {
    let (all, health, other) = (memory(0x800), memory(0x190), memory(0x190));
    set(health, 0x14, HEALTH.0);
    set(all, 0xd8, health);
    [all, health, other].map(|object| object as usize)
});

extern "win64" fn actor_values() -> usize {
    VALUES[0]
}

/// The effects of the player, in the form of a `BSTArray` with a count of its readers.
static EFFECTS_OF_PLAYER: LazyLock<usize> = LazyLock::new(|| memory(0x20) as usize);

extern "win64" fn effects_of_player() -> usize {
    *EFFECTS_OF_PLAYER
}

/// `nsStatsMenuUtils::GetEffectDisplayInfo`, which another test compares.
///
/// # Safety
///
/// Only for the game.
unsafe extern "win64" fn strength_of(_: Address, item: Address, magnitude: *mut f32, seconds: *mut f32) {
    let [ours, theirs]: [f32; 2] = get(item, 0x40);
    // SAFETY: the game gives two places for numbers.
    unsafe {
        magnitude.write(ours);
        seconds.write(theirs);
    }
}

/// `TESCondition::IsTrue`, which has its answer in place of a list.
extern "win64" fn is_true(conditions: Address) -> bool {
    get(conditions, 0)
}

/// `EffectSetting::CheckConditions`, in the same way.
extern "win64" fn works(setting: Address) -> bool {
    get(setting, 0x180)
}

/// An `ActiveEffect` with its `EffectItem` and its `EffectSetting`.
fn theirs(effect: &Effect) -> Address {
    let (active, item, setting) = (memory(0x100), memory(0x50), memory(0x1c0));
    let [_, health, other] = *VALUES;
    set(active, 0x50, item);
    set(active, 0x78, effect.elapsed);
    set(item, 0x10, setting);
    set(item, 0x20, effect.conditions[0]);
    set(item, 0x40, effect.strength);
    set(setting, 0x70, effect.flags);
    set(setting, 0xd0, effect.archetype.0);
    set(setting, 0xd8, if effect.changes_health { health } else { other });
    set(setting, 0x180, effect.conditions[1]);
    active
}

fn base(effect: &Effect) -> MagicEffect {
    let value = if effect.changes_health { HEALTH } else { ACTION_POINTS };
    MagicEffect {
        flags: effect.flags,
        archetype: Some(effect.archetype.1),
        value: Some(Link::new(value)),
        ..MagicEffect::default()
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn as_much_health_comes_back() {
    let mut game = game();
    let _stand_ins = stand_ins(&mut game);
    // SAFETY: the signatures of the functions, but for arguments that nobody looks at.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                (0x1_4006_b1f0, actor_values as *const c_void),
                (0x1_40bc_4c60, strength_of as *const _),
                (0x1_4072_af80, is_true as *const _),
                (0x1_4007_0090, works as *const _),
            ],
        )
    };
    let health = prop::sample::select(vec![
        (100.0, 0.0),
        (35.5, -64.5),
        (-10.0, -130.0),
        (0.0, 0.0),
        (80.0, 80.0),
        (-50.0, -20.0),
    ]);
    let values = (health, prop::collection::vec(any_effect(), 0..8));
    run(5000, &values, |((value, damage), effects)| {
        let world = World::new(Given::default());
        world.change(|given| _ = given.values.insert(VALUES[1], (value, damage)));
        let objects: Vec<_> = effects.iter().map(theirs).collect();
        let (table, list) = (memory(0x80), *EFFECTS_OF_PLAYER as Address);
        set(table, 0x38, effects_of_player as *const c_void);
        set(world.player, 0x110, table);
        set(list, 0, objects.as_ptr());
        set(list, 0x10, objects.len() as u32);

        let bases: Vec<_> = effects.iter().map(base).collect();
        let healing = bases.iter().zip(&effects).map(|(base, effect)| Healing {
            effect: base,
            strength: effect.strength,
            elapsed: effect.elapsed,
            is_affected: effect.conditions == [true; 2],
        });
        let ours = coming_health(healing, value - damage);
        let theirs = call!(0x1_412c_1680, () -> f32,);
        // A stimpak without a duration is no number for both, whose bits say nothing.
        prop_assert!(ours.to_bits() == theirs.to_bits() || ours.is_nan() && theirs.is_nan(), "{} and {}", ours, theirs);
        Ok(())
    });
}
