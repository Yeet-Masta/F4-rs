//! What the menu needs from the rest of the game.

use std::sync::Arc;

use f4_forms::FormId;
use f4_world::Message;

use super::View;
use crate::{
    items::list::Entry,
    menus::container::{Purse, Side},
    objects::color::GameColors,
};

/// Something that a deal does. Places of stacks are those from before the deal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deed {
    /// The player gets things that the merchant offers, which count as bought.
    ///
    /// The offer only has copies. Something that lies in the shop is picked up, and belongs to nobody any more. All else
    /// is taken from whoever really has it, out of the stack that is the same.
    Buy {
        /// The form.
        object: FormId,
        /// How many of each stack.
        stacks: Vec<(u16, u32)>,
    },
    /// Things of the player go into the chest of the merchant, or to themselves if they have none.
    Sell {
        /// The form.
        object: FormId,
        /// How many of each stack.
        stacks: Vec<(u16, u32)>,
    },
    /// The player pays so many caps, which go where sold things go.
    Pay(u32),
    /// The player gets caps that the merchant offers.
    Receive {
        /// The stack of caps in the offer. Whoever really has it pays.
        stack: u16,
        /// How many.
        caps: u32,
    },
    /// The player pays so many caps to make the shop better. The merchant remembers that, the player is told of it
    /// (`sInvestedInStore`), and so are scripts.
    Invest(u32),
}

/// What the player can invest in the shop of a merchant.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Investment {
    /// How many caps perks let the player invest in all.
    pub most: f32,
    /// How many they have invested already.
    pub done: u32,
}

impl Investment {
    /// How many caps the player can invest now. They can only invest all that is missing at once.
    pub fn possible(&self, caps: u32) -> u32 {
        let missing = self.most - self.done as f32;
        if missing > 0.0 && caps as f32 >= missing { missing as u32 } else { 0 }
    }
}

/// Something that the player is asked, with the buttons `$OK` and `$Cancel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    /// Whether to leave without the deal.
    Leave,
    /// Whether to take everything back.
    TakeBack,
    /// Whether to agree.
    Agree,
    /// Whether to agree although the merchant cannot pay all of it.
    AgreeToLess,
    /// Whether to invest so many caps.
    Invest(u32),
}

impl Question {
    /// What the player reads, where `invest` is `sInvestConfirm`.
    pub fn text(self, invest: &str) -> String {
        match self {
            Self::Leave | Self::TakeBack => "$CancelTradeInProgress".to_owned(),
            Self::Agree => "$ConfirmTrade".to_owned(),
            Self::AgreeToLess => "$VendorCapsTooLow".to_owned(),
            Self::Invest(caps) => invest.replacen("%u", &caps.to_string(), 1),
        }
    }
}

/// What the menu needs from the rest of the game.
pub trait Host {
    /// Looks at what there is now.
    fn look<R>(&self, action: impl FnOnce(&View<'_>) -> R) -> R;

    /// What the merchant is called: the short name of their form if it has one, and otherwise their name.
    fn merchant(&self) -> Arc<str>;

    /// Makes the offer of the merchant anew, when the menu opens and after each deal.
    fn renew_offer(&mut self);

    /// Throws the offer away, as the menu closes. Prices are those without a merchant again.
    fn end_offer(&mut self);

    /// Does what a deal does.
    fn perform(&mut self, deed: Deed);

    /// Asks the player. The answer comes as a message of the kind [`MessageKind::Custom`](f4_world::MessageKind::Custom),
    /// with [`Payload::Bool`](f4_world::Payload::Bool).
    fn ask(&mut self, question: Question);

    /// Sends a message to a menu.
    fn send(&mut self, message: Message);

    /// Plays a sound of menus.
    fn play(&mut self, sound: &str);

    /// Plays the sound of something that is picked up or put down.
    fn play_for(&mut self, object: FormId, is_taken: bool);

    /// The colors that are set now.
    fn colors(&self) -> GameColors;

    /// Switches the HUD to its mode `ContainerMode`, or back. What is out of focus is blurred in the plain way
    /// meanwhile, without bokeh.
    fn set_shown(&mut self, is_shown: bool);

    /// The kinds of things of which somebody has more or less since this was last asked, or nothing if all is the same. An
    /// empty list says that everything can be different.
    fn take_changes(&mut self, side: Side) -> Option<Vec<FormId>>;

    /// What somebody carries.
    fn purse(&self, side: Side) -> Purse;

    /// What the player can invest here.
    fn investment(&self) -> Investment;

    /// Shows the model of something, as if it was not turned or moved yet.
    fn show_model(&mut self, owner: Side, entry: &Entry);

    /// Opens the menu that shows a single thing.
    fn inspect(&mut self, owner: Side, entry: &Entry);
}
