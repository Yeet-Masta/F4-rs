//! Functions of `GlobalVariable`: numbers that scripts and conditions share.

use f4_forms::{Link, global::Global};
use f4_script::{Call, Natives, Object, native::Severity};
use f4_world::calendar::Calendar;

use super::{Basics, classes::GlobalVariable, link};
use crate::saved::Globals;

/// The values of global variables. Those that the time is made of are in the calendar.
pub trait Variables: Basics {
    /// What they are now.
    fn variables(&self) -> (&Globals, &Calendar);

    /// The same, to change them.
    fn variables_mut(&mut self) -> (&mut Globals, &mut Calendar);
}

/// Adds the functions of this class.
pub fn add_to<W: Variables>(natives: &mut Natives<W>) {
    natives
        .class::<GlobalVariable>()
        .method("GetValue", value)
        .method("SetValue", set_value)
        .immediate(&["GetValue", "SetValue"]);
}

/// `float Function GetValue() native`
fn value<W: Variables>(_: &mut Call<'_>, world: &mut W, variable: Object<GlobalVariable>) -> f32 {
    let (globals, calendar) = world.variables();
    link(Some(variable)).and_then(|variable| globals.get(variable, calendar, world.forms())).unwrap_or(0.0)
}

/// `Function SetValue(float afNewValue) native`
fn set_value<W: Variables>(call: &mut Call<'_>, world: &mut W, variable: Object<GlobalVariable>, value: f32) {
    let Some(variable) = link(Some(variable)) else { return };
    if is_constant(world, variable) {
        call.complain(Severity::Error, "Cannot set the value of a constant GlobalVariable");
        return;
    }
    let (globals, calendar) = world.variables_mut();
    globals.set(variable, value, calendar);
}

/// Whether a variable never changes, which is a flag of its record.
fn is_constant(world: &impl Basics, variable: Link<Global>) -> bool {
    const IS_CONSTANT: u32 = 1 << 6;
    world.forms().get(variable).is_some_and(|variable| variable.flags & IS_CONSTANT != 0)
}
