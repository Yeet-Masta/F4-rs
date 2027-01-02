//! Functions of `Weapon`.

use f4_forms::{FormId, Link, equipment};
use f4_script::{Call, Natives, Object, native::Severity};

use super::{
    Basics,
    classes::{Ammo, ObjectReference, Weapon},
    link, number, object,
};

/// Who lets weapons fire.
pub trait Shooting: Basics {
    /// Whether the cell that something is in is loaded.
    fn is_in_loaded_cell(&self, thing: FormId) -> bool;

    /// In which hand somebody has a weapon. Nothing if it is no actor, and [`NOWHERE`](HandPlace::NOWHERE) if they do not
    /// have it in one.
    fn place_in_hand(&self, who: FormId, weapon: Link<equipment::Weapon>) -> Option<HandPlace>;

    /// Lets a weapon fire once in this frame.
    fn fire(&mut self, shot: Shot);
}

/// The original's number for a place in which somebody has a weapon ready, such as 0 for the one in the hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HandPlace(pub u32);

impl HandPlace {
    /// The weapon is not ready.
    pub const NOWHERE: Self = Self(u32::MAX);
}

/// A shot that a script wants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    /// The weapon.
    pub weapon: Link<equipment::Weapon>,
    /// Who shoots, or what it comes from.
    pub source: FormId,
    /// In which hand they have it.
    pub place: HandPlace,
    /// What is fired. If it is nothing, the weapon decides.
    pub ammo: Option<Link<equipment::Ammo>>,
}

/// Adds the functions of this class.
pub fn add_to<W: Shooting>(natives: &mut Natives<W>) {
    natives.class::<Weapon>().method("Fire", fire).method("GetAmmo", ammo);
}

/// `Function Fire(ObjectReference akSource, Ammo akAmmo = None) native`
fn fire<W: Shooting>(
    call: &mut Call<'_>,
    world: &mut W,
    weapon: Object<Weapon>,
    source: Option<Object<ObjectReference>>,
    ammo: Option<Object<Ammo>>,
) {
    let Some(source) = source.and_then(number) else {
        call.complain(Severity::Error, "Cannot fire a weapon from a None source");
        return;
    };
    if !world.is_in_loaded_cell(source) {
        call.complain(Severity::Error, "Cannot fire a weapon in an unloaded cell");
        return;
    }
    if let Some(weapon) = link(Some(weapon)) {
        let place = world.place_in_hand(source, weapon).unwrap_or_default();
        world.fire(Shot { weapon, source, place, ammo: link(ammo) });
    }
}

/// `Ammo Function GetAmmo() native`
fn ammo<W: Shooting>(_: &mut Call<'_>, world: &mut W, weapon: Object<Weapon>) -> Option<Object<Ammo>> {
    object(world.forms().weapons.get(number(weapon)?)?.data.stats.ammo)
}
