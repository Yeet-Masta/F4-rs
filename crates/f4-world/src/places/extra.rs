//! Things become a part of a settlement, or leave it.

use f4_forms::{
    Any, Link,
    keyword::{Keyword, LocationRefType},
    world_location::WorldLocation,
};

use super::locations::Locations;
use crate::{ReferenceKey, References};

/// A settlement, as far as its things have to know it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settlement {
    /// Its workshop.
    pub workshop: Link<Any>,
    /// The location that its workshop is in now.
    pub location: Option<Link<WorldLocation>>,
    /// The keyword by which things are linked with their workshop.
    pub keyword: Link<Keyword>,
}

impl Settlement {
    /// Makes something a part of it. If the [base](f4_forms::Form) of the thing has a role in locations, the thing gets
    /// it in this one.
    pub fn take_in(
        &self,
        key: ReferenceKey,
        role: Option<Link<LocationRefType>>,
        locations: &mut Locations,
        references: &mut References,
    ) {
        references.set_linked(key, Some(self.keyword), Some(self.workshop));
        if let (Some(role), Some(location)) = (role, self.location) {
            locations.give_role(key, role, location, references);
        }
    }

    /// Lets something go that belonged to it, with the role that its base gave it.
    pub fn let_go(
        &self,
        key: ReferenceKey,
        role: Option<Link<LocationRefType>>,
        locations: &mut Locations,
        references: &mut References,
    ) {
        references.set_linked(key, Some(self.keyword), None);
        if role.is_some() && self.location.is_some() {
            locations.take_role(key, references);
        }
    }
}
