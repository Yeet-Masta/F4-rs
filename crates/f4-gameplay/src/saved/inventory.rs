//! What somebody has, in a save.

use std::collections::HashMap;

use f4_forms::{
    FormId, Link,
    instance::{Assembly, Attached},
};
use f4_save::{
    Extra, LongList, SavedPlugins,
    extra::{self, Interactions},
    inventory,
};
use f4_world::{Scale, saved::Order};

use crate::inventory::{Inventory, Marks, Particulars, Stack, stack::QuestAlias, stack::UniqueNumber};

/// What a save says about things that somebody has and is not in their [`Inventory`].
///
/// Stacks have no names, so this only counts for a stack as long as it is the same one: at the same place among those
/// of its kind, and alike.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedInventory {
    /// By the kind of things and the place of the stack.
    stacks: HashMap<(FormId, usize), SavedStack>,
}

#[derive(Clone, Debug, PartialEq)]
struct SavedStack {
    order: Order,
    /// What the stack was like, if the save had something about it that is not known here.
    was: Option<Particulars>,
}

/// What a template of parts has that is none.
const NO_TEMPLATE: u16 = u16::MAX;

impl SavedInventory {
    /// Makes an inventory out of a save.
    ///
    /// As in the original, things whose plugin is gone are gone too, and so is one thing of each stack that belonged to
    /// an outfit which is gone.
    pub fn load(saved: LongList<inventory::Item>, plugins: &SavedPlugins) -> (Inventory, Self) {
        let (mut inventory, mut this) = (Inventory::default(), Self::default());
        for inventory::Item { base, stacks } in saved.0.into_iter().filter(|item| item.base != FormId(0)) {
            let mut kind = Vec::new();
            for saved in stacks.0 {
                let is_outfit_gone = saved.extra.contains(&Extra::Outfit(FormId(0)));
                let count = saved.count.saturating_sub(is_outfit_gone.into());
                if count == 0 && is_outfit_gone {
                    continue;
                }
                let mut particulars = Particulars::default();
                let order = Order::new(&saved.extra, |extra| particulars.take_over(extra, plugins));
                let was = order.keeps_anything().then(|| particulars.clone());
                this.stacks.insert((base, kind.len()), SavedStack { order, was });
                kind.push(Stack { count, marks: Marks::from_bits_retain(saved.flags), particulars });
            }
            inventory.append_kind(base, kind);
        }
        (inventory, this)
    }

    /// An inventory for a save. `holder` is the reference that has the things.
    pub fn saved(&self, inventory: &Inventory, holder: FormId) -> LongList<inventory::Item> {
        let items = inventory.held().iter().map(|held| {
            let base = held.object();
            let stacks = held.stacks().iter().enumerate().map(|(place, stack)| {
                let now = stack.particulars.saved(holder);
                let saved = self.stacks.get(&(base, place)).filter(|saved| saved.is_still(&stack.particulars, &now));
                let extra = match saved {
                    Some(saved) => saved.order.arrange(now),
                    None => Order::default().arrange(now),
                };
                inventory::Stack { extra, count: stack.count, flags: stack.marks.bits() }
            });
            inventory::Item { base, stacks: LongList(stacks.collect()) }
        });
        LongList(items.collect())
    }
}

impl SavedStack {
    /// Whether a stack is the one that the save had, as far as that matters. `now` is what makes it differ.
    fn is_still(&self, particulars: &Particulars, now: &[Extra]) -> bool {
        match &self.was {
            Some(was) => was == particulars,
            // Then there is only an order, which means nothing and only has to have the same kinds.
            None => {
                self.order.kinds().count() == now.len()
                    && self.order.kinds().all(|kind| now.iter().any(|extra| extra.number() == kind))
            }
        }
    }
}

/// What is noted about a thing in an inventory once the player was told about it. For something in the world, the same
/// bit means that they cannot use it.
const IS_KNOWN: Interactions = Interactions::BLOCKED_FOR_PLAYER;

