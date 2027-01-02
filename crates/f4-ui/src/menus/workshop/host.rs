//! What the menu for building has to know of the game, and what it wants to have done.

use std::sync::Arc;

use bitflags::bitflags;
use f4_core::settings::settings;
use f4_forms::{FormId, Forms, Link, keyword::Keyword, part::Recipe, transform::Transform as Preview};
use f4_platform::input::layers::Layers;
use f4_world::{Message, ReferenceKey};
use glam::{Vec2, Vec3};

use super::origin::Origin;
use crate::{menus::caravan::Purpose, menus::lock::BarHost, models::view::View, names::named};

/// A place in the tree of what can be built.
///
/// The rules of the tree are not part of this crate. Whoever has them gives the rows that lead to where the player is, as
/// [`Row`]s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// The label whose recipes it has, or the label in the list of a recipe.
    pub label: Option<Link<Keyword>>,
    /// The recipe, if something can be built here.
    pub recipe: Option<Link<Recipe>>,
    /// What is built.
    pub form: Option<FormId>,
    /// Whether there is a row below it.
    pub has_row: bool,
    /// What is built by the first place below it, if that builds something.
    pub first_below: Option<FormId>,
    /// Which add-on has brought it.
    pub origin: Origin,
}

/// One row of the tree: everything that is below the place that is chosen in the row before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// What can be chosen.
    pub places: Vec<Place>,
    /// The place of the one that is chosen.
    pub chosen: usize,
}

impl Row {
    /// What is chosen.
    pub fn chosen_place(&self) -> Option<&Place> {
        self.places.get(self.chosen)
    }
}

/// To which side the player goes in a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// To the one before.
    Left,
    /// To the next one.
    Right,
}

bitflags! {
    /// What is true while the player builds, besides what is known of single things.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Situation: u32 {
        /// The chosen thing is in front of the player, who builds one after the other.
        const IS_BUILDING = 1;
        /// Something that stood there already is in the player's hands, or a wire whose end is still loose.
        const IS_MOVING = 1 << 1;
        /// The model of what the player wants to build is not there yet.
        const IS_LOADING = 1 << 2;
        /// What the player holds may stand where it is now.
        const CAN_PLACE = 1 << 3;
        /// It can be stored.
        const CAN_STORE = 1 << 4;
        /// It can be scrapped.
        const CAN_SCRAP = 1 << 5;
        /// It can be scrapped, and not taken up.
        const CAN_ONLY_SCRAP = 1 << 6;
        /// It can be taken up.
        const CAN_SELECT = 1 << 7;
        /// It can be taken up together with everything that touches it.
        const CAN_SELECT_ALL = 1 << 8;
        /// The player has fixed the first end of a wire.
        const HAS_WIRE_END = 1 << 9;
        /// There is something at which a wire can begin or end.
        const HAS_CONNECTION = 1 << 10;
        /// Somebody waits for what the player tells them to do.
        const IS_COMMANDING = 1 << 11;
        /// Building costs nothing.
        const IS_FREE = 1 << 12;
        /// A menu that stops time is open.
        const IS_PAUSED = 1 << 13;
    }
}

/// What the menu sees of the moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moment {
    /// What is true now.
    pub situation: Situation,
    /// What the player holds, or could take up.
    pub held: Option<Thing>,
    /// What the player looks at.
    pub looked_at: Option<Thing>,
    /// How much of the settlement's limit is used. From 1 on, nothing more can be built.
    pub size: f32,
    /// Which kind of end a wire has there, as the movie knows it: 1 for what gives power, and 2 for what takes it.
    pub connection: u32,
    /// How many ranks of the perk the player has with which they can send caravans, the default object
    /// `WorkshopLocalLeaderPerk_DO`.
    pub leader_ranks: u32,
}

impl Moment {
    pub(super) fn is(&self, situation: Situation) -> bool {
        self.situation.contains(situation)
    }

    pub(super) fn holds_wire(&self) -> bool {
        self.held.as_ref().is_some_and(|held| held.is(Traits::IS_WIRE))
    }

    /// Whether the settlement is full.
    pub(super) fn is_full(&self) -> bool {
        self.size >= 1.0
    }

    /// Whether the player can go through the tree now, and has not something else in their hands.
    pub(super) fn can_navigate(&self) -> bool {
        !self.is(Situation::HAS_WIRE_END)
            && (!self.is(Situation::IS_MOVING) || self.is(Situation::IS_BUILDING))
            && !self.is(Situation::IS_COMMANDING)
    }
}

