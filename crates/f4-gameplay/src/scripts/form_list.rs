//! Functions of `FormList`, and what scripts added to lists.

use std::collections::BTreeMap;

use f4_core::name::Name;
use f4_forms::{FormId, Forms, Link, list};
use f4_script::{Call, Class, Handle, Natives, Object};

use super::{
    Basics,
    classes::{Form, FormList, ObjectReference},
    complain_about, link, number,
};

/// Lists that scripts changed.
pub trait ChangingLists: Basics {
    /// What scripts added.
    fn added_forms(&self) -> &AddedForms;

    /// The same, to change it.
    fn added_forms_mut(&mut self) -> &mut AddedForms;
}

/// The forms that scripts added to lists, which are saved with the game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AddedForms(BTreeMap<FormId, Added>);

/// What scripts added to one list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Added {
    /// What is in the world or what the game made. Scripts see them before all others. They can go away.
    passing: Vec<FormId>,
    /// Forms of plugins, which are behind those of the record.
    lasting: Vec<FormId>,
}

impl AddedForms {
    /// What is in the world, or what the game made, among what was added to a list.
    fn passing(&self, list: Link<list::FormList>) -> &[FormId] {
        self.0.get(&list.id).map_or(&[], |added| &added.passing)
    }

    /// The forms of plugins that were added to a list.
    fn lasting(&self, list: Link<list::FormList>) -> &[FormId] {
        self.0.get(&list.id).map_or(&[], |added| &added.lasting)
    }

    /// What was added to a list, in the order in which scripts see it. What is gone may still be there.
    pub fn of(&self, list: Link<list::FormList>) -> impl Iterator<Item = FormId> {
        self.passing(list).iter().chain(self.lasting(list)).copied()
    }

    /// Adds a form to a list, unless it is there already. `is_passing` says whether it is in the world or was made by the
    /// game, and `is_recorded` whether the record of the list names it.
    pub fn add(&mut self, list: Link<list::FormList>, form: FormId, is_passing: bool, is_recorded: bool) {
        if !is_passing && is_recorded {
            return;
        }
        let added = self.0.entry(list.id).or_default();
        let forms = if is_passing { &mut added.passing } else { &mut added.lasting };
        if !forms.contains(&form) {
            forms.push(form);
        }
    }

    /// Takes everything out of a list that scripts added to it.
    pub fn clear(&mut self, list: Link<list::FormList>) {
        self.0.remove(&list.id);
    }

    /// Takes something out of a list that a script added. As in the original, the last one comes to its place. Unlike there,
    /// what the record names always stays.
    pub fn remove(&mut self, list: Link<list::FormList>, form: FormId) {
        let Some(added) = self.0.get_mut(&list.id) else { return };
        for forms in [&mut added.passing, &mut added.lasting] {
            if let Some(place) = forms.iter().position(|&other| other == form) {
                forms.swap_remove(place);
                break;
            }
        }
        if added.passing.is_empty() && added.lasting.is_empty() {
            self.0.remove(&list.id);
        }
    }
}

/// Adds the functions of this class.
pub fn add_to<W: ChangingLists>(natives: &mut Natives<W>) {
    natives
        .class::<FormList>()
        .method("AddForm", add_form)
        .method("Find", find)
        .method("GetAt", get_at)
        .method("GetSize", size)
        .method("HasForm", has_form)
        .method("RemoveAddedForm", remove_added_form)
        .method("Revert", revert);
}

type List = Object<FormList>;

/// The forms that the record of a list names, without those that do not exist.
fn recorded(world: &impl Basics, list: Link<list::FormList>) -> impl Iterator<Item = FormId> {
    let record = world.forms().get(list).map_or(&[][..], |list| &list.data.forms);
    record.iter().flatten().map(|form| form.id).filter(|&form| exists(world, form))
}

fn exists(world: &impl Basics, form: FormId) -> bool {
    Forms::type_of(world.forms(), form).is_some() || world.is_there(Handle::Form(form))
}

/// All forms of a list in the order in which scripts see them. Those that are gone are among them.
pub fn forms_in(world: &impl ChangingLists, list: Link<list::FormList>) -> impl Iterator<Item = FormId> {
    let added = world.added_forms();
    let lasting = added.lasting(list).iter().copied();
    added.passing(list).iter().copied().chain(recorded(world, list)).chain(lasting)
}

