//! What happens when the player and a merchant have agreed.

use f4_forms::{FormId, Forms, Link, equipment::Ammo, instance::MadeWeapon};

use super::{Lying, Offer};
use crate::{
    inventory::{
        Inventory,
        moving::{CAPS, Delivery, Exchange, Reason, Removal},
        stack::{Particulars, Stack},
    },
    workbench::Stocked,
};

/// Everything that a deal can change.
#[derive(Debug)]
pub struct Shop<'a> {
    /// The player.
    pub player: Stocked<'a>,
    /// The merchant.
    pub merchant: Stocked<'a>,
    /// The containers with their things: those of [`containers`](super::offer::containers), and then those that stand in
    /// the shop.
    pub containers: Vec<Stocked<'a>>,
    /// The chest of the merchant's faction among the containers. Without one, the merchant takes things and caps.
    pub chest: Option<usize>,
    /// What lies in the shop.
    pub lying: Vec<Lying>,
}

/// Something that lay in the shop and that the player has now. Whoever has the world takes it away there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken {
    /// The reference.
    pub reference: FormId,
    /// How many still lie there. The original takes them away as well.
    pub left: u32,
}

impl<'a> Shop<'a> {
    /// All that the merchant offers now.
    pub fn offer(&self, forms: &Forms) -> Offer {
        let mut offer = Offer::default();
        offer.add_own(self.merchant.holder.id, self.merchant.inventory, forms);
        for Stocked { holder, inventory } in &self.containers {
            offer.add_container(holder.id, inventory, forms);
        }
        for lying in &self.lying {
            offer.add_lying(lying, forms);
        }
        offer
    }

    /// Gives the player so many things of each stack of the offer.
    ///
    /// The original also takes as many of the same kind out of the chest if the things were not in there. Here only
    /// what was bought goes.
    #[must_use = "what lay in the shop has to go from the world"]
    pub fn buy(
        &mut self,
        offer: &Offer,
        object: FormId,
        stacks: impl IntoIterator<Item = (usize, u32)>,
        exchange: &mut Exchange<'_>,
    ) -> Vec<Taken> {
        let mut taken = Vec::new();
        for (place, count) in stacks {
            let Some(offered) = offer.stack(object, place) else { continue };
            let Some(lender) = offered.particulars.lent_by else { continue };
            if let Some(place) = self.lying.iter().position(|lying| lying.reference == lender) {
                taken.push(self.pick_up(place, count, exchange));
            } else {
                self.take_from(lender, object, offered, count, exchange);
            }
        }
        taken
    }

    /// Gives the player something that lies in the shop, and the shots that are in it.
    fn pick_up(&mut self, place: usize, count: u32, exchange: &mut Exchange<'_>) -> Taken {
        let lying = &mut self.lying[place];
        let count = count.min(lying.count);
        lying.count -= count;
        let mut particulars = match lying.particulars.origin {
            Some(_) => lying.particulars.clone(),
            None => lying.particulars.in_container(),
        };
        particulars.ownership.owner = None;
        let shots = particulars.item.rounds.take().or(lying.particulars.item.rounds).unwrap_or(0);
        let ammunition = ammunition(lying.object, &particulars, exchange.forms).filter(|_| shots > 0);
        let delivery = Delivery {
            particulars,
            picked_up: Some((lying.reference, lying.flags)),
            ..Delivery::new(lying.object, count)
        };
        let taken = Taken { reference: lying.reference, left: lying.count };
        if lying.count == 0 {
            self.lying.remove(place);
        }
        self.player.inventory.receive(&self.player.holder, delivery, exchange);
        if let Some(ammunition) = ammunition {
            let shots = Delivery::new(ammunition.id, shots.wrapping_mul(count));
            self.player.inventory.receive(&self.player.holder, shots, exchange);
        }
        taken
    }

    /// Takes things from whoever really has them.
    fn take_from(&mut self, lender: FormId, object: FormId, offered: &Stack, count: u32, exchange: &mut Exchange<'_>) {
        let stock = stock_of(&mut self.merchant, &mut self.containers, lender);
        let Some(Stocked { holder, inventory }) = stock else { return };
        let Some(place) = real_stack(inventory, object, offered, exchange.forms) else { return };
        let removal = Removal { object, count, stacks: &[place] };
        let player = (&self.player.holder, &mut *self.player.inventory);
        inventory.hand_over(holder, removal, Reason::Selling, player, exchange);
    }