/// Whether something lives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Life {
    /// It is no actor.
    #[default]
    Thing,
    /// It is an actor who stands on their feet.
    Alive,
    /// It is an actor who cannot die, and is down for a while.
    Down,
    /// It is a dead actor.
    Dead,
}

bitflags! {
    /// What is known about a thing in the settlement.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Traits: u32 {
        /// It is a wire.
        const IS_WIRE = 1;
        /// A recipe builds it.
        const HAS_RECIPE = 1 << 1;
        /// One can carry it in an inventory.
        const IS_ITEM = 1 << 2;
        /// It belongs to the settlement.
        const IS_OF_SETTLEMENT = 1 << 3;
        /// A wire can be fixed to it.
        const TAKES_WIRES = 1 << 4;
        /// It is broken.
        const NEEDS_REPAIR = 1 << 5;
        /// Nobody can repair it (`WorkshopNoRepairKeyword_DO`).
        const CANNOT_BE_REPAIRED = 1 << 6;
        /// Nobody can scrap it (`WorkshopNoScrapKeyword_DO`).
        const CANNOT_BE_SCRAPPED = 1 << 7;
        /// The player can take it up.
        const CAN_SELECT = 1 << 8;
        /// The player can scrap it, and it is in the area of the settlement.
        const CAN_SCRAP = 1 << 9;
        /// It is an actor who is fixed to the ground and fights.
        const IS_TURRET = 1 << 10;
        /// It is an actor who only wears clothes.
        const IS_MANNEQUIN = 1 << 11;
        /// It is somebody dead, or their ashes, which can be cleared away.
        const IS_BODY = 1 << 12;
        /// It is a pile of ashes.
        const IS_ASH_PILE = 1 << 13;
        /// Somebody can work at it (`WorkShopObject_DO`).
        const IS_WORKPLACE = 1 << 14;
        /// Somebody works at it.
        const HAS_WORKER = 1 << 15;
        /// It listens to the player while they build (`WNPC_Command_DO`).
        const CAN_BE_TOLD = 1 << 16;
        /// It can move to another settlement (`WNPC_Move_KW`).
        const CAN_MOVE = 1 << 17;
        /// It can go between two settlements (`WNPC_Caravan_KW`).
        const CAN_LEAD_CARAVAN = 1 << 18;
        /// It needs power to work.
        const USES_POWER = 1 << 19;
        /// It has power now.
        const HAS_POWER = 1 << 20;
        /// It decides by itself whether it passes power on, such as a gate that wants power from both sides.
        const IS_GATE = 1 << 21;
    }
}

/// Something in the settlement, or what is about to be built.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing {
    /// What it is in the world. Something that is not built yet is nothing there.
    pub key: Option<ReferenceKey>,
    /// What is known about it.
    pub traits: Traits,
    /// Whether it lives.
    pub life: Life,
    /// Its name, which is empty if it has none.
    pub name: Arc<str>,
    /// The recipe that builds it.
    pub recipe: Option<Link<Recipe>>,
    /// What somebody does for the settlement.
    pub job: Job,
    /// What it gives to the settlement, and what it needs.
    pub gives: Gives,
    /// For a wire, what it connects: where power comes from, and where it goes.
    pub ends: Option<[Arc<str>; 2]>,
    /// For a gate, what it is connected with.
    pub connections: Vec<Connection>,
    /// For a gate, whether it passes power on.
    pub passes_power: bool,
}

impl Thing {
    pub(super) fn is(&self, traits: Traits) -> bool {
        self.traits.contains(traits)
    }

    pub(super) fn is_any(&self, traits: Traits) -> bool {
        self.traits.intersects(traits)
    }

    pub(super) fn is_actor(&self) -> bool {
        self.life != Life::Thing
    }

    /// Whether the player can repair it. People are not things, but turrets are.
    pub(super) fn can_be_repaired(&self) -> bool {
        (!self.is_actor() || self.is(Traits::IS_TURRET)) && !self.is(Traits::CANNOT_BE_REPAIRED)
    }
}

/// What something gives to a settlement, and what it needs. These are actor values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gives {
    /// How much power it needs.
    pub needed_power: f32,
    /// How much power it gives.
    pub power: f32,
    /// How many people it feeds.
    pub food: f32,
    /// How many people it gives water to.
    pub water: f32,
    /// How much safer the settlement is with it. Below 0, it is in danger.
    pub safety: f32,
    /// How much happier people are with it (`WorkshopBonusHappiness_DO`).
    pub happiness: f32,
}

