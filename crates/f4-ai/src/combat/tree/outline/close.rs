//! Trees for moving around a target that is near, on the ground and in the air.

use super::{
    Given::Number, Outline, act, always, asked, check, choose, context, flying, if_lucky, if_so, is, not, only_if,
    repeat, repeat_until_it_works, sequence, try_by, try_each, valued, watch, with, worth, yes,
};
use crate::combat::tree::By;

/// Moves around a target that is near.
pub(super) fn close_movement() -> Outline {
    context(
        "Close Movement Context",
        "ContextCloseMovement",
        repeat(
            "Movement Repeat",
            choose(
                "Movement Selector",
                By::Condition,
                [
                    valued(
                        yes("ContextCloseMovement::CheckOutOfRange"),
                        try_each(
                            "Out of Range Movement Selector",
                            [
                                only_if(
                                    yes("ContextCloseMovement::CheckShouldFallbackToRanged"),
                                    act("Fallback To Ranged", "FallbackToRanged"),
                                ),
                                act("Advance", "Advance"),
                                act("Surround", "Surround"),
                                if_lucky(
                                    asked("CombatAIFormulas::CalcCircleDistantChance"),
                                    act("Circle Distant", "CircleDistant"),
                                ),
                                act("Close Movement Idle", with("MovementIdle", [Number(0.25)])),
                            ],
                        ),
                    ),
                    valued(
                        yes("ContextCloseMovement::CheckOutOfPosition"),
                        try_each(
                            "Out of Position Movement Selector",
                            [
                                act("Reposition", "Reposition"),
                                act("Surround", "Surround"),
                                act("Close Movement Idle", with("MovementIdle", [Number(0.25)])),
                            ],
                        ),
                    ),
                    always(try_each(
                        "In Range Movement Selector",
                        [
                            choose(
                                "Fallback/Circle Selector",
                                By::Chance,
                                [
                                    worth(asked("CombatAIFormulas::CalcFallbackChance"), act("Fallback", "Fallback")),
                                    worth(asked("CombatAIFormulas::CalcCircleChance"), act("Circle", "Circle")),
                                ],
                            ),
                            if_lucky(asked("CombatAIFormulas::CalcBackoffChance"), act("Backoff", "Backoff")),
                            act("Close Movement Idle", with("MovementIdle", [Number(0.25)])),
                        ],
                    )),
                ],
            ),
        ),
    )
}

/// Attacks from the air, and lands.
pub(super) fn flight() -> Outline {
    sequence(
        "Flight Sequence",
        [
            if_so(yes("ShouldAttackerTakeOff"), act("Takeoff", "Takeoff")),
            watch(
                "!Flight Selector",
                1.0,
                [
                    valued(
                        yes("Actor::CanFly"),
                        repeat(
                            "Flight Repeat",
                            try_each(
                                "Attack Sequence Selector",
                                [
                                    only_if(not(yes("CanAttackTarget")), act("Orbit Distant", "OrbitDistant")),
                                    only_if(
                                        is("ActorState::GetFlyState", flying::CRUISING),
                                        sequence(
                                            "Attack Sequence",
                                            [
                                                act("Orbit", "Orbit"),
                                                try_by(
                                                    "Attack Selector",
                                                    By::Weight,
                                                    [
                                                        worth(
                                                            asked("CombatAIFormulas::CalcGroundAttackChance"),
                                                            act("Ground Attack", "GroundAttack"),
                                                        ),
                                                        worth(
                                                            asked("CombatAIFormulas::CalcHoverChance"),
                                                            act("Hover", "Hover"),
                                                        ),
                                                        worth(
                                                            asked("CombatAIFormulas::CalcDiveBombChance"),
                                                            act("Dive Bomb", "DiveBomb"),
                                                        ),
                                                        worth(
                                                            asked("CombatAIFormulas::CalcPerchAttackChance"),
                                                            act("Perch Attack", "PerchAttack"),
                                                        ),
                                                        worth(
                                                            asked("CombatAIFormulas::CalcFlyingAttackChance"),
                                                            act("Flying Attack", "FlyingAttack"),
                                                        ),
                                                    ],
                                                ),
                                            ],
                                        ),
                                    ),
                                ],
                            ),
                        ),
                    ),
                    valued(is("ActorState::GetFlyState", flying::PERCHED), act("Leave Perch", "Takeoff")),
                    valued(
                        yes("ActorState::GetFlying"),
                        sequence(
                            "Crash Land Sequence",
                            [
                                repeat_until_it_works(
                                    "Wait for Cruise Repeat",
                                    check("Wait for Cruise", is("ActorState::GetFlyState", flying::CRUISING)),
                                ),
                                try_each(
                                    "Land Selector",
                                    [
                                        act("Land", with("Land", [Number(6000.0)])),
                                        act("Land Nearby", with("LandNearby", [Number(6000.0)])),
                                        act("Land Far", "Land"),
                                        act("Wait to Land", "Orbit"),
                                    ],
                                ),
                            ],
                        ),
                    ),
                ],
            ),
        ],
    )
}
