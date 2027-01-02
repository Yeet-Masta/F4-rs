//! Functions of `Package`: what people do, and when.

use f4_forms::package;
use f4_script::{Call, Natives, Object};

use super::{
    Basics,
    classes::{Package, Quest},
    number, object,
};

/// Adds the functions of this class.
pub fn add_to<W: Basics>(natives: &mut Natives<W>) {
    natives.class::<Package>().method("GetOwningQuest", owning_quest).method("GetTemplate", template);
}

fn record(world: &impl Basics, package: Object<Package>) -> Option<&package::Package> {
    world.forms().packages.get(number(package)?).map(|package| &package.data)
}

/// `Quest Function GetOwningQuest() native`
fn owning_quest<W: Basics>(_: &mut Call<'_>, world: &mut W, package: Object<Package>) -> Option<Object<Quest>> {
    object(record(world, package)?.quest)
}

/// `Package Function GetTemplate() native`: the one that it is based on, which has the procedures.
fn template<W: Basics>(_: &mut Call<'_>, world: &mut W, package: Object<Package>) -> Option<Object<Package>> {
    /// The kinds of packages that plugins have: those that people do, and those that others are based on.
    const WITH_PROCEDURES: [i8; 2] = [18, 19];
    let package = record(world, package).filter(|package| WITH_PROCEDURES.contains(&package.kind))?;
    object(package.based_on)
}