/// Something that a gate is connected with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    /// Its name.
    pub name: Arc<str>,
    /// Whether power comes from there, and not goes there.
    pub is_input: bool,
    /// Whether it gives power now. A switch that is off does not.
    pub gives_power: bool,
}

named! {
    /// What somebody does for a settlement. The movie knows the names.
    pub enum Job {
        /// Nothing yet.
        None = "Unassigned",
        /// Growing food.
        Food = "Food",
        /// Keeping watch.
        Safety = "Safety",
        /// Leading a caravan.
        Provisioner = "Provisioner",
        /// Looking for junk.
        Scavenger = "Scavenger",
        /// Selling all kinds of things.
        VendorGeneral = "VendorGeneral",
        /// Healing people.
        VendorClinic = "VendorClinic",
        /// Selling clothes.
        VendorClothing = "VendorClothing",
        /// Selling armor.
        VendorArmor = "VendorArmor",
        /// Selling weapons.
        VendorWeapons = "VendorWeapons",
        /// Selling drinks.
        VendorBar = "VendorBar",
        /// Something else.
        Miscellaneous = "Miscellaneous",
    }
}

#[expect(clippy::derivable_impls, reason = "the macro makes the enum")]
impl Default for Job {
    fn default() -> Self {
        Self::None
    }
}

/// How the settlement is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ratings {
    /// How many people live there.
    pub people: u32,
    /// How many of them there is food for.
    pub food: u32,
    /// How many of them there is water for.
    pub water: u32,
    /// How much power there is.
    pub power: u32,
    /// How safe it is.
    pub safety: u32,
    /// How many beds there are.
    pub beds: u32,
    /// How happy people are, in percent.
    pub happiness: u32,
    /// Whether they become happier, which is above 0, or less happy.
    pub trend: i32,
    /// Whether there is too little food.
    pub lacks_food: bool,
    /// Whether there is too little water.
    pub lacks_water: bool,
    /// Whether there is too little power.
    pub lacks_power: bool,
    /// Whether there are too few beds.
    pub lacks_beds: bool,
    /// Whether the settlement does not want all this to be shown (`WorkshopHideHappinessBarAVObject`).
    pub is_hidden: bool,
}

settings! {
    /// How the menu moves and looks.
    pub struct WorkshopSettings {
        /// How many milliseconds rows take to move.
        slide_time: f32 = Ini("fWorkshopAnimTime:Interface", 500.0),
        /// How fast the chosen thing turns, in radians per second.
        turn_speed: f32 = Ini("fWorkshopRotateSpeed:Interface", 1.0),
        /// How little transparent things are that cannot be built.
        faded: f32 = Ini("fWorkshopFadeOut3DAlpha:Interface", 0.75),
        /// How many times as far away things are as their form says.
        distance: f32 = Ini("fWorkshopMenuItem3DScale:Interface", 6.0),
        /// How many seconds pass until a key that is held goes on to the next thing.
        repeat_time: f32 = Ini("fWorkshopRepeatTime:Interface", 0.25),
        /// For how many seconds the player can come back with a key after the menu was closed.
        reenter_time: f32 = Ini("fWorkshopReenterTime:Interface", 45.0),
    }
}

/// The texts of the menu, from settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texts {
    /// `sWorkshopMenuBuildText`
    pub build: Arc<str>,
    /// `sWorkshopMenuRepairText`
    pub repair: Arc<str>,
    /// `sWorkshopMenuLogicText`
    pub gate: Arc<str>,
    /// `sWireDisplayName`
    pub wire: Arc<str>,
    /// `sTo`
    pub to: Arc<str>,
    /// `sIn`
    pub input: Arc<str>,
    /// `sOut`
    pub output: Arc<str>,
    /// `sMisc`
    pub unsorted: Arc<str>,
    /// `sWorkshopThousandsAbbreviation`
    pub thousands: Arc<str>,
}

impl Default for Texts {
    fn default() -> Self {
        Self {
            build: "BUILD WITH".into(),
            repair: "REPAIR WITH".into(),
            gate: "LOGIC GATE".into(),
            wire: "Wire".into(),
            to: "To".into(),
            input: "In".into(),
            output: "Out".into(),
            unsorted: "MISC".into(),
            thousands: "K".into(),
        }
    }
}

