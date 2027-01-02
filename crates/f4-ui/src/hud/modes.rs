//! In which mode which part is shown.
//!
//! Menus and other parts of the game put modes on a stack, and what is on top counts. The HUD's movie knows the names,
//! too, and hides things of its own by them.

use crate::names::named;

named! {
    /// What the player is doing, as far as the HUD is concerned.
    pub enum Mode {
        /// Walking around, with nothing special.
        All = "All",
        /// Looking at something with two actions.
        ActivateType = "ActivateTypeMode",
        /// The camera turns around the player, who does nothing.
        AutoVanity = "AutoVanity",
        /// Reading a book.
        Book = "BookMode",
        /// The beginning of the game, in front of the mirror.
        CharGenInit = "CharGen_Init",
        /// The beginning of the game, on the way to the vault.
        CharGenWalkingToVault = "CharGen_WalkingToVault",
        /// Looking into a container.
        Container = "ContainerMode",
        /// The camera shows who talks.
        DialogueCamera = "DialogueCameraMode",
        /// Talking to somebody.
        Dialogue = "DialogueMode",
        /// Sitting down or standing up.
        FurnitureEnterExit = "FurnitureEnterExit",
        /// Playing a holotape.
        Holotape = "Holotape",
        /// Inside of somebody's memories.
        InsideMemory = "InsideMemory",
        /// Turning an item to look at it.
        Inspect = "InspectMode",
        /// Aiming.
        IronSights = "IronSights",
        /// The game loads.
        Loading = "Loading",
        /// Picking a lock.
        Lockpicking = "LockpickingMode",
        /// Changing the face and body.
        Looks = "LooksMenu",
        /// A question that needs an answer.
        Message = "MessageMode",
        /// The player cannot move.
        MovementDisabled = "MovementDisabled",
        /// The menu that stops the game.
        Pause = "PauseMode",
        /// The Pip-Boy.
        Pipboy = "Pipboy",
        /// Inside of power armor.
        PowerArmor = "PowerArmor",
        /// Looking through a scope.
        Scope = "ScopeMenu",
        /// Sitting, where one can wait.
        SitWait = "SitWaitMode",
        /// Sleeping or waiting.
        SleepWait = "SleepWaitMode",
        /// Choosing the seven attributes.
        Special = "SpecialMode",
        /// Using a terminal.
        Terminal = "TerminalMode",
        /// Choosing targets in V.A.T.S.
        Vats = "VATS",
        /// Watching what was chosen in V.A.T.S.
        VatsPlayback = "VATSPlayback",
        /// Flying in a vertibird.
        Vertibird = "VertibirdMode",
        /// Building a settlement.
        Workshop = "WorkshopMode",
        /// Choosing a supply line.
        WorkshopCaravan = "WorkshopCaravanMode",
        /// The video at the end.
        EndingVideo = "EndingVideo",
        /// No mode at all. No part is shown in it.
        Invalid = "Invalid",
    }
}

impl Mode {
    /// The mode of the beginning that a script asks for with `Game.SetCharGenHUDMode`.
    pub fn of_beginning(number: u32) -> Self {
        match number {
            1 => Self::CharGenInit,
            2 => Self::CharGenWalkingToVault,
            3 => Self::EndingVideo,
            _ => Self::Invalid,
        }
    }

    /// The mode that counts, which is the one on top. `open` has the lowest first.
    pub fn top(open: &[Self]) -> Self {
        open.last().copied().unwrap_or(Self::All)
    }
}

/// How a part of the HUD gets on with the cockpit of power armor, which has gauges of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cockpit {
    /// It does not matter.
    #[default]
    Ignored,
    /// The part is only shown in the cockpit.
    Only,
    /// The part is not shown in the cockpit.
    Never,
}

/// When a part of the HUD can be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown<'a> {
    /// In which modes.
    pub modes: &'a [Mode],
    /// Whether in the cockpit of power armor.
    pub cockpit: Cockpit,
}

