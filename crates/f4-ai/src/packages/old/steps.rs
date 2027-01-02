//! The steps of packages of older kinds, and what people do for each.

use f4_save::actor::Attention;

use super::deeds::Deed;

use crate::packages::rules::kind::Action;

macro_rules! steps {
    ($($(#[$doc:meta])* $name:ident)*) => {
        /// A step of a package that has no steps of its own. What people do for one [`Action`] is a few of these, one
        /// after the other.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Step {
            $($(#[$doc])* $name,)*
        }

        impl Step {
            /// All of them, in the order of their numbers in the game, which begin with 0.
            pub const ALL: &[Self] = &[$(Self::$name,)*];
        }
    };
}

steps! {
    /// Go to the place.
    Travel
    /// Walk around there.
    Wander
    /// Use the target.
    Activate
    /// Get the target.
    Acquire
    /// Sleep.
    Sleep
    /// Eat.
    Eat
    /// Follow the target.
    Follow
    /// Bring the target to the place.
    Escort
    /// Call for help.
    Alarm
    /// Flee.
    Flee
    /// Give up. Nobody does it.
    Yield
    /// Talk.
    Dialogue
    /// Wait until the target is near.
    Wait
    /// Go to the target.
    TravelToTarget
    /// Run after the target.
    Pursue
    /// Greet somebody.
    Greet
    /// Let the target follow.
    CreateFollow
    /// Watch a fight.
    ObserveCombat
    /// Listen to others. Nobody does it.
    ObserveDialogue
    /// Say something to somebody dead.
    GreetDead
    /// Warn the target.
    Warn
    /// Get up.
    GetUp
    /// Get on a horse.
    Mount
    /// Get off it.
    Dismount
    /// Do nothing.
    DoNothing
    /// Tell somebody that one is there.
    Notify
    /// Go beside the target.
    Accompany
    /// Use something at the place.
    UseItemAt
    /// Feed on somebody who sleeps.
    VampireFeed
    /// Wait in hiding.
    WaitInAmbush
    /// Come up for air.
    Surface
    /// Wait for a spell.
    WaitForSpell
    /// Choose a spell. Nobody does it.
    ChooseSpell
    /// Keep away from something without a fight.
    FleeWithoutCombat
    /// Put clothes away.
    RemoveWornItems
    /// Search.
    Search
    /// Make room for somebody who gets on a mount.
    ClearMountPosition
    /// Nobody knows what it was for.
    Unused
    /// Step out of the way.
    AvoidReference
    /// Put armor away. Nobody does it.
    UnequipArmor
    /// Take something back from a thief.
    TakeBackItem
    /// Spend time in a place.
    Sandbox
    /// Use an idle marker.
    UseIdleMarker
    /// Go from marker to marker.
    Patrol
    /// React to a bump.
    BumpReaction
    /// Pick up a grenade and throw it back.
    GrenadeReaction
    /// Guard something.
    Guard
    /// Search after an alarm.
    AlertSearch
    /// Go to somebody and begin to talk.
    DialogueActivate
    /// Shoot at something.
    UseWeapon
    /// Wait because something is in the way.
    MovementBlocked
    /// Feed on somebody dead.
    CannibalFeed
    /// Do the steps of the package.
    Custom
    /// Land.
    Land
    /// Get out of power armor.
    ClearPowerArmorExit
    /// Nothing is left.
    Done
}

impl Action {
    /// What people do for it, one after the other, without the end.
    pub const fn step_list(self) -> &'static [Step] {
        use Step as S;
        match self {
            Self::Travel => &[S::Travel],
            Self::Wander => &[S::Travel, S::Wander],
            Self::FindAndActivate => &[S::Travel, S::Activate],
            Self::Acquire => &[S::Travel, S::Acquire],
            Self::Sleep => &[S::Travel, S::Sleep, S::Wander],
            Self::Eat => &[S::Travel, S::Eat, S::Wander],
            Self::FollowWithEscort => &[S::Wait, S::Follow],
            Self::AmbushFollow => &[S::Travel, S::Wait, S::Follow],
            Self::EscortPerson => &[S::CreateFollow, S::TravelToTarget, S::Wait, S::Escort],
            Self::EscortObject => &[S::Acquire, S::Escort],
            Self::Dialogue => &[S::Travel, S::DialogueActivate, S::Dialogue],
            Self::Alarm => &[S::Alarm, S::Pursue, S::FleeWithoutCombat, S::TakeBackItem],
            Self::Activate => &[S::TravelToTarget, S::Activate],
            Self::Greet => &[S::Greet],
            Self::ObserveCombat => &[S::ObserveCombat],
            Self::ObserveDialogue => &[S::ObserveDialogue],
            Self::TalkToDead => &[S::Travel, S::GreetDead],
            Self::Flee => &[S::Flee],
            Self::Trespass => &[S::Pursue, S::Warn],
            Self::GetUp => &[S::GetUp],
            Self::FindPerson => &[S::Travel, S::Activate, S::Wait],
            Self::Mount => &[S::Travel, S::Mount],
            Self::Dismount => &[S::Dismount],
            Self::DoNothing => &[S::DoNothing],
            Self::AcquireAny => &[S::Travel, S::Acquire, S::Wander],
            Self::Accompany => &[S::TravelToTarget, S::Accompany],
            Self::UseItemAt => &[S::Acquire, S::Travel, S::UseItemAt],
            Self::VampireFeed => &[S::VampireFeed],
            Self::Ambush => &[S::Travel, S::WaitInAmbush],
            Self::Surface => &[S::Surface],
            Self::FleeWithoutCombat => &[S::FleeWithoutCombat],
            Self::Search => &[S::AlertSearch, S::Search],
            Self::ClearMountPosition => &[S::ClearMountPosition],
            Self::AvoidReference => &[S::AvoidReference],
            Self::Sandbox => &[S::Travel, S::Sandbox],
            Self::Patrol => &[S::Patrol],
            Self::BumpReaction => &[S::BumpReaction],
            Self::GrenadeReaction => &[S::GrenadeReaction, S::Flee],
            Self::Guard => &[S::GetUp, S::Guard],
            Self::StealWarning => &[S::Warn, S::TakeBackItem],
            Self::PickpocketWarning => &[S::Warn, S::TakeBackItem],
            Self::UseWeapon => &[S::Acquire, S::Travel, S::UseWeapon],
            Self::Follow => &[S::Follow],
            Self::MovementBlocked => &[S::MovementBlocked],
            Self::Cannibal => &[S::CannibalFeed],
            Self::WaitForDialogue | Self::Custom | Self::KeepAnEyeOn | Self::WarnToLeave | Self::CustomFlee => {
                &[S::Custom]
            }
            Self::Land => &[S::Land],
            Self::ClearPowerArmorExit => &[S::ClearPowerArmorExit],
        }
    }

    /// What people do who are at a place of the list. Behind its end, they are done.
    pub fn step_at(self, place: u32) -> Step {
        let step = usize::try_from(place).ok().and_then(|place| self.step_list().get(place));
        step.copied().unwrap_or(Step::Done)
    }

    /// Whether the game still makes packages for it.
    ///
    /// Plugins have only packages with steps, so what is not here is never done: the code for it is left from games
    /// before this one. Some functions of it are still used by others. A script can still ask for
    /// [`UseWeapon`](Self::UseWeapon), and only the player travels like this, through a door, or sits down.
    pub const fn is_made(self) -> bool {
        matches!(
            self,
            Self::Travel
                | Self::FollowWithEscort
                | Self::Dialogue
                | Self::Alarm
                | Self::ObserveCombat
                | Self::TalkToDead
                | Self::Flee
                | Self::Trespass
                | Self::GetUp
                | Self::Mount
                | Self::Dismount
                | Self::DoNothing
                | Self::VampireFeed
                | Self::Surface
                | Self::ClearMountPosition
                | Self::WaitForDialogue
                | Self::AvoidReference
                | Self::BumpReaction
                | Self::Guard
                | Self::StealWarning
                | Self::UseWeapon
                | Self::Follow
                | Self::MovementBlocked
                | Self::Cannibal
                | Self::Custom
                | Self::Land
                | Self::KeepAnEyeOn
                | Self::WarnToLeave
                | Self::CustomFlee
                | Self::ClearPowerArmorExit
        )
    }
}

/// How much of a step people do. Who is not seen does it in a simpler way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Detail {
    /// Everything that one can see.
    Full,
    /// Without what only matters from close by. For some steps, this is all that there is.
    Middle,
    /// Only the results.
    Low,
}

/// What somebody does for a step in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Chore {
    /// The step itself.
    Do(Step, Detail),
    /// Nothing but to go on, with the step so many places further.
    GoOn(u32),
    /// End what interrupts their package.
    EndInterruption,
    /// Nothing. The step has no end either, until the package is over or they are looked at more closely.
    Nothing,
}

