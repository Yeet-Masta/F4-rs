//! Who opens the menu for trade, and with whom the player trades then.

use f4_core::name::Name;
use f4_forms::FormId;
use f4_script::{Call, Class, Handle, Natives, Object};
use f4_world::{ActorKey, Message, MessageKind, Payload};

use crate::inventory::moving::PLAYER;

/// The name of the menu.
pub const MENU: &str = "BarterMenu";

/// What is needed to open the menu.
pub trait Counter {
    /// Somebody in the world, or nothing if this is no actor.
    fn actor(&self, who: FormId) -> Option<ActorKey>;

    /// Who talks for something that is no actor, such as an intercom.
    fn voice_of(&self, thing: FormId) -> Option<ActorKey>;

    /// Whether a menu is open, or will be because of a [message](MessageKind::Show) that it has not got yet.
    fn is_open(&self, menu: &Name) -> bool;

    /// Ends what somebody says, as [`Speaker::stop`](crate::talking::speaker::Speaker::stop) does without force.
    fn stop_talking(&mut self, who: ActorKey);

    /// Sends a message to a menu.
    fn send(&mut self, message: Message);
}

/// Lets the player trade with somebody, whether they are a merchant or not. They stop talking for it.
///
/// Nothing happens while the player trades already.
pub fn open(world: &mut impl Counter, merchant: ActorKey) {
    let menu = Name::new(MENU);
    if !world.is_open(&menu) {
        world.stop_talking(merchant);
        world.send(Message { menu, kind: MessageKind::Show, payload: Payload::Reference(merchant.into()) });
    }
}

/// `ShowBarterMenu`: does the same for whoever the console has chosen, or for who talks for a thing.
pub fn open_by_command(world: &mut impl Counter, chosen: Option<FormId>) {
    let Some(chosen) = chosen.filter(|&chosen| chosen != PLAYER) else { return };
    if let Some(merchant) = world.actor(chosen).or_else(|| world.voice_of(chosen)) {
        open(world, merchant);
    }
}

/// `Scriptname Actor extends ObjectReference Native Hidden`
pub enum Actor {}

impl Class for Actor {
    const NAME: &'static str = "Actor";
}

/// Adds the functions of this file.
pub fn add_to<W: Counter + 'static>(natives: &mut Natives<W>) {
    natives.class::<Actor>().method("ShowBarterMenu", show_barter_menu);
}

/// `Function ShowBarterMenu() native`
fn show_barter_menu(_: &mut Call<'_>, world: &mut impl Counter, merchant: Object<Actor>) {
    if let Handle::Form(merchant) = merchant.handle
        && let Some(merchant) = world.actor(merchant)
    {
        open(world, merchant);
    }
}