    /// Takes so many things of each stack from the player. They go into the chest.
    pub fn sell(
        &mut self,
        object: FormId,
        stacks: impl IntoIterator<Item = (usize, u32)>,
        exchange: &mut Exchange<'_>,
    ) {
        let Some(held) = self.player.inventory.get(object) else { return };
        let is_whole =
            |&(place, count): &(usize, u32)| held.stacks().get(place).is_some_and(|stack| count >= stack.count);
        let (whole, mut parts): (Vec<_>, Vec<_>) = stacks.into_iter().partition(is_whole);
        // All that is taken at once comes from the stacks in their order, as many as there are. So only the last one can
        // be a part of a stack. Other parts go before, which leaves each stack in its place.
        let at_once: Vec<_> = whole.into_iter().chain(parts.pop()).collect();
        for stacks in parts.chunks(1).chain([&at_once[..]]) {
            let places: Vec<_> = stacks.iter().map(|&(place, _)| place).collect();
            let count = stacks.iter().fold(0_u32, |sum, &(_, count)| sum.saturating_add(count));
            let removal = Removal { object, count, stacks: &places };
            let (player, till) = self.player_and_till();
            let to = (&till.holder, &mut *till.inventory);
            player.inventory.hand_over(&player.holder, removal, Reason::Selling, to, exchange);
        }
    }

    /// Takes so many caps from the player. They go into the chest.
    pub fn pay(&mut self, caps: u32, exchange: &mut Exchange<'_>) {
        let (player, till) = self.player_and_till();
        player.inventory.pay(&player.holder, caps, (&till.holder, &mut *till.inventory), exchange);
    }

    /// Gives the player so many caps of a stack of the offer. Whoever really has them pays, or they are picked up.
    #[must_use = "what lay in the shop has to go from the world"]
    pub fn receive(&mut self, offer: &Offer, stack: usize, caps: u32, exchange: &mut Exchange<'_>) -> Option<Taken> {
        let lender = offer.stack(CAPS, stack)?.particulars.lent_by?;
        if let Some(place) = self.lying.iter().position(|lying| lying.reference == lender) {
            return Some(self.pick_up(place, caps, exchange));
        }
        let Stocked { holder, inventory } = stock_of(&mut self.merchant, &mut self.containers, lender)?;
        inventory.pay(holder, caps, (&self.player.holder, &mut *self.player.inventory), exchange);
        None
    }

    /// Lets the player invest so many caps. `invested` is what the chest remembers of that, or the merchant without one.
    ///
    /// Who calls this tells the player (`sInvestedInStore`) and [counts](crate::statistics::Event::InvestmentMade) it.
    pub fn invest(&mut self, caps: u32, invested: &mut u32, exchange: &mut Exchange<'_>) {
        self.pay(caps, exchange);
        *invested = invested.wrapping_add(caps);
    }

    /// The player, and who takes what the player sells and pays.
    fn player_and_till(&mut self) -> (&mut Stocked<'a>, &mut Stocked<'a>) {
        let chest = self.chest.and_then(|chest| self.containers.get_mut(chest));
        (&mut self.player, chest.unwrap_or(&mut self.merchant))
    }
}

/// What a weapon shoots with its parts.
fn ammunition(object: FormId, particulars: &Particulars, forms: &Forms) -> Option<Link<Ammo>> {
    let weapon = forms.weapons.get(object)?;
    match &particulars.assembly {
        Some(assembly) => MadeWeapon::new(weapon, assembly, forms).stats.ammo,
        None => weapon.data.stats.ammo,
    }
}

/// Whose things are those with this number.
fn stock_of<'s, 'a>(
    merchant: &'s mut Stocked<'a>,
    containers: &'s mut [Stocked<'a>],
    lender: FormId,
) -> Option<&'s mut Stocked<'a>> {
    std::iter::once(merchant).chain(containers).find(|stock| stock.holder.id == lender)
}

/// The place of the stack that is the same as an offered one, among those of whoever has it.
fn real_stack(things: &Inventory, object: FormId, offered: &Stack, forms: &Forms) -> Option<usize> {
    // Only an offer says who has things.
    let particulars = Particulars { lent_by: None, ..offered.particulars.clone() };
    let wanted = Stack { particulars, ..*offered };
    things.get(object)?.stacks().iter().position(|stack| wanted.can_join(stack, forms))
}