/// What somebody does in a frame, by how closely the game looks at them.
///
/// With [`Attention::Low`], nobody [escorts](Step::Escort) others for a package that is not one to follow, escort,
/// accompany or flee. No other has that step.
pub const fn chore(step: Step, attention: Attention) -> Chore {
    match attention {
        Attention::High => chore_in_sight(step),
        Attention::MiddleHigh => chore_nearby(step),
        Attention::MiddleLow => chore_far_away(step, true),
        Attention::Low => chore_far_away(step, false),
    }
}

/// What the players see.
const fn chore_in_sight(step: Step) -> Chore {
    use Step as S;
    match step {
        // There is only one way to talk, for everybody near enough.
        S::Dialogue => Chore::Do(step, Detail::Middle),
        S::WaitForSpell | S::GrenadeReaction => Chore::GoOn(1),
        // Who shoots at something because a script says so does nothing here.
        S::Escort
        | S::Yield
        | S::ObserveDialogue
        | S::ChooseSpell
        | S::Search
        | S::Unused
        | S::UnequipArmor
        | S::Sandbox
        | S::Patrol
        | S::AlertSearch
        | S::UseWeapon => Chore::Nothing,
        S::Travel
        | S::Wander
        | S::Activate
        | S::Acquire
        | S::Sleep
        | S::Eat
        | S::Follow
        | S::Alarm
        | S::Flee
        | S::Wait
        | S::TravelToTarget
        | S::Pursue
        | S::Greet
        | S::CreateFollow
        | S::ObserveCombat
        | S::GreetDead
        | S::Warn
        | S::GetUp
        | S::Mount
        | S::Dismount
        | S::DoNothing
        | S::Notify
        | S::Accompany
        | S::UseItemAt
        | S::VampireFeed
        | S::WaitInAmbush
        | S::Surface
        | S::FleeWithoutCombat
        | S::RemoveWornItems
        | S::ClearMountPosition
        | S::AvoidReference
        | S::TakeBackItem
        | S::UseIdleMarker
        | S::BumpReaction
        | S::Guard
        | S::DialogueActivate
        | S::MovementBlocked
        | S::CannibalFeed
        | S::Custom
        | S::Land
        | S::ClearPowerArmorExit
        | S::Done => Chore::Do(step, Detail::Full),
    }
}

