//! What something is: its base, its keywords, its name, and what it is for in its location.
//!
//! Some functions here can also be called on an item that somebody carries.

use f4_core::name::Name;
use f4_forms::{
    FormId, FormType, Forms, Link,
    activator::{Activator, Flora, Furniture, Terminal},
    furnishing::{Container, Static},
    keyword::{self, LocationRefType as RefType},
    list::FormList as List,
    message::Message as MessageForm,
    person::Person,
    world_location::WorldLocation,
};
use f4_script::{Call, Carried, Natives, Object, ReferenceOrItem, native::Severity};
use f4_world::{Reference as Thing, ReferenceKey, item::Item};

use super::{
    ObjectReference, Parts, Reference, Things,
    classes::{Form, FormList, Keyword, Location, LocationRefType, Message},
    complain_about, find, link, note_change, number, object,
};
use crate::inventory::{Held, Inventory, Particulars, Stack};

/// What the functions need to know and to change about what something is.
pub trait Labels: Things {
    /// Whether something has a keyword without what scripts [changed](KeywordChanges): from its base, its modifications,
    /// the aliases of quests that it fills or, for people, their race.
    fn has_own_keyword(&self, thing: ReferenceKey, keyword: Link<keyword::Keyword>) -> bool;

    /// The same for an item that somebody carries.
    fn item_has_own_keyword(&self, item: Carried, keyword: Link<keyword::Keyword>) -> bool;

    /// What somebody is who was chosen from a leveled list, as the plugins have them. Their base can be another one that
    /// the game made for them.
    fn chosen_base(&self, thing: ReferenceKey) -> Option<FormId>;

    /// What somebody carries, if anything was ever different from what their base has.
    fn inventory(&self, owner: FormId) -> Option<&Inventory>;

    /// What scripts changed about the keywords of an item that somebody carries.
    fn item_keywords(&self, item: Carried) -> Option<&KeywordChanges>;

    /// Changes an item that somebody carries, and only this one if it lies in a stack with others.
    fn change_item(&mut self, item: Carried, change: &mut dyn FnMut(&mut Particulars, &mut KeywordChanges));

    /// All forms of a list: those of the record, and then those that scripts added.
    fn forms_in(&self, list: Link<List>) -> Vec<FormId>;

    /// Keywords of furniture or of somebody are other ones now. Which animations people have at it depends on them.
    fn choose_animations_again(&mut self, thing: ReferenceKey);
}

/// Keywords that a single thing has or lacks, whatever else says so.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeywordChanges {
    changes: Vec<(Link<keyword::Keyword>, bool)>,
}

impl KeywordChanges {
    /// Lets the thing have a keyword, or lack it.
    pub fn set(&mut self, keyword: Link<keyword::Keyword>, has_it: bool) {
        match self.changes.iter_mut().find(|(known, _)| *known == keyword) {
            Some((_, old)) => *old = has_it,
            None => self.changes.push((keyword, has_it)),
        }
    }

    /// Lets others decide again about a keyword.
    pub fn reset(&mut self, keyword: Link<keyword::Keyword>) {
        self.changes.retain(|&(known, _)| known != keyword);
    }

    /// What was changed about a keyword.
    pub fn get(&self, keyword: Link<keyword::Keyword>) -> Option<bool> {
        self.changes.iter().find(|&&(known, _)| known == keyword).map(|&(_, has_it)| has_it)
    }

    /// Whether nothing was changed.
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }
}

/// Adds the functions of this file.
pub(super) fn add_to<W: Labels>(natives: &mut Natives<W>) {
    natives
        .class::<ObjectReference>()
        .method("AddKeyword", add_keyword)
        .method("AddTextReplacementData", add_text_replacement_data)
        .method("GetBaseObject", base_object)
        .method("GetLocRefTypes", location_ref_types)
        .method("HasKeyword", has_keyword)
        .method("HasKeywordInFormList", has_keyword_in_form_list)
        .method("HasLocRefType", has_location_ref_type)
        .method("RemoveKeyword", remove_keyword)
        .method("ResetKeyword", reset_keyword)
        .method("SetActivateTextOverride", set_activate_text_override)
        .method("SetAttractionActive", set_attraction_active)
        .method("SetLocRefType", set_location_ref_type)
        .immediate(&["AddKeyword", "HasKeyword", "RemoveKeyword", "ResetKeyword"]);
}

/// Something in the world or in an inventory.
enum Place {
    World(ReferenceKey),
    Inventory(Carried),
}

