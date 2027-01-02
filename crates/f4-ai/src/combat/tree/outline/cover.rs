//! Trees for cover, flight from a fight, and danger.

use std::f32::consts::PI;

use super::{
    Given::{Asked, Flag, Key, Number},
    Outline, act, act_above, asked, await_event, below, check, choose, claim, context, endless, if_so, link, not,
    only_if, parallel, perhaps, repeat, reset, sequence, try_at_once, try_by, try_each, valued, with, worth, yes,
};
use crate::combat::tree::{By, Claiming, Priority};

/// Hides behind something between attacks.
pub(super) fn use_cover() -> Outline {
    context(
        "Cover Context",
        "ContextCover",
        sequence(
            "Find Cover Sequence",
            [
                if_so(not(yes("ContextCover::CheckAtCoverLocation")), act("Find Cover", "FindCover")),
                endless(
                    "Use Cover Loop",
                    [
                        act("Wait Behind Cover", "WaitBehindCover"),
                        link("Move In Cover After Wait Link", "MoveInCover"),
                        if_so(
                            below("ContextCover::GetTimeInCover", 1.0),
                            act("Wait Before Attack", with("WaitBehindCover", [Asked("fCombatCoverWaitTimeShort")])),
                        ),
                        worth(
                            asked("ContextCover::CalcBlindFireChance"),
                            choose(
                                "Cover Attack Selector",
                                By::Coin,
                                [
                                    act("Attack From Cover", "AttackFromCover"),
                                    act("Blindfire From Cover", "BlindFireFromCover"),
                                ],
                            ),
                        ),
                        link("Move In Cover After Attack Link", "MoveInCover"),
                        if_so(yes("ContextCover::CheckShouldFail"), act("Check Should Fail", "ForceFail")),
                    ],
                ),
            ],
        ),
    )
}

/// Changes the place or the cover.
pub(super) fn move_in_cover() -> Outline {
    sequence(
        "Move In Cover Sequence",
        [
            check("Update Cover Location Data", yes("ContextCover::UpdateCoverLocationData")),
            valued(
                yes("ContextCover::ShouldMoveInCover"),
                choose(
                    "Check Should Move In Cover",
                    By::Place,
                    [
                        act_above(
                            "Ignore Change Direction Failure",
                            "IgnoreFailure",
                            [act("Change Direction", "ChangeCoverDirection")],
                        ),
                        try_each(
                            "Move In Cover Selector",
                            [
                                try_by(
                                    "Move In Cover Chance Selector",
                                    By::Chance,
                                    [
                                        worth(
                                            asked("ContextCover::CalcCoverPairedRushChance"),
                                            act("Paired Rush", "CoverPairedRush"),
                                        ),
                                        worth(
                                            asked("ContextCover::CalcCoverFlankChance"),
                                            act("Flank Cover", "CoverFlank"),
                                        ),
                                        worth(
                                            asked("ContextCover::CalcCoverAdvanceChance"),
                                            try_each(
                                                "Advance/Rush Selector",
                                                [
                                                    act("Advance Cover", "CoverAdvance"),
                                                    only_if(
                                                        yes("ContextCover::CheckAtCoverLocation"),
                                                        act("Rush From Cover", "CoverRush"),
                                                    ),
                                                ],
                                            ),
                                        ),
                                        worth(
                                            asked("ContextCover::CalcChangeStanceChance"),
                                            act("Change Cover Stance", "ChangeCoverStance"),
                                        ),
                                        worth(
                                            asked("ContextCover::CalcChangePositionChance"),
                                            act("Change Cover Position", "ChangeCoverPosition"),
                                        ),
                                        worth(
                                            asked("ContextCover::CalcChangeCoverChance"),
                                            act(
                                                "Change Cover",
                                                with("FindCover", [Asked("fCombatCoverChangeCoverDistance")]),
                                            ),
                                        ),
                                    ],
                                ),
                                act("Change Direction", "ChangeCoverDirection"),
                                only_if(
                                    yes("ContextCover::CheckAtCoverLocation"),
                                    act("Force Success", "ForceSuccess"),
                                ),
                            ],
                        ),
                    ],
                ),
            ),
        ],
    )
}

