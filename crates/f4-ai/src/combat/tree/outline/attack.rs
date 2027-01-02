//! Trees for weapons, shields, spells and potions.

use super::{
    Given::{Asked, Count, Flag},
    Outline, act, act_above, asked, casting, choose, context, idle, if_lucky, numbered, numbered_by, only_if, repeat,
    sequence, try_again_and_again, try_each, valued, with, yes,
};
use crate::combat::tree::{By, Number::Fixed};

/// Shoots, and reloads.
pub(super) fn gun() -> Outline {
    context(
        "Gun Context",
        with("ContextGun", [Asked("EquipContext::QEquippedItem")]),
        repeat(
            "Gun Attack Repeat",
            try_each(
                "Gun Attack Selector",
                [
                    numbered_by(
                        "ContextGun::GetAttackType",
                        choose(
                            "Gun Attack Type Selector",
                            By::Place,
                            [
                                if_lucky(
                                    asked("CombatAIFormulas::CalcRangedGunAttackChance"),
                                    try_again_and_again(
                                        "Fire Selector",
                                        [act("Fire", "GunFire"), act("Suppressive Fire", "GunSuppressiveFire")],
                                    ),
                                ),
                                if_lucky(
                                    asked("CombatAIFormulas::CalcRangedGunAttackChance"),
                                    try_again_and_again(
                                        "Burst Fire Selector",
                                        [
                                            act("Burst Fire", "GunBurstFire"),
                                            act("Suppressive Burst Fire", "GunSuppressiveBurstFire"),
                                        ],
                                    ),
                                ),
                                if_lucky(
                                    asked("CombatAIFormulas::CalcRangedGunAttackChance"),
                                    try_each(
                                        "Fire Charge Selector",
                                        [
                                            act("Fire Charge", "GunFireCharge"),
                                            act("Suppressive Fire Charge", "GunSuppressiveFireCharge"),
                                        ],
                                    ),
                                ),
                            ],
                        ),
                    ),
                    only_if(
                        yes("ContextGun::CheckShouldReload"),
                        try_each(
                            "Reload Selector",
                            [
                                if_lucky(
                                    asked("CombatAIFormulas::CalcRangedGunReloadBehindCoverChance"),
                                    act("Reload Behind Cover", "GunReloadBehindCover"),
                                ),
                                act("Reload", "GunReload"),
                            ],
                        ),
                    ),
                    idle("Gun Attack Idle", Fixed(0.25)),
                ],
            ),
        ),
    )
}

/// Shoots with a bow.
pub(super) fn bow() -> Outline {
    context(
        "Bow Context",
        with("ContextBow", [Asked("EquipContext::QEquippedItem")]),
        repeat(
            "Bow Attack Repeat",
            try_each(
                "Bow Attack Selector",
                [
                    if_lucky(asked("CombatAIFormulas::CalcRangedBowAttackChance"), act("Bow Attack", "BowAttack")),
                    idle("Bow Attack Idle", Fixed(0.25)),
                ],
            ),
        ),
    )
}

/// Throws grenades.
pub(super) fn grenade() -> Outline {
    context(
        "Grenade Context",
        with("ContextGrenade", [Asked("EquipContext::QEquippedItem")]),
        repeat(
            "Grenade Repeat",
            try_each(
                "Grenade Attack Selector",
                [
                    if_lucky(asked("ContextGrenade::CalcThrowChance"), act("Throw Grenade", "GrenadeThrow")),
                    only_if(yes("IsActorAdvancing"), act("Throw Grenade Advancing", "GrenadeThrow")),
                    act("Flush Target", "GrenadeFlushTarget"),
                    act("Throw Grenade At Group", "GrenadeThrowAtGroup"),
                    idle("Grenade Idle", Fixed(0.5)),
                ],
            ),
        ),
    )
}

/// Throws a weapon.
pub(super) fn throw() -> Outline {
    context(
        "Throw Context",
        with("ContextThrow", [Asked("EquipContext::QEquippedItem")]),
        repeat(
            "Throw Repeat",
            try_each(
                "Throw Attack Selector",
                [
                    if_lucky(asked("ContextThrow::CalcThrowChance"), act("Throw", "Throw")),
                    idle("Throw Idle", Fixed(0.5)),
                ],
            ),
        ),
    )
}

/// Attacks with something in the hand, or without.
pub(super) fn melee() -> Outline {
    context(
        "Melee Context",
        with("ContextMelee", [Asked("EquipContext::QEquippedItem"), Count(0)]),
        repeat(
            "Attack Repeat",
            try_each(
                "Attack Selector",
                [
                    if_lucky(
                        asked("CombatAIFormulas::CalcSpecialAttackChance"),
                        act("Special Attack", "SpecialAttack"),
                    ),
                    if_lucky(asked("CombatAIFormulas::CalcMeleeAttackChance"), act("Attack", "Attack")),
                    if_lucky(
                        asked("CombatAIFormulas::CalcMeleeRetargetAttackChance"),
                        act("RetargetAttack", "RetargetAttack"),
                    ),
                    only_if(yes("Actor::CanMeleeAttack"), idle("Attack Idle", Fixed(0.25))),
                    idle("Attack Idle Quick", Fixed(0.05)),
                ],
            ),
        ),
    )
}