fn place(world: &impl Labels, thing: ReferenceOrItem) -> Option<Place> {
    match thing {
        ReferenceOrItem::Reference(reference) => world.references().key(reference).map(Place::World),
        ReferenceOrItem::Item { item, .. } => Some(Place::Inventory(item)),
    }
}

/// What an item is among the things that somebody carries, if they have it.
fn find_item(world: &impl Labels, item: Carried) -> Option<&Held> {
    let has_number = |stack: &Stack| stack.particulars.unique.is_some_and(|unique| unique.number == item.item);
    world.inventory(item.owner)?.held().iter().find(|held| held.stacks().iter().any(has_number))
}

/// Whether something in the world has a keyword, with all that scripts changed.
pub fn thing_has_keyword(world: &impl Labels, thing: ReferenceKey, keyword: Link<keyword::Keyword>) -> bool {
    let changed = world.marks().keywords.get(thing).and_then(|changes| changes.get(keyword));
    changed.unwrap_or_else(|| world.has_own_keyword(thing, keyword))
}

/// `Form Function GetBaseObject() native`
///
/// For somebody from a leveled list, this is who was chosen.
fn base_object(_: &mut Call<'_>, world: &mut impl Labels, thing: ReferenceOrItem) -> Option<Object<Form>> {
    let base = match place(world, thing)? {
        Place::World(key) => {
            let base = || world.references().get(key)?.base.map(|base| base.id);
            world.chosen_base(key).or_else(base)?
        }
        Place::Inventory(item) => find_item(world, item)?.object(),
    };
    Some(object(base))
}

/// `bool Function HasKeyword(Keyword akKeyword) native`
fn has_keyword(
    call: &mut Call<'_>,
    world: &mut impl Labels,
    thing: ReferenceOrItem,
    keyword: Option<Object<Keyword>>,
) -> bool {
    let Some(keyword) = link(keyword) else {
        call.complain(Severity::Error, "Cannot check for a None keyword");
        return false;
    };
    has_any(world, thing, &[keyword])
}

/// `bool Function HasKeywordInFormList(FormList akKeywordList) native`, which is true if it has one of them.
fn has_keyword_in_form_list(
    call: &mut Call<'_>,
    world: &mut impl Labels,
    thing: ReferenceOrItem,
    list: Option<Object<FormList>>,
) -> bool {
    let Some(list) = link(list) else {
        call.complain(Severity::Error, "Cannot check for keywords in a None form list");
        return false;
    };
    let keywords: Vec<_> =
        world.forms_in(list).into_iter().filter_map(|form| as_keyword(world.forms(), form)).collect();
    has_any(world, thing, &keywords)
}

/// A form, if it is a keyword. What things are for in locations are no keywords here.
pub(super) fn as_keyword(forms: &Forms, form: FormId) -> Option<Link<keyword::Keyword>> {
    (forms.type_of(form) == Some(keyword::Keyword::TAG)).then(|| Link::new(form))
}

fn has_any(world: &impl Labels, thing: ReferenceOrItem, keywords: &[Link<keyword::Keyword>]) -> bool {
    let has = |place: &Place, keyword| match *place {
        Place::World(key) => thing_has_keyword(world, key, keyword),
        Place::Inventory(item) => find_item(world, item).is_some_and(|_| {
            let changed = world.item_keywords(item).and_then(|changes| changes.get(keyword));
            changed.unwrap_or_else(|| world.item_has_own_keyword(item, keyword))
        }),
    };
    place(world, thing).is_some_and(|place| keywords.iter().any(|&keyword| has(&place, keyword)))
}

/// `Function AddKeyword(Keyword apKeyword) native`
fn add_keyword(call: &mut Call<'_>, world: &mut impl Labels, thing: ReferenceOrItem, keyword: Option<Object<Keyword>>) {
    match link(keyword) {
        Some(keyword) => change_keywords(world, thing, |changes| changes.set(keyword, true)),
        None => call.complain(Severity::Error, "Cannot add a None keyword to a reference"),
    }
}

/// `Function RemoveKeyword(Keyword apKeyword) native`. Also takes away what its base has.
fn remove_keyword(
    call: &mut Call<'_>,
    world: &mut impl Labels,
    thing: ReferenceOrItem,
    keyword: Option<Object<Keyword>>,
) {
    match link(keyword) {
        Some(keyword) => change_keywords(world, thing, |changes| changes.set(keyword, false)),
        None => call.complain(Severity::Error, "Cannot remove a None keyword"),
    }
}

