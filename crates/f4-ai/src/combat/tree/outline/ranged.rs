//! Trees for moving while shooting.

use super::{
    Given::{Asked, Key, Number},
    Outline, act, asked, choose, context, idle, if_lucky, if_so, link, not, only_if, repeat, reprioritize, sequence,
    try_each, valued, wait, with, worth, yes,
};
use crate::combat::tree::{By, Number::Fixed, Priority};

/// Keeps a distance to shoot from.
pub(super) fn ranged_movement() -> Outline {
    context(
        "Ranged Movement Context",
        "ContextRangedMovement",
        sequence(
            "Ranged Movement Sequence",
            [
                valued(not(yes("ActorState::IsDrawingWeapon")), wait("Wait To Draw Weapon")),
                idle("Initial Ranged Movement Delay", Fixed(0.01)),
                repeat(
                    "Ranged Movement Repeat",
                    try_each(
                        "Ranged Movement Selector",
                        [
                            link("Use Cover", "UseCover"),
                            link("Find Attack Location", "FindAttackLocation"),
                            sequence(
                                "Ranged Movement Sequence",
                                [
                                    try_each(
                                        "Ranged Movement Primary Selector",
                                        [
                                            only_if(
                                                yes("ContextRangedMovement::CheckOutOfRange"),
                                                try_each(
                                                    "Maintain Optimal Range Selector",
                                                    [
                                                        act("Maintain Optimal Range", "MaintainOptimalRange"),
                                                        act("Acquire Optimal Range", "AcquireOptimalRange"),
                                                    ],
                                                ),
                                            ),
                                            choose(
                                                "Ranged Movement Secondary Selector",
                                                By::Chance,
                                                [
                                                    worth(
                                                        asked("CombatAIFormulas::CalcStrafeChance"),
                                                        act("Strafe", "Strafe"),
                                                    ),
                                                    worth(
                                                        asked("CombatAIFormulas::CalcAdjustRangeChance"),
                                                        act("Adjust Range", "AdjustRange"),
                                                    ),
                                                ],
                                            ),
                                            act("Force Success", "ForceSuccess"),
                                        ],
                                    ),
                                    reprioritize(
                                        "Change Movement Resource Priority",
                                        "Movement",
                                        Priority::Low,
                                        try_each(
                                            "Ranged Movement Idle Selector",
                                            [
                                                if_lucky(
                                                    asked("CombatAIFormulas::CalcCrouchChance"),
                                                    act("Crouch", "Crouch and CheckRangedTarget"),
                                                ),
                                                act(
                                                    "Wait",
                                                    with(
                                                        "MovementIdle and CheckRangedTarget",
                                                        [Asked("CombatAIFormulas::CalcRangedMovementWaitTime")],
                                                    ),
                                                ),
                                            ],
                                        ),
                                    ),
                                ],
                            ),
                        ],
                    ),
                ),
            ],
        ),
    )
}

/// Goes to where the target can be hit.
pub(super) fn find_attack_location() -> Outline {
    context(
        "Find Attack Location Context",
        "ContextFindAttackLocation",
        try_each(
            "Find Attack Location Selector",
            [
                act("Find Lateral Attack Location", "FindLateralAttackLocation"),
                act("Find Attack Location", "FindAttackLocation"),
                act("Find Hold Position Location", "FindHoldPositionAttackLocation"),
                act("Find Ally Attack Location", "FindAllyAttackLocation"),
                act(
                    "Set Failed Timestamp",
                    with("SetBlackboardData", [Key("FindAttackLocationFailedTimeStampKey"), Asked("AITimer::QTimer")]),
                ),
            ],
        ),
    )
}

/// Gets to the side of the target.
pub(super) fn flanking_movement() -> Outline {
    context(
        "Flanking Movement Context",
        "ContextFlankingMovement",
        repeat(
            "Flank Repeat",
            sequence(
                "Flank Sequence",
                [
                    if_so(yes("ContextFlankingMovement::CheckShouldStalk"), act("sTalk", "Stalk")),
                    if_so(yes("ContextFlankingMovement::CheckShouldDistract"), act("Distract", "Distract")),
                    try_each(
                        "Flank Selector",
                        [
                            act("Flank", "Flank"),
                            act("Chase", "Chase"),
                            act("Flank Distant", "FlankDistant"),
                            act("Watch Target", with("WatchTarget", [Number(1.0)])),
                        ],
                    ),
                ],
            ),
        ),
    )
}