impl Particulars {
    /// Takes over extra data of a save, and says whether that is something that things in an inventory have.
    fn take_over(&mut self, saved: &Extra, plugins: &SavedPlugins) -> bool {
        match saved {
            // The stack has the count, and how many rounds are in a weapon that somebody carries is never saved.
            Extra::Count(_) | Extra::Ammo(_) => return false,
            Extra::Mods(saved) => self.assembly = Some(assembly(saved)),
            Extra::ModRank(rank) => self.part_rank = Some(*rank),
            Extra::Scale(factor) => self.scale = Some(Scale::from_factor(*factor)),
            // Who has it is whoever has the inventory.
            Extra::Origin(saved) => self.origin = Some(saved.reference),
            Extra::UniqueId(saved) => {
                self.unique = Some(UniqueNumber { number: saved.number, container: saved.base });
            }
            Extra::Aliases(saved) => self.aliases = saved.iter().filter_map(alias).collect(),
            Extra::FromAlias(saved) => self.given_for = alias(saved),
            // With other bits, which are not known here, all of them are kept.
            Extra::Interactions(bits) if *bits == IS_KNOWN => self.is_known = true,
            _ => return self.ownership.take_over(saved) || self.item.take_over(saved, plugins),
        }
        true
    }

    /// What a save has about things that `holder` has.
    fn saved(&self, holder: FormId) -> Vec<Extra> {
        let is_in_stack = |extra: &Extra| !matches!(extra, Extra::Count(_) | Extra::Ammo(_));
        let mut all: Vec<_> = self.item.saved().into_iter().filter(is_in_stack).collect();
        all.extend(self.ownership.saved());
        let origin = |reference| Extra::Origin(extra::Origin { reference, container: holder });
        let unique = |unique: UniqueNumber| extra::UniqueId { number: unique.number, base: unique.container };
        let aliases = || Extra::Aliases(self.aliases.iter().map(saved_alias).collect());
        let others = [
            self.assembly.as_ref().map(saved_mods),
            self.part_rank.map(Extra::ModRank),
            self.scale.map(|scale| Extra::Scale(scale.factor())),
            self.origin.map(origin),
            self.unique.map(unique).map(Extra::UniqueId),
            (!self.aliases.is_empty()).then(aliases),
            self.given_for.as_ref().map(saved_alias).map(Extra::FromAlias),
            self.is_known.then_some(Extra::Interactions(IS_KNOWN)),
        ];
        all.extend(others.into_iter().flatten());
        all
    }
}

fn assembly(saved: &extra::Mods) -> Assembly {
    // A part whose plugin is gone is gone too.
    let part = |saved: &extra::Mod| {
        let &extra::Mod { ref form, place, rank, is_disabled } = saved;
        Some(Attached { part: form.link()?, index: place, rank, is_disabled })
    };
    Assembly {
        template: Some(saved.combination).filter(|&template| template != NO_TEMPLATE),
        parts: saved.mods.0.iter().filter_map(part).collect(),
    }
}

fn saved_mods(assembly: &Assembly) -> Extra {
    let part = |attached: &Attached| {
        let Attached { part, index, rank, is_disabled } = *attached;
        extra::Mod { form: part.id, place: index, rank, is_disabled }
    };
    Extra::Mods(extra::Mods {
        combination: assembly.template.unwrap_or(NO_TEMPLATE),
        mods: LongList(assembly.parts.iter().map(part).collect()),
    })
}

fn alias(saved: &extra::Alias) -> Option<QuestAlias> {
    Some(QuestAlias { quest: saved.quest.link()?, alias: saved.alias })
}

fn saved_alias(alias: &QuestAlias) -> extra::Alias {
    let QuestAlias { quest: Link { id, .. }, alias } = *alias;
    extra::Alias { quest: id, alias }
}
