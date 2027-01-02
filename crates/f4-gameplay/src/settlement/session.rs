//! The time in which the player builds in a settlement: how it begins, what is done in each picture, and how it ends.
//!
//! The lists of [`Step`]s only say what has to be done, in the order of the original. Where the thing in the player's
//! hands is, is not in them.

use f4_core::settings::settings;
use f4_forms::FormId;

settings! {
    /// How far the player can go.
    pub struct AreaLimit {
        /// How long the player may be outside, in seconds.
        seconds: f32 = Game("fPlayerOutsideBuildAreaTimerDuration", 5.0),
    }
}

/// What has to be done while the player builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    /// Look through the player's eyes.
    ForceFirstPerson,
    /// Go back to seeing the player from behind.
    ForceThirdPerson,
    /// Let the camera turn around the player when nothing happens, or not.
    AllowIdleCamera(bool),
    /// Only let the player walk, look around, jump, and open the menu of the game and the console.
    LimitControls,
    /// Let the player do everything again.
    FreeControls,
    /// Find out what the menu has here.
    BuildMenu,
    /// Give the workbench room for its power and for what is stored, if it has none. Saves have it from then on.
    AddSettlement,
    /// Show the marks around the settlement that are linked to the workbench, or hide them.
    ShowBorder(bool),
    /// Put what is in the other workbenches of the settlement, such as the one for weapons, into its container.
    EmptyWorkbenches,
    /// Put what is in the containers together for building, as [`sharing`](super::sharing) says.
    ShareContainers,
    /// Forget the containers.
    ForgetContainers,
    /// Take the size of the settlement, and how large it can be, from the workbench.
    TakeSize,
    /// Open the menu.
    ShowMenu,
    /// Close the menu. If the player can come back, it waits for that.
    HideMenu {
        /// Whether the player can come back.
        can_return: bool,
    },
    /// Add up the power and all resources at once.
    AddUpResources,
    /// Tell the workbench that the player begins to build, or stops.
    TellMode(bool),
    /// Give what can be scrapped and has no body in the world of physics a small ball, so that one can point at it.
    AddBodies,
    /// Take these balls away.
    RemoveBodies,
    /// Put back what the player holds.
    CancelEdit,
    /// Take away what the player was about to build.
    RemoveOffer,
    /// Let the player put the weapon away.
    PutWeaponAway,
    /// Let go what has nothing below it any more.
    DropUnsupported,
    /// Add up the resources of the settlements that [wait](super::resources::Waiting) for it.
    AddUpWaiting,
    /// Take up what belongs to the thing that the player has just taken.
    TakeAlong,
    /// Look for [roofs](super::beds) over all beds, and add up the resources.
    CheckBeds,
}

/// Something that the player is told about the border of the settlement. The workbench menu is told too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Notice {
    /// The player is outside, and has so many seconds to come back.
    Outside(f32),
    /// The player came back in time.
    BackInside,
    /// The player was outside for too long, and building ends.
    TooLate,
}

/// A request to stop building, which is done at the beginning of the next picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leaving {
    /// Whether the player can come back.
    pub can_return: bool,
}

/// What is there while the player builds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    /// The workbench, if the player builds now.
    workbench: Option<FormId>,
    /// The workbench of the last time.
    last: Option<FormId>,
    /// Whether the player saw everything through their own eyes before.
    was_first_person: bool,
    /// How long nothing can be built, in seconds.
    pause: f32,
    /// How long the player can still be outside, or 0 inside.
    time_outside: f32,
    /// Whether the player stops.
    leaving: Option<Leaving>,
    /// Whether something was built, moved or taken away that can be a roof.
    has_new_roofs: bool,
}

/// What a picture depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// How long the last picture took.
    pub seconds: f32,
    /// Whether the player is in the area of the settlement.
    pub is_inside: bool,
    /// Whether the player has a weapon in their hands, or is about to.
    pub has_weapon_out: bool,
}

/// Why the player cannot begin to build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The player builds already. If they ask for it, building ends and begins anew.
    AlreadyBuilding,
    /// The workbench cannot be used yet, as the settlement belongs to somebody else.
    Blocked,
}

impl Session {
    /// The workbench where the player builds.
    pub fn workbench(&self) -> Option<FormId> {
        self.workbench
    }

