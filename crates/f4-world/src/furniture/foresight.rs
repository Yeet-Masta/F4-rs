//! What conditions say about furniture before somebody is in it.
//!
//! The idles for getting into furniture have conditions that are about the moment when it happens: whether somebody sits
//! already, or what weapon is drawn. Whoever looks for a way in does not want to hear of those. So each kind of question
//! counts as true, counts as false, or is asked, by a list that the game has.

use f4_forms::condition::{Condition, Conditions, Subject};

/// How much of the conditions of idles is asked while somebody looks for a way into furniture or out of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Foresight {
    /// From where one gets to the marker, in the bits of [`Marker::entries`](f4_forms::activator::Marker::entries).
    pub entries: u32,
    /// Whether the questions that are not in the list are asked. Otherwise they count as true.
    pub asks_others: bool,
}

impl Default for Foresight {
    /// For furniture as a whole: any way in will do.
    fn default() -> Self {
        Self { entries: u32::MAX, asks_others: false }
    }
}

/// Who the conditions are about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct About {
    /// Whether nobody uses anything: who would use it and what would be used are the same, or neither is known.
    pub is_alone: bool,
    /// Whether one of the two has a behavior graph.
    pub has_graph: bool,
}

/// What to do with a condition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    /// Ask.
    Ask,
    /// It is not asked, and counts as this.
    Is(bool),
}

impl Foresight {
    /// Whether the conditions of an idle are true, as far as one can know before. `ask` answers one of them.
    pub fn holds(&self, conditions: &Conditions, about: About, mut ask: impl FnMut(&Condition) -> bool) -> bool {
        conditions.hold(|condition| match self.verdict(condition, about) {
            Verdict::Ask => ask(condition),
            Verdict::Is(answer) => answer,
        })
    }

    fn verdict(&self, condition: &Condition, about: About) -> Verdict {
        let ask_if = |can_know| if can_know { Verdict::Ask } else { Verdict::Is(true) };
        match condition.function {
            // What somebody is or has: GetItemCount, GetIsRace, GetIsID, GetIsGhost, GetIsUsedItem, GetIsUsedItemType,
            // IsInCombat, IsEssential, IsChild, IsInList, GetIsObjectType, IsCarryable, HasKeyword, GetActivationHeight,
            // GetKnockedStateEnum, CurrentFurnitureHasKeyword.
            47 | 69 | 72 | 237 | 246 | 247 | 289 | 354 | 365 | 372 | 432 | 487 | 560 | 680 | 725 | 766 => {
                ask_if(condition.subject == Subject::Target || !about.is_alone)
            }
            // What somebody does at the moment: GetValue, GetLineOfSight, GetDead, GetSleeping, IsWeaponMagicOut,
            // GetSitting, IsSwimming, IsSneaking, IsRidingMount, IsWeaponInList, GetPlayerTeammate, IsSprinting,
            // GetRelativeAngle, where a path leads, GetMovementSpeed, IsAttacking, WornHasKeyword, the speed on a path,
            // GetActorStance, MovementIdleMatches, GetActionData, IsMidAction, IsMeleeAttacking, PathingRequestedQuickTurn.
            14
            | 27
            | 46
            | 49
            | 101
            | 159
            | 185
            | 286
            | 327
            | 398
            | 453
            | 568
            | 584
            | 619..=623
            | 672
            | 682..=684
            | 729
            | 744
            | 747
            | 790
            | 795
            | 812 => Verdict::Is(true),
            // GetCurrentAIProcedure, GetPlantedExplosive.
            143 | 427 => Verdict::Is(false),
            // IsFurnitureEntryType, IsFurnitureExitType.
            439 | 637 => Verdict::Is(condition.parameters[0].number & self.entries != 0),
            // GetGraphVariableFloat, GetGraphVariableInt.
            447 | 675 => ask_if(condition.subject == Subject::Itself && about.has_graph),
            _ => ask_if(self.asks_others),
        }
    }
}