/// For those who have a model, but are not seen.
const fn chore_nearby(step: Step) -> Chore {
    use Step as S;
    match step {
        S::Travel
        | S::Activate
        | S::Acquire
        | S::Eat
        | S::Follow
        | S::Escort
        | S::Alarm
        | S::Flee
        | S::Dialogue
        | S::Wait
        | S::TravelToTarget
        | S::Pursue
        | S::CreateFollow
        | S::GetUp
        | S::Accompany
        | S::FleeWithoutCombat
        | S::RemoveWornItems
        | S::DialogueActivate
        | S::Done => Chore::Do(step, Detail::Middle),
        S::Notify | S::MovementBlocked | S::Custom => Chore::Do(step, Detail::Full),
        S::UseItemAt | S::WaitInAmbush | S::UseWeapon => Chore::Do(step, Detail::Low),
        S::AvoidReference | S::Land => Chore::GoOn(1),
        S::TakeBackItem => Chore::GoOn(2),
        S::Wander
        | S::Sleep
        | S::Yield
        | S::Greet
        | S::ObserveCombat
        | S::ObserveDialogue
        | S::GreetDead
        | S::Warn
        | S::Mount
        | S::Dismount
        | S::DoNothing
        | S::VampireFeed
        | S::Surface
        | S::WaitForSpell
        | S::ChooseSpell
        | S::Search
        | S::ClearMountPosition
        | S::Unused
        | S::UnequipArmor
        | S::Sandbox
        | S::UseIdleMarker
        | S::Patrol
        | S::BumpReaction
        | S::GrenadeReaction
        | S::Guard
        | S::AlertSearch
        | S::CannibalFeed
        | S::ClearPowerArmorExit => Chore::Nothing,
    }
}

/// For everybody without a model. `is_loaded` says whether their cell is loaded.
const fn chore_far_away(step: Step, is_loaded: bool) -> Chore {
    use Step as S;
    match step {
        S::Travel
        | S::Activate
        | S::Acquire
        | S::Follow
        | S::Escort
        | S::Alarm
        | S::Flee
        | S::Wait
        | S::TravelToTarget
        | S::Pursue
        | S::CreateFollow
        | S::Accompany
        | S::UseItemAt
        | S::WaitInAmbush
        | S::FleeWithoutCombat
        | S::DialogueActivate
        | S::UseWeapon
        | S::Done => Chore::Do(step, Detail::Low),
        S::Notify | S::Guard | S::MovementBlocked | S::Custom => Chore::Do(step, Detail::Full),
        S::RemoveWornItems if !is_loaded => Chore::Do(step, Detail::Middle),
        S::AvoidReference if is_loaded => Chore::GoOn(1),
        S::Land => Chore::GoOn(1),
        S::TakeBackItem => Chore::GoOn(2),
        S::Dialogue => Chore::EndInterruption,
        S::RemoveWornItems
        | S::AvoidReference
        | S::Wander
        | S::Sleep
        | S::Eat
        | S::Yield
        | S::Greet
        | S::ObserveCombat
        | S::ObserveDialogue
        | S::GreetDead
        | S::Warn
        | S::GetUp
        | S::Mount
        | S::Dismount
        | S::DoNothing
        | S::VampireFeed
        | S::Surface
        | S::WaitForSpell
        | S::ChooseSpell
        | S::Search
        | S::ClearMountPosition
        | S::Unused
        | S::UnequipArmor
        | S::Sandbox
        | S::UseIdleMarker
        | S::Patrol
        | S::BumpReaction
        | S::GrenadeReaction
        | S::AlertSearch
        | S::CannibalFeed
        | S::ClearPowerArmorExit => Chore::Nothing,
    }
}

/// What somebody does who [uses something](Step::UseItemAt) or [shoots](Step::UseWeapon) while nobody sees them: nothing but
/// to go back to where it is, or on. `ends` says whether the package is done once they did it.
pub fn use_unseen(is_at_place: bool, ends: bool) -> Option<Deed> {
    if is_at_place { ends.then_some(Deed::GoOn(1)) } else { Some(Deed::GoOn(-1)) }
}