impl Shown<'_> {
    /// Whether the part can be shown with these modes, of which the last one is on top.
    ///
    /// While the camera shows who talks, this is so below other modes as well: only parts that know this mode are shown.
    pub fn is_shown(&self, open: &[Mode]) -> bool {
        self.modes.contains(&Mode::top(open))
            && !self.is_hidden_by_dialogue_camera(open)
            && match self.cockpit {
                Cockpit::Ignored => true,
                Cockpit::Only => shows_cockpit(open),
                Cockpit::Never => !shows_cockpit(open),
            }
    }

    fn is_hidden_by_dialogue_camera(&self, open: &[Mode]) -> bool {
        open.contains(&Mode::DialogueCamera) && !self.modes.contains(&Mode::DialogueCamera)
    }
}

/// Whether one sees the cockpit of power armor.
pub fn shows_cockpit(open: &[Mode]) -> bool {
    let cockpit = Shown { cockpit: Cockpit::Ignored, ..Part::PowerArmorCockpit.shown() };
    open.contains(&Mode::PowerArmor) && cockpit.is_shown(open)
}

macro_rules! parts {
    ($($(#[doc = $doc:literal])* $part:ident: $cockpit:ident [$($mode:ident)*],)*) => {
        /// A part of the HUD that is shown in some modes and not in others.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Part {
            $($(#[doc = $doc])* $part,)*
        }

        impl Part {
            /// All of them.
            pub const ALL: &[Self] = &[$(Self::$part,)*];

            /// How it gets on with the cockpit, and the modes in which it can be shown.
            const fn rule(self) -> (Cockpit, &'static [Mode]) {
                match self {
                    $(Self::$part => (Cockpit::$cockpit, &[$(Mode::$mode,)*]),)*
                }
            }
        }
    };
}
parts! {
    /// The player's health.
    HealthMeter: Never [All ActivateType SitWait Vertibird Dialogue Vats IronSights Scope],
    /// Action points.
    ActionPointsMeter: Never [All ActivateType Dialogue Vats IronSights Scope CharGenWalkingToVault],
    /// Icons of effects that work on the player.
    ActiveEffects: Ignored [ActivateType All Dialogue IronSights PowerArmor Scope SitWait Vats Vertibird],
    /// How much ammunition is left.
    Ammunition: Never [All ActivateType SitWait Vertibird Dialogue Vats IronSights Scope],
    /// The compass.
    Compass: Never [All ActivateType IronSights CharGenWalkingToVault],
    /// How near the next critical hit in V.A.T.S. is.
    CriticalMeter: Ignored [All Vats VatsPlayback],
    /// The crosshair.
    Crosshair: Ignored [
        All ActivateType SitWait Vertibird IronSights PowerArmor Workshop CharGenInit CharGenWalkingToVault
        InsideMemory
    ],
    /// Everything that has no rule of its own.
    Other: Ignored [All],
    /// Where hits come from.
    DirectionalHits: Ignored [All ActivateType PowerArmor IronSights Scope],
    /// The health of an enemy.
    EnemyHealthMeter: Ignored [
        All ActivateType SitWait Vertibird Dialogue Vats VatsPlayback PowerArmor IronSights Scope
    ],
    /// Experience that the player gets.
    ExperienceMeter: Ignored [
        All Vats VatsPlayback ActivateType SitWait Vertibird Dialogue DialogueCamera Terminal PowerArmor IronSights
        Scope Inspect Workshop
    ],
    /// Where grenades and mines are.
    Explosives: Ignored [All ActivateType PowerArmor IronSights Scope],
    /// How many grenades and mines are left.
    ExplosiveAmmunition: Ignored [All ActivateType SitWait Vertibird Dialogue Vats IronSights Scope PowerArmor],
    /// Markers of quests that float in the world.
    FloatingQuestMarkers: Ignored [
        All ActivateType SitWait Vertibird PowerArmor IronSights Scope CharGenWalkingToVault InsideMemory Workshop
    ],
    /// Whether the light is on.
    Flashlight: Never [All ActivateType SitWait Vertibird Dialogue Vats IronSights Scope],
    /// That the player hit somebody.
    HitIndicator: Ignored [All PowerArmor IronSights Scope],
    /// The name of the place.
    LocationText: Ignored [All ActivateType SitWait Vertibird Dialogue DialogueCamera PowerArmor],
    /// Messages in the corner.
    Messages: Ignored [
        All Vats VatsPlayback ActivateType SitWait Vertibird Dialogue DialogueCamera Holotape Pipboy Terminal
        PowerArmor IronSights Scope Workshop Inspect Container CharGenInit CharGenWalkingToVault
    ],
    /// The cockpit of power armor.
    PowerArmorCockpit: Only [
        PowerArmor ActivateType Dialogue Holotape MovementDisabled Pipboy IronSights Vertibird FurnitureEnterExit
    ],
    /// News of quests.
    QuestUpdates: Ignored [
        All Vats VatsPlayback Container Dialogue DialogueCamera ActivateType SitWait Vertibird Terminal
        MovementDisabled Lockpicking PowerArmor IronSights Scope Workshop Holotape Pipboy FurnitureEnterExit
        InsideMemory
    ],
    /// The Vault Boy that shows a perk.
    PerkVaultBoy: Ignored [
        All Vats VatsPlayback Container Dialogue DialogueCamera ActivateType SitWait Vertibird Terminal
        MovementDisabled Lockpicking PowerArmor IronSights Scope Workshop Holotape Pipboy FurnitureEnterExit
        InsideMemory
    ],
    /// Radiation.
    RadiationMeter: Never [All ActivateType SitWait Vertibird Dialogue Vats IronSights Scope Pipboy Workshop],
    /// What the keys do with what the player looks at.
    ActivatePrompt: Ignored [
        All ActivateType SitWait Vertibird PowerArmor IronSights Scope CharGenInit CharGenWalkingToVault InsideMemory
    ],
    /// Whether somebody notices the player who sneaks.
    StealthMeter: Ignored [All ActivateType PowerArmor IronSights Scope],
    /// Subtitles.
    Subtitles: Ignored [
        All MovementDisabled CharGenInit CharGenWalkingToVault Dialogue DialogueCamera ActivateType SitWait Vertibird
        Vats PowerArmor IronSights Scope InsideMemory FurnitureEnterExit
    ],
    /// Help.
    TutorialText: Ignored [
        All Vats VatsPlayback ActivateType SitWait Vertibird Container Dialogue DialogueCamera Inspect Lockpicking
        Looks Pipboy Terminal Workshop WorkshopCaravan PowerArmor IronSights Scope FurnitureEnterExit InsideMemory
    ],
    /// The Vault Boy that shows hurt limbs.
    VaultBoyCondition: Never [All ActivateType SitWait Vertibird IronSights Scope],
}

impl Part {
    /// When it can be shown.
    pub fn shown(self) -> Shown<'static> {
        let (cockpit, modes) = self.rule();
        Shown { modes, cockpit }
    }
}

#[cfg(test)]
mod tests {
    use super::{Mode, Part, shows_cockpit};

    #[test]
    fn the_mode_on_top_counts() {
        let health = Part::HealthMeter.shown();
        assert!(health.is_shown(&[]));
        assert!(health.is_shown(&[Mode::Pause, Mode::IronSights]));
        assert!(!health.is_shown(&[Mode::IronSights, Mode::Pause]));
    }

    #[test]
    fn power_armor_has_its_own_gauges() {
        let inside = [Mode::PowerArmor, Mode::IronSights];
        assert!(shows_cockpit(&inside));
        assert!(!Part::HealthMeter.shown().is_shown(&inside));
        assert!(Part::Crosshair.shown().is_shown(&inside));
        assert!(Part::PowerArmorCockpit.shown().is_shown(&inside));
        // One does not see the cockpit in the workshop, although one wears it.
        assert!(!shows_cockpit(&[Mode::PowerArmor, Mode::Workshop]));
    }

    #[test]
    fn the_camera_of_a_dialogue_hides_also_from_below() {
        let open = [Mode::DialogueCamera, Mode::Dialogue];
        assert!(Part::Subtitles.shown().is_shown(&open));
        assert!(!Part::HealthMeter.shown().is_shown(&open));
        assert!(Part::HealthMeter.shown().is_shown(&open[1..]));
    }
}
