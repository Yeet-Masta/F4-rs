//! Functions of `ObjectReference` that put parts on things and take them off.
//!
//! They work on things in the world, on items that somebody carries and that scripts know, and on the only item of a
//! kind that somebody has.

use f4_forms::{FormId, Forms, Link, instance::Attached, part::Part};
use f4_script::{Call, Carried as CarriedItem, Class, Handle, Natives, Object, ReferenceOrItem, native::Severity};
use f4_world::{ReferenceKey, assembly::Detached};

use super::changing::{Changed, PartChange};
use crate::{
    crafting::title_of,
    inventory::{Inventory, Marks, worth::Carried},
    scripts::reference::{ObjectReference, keywords::Labels},
};

/// `Scriptname ObjectMod extends Form Native Hidden`
pub enum ObjectMod {}

impl Class for ObjectMod {
    const NAME: &'static str = "ObjectMod";
}

/// `Scriptname Form Native Hidden`
pub enum Form {}

impl Class for Form {
    const NAME: &'static str = "Form";
}

/// What the functions need to change and to tell about parts.
pub trait Tinkering: Labels {
    /// What somebody carries, to change it, and what the plugins say. If nothing was ever different from what their base
    /// has, it is filled now.
    fn inventory_to_change(&mut self, owner: FormId) -> Option<(&mut Inventory, &Forms)>;

    /// Lets somebody take something off and put it on again, as its parts are others now. `marks` say where it is worn,
    /// and whether they cannot take it off by themselves, which does not count here.
    fn wear_anew(&mut self, owner: FormId, object: FormId, marks: Marks);

    /// Shows something in the world anew, as its parts are others now.
    fn show_anew(&mut self, thing: ReferenceKey);
}

/// Adds the functions of this file.
pub fn add_to<W: Tinkering>(natives: &mut Natives<W>) {
    natives
        .class::<ObjectReference>()
        .method("AttachMod", attach_mod)
        .method("AttachModToInventoryItem", attach_mod_to_inventory_item)
        .method("RemoveAllMods", remove_all_mods)
        .method("RemoveAllModsFromInventoryItem", remove_all_mods_from_inventory_item)
        .method("RemoveMod", remove_mod)
        .method("RemoveModFromInventoryItem", remove_mod_from_inventory_item);
}

fn number<K>(object: Object<K>) -> Option<FormId> {
    match object.handle {
        Handle::Form(form) => Some(form),
        Handle::Alias { .. } | Handle::Item { .. } | Handle::Effect { .. } | Handle::InputLayer(_) => None,
    }
}

/// The part that a script gave, if it gave one.
fn part(object: Option<Object<ObjectMod>>) -> Option<Link<Part>> {
    number(object?).map(Link::new)
}

/// `bool Function AttachMod(ObjectMod akMod, int aiAttachIndex = 0) native`
fn attach_mod<W: Tinkering>(
    call: &mut Call<'_>,
    world: &mut W,
    thing: ReferenceOrItem,
    new: Option<Object<ObjectMod>>,
    index: u32,
) -> bool {
    /// How good parts are that come from scripts.
    const RANK: u8 = 1;

    let Some(part) = part(new) else {
        call.complain(Severity::Error, "Cannot attach None mod");
        return false;
    };
    // As in the original, only the lowest byte of the place counts.
    let index = index as u8;
    match thing {
        ReferenceOrItem::Reference(reference) => {
            let Some(key) = world.references().key(reference) else { return false };
            let parts = world.parts();
            let new = Attached { part, index, rank: RANK, is_disabled: false };
            let is_on = parts.references.attach_part(key, new, parts.forms);
            world.show_anew(key);
            is_on
        }
        ReferenceOrItem::Item { item, .. } => change_item(world, item, PartChange::Attach(part, index)),
    }
}

/// `Function RemoveMod(ObjectMod akMod) native`
fn remove_mod<W: Tinkering>(
    call: &mut Call<'_>,
    world: &mut W,
    thing: ReferenceOrItem,
    old: Option<Object<ObjectMod>>,
) {
    let Some(part) = part(old) else {
        return call.complain(Severity::Error, "Cannot remove None mod");
    };
    let key = match thing {
        ReferenceOrItem::Reference(reference) => world.references().key(reference),
        ReferenceOrItem::Item { item, .. } => {
            change_item(world, item, PartChange::Detach(part));
            return;
        }
    };
    let Some(key) = key else { return };
    let parts = world.parts();
    match parts.references.detach_part(key, part, parts.forms) {
        Detached::Done => world.show_anew(key),
        Detached::NoSuchPart => complain_about(call, world, part.id, "could not be found to be removed"),
        Detached::NoParts => call.complain(Severity::Error, "no mods found on reference"),
    }
}