/// `Function ResetKeyword(Keyword apKeyword) native`. It has the keyword if its base has it.
fn reset_keyword(
    call: &mut Call<'_>,
    world: &mut impl Labels,
    thing: ReferenceOrItem,
    keyword: Option<Object<Keyword>>,
) {
    match link(keyword) {
        Some(keyword) => change_keywords(world, thing, |changes| changes.reset(keyword)),
        None => call.complain(Severity::Error, "Cannot reset a None keyword"),
    }
}

fn change_keywords(world: &mut impl Labels, thing: ReferenceOrItem, change: impl Fn(&mut KeywordChanges)) {
    let key = match place(world, thing) {
        Some(Place::World(key)) => key,
        Some(Place::Inventory(item)) => return world.change_item(item, &mut |_, keywords| change(keywords)),
        None => return,
    };
    let all = &mut world.parts().marks.keywords;
    if let Some(entry) = all.entry(key) {
        let changes = entry.or_default();
        change(changes);
        if changes.is_empty() {
            all.remove(key);
        }
    }
    note_change(world, key);
    if world.references().actor(key).is_some() || is_furniture(world, key) {
        world.choose_animations_again(key);
    }
}

/// Whether something is furniture or a terminal.
pub(super) fn is_furniture(world: &impl Things, thing: ReferenceKey) -> bool {
    let base = world.references().get(thing).and_then(|thing| thing.base);
    let kind = base.and_then(|base| world.forms().type_of(base.id));
    kind.is_some_and(|kind| [Furniture::TAG, Terminal::TAG].contains(&kind))
}

/// `Function AddTextReplacementData(string asTokenID, Form akTokenData) native`
///
/// Lets a tag in its name, such as `<Token.Name=...>`, stand for a form. As in the original, this alone is not saved.
fn add_text_replacement_data(
    call: &mut Call<'_>,
    world: &mut impl Labels,
    thing: ReferenceOrItem,
    label: std::sync::Arc<str>,
    form: Option<Object<Form>>,
) {
    let Some(form) = form.filter(|_| !label.is_empty()) else {
        return call.complain(Severity::Error, "Cannot add text replacement pair for missing data");
    };
    let Some(data) = number(form).filter(|&data| is_form(world, data)) else {
        return complain_about(call, world, form.handle, "cannot be set as text replacement data");
    };
    let set = |item: &mut Item| item.name.get_or_insert_default().set_token(Name::new(&label), Link::new(data));
    match place(world, thing) {
        Some(Place::World(key)) => {
            if let Some(entry) = world.parts().references.extra.items.entry(key) {
                set(entry.or_default());
            }
        }
        Some(Place::Inventory(item)) => world.change_item(item, &mut |particulars, _| set(&mut particulars.item)),
        None => {}
    }
}

/// Whether something is a form that plugins have, and not something in the world.
fn is_form(world: &impl Things, id: FormId) -> bool {
    world.references().key(id).is_none() && world.forms().type_of(id).is_some()
}

/// `Function SetActivateTextOverride(Message akText) native`. Without a message, the usual text is there again.
fn set_activate_text_override(
    _: &mut Call<'_>,
    world: &mut impl Labels,
    thing: Reference,
    text: Option<Object<Message>>,
) {
    let Some(key) = find(world, thing) else { return };
    let texts = &mut world.parts().marks.use_texts;
    match link::<_, MessageForm>(text) {
        Some(text) => texts.insert(key, text),
        None => texts.remove(key),
    };
    note_change(world, key);
}

/// `Function SetAttractionActive(Keyword akKeyword, bool abActive) native`
///
/// Lets people come to something because of a keyword, or not any more. As in the original, this alone is not saved.
fn set_attraction_active(
    call: &mut Call<'_>,
    world: &mut impl Labels,
    thing: Reference,
    keyword: Option<Object<Keyword>>,
    is_active: bool,
) {
    let Some(keyword) = link(keyword) else {
        return complain_about(call, world, thing.handle, "No keyword specified.");
    };
    let Some(key) = find(world, thing) else { return };
    let all = &mut world.parts().marks.ignored_attractions;
    let Some(entry) = all.entry(key) else { return };
    let ignored = entry.or_default();
    if let Some(known) = ignored.iter().position(|&known| known == keyword) {
        if is_active {
            ignored.swap_remove(known);
        }
    } else if !is_active {
        ignored.push(keyword);
    }
    if ignored.is_empty() {
        all.remove(key);
    }
}

