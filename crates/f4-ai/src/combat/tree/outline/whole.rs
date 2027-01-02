//! The trees that put the others together.

use super::{
    Given::{Asked, Number},
    Outline, above, act, always, as_long_as, asked, check, choose, claim, context, either, flying, idle, if_so, is,
    item, link, not, numbered, numbered_by, parallel, pause, repeat, sequence, spawn, valued, wait, watch, weapon,
    with, yes,
};
use crate::combat::tree::{By, Claiming, Priority};

/// What the legs do and what the hands do, at the same time.
pub(super) fn combat() -> Outline {
    parallel("Combat Parallel", [link("Movement Link", "Movement"), link("Action Link", "Action")])
}

/// What the hands do, with each weapon or spell on its own.
pub(super) fn action() -> Outline {
    repeat(
        "Action Repeat",
        claim(
            "Acquire Action Resource",
            "Action",
            Priority::Medium,
            Claiming::empty(),
            spawn(
                "Use Equipment Parallel",
                "CombatInventory::GetEquipSlotCount",
                context(
                    "Equipment Slot Context",
                    with("EquipContext", [Asked("Thread::GetChildIndex")]),
                    link("Equipment Slot Action Link", "ActionEquipmentSelector"),
                ),
            ),
        ),
    )
}

/// Equips something, and then does what it is for.
pub(super) fn action_equipment_selector() -> Outline {
    repeat(
        "Action Equipment Selector Repeat",
        valued(
            not(yes("EquipContext::CheckEquipmentChanged")),
            as_long_as(
                "!Action Equipment Dynamic Conditional Node",
                repeat(
                    "Action Equipment Selector Repeat",
                    if_so(yes("EquipContext::CanEquipItem"), sequence("Check Equip", [use_item()])),
                ),
            ),
        ),
    )
}

/// Does what the item at hand is for.
fn use_item() -> Outline {
    numbered_by(
        "EquipContext::GetEquipmentType",
        choose(
            "Action Equipment Selector",
            By::Match,
            [
                numbered(
                    item::MELEE,
                    sequence("Melee Sequence", [act("Equip Weapon", "EquipObject"), link("Melee Link", "Melee")]),
                ),
                numbered(
                    item::RANGED,
                    sequence(
                        "Ranged Sequence",
                        [
                            act("Equip Ranged Weapon", "EquipRangedWeapon"),
                            numbered_by(
                                with("GetWeaponType", [Asked("EquipContext::QEquippedItem")]),
                                choose(
                                    "Ranged Weapon Selector",
                                    By::Match,
                                    [
                                        numbered(weapon::GUN, link("Gun Link", "Gun")),
                                        numbered(weapon::GRENADE, link("Grenade Link", "Grenade")),
                                        numbered(weapon::THROWN, link("Thrown Link", "Throw")),
                                        numbered(weapon::BOW, link("Bow Link", "Bow")),
                                    ],
                                ),
                            ),
                        ],
                    ),
                ),
                numbered(
                    item::SHIELD,
                    sequence("Shield Sequence", [act("Equip Shield", "EquipObject"), link("Block Link", "Block")]),
                ),
                numbered(
                    item::SPELL,
                    sequence("Magic Sequence", [act("Equip Magic", "EquipSpell"), link("Magic Link", "Magic")]),
                ),
                numbered(
                    item::POTION,
                    sequence(
                        "Potion Sequence",
                        [check("Equip Potion", yes("EquipContext::EquipItem")), link("Potion Link", "UsePotion")],
                    ),
                ),
                numbered(
                    item::STAFF,
                    sequence("Staff Sequence", [act("Equip Staff", "EquipObject"), link("Staff Link", "Magic")]),
                ),
                numbered(
                    item::SCROLL,
                    sequence("Scroll Sequence", [act("Equip Scroll", "EquipObject"), link("Scroll Link", "Magic")]),
                ),
                numbered(
                    item::NONE,
                    sequence(
                        "Empty Sequence",
                        [check("Equip Empty", yes("EquipContext::EquipItem")), pause("Equip Pause")],
                    ),
                ),
            ],
        ),
    )
}

/// Where to go, by what is most important at the moment.
pub(super) fn movement() -> Outline {
    sequence(
        "Movement Sequence",
        [
            idle("Initial Movement Delay", asked("fCombatInitialMovementDelayTime")),
            valued(not(yes("IsEquippingItem")), wait("Wait for Equip")),
            parallel(
                "Movement Parallel",
                [
                    link("Check Unreachable Target Link", "CheckUnreachableTarget"),
                    link("Movement Request Link", "MovementRequest"),
                    link("Acquire Object Link", "AcquireObject"),
                    claim(
                        "Acquire Movement Resource",
                        "Movement",
                        Priority::Medium,
                        Claiming::empty(),
                        repeat(
                            "Movement Repeat",
                            watch(
                                "!Movement Selector",
                                0.25,
                                [
                                    valued(
                                        not(yes("Actor::CanMove")),
                                        act("Cannot Move ", with("MovementIdle and TrackTarget", [Number(10000.0)])),
                                    ),
                                    valued(
                                        either(yes("Actor::CanFly"), not(is("ActorState::GetFlyState", flying::NOT))),
                                        link("Flight Link", "Flight"),
                                    ),
                                    valued(
                                        yes("HasInvalidLocation"),
                                        link("Find Valid Location Link", "FindValidLocation"),
                                    ),
                                    valued(
                                        not(yes("CombatController::CheckCombatArea")),
                                        link("Return to Combat Area Link", "ReturnToCombatArea"),
                                    ),
                                    valued(
                                        either(yes("CombatState::CheckShouldFlee"), yes("Actor::IsInBleedout")),
                                        link("Flee Link", "Flee"),
                                    ),
                                    valued(yes("CombatState::CheckShouldHide"), link("Hide Link", "Hide")),
                                    valued(yes("CheckShouldSearch"), link("Search Link", "Search")),
                                    valued(
                                        above("CombatInventory::QRawMaxRange", 1024.0),
                                        link("Ranged Movement Link", "RangedMovement"),
                                    ),
                                    always(link("Close Movement Link", "CloseMovement")),
                                ],
                            ),
                        ),
                    ),
                    link("Avoid Threat Link", "AvoidThreat"),
                ],
            ),
        ],
    )
}
