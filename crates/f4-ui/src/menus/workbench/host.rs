//! What menus of workbenches need from the rest of the game, and what they see of it.

use std::sync::Arc;

use f4_core::settings::settings;
use f4_forms::{FormId, Forms};
use f4_world::Message;

use super::confirm::{Amount, Question};
use crate::{
    items::{
        Judge, KnownForms, Thing,
        card::{Card, Comparison, Numbers, Ratings, Writer},
    },
    menus::lock::BarHost,
};

/// What kind of workbench somebody uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    /// For weapons.
    Weapons,
    /// For armor.
    Armor,
    /// For power armor on its frame.
    PowerArmor,
    /// For robots.
    Robots,
    /// For food: it has the keyword `WorkbenchCookingKeyword`.
    Cooking,
    /// For drugs and explosives: it has the keyword `WorkbenchChemlabKeyword`.
    Chemistry,
    /// Anything else, for which there is no tutorial.
    #[default]
    Other,
}

impl Kind {
    /// The tutorial for who begins to use it.
    pub(super) fn first_lesson(self) -> Option<&'static str> {
        Some(match self {
            Self::Weapons => "WeaponsWorkbenchEntered",
            Self::Armor => "ArmorWorkbenchEntered",
            Self::PowerArmor => "PowerArmorWorkbenchEntered",
            Self::Robots => "RobotWorkbenchEntered",
            Self::Cooking => "OnEnterCookingWorkbench",
            Self::Chemistry => "OnEnterChemWorkbench",
            Self::Other => return None,
        })
    }

    /// The tutorial for who is torn away from it. Robots have none.
    pub(super) fn last_lesson(self) -> Option<&'static str> {
        Some(match self {
            Self::Weapons => "WeaponsWorkbenchExited",
            Self::Armor => "ArmorWorkbenchExited",
            Self::PowerArmor => "PowerArmorWorkbenchExited",
            Self::Cooking => "OnExitCookingWorkbench",
            Self::Chemistry => "OnExitChemWorkbench",
            Self::Robots | Self::Other => return None,
        })
    }
}

/// Something that can be made, as a menu offers it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    /// What it is: food, or a part of a thing.
    pub product: FormId,
    /// Its name, with the suffix for how good it is.
    pub title: Arc<str>,
    /// What its form says about it.
    pub description: Arc<str>,
    /// Whether the player may make it, and has enough for it.
    pub can_be_made: bool,
    /// Whether the player has marked the recipe itself.
    pub is_tagged: bool,
    /// The perks that it takes.
    pub perks: Vec<NeededPerk>,
    /// What it is made of. There is nothing if no recipe makes it.
    pub needs: Option<Vec<Amount>>,
}

/// A perk that something takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeededPerk {
    /// The perk of its lowest rank.
    pub perk: FormId,
    /// Its name.
    pub title: Arc<str>,
    /// Which rank it has to be, from 1.
    pub rank: u32,
    /// Whether the player does not have that rank.
    pub is_missing: bool,
}

/// A part of a recipe: a component, or something that is used as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Need {
    /// What it is.
    pub object: FormId,
    /// How many it takes.
    pub count: u32,
    /// How many there are, also in junk.
    pub available: u32,
    /// Whether the player looks for it.
    pub is_tagged: bool,
}

/// What one hears while something is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkSound {
    /// `CookingMenuCraftingLoopSound_DO`
    Cooking,
    /// `ChemlabMenuCraftingLoopSound_DO`
    Chemistry,
    /// `ExamineMenuCraftingLoopSound_DO`, for weapons and all armor.
    Smithing,
}

/// Texts of the game's settings.
#[derive(Clone, Copy, Debug)]
pub struct Texts<'a> {
    /// `sLanguage`, such as `en`.
    pub language: &'a str,
    /// `sExitWorkbenchMenu`, which asks whether the player wants to go.
    pub leave: &'a str,
    /// `sModMenuNone`, for something that takes nothing.
    pub nothing: &'a str,
    /// `sCannotBuildMessage`
    pub cannot_build: &'a str,
    /// `sModMenuCannotBuild`, for what takes more than there is.
    pub not_enough: &'a str,
}

settings! {
    /// How fast things go at workbenches.
    pub struct Pace {
        /// How long the sound of something that is used up lasts before the next one, in milliseconds.
        each_part: u32 = Ini("uModConsumptionSoundTime:Interface", 250),
        /// How far the left stick moves the model in a second.
        stick_speed: f32 = Ini("fInspectModeThumbstickToPanSpeed:Interface", 0.5),
    }
}