/// Blocks, parries, and bashes with what one holds.
pub(super) fn block() -> Outline {
    context(
        "Block Context",
        with("ContextBlock", [Asked("EquipContext::QEquippedItem"), Count(1)]),
        valued(
            yes("ContextBlock::CheckShouldParry"),
            choose(
                "Block/Parry Selector",
                By::Place,
                [
                    repeat(
                        "Block Repeat",
                        try_each(
                            "Block Selector",
                            [
                                if_lucky(
                                    asked("CombatAIFormulas::CalcBlockAttackChance"),
                                    act_above(
                                        "Block Attack",
                                        "BlockAttack",
                                        [if_lucky(asked("CombatAIFormulas::CalcBashChance"), act("Bash", "Bash"))],
                                    ),
                                ),
                                if_lucky(
                                    asked("CombatAIFormulas::CalcOffensiveBashChance"),
                                    act("Offensive Bash", "Bash"),
                                ),
                                if_lucky(
                                    asked("CombatAIFormulas::CalcBlockChance"),
                                    act_above(
                                        "Block",
                                        "Block",
                                        [if_lucky(asked("CombatAIFormulas::CalcBashChance"), act("Bash", "Bash"))],
                                    ),
                                ),
                                if_lucky(
                                    asked("CombatAIFormulas::CalcBlockThreatChance"),
                                    act("Block Threat", "BlockThreat"),
                                ),
                                idle("Block Idle", Fixed(0.25)),
                            ],
                        ),
                    ),
                    repeat(
                        "Parry Repeat",
                        try_each(
                            "Parry Selector",
                            [
                                if_lucky(asked("CombatAIFormulas::CalcParryChance"), act("Parry", "Parry")),
                                idle("Parry Idle", Fixed(0.1)),
                            ],
                        ),
                    ),
                ],
            ),
        ),
    )
}

/// Casts spells.
pub(super) fn magic() -> Outline {
    context(
        "Magic Context",
        with("ContextMagic", [Asked("EquipContext::QEquippedItem")]),
        numbered_by(
            "ContextMagic::GetCastingType",
            choose(
                "Casting Type Selector",
                By::Match,
                [
                    numbered(
                        casting::ONCE,
                        repeat(
                            "Cast Immediate Repeat",
                            try_each(
                                "Cast Immediate Spell Selector",
                                [
                                    if_lucky(
                                        asked("ContextMagic::CalcDualCastMagicChance"),
                                        act_above(
                                            "Prepare Dual Cast Immediate",
                                            "PrepareDualCast",
                                            [act(
                                                "Dual Cast Immediate Spell",
                                                with("CastImmediateSpell", [Flag(true)]),
                                            )],
                                        ),
                                    ),
                                    if_lucky(
                                        asked("ContextMagic::CalcCastMagicChance"),
                                        act("Cast Immediate Spell", "CastImmediateSpell"),
                                    ),
                                    idle("Cast Immediate Spell Idle", Fixed(0.25)),
                                ],
                            ),
                        ),
                    ),
                    numbered(
                        casting::CONTINUOUS,
                        repeat(
                            "Cast Concentration Repeat",
                            try_each(
                                "Cast Concentration Spell Selector",
                                [
                                    if_lucky(
                                        asked("ContextMagic::CalcDualCastMagicChance"),
                                        act_above(
                                            "Prepare Dual Cast Concentration",
                                            "PrepareDualCast",
                                            [act(
                                                "Dual Cast Concentration Spell",
                                                with("CastConcentrationSpell", [Flag(true)]),
                                            )],
                                        ),
                                    ),
                                    if_lucky(
                                        asked("ContextMagic::CalcCastMagicChance"),
                                        act("Cast Concentration Spell", "CastConcentrationSpell"),
                                    ),
                                    idle("Cast Concentration Spell Idle", Fixed(0.25)),
                                ],
                            ),
                        ),
                    ),
                ],
            ),
        ),
    )
}

/// Takes a potion or another remedy.
pub(super) fn use_potion() -> Outline {
    context(
        "Use Potion Context",
        with("ContextUsePotion", [Asked("EquipContext::QEquippedItem")]),
        repeat(
            "Use Potion Repeat",
            try_each(
                "Use Potion Selector",
                [
                    sequence(
                        "Use Potion Sequence",
                        [act("Use Potion", "UsePotion"), idle("Use Potion Wait", Fixed(3.0))],
                    ),
                    idle("Use Potion Idle", Fixed(0.25)),
                ],
            ),
        ),
    )
}