    /// The workbench where the player builds, or did the last time.
    pub fn last_workbench(&self) -> Option<FormId> {
        self.last
    }

    /// How long nothing can be built, in seconds.
    pub fn pause(&self) -> f32 {
        self.pause
    }

    /// Waits before the next thing can be built, as [`BuildingPause`](super::building::BuildingPause) says.
    pub fn wait(&mut self, seconds: f32) {
        self.pause = seconds;
    }

    /// Notes that beds have to be checked again.
    pub fn note_new_roofs(&mut self) {
        self.has_new_roofs = true;
    }

    /// Whether the player can begin to build at a workbench near them.
    pub fn refusal(&self, is_blocked: bool, can_do_everything: bool) -> Option<Refusal> {
        if self.workbench.is_some() {
            Some(Refusal::AlreadyBuilding)
        } else {
            (is_blocked && !can_do_everything).then_some(Refusal::Blocked)
        }
    }

    /// Lets the player stop with the next picture.
    pub fn leave(&mut self, leaving: Leaving) {
        self.leaving = Some(leaving);
    }

    /// Begins at a workbench. Without one, it is that of the last time; if there was none, nothing happens.
    pub fn begin(&mut self, workbench: Option<FormId>, is_first_person: bool) -> Vec<Step> {
        let Some(workbench) = workbench.or(self.last) else { return Vec::new() };
        *self = Self {
            workbench: Some(workbench),
            last: Some(workbench),
            was_first_person: is_first_person,
            has_new_roofs: self.has_new_roofs,
            ..Self::default()
        };
        vec![
            Step::ForceFirstPerson,
            Step::AllowIdleCamera(false),
            Step::LimitControls,
            Step::BuildMenu,
            Step::AddSettlement,
            Step::ShowBorder(true),
            Step::EmptyWorkbenches,
            Step::ShareContainers,
            Step::TakeSize,
            Step::ShowMenu,
            Step::AddUpResources,
            Step::TellMode(true),
            Step::AddBodies,
        ]
    }

    /// What is done in each picture before the thing in the player's hands is moved, and after that.
    pub fn pass(&mut self, moment: &Moment, limit: &AreaLimit) -> (Vec<Step>, Vec<Step>, Option<Notice>) {
        if let Some(leaving) = self.leaving.take() {
            return (self.end(leaving), Vec::new(), None);
        }
        if self.pause > 0.0 {
            self.pause -= moment.seconds;
        }
        self.pause = self.pause.max(0.0);
        let notice = self.watch_border(moment, limit);
        let mut before = Vec::new();
        if moment.has_weapon_out {
            before.push(Step::PutWeaponAway);
        }
        before.extend([Step::AddUpWaiting, Step::DropUnsupported, Step::TakeAlong]);
        let has_to_check = self.workbench.is_some() && std::mem::take(&mut self.has_new_roofs);
        let after = if has_to_check { vec![Step::CheckBeds] } else { Vec::new() };
        (before, after, notice)
    }

    fn watch_border(&mut self, moment: &Moment, limit: &AreaLimit) -> Option<Notice> {
        if moment.is_inside || self.workbench.is_none() {
            let was_outside = self.time_outside > 0.0;
            if was_outside {
                self.time_outside = 0.0;
            }
            return was_outside.then_some(Notice::BackInside);
        }
        if self.time_outside == 0.0 {
            self.time_outside = limit.seconds;
            return Some(Notice::Outside(limit.seconds));
        }
        self.time_outside -= moment.seconds;
        if self.time_outside > 0.0 {
            return None;
        }
        self.time_outside = 0.0;
        self.leaving = Some(Leaving { can_return: true });
        Some(Notice::TooLate)
    }

    fn end(&mut self, leaving: Leaving) -> Vec<Step> {
        let workbench = self.workbench.take();
        let mut steps = vec![
            Step::RemoveBodies,
            Step::CancelEdit,
            Step::RemoveOffer,
            Step::ForgetContainers,
            Step::FreeControls,
            Step::HideMenu { can_return: leaving.can_return },
        ];
        if workbench.is_some() {
            steps.push(Step::ShowBorder(false));
        }
        steps.extend([Step::AllowIdleCamera(true), Step::DropUnsupported]);
        if workbench.is_some() && !self.was_first_person {
            steps.push(Step::ForceThirdPerson);
        }
        steps.push(Step::TellMode(false));
        steps
    }
}
