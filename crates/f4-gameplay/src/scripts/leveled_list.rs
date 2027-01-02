//! Functions of `LeveledActor`, `LeveledItem` and `LeveledSpell`: lists from which the game takes something by the level
//! of the player. All three do the same.

use f4_forms::{Forms, added::AddedEntries};
use f4_script::{Call, Class, Natives, Object, native::Severity};

use super::{
    Basics,
    classes::{Form, LeveledActor, LeveledItem, LeveledSpell},
    complain_about, number,
};

/// Leveled lists that scripts changed.
pub trait ChangingLeveledLists: Basics {
    /// What scripts added, to change it, and what the plugins say.
    fn added_entries(&mut self) -> (&mut AddedEntries, &Forms);
}

/// Adds the functions of these classes.
pub fn add_to<W: ChangingLeveledLists>(natives: &mut Natives<W>) {
    natives.class::<LeveledActor>().method("AddForm", add_actor).method("Revert", revert::<W, LeveledActor>);
    natives.class::<LeveledItem>().method("AddForm", add_item).method("Revert", revert::<W, LeveledItem>);
    natives.class::<LeveledSpell>().method("AddForm", add_spell).method("Revert", revert::<W, LeveledSpell>);
}

/// `Function AddForm(Form apForm, int aiLevel) native`
fn add_actor<W: ChangingLeveledLists>(
    call: &mut Call<'_>,
    world: &mut W,
    list: Object<LeveledActor>,
    form: Option<Object<Form>>,
    level: u32,
) {
    add(call, world, list, form, [level, 1], "Cannot add invalid form to leveled actor");
}

/// `Function AddForm(Form apForm, int aiLevel, int aiCount) native`
fn add_item<W: ChangingLeveledLists>(
    call: &mut Call<'_>,
    world: &mut W,
    list: Object<LeveledItem>,
    form: Option<Object<Form>>,
    level: u32,
    count: u32,
) {
    add(call, world, list, form, [level, count], "Cannot add invalid form to leveled item");
}

/// `Function AddForm(Form apForm, int aiLevel) native`
fn add_spell<W: ChangingLeveledLists>(
    call: &mut Call<'_>,
    world: &mut W,
    list: Object<LeveledSpell>,
    form: Option<Object<Form>>,
    level: u32,
) {
    add(call, world, list, form, [level, 1], "Cannot add invalid form to leveled spell");
}

/// Adds something to a list, from a level on and so many of it.
fn add<K: Class>(
    call: &mut Call<'_>,
    world: &mut impl ChangingLeveledLists,
    list: Object<K>,
    form: Option<Object<Form>>,
    level_and_count: [u32; 2],
    refusal: &str,
) {
    let Some(form) = form.and_then(number) else {
        call.complain(Severity::Error, "Cannot add form None to leveled list");
        return;
    };
    let Some(list) = number(list) else { return };
    // Only the lowest bytes, as in the original: 65,536 counts as 0.
    let [level, count] = level_and_count.map(|number| number as u16);
    let (added, forms) = world.added_entries();
    if added.add(forms, list, form, level, count).is_err() {
        complain_about(call, world, form, refusal);
    }
}

/// `Function Revert() native`: takes out what scripts added.
fn revert<W: ChangingLeveledLists, K: Class>(_: &mut Call<'_>, world: &mut W, list: Object<K>) {
    if let Some(list) = number(list) {
        world.added_entries().0.clear(list);
    }
}
