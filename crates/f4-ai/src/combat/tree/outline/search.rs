//! Trees for lost targets, things on the ground, and the way back.

use super::{
    Given::{Asked, Count, Nothing, Number},
    Outline, act, always, asked, await_event, below, both, choose, claim, context, idle, if_so, link, more_than, not,
    only_if, parallel, repeat, repeat_after_pause, search_place, sequence, tell, try_each, valued, wait_while, watch,
    with, yes,
};
use crate::combat::tree::{By, Claiming, Number::Fixed, Priority};

/// Looks for a target that is lost.
pub(super) fn search() -> Outline {
    context(
        "Search Context",
        "ContextSearch",
        sequence(
            "Search Sequence",
            [
                try_each(
                    "Search Start Selector",
                    [
                        only_if(
                            not(yes("CombatGroup::GetTargetObserved")),
                            idle("Wait to Start Search", asked("CombatAIFormulas::CalcSearchStartWaitTime")),
                        ),
                        only_if(not(yes("CombatGroup::GetTargetIdentified")), act("Take Cover", "SearchTakeCover")),
                        act("Force Success", "ForceSuccess"),
                    ],
                ),
                repeat(
                    "Search Repeat",
                    parallel(
                        "Search Parallel",
                        [
                            sequence(
                                "Search Sequence",
                                [
                                    try_each(
                                        "Search Selector",
                                        [
                                            act(
                                                "Search Location",
                                                with("SearchLocation", [Count(search_place::IMPORTANT)]),
                                            ),
                                            act("Search", with("Search", [Count(search_place::IMPORTANT)])),
                                            act(
                                                "Search Unimportant Location",
                                                with("SearchLocation", [Count(search_place::STANDARD)]),
                                            ),
                                            act("Search Wander", with("SearchWander", [Count(search_place::STANDARD)])),
                                            act("Search Center", with("SearchCenter", [Count(search_place::STANDARD)])),
                                            sequence(
                                                "Idle Sequence",
                                                [
                                                    act("Search Idle", with("MovementIdle", [Number(0.25)])),
                                                    act("Fail Search", "ForceFail"),
                                                ],
                                            ),
                                        ],
                                    ),
                                    try_each(
                                        "Investigate Selector",
                                        [
                                            only_if(
                                                yes("ActorState::IsInCover"),
                                                act(
                                                    "Investigating From Cover",
                                                    with(
                                                        "SearchInvestigateFromCover",
                                                        [Asked("fCombatSearchInvestigateTime")],
                                                    ),
                                                ),
                                            ),
                                            act("Investigating Door", "SearchInvestigateDoor"),
                                            only_if(
                                                more_than(
                                                    "ContextSearch::QCurrentSearchPriority",
                                                    search_place::IMPORTANT,
                                                ),
                                                idle("Investigating", asked("fCombatSearchInvestigateTime")),
                                            ),
                                            idle("Looking", asked("fCombatSearchLookTime")),
                                        ],
                                    ),
                                    tell("!Clear Cover Location", with("ContextSearch::SetCoverLocation", [Nothing])),
                                ],
                            ),
                            wait_while("!Find Search Location", not(yes("ContextSearch::CheckForNewSearchLocation"))),
                        ],
                    ),
                ),
            ],
        ),
    )
}

