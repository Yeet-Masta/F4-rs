//! Trees for creatures that run at their target.

use super::{
    Given::{Count, Flag, Key, Number},
    Outline, act, always, animation, asked, choose, context, idle, if_lucky, link, perhaps, repeat, sequence, speed,
    tell, try_each, valued, watch, with, worth, yes,
};
use crate::combat::tree::{By, Number::Fixed};

/// Runs at the target and past it.
pub(super) fn charging_movement() -> Outline {
    context(
        "Charging Movement Context",
        "ContextChargingMovement",
        repeat(
            "Charging Movement Repeat",
            try_each(
                "Action Selector",
                [
                    if_lucky(
                        asked("ContextChargingMovement::CalcInitialStompRoarChance"),
                        sequence(
                            "Initial Stomp-Roar",
                            [
                                act(
                                    "Stomp-Roar",
                                    with("Animate", [Count(animation::INTIMIDATE), Count(1), Flag(false)]),
                                ),
                                act(
                                    "Set Stomp Roar Flag",
                                    with("SetBlackboardFlag", [Key("InitialFlourishBlackboardFlag"), Flag(true)]),
                                ),
                            ],
                        ),
                    ),
                    if_lucky(
                        asked("ContextChargingMovement::CalcTooLongWithoutHittingChance"),
                        sequence(
                            "Charging Close Movement (Too Long Without Hitting Target)",
                            [
                                tell("Reset Timer", "ContextChargingMovement::ResetTooLongWithoutHittingTimer"),
                                link("ChargingCloseMovement", "ChargingCloseMovement"),
                            ],
                        ),
                    ),
                    if_lucky(
                        asked("ContextChargingMovement::CalcFlipVeryNearDynamicObjectChance"),
                        act("Flip-Throw Nearby Dynamic Object", "FlipDynamicObject"),
                    ),
                    if_lucky(
                        asked("ContextChargingMovement::CalcFlipDynamicObjectChance"),
                        act("Flip-Throw Dynamic Object", "FlipDynamicObject"),
                    ),
                    if_lucky(
                        asked("ContextChargingMovement::CalcAOEAttackChance"),
                        act("CombatBehaviorAOEAttack", "AOEAttack"),
                    ),
                    if_lucky(asked("ContextChargingMovement::CalcAllowSprintChance"), charge_past()),
                    if_lucky(
                        asked("ContextChargingMovement::CalcSideswipeChance"),
                        sequence(
                            "Sideswipe Sequence",
                            [
                                act("Withdraw (Before Sideswipe)", "Withdraw"),
                                act("Sideswipe", "Sideswipe"),
                                act("Sprint Away (After Sideswipe)", "SprintAway"),
                                act(
                                    "Withdraw (After Sideswipe)",
                                    with("Withdraw", [Count(speed::SPRINT), Count(speed::RUN)]),
                                ),
                            ],
                        ),
                    ),
                    if_lucky(
                        asked(with("ContextChargingMovement::CalcRelentChance", [Flag(true)])),
                        sequence(
                            "Relent Sequence",
                            [
                                act("Relent", with("Withdraw", [Count(speed::RUN), Count(speed::RUN), Flag(true)])),
                                act(
                                    "Roar (After Relent)",
                                    with("Animate", [Count(animation::INTIMIDATE), Count(0), Flag(true)]),
                                ),
                            ],
                        ),
                    ),
                    always(link("Charging Close Movement Link", "ChargingCloseMovement")),
                ],
            ),
        ),
    )
}

/// Runs past the target, with a swing at it, and turns around.
fn charge_past() -> Outline {
    sequence(
        "Charge Past Sequence",
        [
            act("Withdraw (Before Charge)", "Withdraw"),
            perhaps(
                asked("ContextChargingMovement::CalcChargePastRoarChance"),
                sequence(
                    "Potential Roar (Before Charge)",
                    [
                        tell(
                            "Reset Roar Timer",
                            with("ContextChargingMovement::SetTimeUntilChargeRoarAllowed", [Number(15.0)]),
                        ),
                        act(
                            "Roar (Before Charge)",
                            with("Animate", [Count(animation::INTIMIDATE), Count(1), Flag(true)]),
                        ),
                    ],
                ),
            ),
            act("Charge", "ChargePast"),
            act("Sprint Away (After Charge)", "SprintAway"),
            act("Withdraw (After Charge)", with("Withdraw", [Count(speed::SPRINT), Count(speed::RUN)])),
        ],
    )
}

/// Moves around the target between two charges.
pub(super) fn charging_close_movement() -> Outline {
    try_each(
        "Action Selector",
        [watch(
            "Charging Movement Dynamic Selector",
            1.0,
            [
                valued(
                    yes(with("ContextChargingMovement::CheckShouldFlipThrow", [Flag(true)])),
                    act("Abort Dynamic Movement to Flip-Throw Nearby Dynamic Object", "ForceFail"),
                ),
                valued(
                    yes("ContextChargingMovement::CheckDisengage"),
                    sequence(
                        "Disengage From Standard Close Actions; Return to Charging Actions",
                        [
                            tell("Reset Timer", "ContextChargingMovement::ResetDisengageTimer"),
                            act("Return to charging actions", "ForceFail"),
                        ],
                    ),
                ),
                valued(
                    yes("ContextCloseMovement::CheckOutOfRange"),
                    try_each(
                        "Out of Range Movement Selector",
                        [
                            act("Sprint Back Into Range", with("ChargePast", [Flag(true)])),
                            act("Advance", "Advance"),
                            act("Surround", "Surround"),
                            idle("Charging Movement Idle", Fixed(0.25)),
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
                            idle("Charging Movement Idle", Fixed(0.25)),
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
                        idle("Charging Movement Idle", Fixed(0.25)),
                    ],
                )),
            ],
        )],
    )
}