/// `Function RemoveAllMods() native`
fn remove_all_mods<W: Tinkering>(_: &mut Call<'_>, world: &mut W, thing: ReferenceOrItem) {
    match thing {
        ReferenceOrItem::Reference(reference) => {
            if let Some(key) = world.references().key(reference)
                && world.parts().references.detach_all_parts(key)
            {
                world.show_anew(key);
            }
        }
        ReferenceOrItem::Item { item, .. } => {
            change_item(world, item, PartChange::DetachAll);
        }
    }
}

/// `bool Function AttachModToInventoryItem(Form akItem, ObjectMod akMod) native`
///
/// Without a part, nothing changes, but it counts as done.
fn attach_mod_to_inventory_item<W: Tinkering>(
    call: &mut Call<'_>,
    world: &mut W,
    owner: Object<ObjectReference>,
    item: Option<Object<Form>>,
    new: Option<Object<ObjectMod>>,
) -> bool {
    change_only_item(call, world, owner, item, part(new).map(|part| PartChange::Attach(part, 0)))
}

/// `Function RemoveModFromInventoryItem(Form akItem, ObjectMod akMod) native`
///
/// Without a part, all go, as the original takes it for that.
fn remove_mod_from_inventory_item<W: Tinkering>(
    call: &mut Call<'_>,
    world: &mut W,
    owner: Object<ObjectReference>,
    item: Option<Object<Form>>,
    old: Option<Object<ObjectMod>>,
) {
    change_only_item(call, world, owner, item, Some(part(old).map_or(PartChange::DetachAll, PartChange::Detach)));
}

/// `Function RemoveAllModsFromInventoryItem(Form akItem) native`
fn remove_all_mods_from_inventory_item<W: Tinkering>(
    call: &mut Call<'_>,
    world: &mut W,
    owner: Object<ObjectReference>,
    item: Option<Object<Form>>,
) {
    change_only_item(call, world, owner, item, Some(PartChange::DetachAll));
}

/// Changes an item that scripts know by its number. As in the original, one that is not there counts as done.
fn change_item(world: &mut impl Tinkering, item: CarriedItem, change: PartChange) -> bool {
    let changed = world.inventory_to_change(item.owner).and_then(|(inventory, forms)| {
        let (object, stack) = inventory.find_unique(item.item)?;
        inventory.change_parts(object, stack, change, forms)
    });
    changed.is_none_or(|changed| finish(world, item.owner, changed))
}

/// Changes the only item of a kind that somebody has, and complains if they have none or more.
fn change_only_item(
    call: &mut Call<'_>,
    world: &mut impl Tinkering,
    owner: Object<ObjectReference>,
    item: Option<Object<Form>>,
    change: Option<PartChange>,
) -> bool {
    let Some(owner) = number(owner) else { return false };
    let item = item.and_then(number);
    let Some(object) = item.filter(|&item| Carried::find(world.forms(), item).is_some()) else {
        complain_about(call, world, item.unwrap_or_default(), "is not a valid inventory item");
        return false;
    };
    let Some((inventory, forms)) = world.inventory_to_change(owner) else { return false };
    let count = inventory.count(object);
    if count != 1 {
        let what = format!("'{}' ({:08X})", title_of(object, forms), object.0);
        let text = if count == 0 {
            format!("does not contain item {what} for modification")
        } else {
            format!("contains too many {what}; Can only mod singular items")
        };
        complain_about(call, world, owner, &text);
        return false;
    }
    let Some(change) = change else { return true };
    let changed = inventory.change_parts(object, 0, change, forms);
    changed.is_some_and(|changed| finish(world, owner, changed))
}

/// Lets somebody wear anew what changed, if they wear it, and says whether the change was done.
fn finish(world: &mut impl Tinkering, owner: FormId, changed: Changed) -> bool {
    if let Some(marks) = changed.worn {
        world.wear_anew(owner, changed.object, marks);
    }
    changed.is_done
}

/// Writes into the log that something is wrong with a form.
fn complain_about(call: &mut Call<'_>, world: &impl Tinkering, form: FormId, text: &str) {
    call.complain(Severity::Error, format!("{}: {text}.", world.describe(Some(Handle::Form(form)))));
}
