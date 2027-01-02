//! Packages that somebody gets for a moment.

use f4_forms::{
    Any, FormId, Link,
    package::{Package, PackagePlace, PackageTarget, PlaceChoice, TargetChoice},
};

use super::MadePackage;
use crate::packages::{
    inputs::older::Older,
    rules::{
        flags::Flags,
        kind::{Action, Kind},
    },
};

impl MadePackage {
    /// Goes to somebody who came too close to the pockets of others, and warns them. Nobody does so in a fight.
    ///
    /// If the package that it `interrupts` lets them put their weapon away, this one does too.
    pub fn pickpocket_warning(id: FormId, whom: Link<Any>, interrupts: Option<&Package>) -> Option<Self> {
        let mut older = Older::new(Kind::PickpocketWarning)?;
        let inherited = interrupts.map_or(Flags::empty(), |package| Flags::from_bits_retain(package.flags));
        older.flags |= Flags::MUST_REACH_PLACE | Flags::MUST_COMPLETE | inherited & Flags::WEAPON_UNEQUIPPED;
        older.place = Some(PackagePlace { at: PlaceChoice::Reference(Some(whom)), ..PackagePlace::default() });
        older.target = Some(PackageTarget { who: TargetChoice::Reference(Some(whom)), value: 0 });
        Some(Self::older(id, older, Action::PickpocketWarning))
    }
}