/// What all things of a base are for in their locations, such as containers that are the boss's. The original ignores
/// what records of other kinds say about this, such as those of things that talk.
fn base_ref_type(forms: &Forms, thing: &Thing) -> Option<Link<RefType>> {
    let Link { id, .. } = thing.base?;
    let of_activator = |activator: &Activator| activator.location_type;
    match forms.type_of(id)? {
        Activator::TAG => of_activator(&forms.activators.get(id)?.data),
        Container::TAG => forms.containers.get(id)?.data.location_type,
        Flora::TAG => of_activator(&forms.flora.get(id)?.data.activator),
        Furniture::TAG => of_activator(&forms.furniture.get(id)?.data.activator),
        Person::TAG => forms.people.get(id)?.data.location_type.map(|kind| Link::new(kind.id)),
        Static::TAG => forms.statics.get(id)?.data.location_type,
        Terminal::TAG => of_activator(&forms.terminals.get(id)?.data.furniture.activator),
        _ => None,
    }
}

/// `LocationRefType[] Function GetLocRefTypes() native`. What its base is for only counts if it has none of its own.
fn location_ref_types(
    _: &mut Call<'_>,
    world: &mut impl Labels,
    thing: Reference,
) -> Vec<Option<Object<LocationRefType>>> {
    let Some(key) = find(world, thing) else { return Vec::new() };
    let own = world.references().extra.roles.get(key).map(|role| role.kinds.as_slice()).unwrap_or_default();
    let of_base = || world.references().get(key).and_then(|thing| base_ref_type(world.forms(), thing));
    let kinds = if own.is_empty() { of_base().into_iter().collect() } else { own.to_vec() };
    kinds.into_iter().map(|kind| Some(object(kind.id))).collect()
}

/// `bool Function HasLocRefType(LocationRefType akRefType) native`
fn has_location_ref_type(
    call: &mut Call<'_>,
    world: &mut impl Labels,
    thing: Reference,
    kind: Option<Object<LocationRefType>>,
) -> bool {
    let Some(kind) = link::<_, RefType>(kind) else {
        call.complain(Severity::Error, "Cannot check if the reference has a None location ref type");
        return false;
    };
    let Some(key) = find(world, thing) else { return false };
    let is_own = world.references().extra.roles.get(key).is_some_and(|role| role.kinds.contains(&kind));
    is_own || world.references().get(key).and_then(|thing| base_ref_type(world.forms(), thing)) == Some(kind)
}

/// `Function SetLocRefType(Location akRefLocation, LocationRefType akNewRefType) native`
///
/// Only for what the game made, and if its base does not decide.
fn set_location_ref_type(
    call: &mut Call<'_>,
    world: &mut impl Labels,
    thing: Reference,
    location: Option<Object<Location>>,
    kind: Option<Object<LocationRefType>>,
) {
    /// Numbers from here on belong to no plugin.
    const MADE_BY_GAME: FormId = FormId(0xff00_0000);

    if number(thing).is_none_or(|id| id < MADE_BY_GAME) {
        let text = "was not created in-game and thus cannot set loc ref type";
        return complain_about(call, world, thing.handle, text);
    }
    let Some(key) = find(world, thing) else { return };
    if world.references().get(key).and_then(|thing| base_ref_type(world.forms(), thing)).is_some() {
        let text = "has a loc ref type forced from the base object and thus cannot set another one";
        return complain_about(call, world, thing.handle, text);
    }
    let Some(location) = link::<_, WorldLocation>(location) else {
        return call.complain(Severity::Error, "Cannot set loc ref type on a ref for a None location");
    };
    let Parts { locations, references, .. } = world.parts();
    match link(kind) {
        Some(kind) => locations.give_role(key, kind, location, references),
        // In the location that it belonged to, it is for nothing any more.
        None => locations.take_role(key, references),
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Link};

    use super::KeywordChanges;

    #[test]
    fn the_last_word_about_a_keyword_counts() {
        let [one, other] = [1, 2].map(|id| Link::new(FormId(id)));
        let mut changes = KeywordChanges::default();
        changes.set(one, true);
        changes.set(other, false);
        changes.set(one, false);
        assert_eq!([one, other].map(|keyword| changes.get(keyword)), [Some(false); 2]);

        changes.reset(one);
        assert_eq!([one, other].map(|keyword| changes.get(keyword)), [None, Some(false)]);
        changes.reset(other);
        assert!(changes.is_empty());
    }
}