/// What one has to know of a model to show it in the row.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// The point around which it turns: the connection point `P-WS-Rotation` of the model, or else the middle of the
    /// sphere around it.
    pub middle: Vec3,
    /// How its form wants to be shown, or else the default object `DefaultPreviewTransform_DO`. Without either, one does
    /// not see it.
    pub preview: Option<Preview>,
}

/// Something that the HUD says to the player, with the sound `UIMenuCancel` but for the last one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Notice {
    /// This person does not listen to the player (`sWorkshopNPCCommandFail`).
    CannotBeTold,
    /// This person stays here (`sWorkshopNPCMoveFail`).
    CannotMove,
    /// This person leads no caravan (`sWorkshopNPCCaravanFail`).
    CannotLeadCaravan,
    /// There is no copper for a wire (`sWorkshopNotEnoughCopper`).
    NotEnoughCopper,
    /// The settlement is full (`sWorkshopCanBuildNoMore`).
    IsFull,
    /// The same, without a sound: the player looks at something that they could build otherwise.
    WouldBeTooMuch,
}

/// What the player does with a stick or the mouse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hand {
    /// The left stick, the one for walking, is so far to the right and up, from -1 to 1.
    LeftStick(Vec2),
    /// The same for the other one.
    RightStick(Vec2),
    /// The mouse was moved so many pixels to the right and down.
    Mouse([i32; 2]),
}

/// A way to move what the player holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// To the left, or to the right.
    Sideways,
    /// Up, or down.
    Vertical,
    /// Away from the player, or nearer.
    Away,
}

/// Something that the menu wants to have done.
///
/// `f4_gameplay::settlement` has the rules for most of these. In a game, each takes effect at once: what the menu asks
/// afterwards has to be as it is then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// Begins to build what is chosen in the tree, or stops it.
    ToggleBuilding,
    /// Puts back what the player has in their hands.
    PutBack,
    /// Takes up what the player looks at, or puts down what they hold.
    Move {
        /// Whether everything that touches it comes along.
        with_all: bool,
    },
    /// Chooses everything that touches what the player took up.
    TakeAll,
    /// Holds another one of what the player builds, or the next wire.
    HoldNext {
        /// Whether it is a wire.
        is_wire: bool,
    },
    /// Forgets how far the player has moved the thing in their hands.
    ResetOffset,
    /// Holds the thing in the middle of the view.
    Recenter,
    /// Forgets what the player holds or looks at, until they look at something again.
    Forget,
    /// Begins a wire at what the player looks at.
    BeginWire,
    /// Asks the player whether the thing is to be stored.
    AskToStore,
    /// Asks the player whether the thing is to be scrapped, if it can be.
    AskToScrap,
    /// Moves what the player holds.
    Shift {
        /// In which direction.
        axis: Axis,
        /// Whether to the left, up or away.
        is_forward: bool,
        /// How far, where 1 is a whole step.
        by: f32,
    },
    /// Turns what the player holds.
    Turn {
        /// To which side.
        is_clockwise: bool,
        /// How far, where 1 is a whole step.
        by: f32,
        /// Whether the key was just pressed. Some things snap only then.
        is_press: bool,
    },
    /// Lets keys and mouse move the thing, and not the player.
    HoldStill(bool),
    /// Holds the thing where it is while the player turns, or lets it go with their view.
    KeepPlace(bool),
    /// Somebody begins to listen to the player. It is who the player looks at.
    BeginCommand,
    /// Tells whoever listens to use what the player looks at, or to go there.
    Command,
    /// Nobody listens to the player any more.
    EndCommand,
    /// Keys mean what they do while the player looks at something that takes wires, which is
    /// [`Context::WorkshopAddition`](f4_platform::input::controls::Context::WorkshopAddition), or not any more.
    UseWireKeys(bool),
    /// Opens the menu that asks for a settlement, for who the player looks at:
    /// [`Request::for_worker`](crate::menus::caravan::Request::for_worker).
    AskForSettlement(Purpose),
    /// The player wants to stop building, and can come back with a key for a while.
    Leave,
    /// The menu closes, so that building has to end.
    End {
        /// Whether the player can come back with a key for a while.
        can_return: bool,
    },
    /// Saves the game, as building is over.
    Save,
    /// Shows models in front of the picture, which is the stage [`workshop`](crate::models::usual::workshop), or not.
    ShowStage(bool),
    /// Gives the picture of the world its motion blur, or takes it away.
    BlurMotion(bool),
}

