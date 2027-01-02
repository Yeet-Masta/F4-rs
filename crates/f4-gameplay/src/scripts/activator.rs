//! Functions of `Activator`: what one can use in the world.

use f4_forms::{FormId, activator};
use f4_script::{Call, Natives, Object};

use super::{Basics, classes::Activator, number};

/// Adds the functions of this class.
pub fn add_to<W: Basics>(natives: &mut Natives<W>) {
    natives.class::<Activator>().method("IsRadio", is_radio).immediate(&["IsRadio"]);
}

/// `bool Function IsRadio() native`
fn is_radio<W: Basics>(_: &mut Call<'_>, world: &mut W, activator: Object<Activator>) -> bool {
    let Some(id) = number(activator) else { return false };
    activator_of(world, id).is_some_and(|activator| activator.flags & activator::Activator::IS_RADIO != 0)
}

/// What a form has of an activator. Scripts also know plants, furniture, terminals and things that talk as such.
fn activator_of(world: &impl Basics, id: FormId) -> Option<&activator::Activator> {
    let forms = world.forms();
    let activator = forms.activators.get(id).map(|form| &form.data);
    activator
        .or_else(|| forms.furniture.get(id).map(|form| &form.data.activator))
        .or_else(|| forms.terminals.get(id).map(|form| &form.data.furniture.activator))
        .or_else(|| forms.flora.get(id).map(|form| &form.data.activator))
        .or_else(|| forms.talking_activators.get(id).map(|form| &form.data.activator))
}