/// The place of a form in a list.
fn place_of(world: &impl ChangingLists, list: Link<list::FormList>, form: FormId) -> Option<usize> {
    forms_in(world, list).position(|other| other == form)
}

/// `Function AddForm(Form apForm) native`. What is there already is not added again.
fn add_form<W: ChangingLists>(_: &mut Call<'_>, world: &mut W, list: List, form: Option<Object<Form>>) {
    /// Numbers of what the game made begin with this.
    const MADE: u32 = 0xff;

    let (Some(list), Some(form)) = (link(Some(list)), form.and_then(number)) else { return };
    let is_reference = || world.is_kind(Handle::Form(form), Name::new(ObjectReference::NAME)) == Some(true);
    let is_passing = form.0 >> 24 == MADE || is_reference();
    let is_recorded = recorded(world, list).any(|other| other == form);
    world.added_forms_mut().add(list, form, is_passing, is_recorded);
}

/// `int Function Find(Form apForm) native`, which gives -1 if it is not in there.
fn find<W: ChangingLists>(call: &mut Call<'_>, world: &mut W, list: List, form: Option<Object<Form>>) -> i32 {
    const NOT_THERE: i32 = -1;

    let Some(list) = link(Some(list)) else { return NOT_THERE };
    let Some(form) = form.and_then(number) else {
        complain_about(call, world, list.id, "Cannot find a None form");
        return NOT_THERE;
    };
    place_of(world, list, form).and_then(|place| i32::try_from(place).ok()).unwrap_or(NOT_THERE)
}

/// `Form Function GetAt(int aiIndex) native`
fn get_at<W: ChangingLists>(_: &mut Call<'_>, world: &mut W, list: List, place: u32) -> Option<Object<Form>> {
    let form = forms_in(world, link(Some(list))?).nth(place as usize)?;
    exists(world, form).then(|| Object::new(Handle::Form(form)))
}

/// `int Function GetSize() native`. What is gone is counted too.
fn size<W: ChangingLists>(_: &mut Call<'_>, world: &mut W, list: List) -> u32 {
    link(Some(list)).map_or(0, |list| u32::try_from(forms_in(world, list).count()).unwrap_or(u32::MAX))
}

/// `bool Function HasForm(Form akForm) native`
fn has_form<W: ChangingLists>(_: &mut Call<'_>, world: &mut W, list: List, form: Option<Object<Form>>) -> bool {
    link(Some(list)).zip(form.and_then(number)).is_some_and(|(list, form)| place_of(world, list, form).is_some())
}

/// `Function RemoveAddedForm(Form apForm) native`. Forms of the record stay.
fn remove_added_form<W: ChangingLists>(_: &mut Call<'_>, world: &mut W, list: List, form: Option<Object<Form>>) {
    if let (Some(list), Some(form)) = (link(Some(list)), form.and_then(number)) {
        world.added_forms_mut().remove(list, form);
    }
}

/// `Function Revert() native`: takes out what scripts added.
fn revert<W: ChangingLists>(_: &mut Call<'_>, world: &mut W, list: List) {
    if let Some(list) = link(Some(list)) {
        world.added_forms_mut().clear(list);
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Link, list::FormList};

    use super::{Added, AddedForms};

    #[test]
    fn the_last_one_takes_the_place_of_what_is_removed() {
        let list = Link::<FormList>::new(FormId(0x800));
        let [passing, lasting] =
            [[0xff00_0800, 0xff00_0801, 0xff00_0802], [1, 2, 3]].map(|ids| ids.map(FormId).to_vec());
        let mut forms = AddedForms([(list.id, Added { passing, lasting })].into());
        let all = |forms: &AddedForms| forms.of(list).map(|form| form.0).collect::<Vec<_>>();
        forms.remove(list, FormId(1));
        assert_eq!(all(&forms), [0xff00_0800, 0xff00_0801, 0xff00_0802, 3, 2]);
        forms.remove(list, FormId(0xff00_0800));
        assert_eq!(all(&forms), [0xff00_0802, 0xff00_0801, 3, 2]);
        // It is not there.
        forms.remove(list, FormId(7));
        assert_eq!(all(&forms).len(), 4);
        for form in [2, 3, 0xff00_0801, 0xff00_0802] {
            forms.remove(list, FormId(form));
        }
        // A list without anything added is like one that nobody ever changed, so that no save has it.
        assert_eq!(forms, AddedForms::default());
    }
}