/// What the menu needs from the rest of the game.
pub trait Host: BarHost {
    /// All forms.
    fn forms(&self) -> &Forms;

    /// The settings of the menu.
    fn settings(&self) -> WorkshopSettings;

    /// The texts of the menu.
    fn texts(&self) -> Texts;

    /// The language, as `sLanguage:General` has it.
    fn language(&self) -> Arc<str>;

    /// What is true now.
    fn moment(&self) -> Moment;

    /// The rows of the tree, from the first one to the one below the last place that is chosen.
    fn rows(&self) -> Vec<Row>;

    /// The row in which the player is.
    fn row(&self) -> usize;

    /// Goes to a row that is there.
    fn go_to(&mut self, row: usize);

    /// Chooses the next place in the row of the player. It says whether there was one. The player then holds that, if they
    /// held what was chosen before.
    fn step(&mut self, side: Side) -> bool;

    /// The keyword of the picture for wires, which is the default object `WorkshopIconWire`. Recipes for wires make it.
    fn wire_icon(&self) -> Option<FormId>;

    /// The name of a form, which is empty if it has none.
    fn title(&self, form: FormId) -> Arc<str>;

    /// How many of something are stored in the workbench.
    fn stored(&self, form: FormId) -> u32;

    /// How often a place can be built with what is there, with those that are stored, also if its conditions do not hold.
    fn possible(&self, place: &Place) -> u32;

    /// The same, but nothing if its conditions do not hold and none is stored.
    fn available(&self, place: &Place) -> u32;

    /// Whether the player has what a wire takes.
    fn has_copper(&self) -> bool;

    /// The recipe for wires of this settlement.
    fn wire_recipe(&self) -> Option<Link<Recipe>>;

    /// Whether the player may build something.
    fn meets_conditions(&self, recipe: Link<Recipe>) -> bool;

    /// How many of an ingredient there are in the settlement, also in things that can be scrapped for it.
    fn owned(&self, ingredient: FormId) -> u32;

    /// How many of an ingredient it takes to repair something that was built with so many.
    fn needed_for_repair(&self, count: u32) -> u32;

    /// How many of an ingredient one gets for what the player looks at, which was built with so many.
    fn gained_by_scrapping(&self, ingredient: FormId, count: u32) -> u32;

    /// Whether the player looks for an ingredient.
    fn is_tagged(&self, ingredient: FormId) -> bool;

    /// Lets the player look for an ingredient, or stop it.
    fn toggle_tag(&mut self, ingredient: FormId);

    /// How many ranks of a perk the player has.
    fn perk_ranks(&self, perk: FormId) -> u32;

    /// What something would be like that is not built yet.
    fn describe(&self, form: FormId) -> Thing;

    /// How the settlement is doing. There is nothing to say if it is not there any more.
    fn ratings(&self) -> Option<Ratings>;

    /// Does something.
    fn perform(&mut self, deed: Deed);

    /// Puts down what the player builds, or the wire that they hold. It says whether that worked.
    fn build(&mut self) -> bool;

    /// Asks the player whether the broken thing is to be repaired, or says what is missing. It says whether the thing was
    /// broken.
    fn ask_to_repair(&mut self) -> bool;

    /// What the player answered in `ExamineConfirmMenu` to the question whether something is to be scrapped, once that
    /// menu is closed. This says it once.
    fn take_answer(&mut self) -> Option<bool>;

    /// Scraps what the player was asked about.
    fn scrap(&mut self);

    /// Who keeps the player from what.
    fn layers(&mut self) -> &mut Layers;

    /// What the player did with mouse and sticks since this was last asked.
    fn take_hands(&mut self) -> Vec<Hand>;

    /// Loads the model of a form. Asking again does nothing.
    fn load_model(&mut self, form: FormId);

    /// The model of a form, if it is there. It stays until the menu closes.
    fn model(&self, form: FormId) -> Option<Shape>;

    /// Whether the glass is there, on which the menu is drawn. The menu is not seen before.
    fn has_glass(&self) -> bool;

    /// The camera in front of the models, and how large the picture is.
    fn view(&self) -> (View, [u32; 2]);

    /// Tells the player something in the HUD.
    fn show_notice(&mut self, notice: Notice);

    /// Plays a sound of menus.
    fn play(&mut self, sound: &str);

    /// Plays the sound of a form.
    fn play_form(&mut self, sound: FormId);

    /// Sends a message to a menu.
    fn send(&mut self, message: Message);
}