/// Gets a weapon, ammunition or a turret nearby.
pub(super) fn acquire_object() -> Outline {
    repeat_after_pause(
        "!Acquire Object Repeat",
        0.25,
        context(
            "Acquire Object Context",
            "ContextAcquireObject",
            sequence(
                "Find Object Sequence",
                [
                    act("Find Object", "FindObject"),
                    claim(
                        "Acquire Movement Resource",
                        "Movement",
                        Priority::High,
                        Claiming::ONCE,
                        valued(
                            yes("ContextAcquireObject::IsFurniture"),
                            choose(
                                "Acquire Object Selector",
                                By::Place,
                                [
                                    sequence(
                                        "Acquire Weapon Sequence",
                                        [
                                            act(
                                                "Move to Weapon",
                                                with("FollowPath", [Asked("ContextAcquireObject::RetrievePath")]),
                                            ),
                                            claim(
                                                "Acquire Action Resource",
                                                "Action",
                                                Priority::High,
                                                Claiming::ONCE,
                                                sequence(
                                                    "Acquire Weapon/Ammo Sequence",
                                                    [
                                                        act(
                                                            "Acquire Weapon",
                                                            with(
                                                                "AcquireItem",
                                                                [Asked("ContextAcquireObject::QObject")],
                                                            ),
                                                        ),
                                                        if_so(
                                                            yes("ContextAcquireObject::QHasSecondaryObject"),
                                                            act(
                                                                "Acquire Ammo",
                                                                with(
                                                                    "AcquireItem",
                                                                    [Asked("ContextAcquireObject::QSecondaryObject")],
                                                                ),
                                                            ),
                                                        ),
                                                        idle("Acquire Idle", Fixed(0.01)),
                                                    ],
                                                ),
                                            ),
                                        ],
                                    ),
                                    sequence(
                                        "Acquire Furniture Sequence",
                                        [
                                            if_so(
                                                yes("ContextAcquireObject::QHasSecondaryObject"),
                                                act(
                                                    "Acquire Furniture Object",
                                                    with(
                                                        "AcquireItem",
                                                        [Asked("ContextAcquireObject::QSecondaryObject")],
                                                    ),
                                                ),
                                            ),
                                            act(
                                                "Acquire Furniture",
                                                with("AcquireFurniture", [Asked("ContextAcquireObject::QObject")]),
                                            ),
                                            if_so(
                                                yes("AIProcess::IsInCombatFurniture"),
                                                act("Use Turret", "UseTurret"),
                                            ),
                                            idle("Acquire Idle", Fixed(0.01)),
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

/// Goes back to where it is to fight.
pub(super) fn return_to_combat_area() -> Outline {
    act("Return To Combat Area", "ReturnToCombatArea")
}

/// Gets out of a place where it cannot walk.
pub(super) fn find_valid_location() -> Outline {
    choose(
        "Find Valid Location Selector",
        By::Condition,
        [
            valued(yes("Actor::IsOnWaterTriangle"), act("Find Valid Location", "FindValidLocation")),
            valued(
                yes("Actor::IsOnInvalidTriangle"),
                act("Find Valid Large Actor Location", "FindValidLocationLargeActor"),
            ),
            always(act("Find Valid Navmesh Location", "FindValidLocationOnNavmesh")),
        ],
    )
}

/// Finds out whether it can get to the target.
pub(super) fn check_unreachable_target() -> Outline {
    sequence(
        "Check Unreachable Target Sequence",
        [
            if_so(
                more_than("CombatState::QUnreachableTargetCount", 0),
                act("Check Unreachable Target Initial", "CheckUnreachableTarget"),
            ),
            await_event(
                "!Wait For Unreachable Target Event",
                "CombatUnreachableTargetAddedEvent",
                act("Check Unreachable Target", "CheckUnreachableTarget"),
            ),
        ],
    )
}

/// Fights while nobody looks closely.
pub(super) fn low_combat() -> Outline {
    repeat(
        "Low Combat Repeat",
        watch(
            "!Low Combat Selector",
            1.0,
            [
                valued(yes("CombatState::CheckShouldFlee"), link("Flee Link", "Flee")),
                valued(
                    not(yes("CombatController::CheckCombatArea")),
                    link("Return to Combat Area Link", "ReturnToCombatArea"),
                ),
                valued(
                    both(
                        not(yes("CombatState::QTargetLost")),
                        below("CombatUtilities::CalculateDistanceSquared", 4194304.0),
                    ),
                    act("Attack", "AttackLow"),
                ),
                valued(not(yes("CombatState::QTargetLost")), act("Pursue", "PursueTarget")),
                valued(yes("CombatGroup::IsSearching"), link("Search Link", "Search")),
            ],
        ),
    )
}