/// Gets away from danger, such as a grenade.
pub(super) fn avoid_threat() -> Outline {
    await_event(
        "Wait For Threat",
        "CombatNewThreatEvent",
        context(
            "Avoid Threat Context",
            "ContextAvoidThreat",
            try_at_once(
                "Avoid Threat Selector",
                [
                    check("Process Threats", not(yes("ContextAvoidThreat::ProcessThreats"))),
                    only_if(
                        yes("ContextAvoidThreat::CheckShouldEvade"),
                        claim(
                            "Check Should Evade",
                            "Movement",
                            Priority::Critical,
                            Claiming::INTERRUPT,
                            act("Evade Threat", "EvadeThreat"),
                        ),
                    ),
                    only_if(
                        yes("ContextAvoidThreat::CheckShouldDodge"),
                        claim(
                            "Check Should Dodge",
                            "Movement",
                            Priority::Critical,
                            Claiming::INTERRUPT,
                            valued(
                                yes("ContextAvoidThreat::CheckShouldUseCover"),
                                choose(
                                    "Dodge Selector",
                                    By::Place,
                                    [
                                        act("Dodge Threat", "DodgeThreat"),
                                        act("Dodge Threat Using Cover", "AvoidThreatCover"),
                                    ],
                                ),
                            ),
                        ),
                    ),
                    only_if(
                        yes("ContextAvoidThreat::CheckShouldAvoid"),
                        claim(
                            "Check Should Avoid",
                            "Movement",
                            Priority::Critical,
                            Claiming::INTERRUPT,
                            try_each(
                                "Avoid Threat Selector",
                                [
                                    only_if(
                                        yes("ContextAvoidThreat::CheckShouldUseCover"),
                                        act("Avoid Threat Using Cover", "AvoidThreatCover"),
                                    ),
                                    sequence(
                                        "Avoid Threat Sequence",
                                        [
                                            act("Avoid Threat", "AvoidThreat"),
                                            reset("Reset Movement Resource", "Movement"),
                                        ],
                                    ),
                                ],
                            ),
                        ),
                    ),
                ],
            ),
        ),
    )
}

/// Runs away.
pub(super) fn flee() -> Outline {
    context(
        "Flee Context",
        "ContextFlee",
        sequence(
            "Panic Sequence",
            [
                perhaps(asked("fCombatFleePanicChance"), act("Panic", "Panic")),
                repeat(
                    "Flee Repeat",
                    sequence(
                        "Flee Sequence",
                        [
                            check("Start Flee", yes("ContextFlee::StartFlee")),
                            if_so(
                                yes("ContextFlee::CheckShouldFlee"),
                                try_each(
                                    "Flee Selector",
                                    [
                                        act("Flee To Ally", "FleeToAlly"),
                                        act("Flee Through Door", "FleeThroughDoor"),
                                        act("Flee To Cover", "FleeToCover"),
                                        act("Flee", "Flee"),
                                        act("Unrestricted Flee", with("Flee", [Number(1.0)])),
                                        check("Boost Confidence", not(yes("CombatState::BoostConfidence"))),
                                    ],
                                ),
                            ),
                            parallel(
                                "Hide Parallel",
                                [
                                    act("Track Target", "TrackTarget"),
                                    act("Turn Around", with("FaceAngle", [Number(PI), Flag(true)])),
                                    try_each(
                                        "Hide Selector",
                                        [
                                            act("Hide", "Hide"),
                                            check("Boost Confidence", yes("CombatState::BoostConfidence")),
                                        ],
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

/// Hides, and waits.
pub(super) fn hide() -> Outline {
    context(
        "Hide Context",
        "ContextHide",
        act_above(
            "Enable Hiding Flag",
            with("EnableBlackboardFlag", [Key("HidingBlackboardFlag")]),
            [repeat(
                "Hide Repeat",
                sequence(
                    "Hide Sequence",
                    [
                        try_each(
                            "Hide Selector",
                            [
                                act("Hide Behind Cover", "FleeToCover"),
                                only_if(
                                    yes("Actor::IsPlayerTeammate"),
                                    act(
                                        "Hide Near Player",
                                        with("MoveToReference", [Asked("GetPlayer"), Number(-192.0)]),
                                    ),
                                ),
                                act("Find Hiding Place", "Flee"),
                                act("Force Success", "ForceSuccess"),
                            ],
                        ),
                        parallel(
                            "Hide Parallel",
                            [
                                act("Track Target", "TrackTarget"),
                                act("Turn Around", with("FaceAngle", [Number(PI), Flag(true)])),
                                act("Hide", "Hide"),
                            ],
                        ),
                    ],
                ),
            )],
        ),
    )
}

/// Goes where others want it to go.
pub(super) fn movement_request() -> Outline {
    context(
        "Movement Request Context",
        "ContextMovementRequest",
        act_above(
            "Wait For Movement Request",
            "WaitForMovementRequest",
            [sequence(
                "Acquire Movement Resource Sequence",
                [
                    if_so(
                        yes(with("CombatBlackboard::CheckFlag", [Key("CombatBlackboardDisableMovementRequestFlag")])),
                        check("Check Movement Request Disabled", yes("ContextMovementRequest::ClearRequest")),
                    ),
                    claim(
                        "Acquire Movement Resource",
                        "Movement",
                        Priority::Critical,
                        Claiming::empty(),
                        act("Movement Request", "MovementRequest"),
                    ),
                ],
            )],
        ),
    )
}