/// What a menu sees of the game for a moment.
pub struct View<'a> {
    /// The player.
    pub judge: &'a dyn Judge,
    /// All forms.
    pub forms: &'a Forms,
    /// Those that decide about cards.
    pub known: &'a KnownForms,
    /// When something counts as better.
    pub ratings: &'a Ratings,
    /// Numbers on cards.
    pub numbers: &'a Numbers,
    /// `sItemCardMax`, in which `%s` stands for the name of health or action points.
    pub at_most: &'a str,
}

impl<'a> View<'a> {
    /// The card of a thing.
    pub(in crate::menus) fn card(&self, thing: &Thing<'a>, comparison: Comparison<'_>) -> Card {
        let &Self { judge, forms, known, ratings, numbers, at_most } = self;
        Writer { judge, forms, known, ratings, numbers, at_most }.card(thing, comparison)
    }
}

/// What all workbenches need from the rest of the game.
pub trait Host: BarHost {
    /// What the player uses.
    fn kind(&self) -> Kind;

    /// Looks again at what can be used here: see [`sources`](super::sources).
    fn renew_stock(&mut self);

    /// All forms.
    fn forms(&self) -> &Forms;

    /// How much there is of everything that a recipe takes, and whether the player looks for it.
    ///
    /// In the original, this also [chooses](Self::cost) what would be used up. That decides in which order junk is used
    /// from then on.
    fn look_up(&mut self, needs: &[Amount]) -> Vec<Need>;

    /// What would be used up for a recipe.
    fn cost(&mut self, needs: &[Amount]) -> Vec<Amount>;

    /// Whether the player can mark something that is missing for a recipe, or take the marks away again.
    fn can_tag(&self, needs: &[Amount]) -> bool;

    /// Does that.
    fn tag(&mut self, needs: &[Amount]);

    /// Texts from the settings.
    fn texts(&self) -> Texts<'_>;

    /// How fast things go.
    fn pace(&self) -> Pace;

    /// Sends a message to a menu.
    fn send(&mut self, message: Message);

    /// Opens the menu with a [question](super::confirm). The answer comes as a message of the kind
    /// [`MessageKind::Custom`](f4_world::MessageKind::Custom), with [`Payload::Bool`](f4_world::Payload::Bool).
    fn ask(&mut self, question: Question);

    /// Plays a sound of menus.
    fn play(&mut self, sound: &str);

    /// Tells the player something at the corner of the HUD.
    fn tell(&mut self, text: &str);

    /// Tells the player in a box that there is not enough for something (`sModMenuCannotBuild`).
    fn refuse(&mut self);

    /// Shows a tutorial about something that happens, such as `CookingSuccess`.
    fn teach(&mut self, event: &'static str);

    /// Gets the picture ready for the menu, or sets it back: the HUD is in its mode `InspectMode` and forgets its
    /// messages, the effect of V.A.T.S. is off, and so are the blur of movement and the smoothing of edges over time. An
    /// effect with the name of the menu is on (`TESImageSpaceModifier::GetInspectIMod`), and gamepads do not shake.
    fn set_shown(&mut self, is_shown: bool);

    /// Plays the sound of something that is used up: the one for crafting, or else the one for putting it down. After
    /// the last one, the sound of the work stops.
    fn play_used(&mut self, part: FormId, is_last: bool);

    /// Plays what one hears all the time while something is made, in place of what there was.
    fn start_work(&mut self, sound: WorkSound);

    /// Stops that.
    fn stop_work(&mut self);

    /// Prepares the [stage](crate::models::usual::workbench) on which things are shown.
    fn open_stage(&mut self);

    /// Takes the stage away.
    fn close_stage(&mut self);

    /// Whether the model of what is shown is there.
    fn has_model(&self) -> bool;

    /// The next model is where the one that is shown is now, and turned like it.
    fn keep_place(&mut self);

    /// Begins or ends to turn the model with the mouse.
    fn hold_model(&mut self, is_held: bool);

    /// Takes the glow off everything that is lit up.
    fn stop_glow(&mut self);

    /// Whether the player sits at the workbench, and neither gets up nor down.
    fn is_seated(&self) -> bool;

    /// Lets the player get up.
    fn stand_up(&mut self);
}
