//! What the game tells menus.
//!
//! Menus are above everything that has something to tell them. So this is here, and not with them. What the HUD has to do
//! is an [`Order`], which goes the way of all messages.

use std::sync::Arc;

use f4_core::name::Name;
use f4_forms::FormId;

use crate::ReferenceKey;

/// Something for a menu, by its name.
///
/// Every part of the game adds to one list of messages, and menus get them in that order when their turn comes in
/// the frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    /// The name of the menu, such as `PipboyMenu`. Nothing happens if there is none.
    pub menu: Name,
    /// What it is about.
    pub kind: MessageKind,
    /// What else belongs to it.
    pub payload: Payload,
}

/// What a [`Message`] is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MessageKind {
    /// Opens the menu.
    Show,
    /// Somebody wants to open the menu, but it is open.
    ShowAgain,
    /// Closes the menu. It can refuse.
    Hide,
    /// Closes the menu, also one that is kept when it is closed.
    ForceHide,
    /// What it shows is different now.
    Update,
    /// The player's items are different now.
    InventoryUpdate,
    /// The player took the gamepad or the keyboard.
    InputDeviceChanged,
    /// Whatever the menu and who sends this agree on.
    Custom,
}

/// What belongs to a [`Message`].
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Payload {
    /// Nothing.
    #[default]
    None,
    /// Yes or no.
    Bool(bool),
    /// A number.
    Unsigned(u32),
    /// Text.
    Text(Arc<str>),
    /// A name with a value, such as a setting.
    Named(Name, Box<Self>),
    /// Any number.
    Number(f32),
    /// A form, such as the book that is opened.
    Form(FormId),
    /// Something in the world, such as the container that is opened.
    Reference(ReferenceKey),
    /// Something that the HUD has to do.
    Hud(Order),
}

/// Something that the HUD has to do, once. One that comes before the HUD opens does not reach it.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// The player does something else now, or stops doing it.
    SetMode {
        /// What they do, by the name that movies and plugins know, such as `PowerArmor`. The HUD ignores others than its
        /// own.
        mode: Name,
        /// Whether they do it now.
        is_on: bool,
    },
    /// A meter stays on the screen, or goes when nothing is new.
    KeepMeter {
        /// Which one.
        meter: MeterKind,
        /// Whether it stays.
        is_kept: bool,
    },
    /// The meter of an actor value blinks, as there is not enough of it.
    FlashMeter(FormId),
    /// All meters are shown for a while, as they may have changed while nobody saw them.
    RefreshMeters,
    /// The player has hit somebody.
    ShowHit,
    /// The player comes to a place with this name.
    ShowLocation(Arc<str>),
}

/// A meter of the HUD that others can keep on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MeterKind {
    /// Action points.
    ActionPoints,
    /// How near the next critical hit is.
    Critical,
    /// The health of an enemy.
    EnemyHealth,
    /// Experience.
    Experience,
    /// The player's health.
    Health,
    /// Radiation.
    Radiation,
}

impl MeterKind {
    /// All of them, in the order of the original's numbers.
    pub const ALL: &[Self] =
        &[Self::ActionPoints, Self::Critical, Self::EnemyHealth, Self::Experience, Self::Health, Self::Radiation];
}

impl From<Order> for Message {
    /// The message that brings an order to the HUD.
    fn from(order: Order) -> Self {
        Self { menu: Name::new("HUDMenu"), kind: MessageKind::Update, payload: Payload::Hud(order) }
    }
}

/// Tells the rest of the game, scripts among them, that a menu opened or closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Toggled {
    /// The name of the menu.
    pub menu: Name,
    /// Whether it is open now.
    pub is_open: bool,
}
