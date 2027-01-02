//! When the members of a faction sell things, and what they trade.

use f4_formats::plugin::Tag;
use f4_forms::{
    Any, FormType, Forms, Link,
    faction::{Faction, Vendor},
    item::{Key, MiscItem},
};

/// How long it takes until somebody looks again whether another of their factions sells, in seconds as the AI counts
/// them.
pub const SECONDS_BETWEEN_LOOKS: f32 = 20.0;

/// Something that is bought or sold.
#[derive(Clone, Copy, Debug)]
pub struct Ware<'a> {
    /// What kind of form it is.
    pub tag: Tag,
    /// Its keywords. Nothing if its kind cannot have any.
    pub keywords: Option<&'a [Link<Any>]>,
    /// The keyword that all things of its kind have. If there is one, no other keyword counts, as in the original.
    pub keyword_of_kind: Option<Link<Any>>,
    /// What it can be taken apart into. Only for a [`MiscItem`].
    pub components: &'a [Link<Any>],
}

/// How somebody wants to trade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trade {
    /// The vendor sells, or takes whatever the other one has.
    Any,
    /// The vendor buys something that is not stolen.
    BuysOwned,
    /// The vendor buys something stolen.
    BuysStolen,
}

/// Whether the members of a faction sell at this hour. The hours themselves do not count, only what is between them.
///
/// Whether the [conditions](Vendor::conditions) hold, and whether the vendor is at their
/// [place](Vendor::location), is for the caller to know.
pub fn is_open(faction: &Faction, hour: f32) -> bool {
    let [start, end] = faction.vendor.hours.map(f32::from);
    faction.flags & Faction::VENDOR != 0 && hour > start && hour < end
}

/// Whether the members of a faction trade anything.
pub fn offers_services(vendor: &Vendor) -> bool {
    vendor.list.is_some() || vendor.list_is_exceptions
}

/// Whether the members of a faction trade something. `takes_all` leaves out what the keywords say.
pub fn trades(vendor: &Vendor, ware: &Ware<'_>, trade: Trade, takes_all: bool, forms: &Forms) -> bool {
    if ware.tag == Key::TAG || !offers_services(vendor) {
        return false;
    }
    let list = vendor.list.and_then(|list| forms.get(list));
    let has = |form: &Link<Any>| list.is_some_and(|list| list.data.forms.contains(&Some(*form)));
    let is_meant = match ware.keywords {
        Some(_) if takes_all => true,
        keywords => {
            let is_listed = keywords.is_some_and(|keywords| match &ware.keyword_of_kind {
                Some(keyword) => has(keyword),
                None => keywords.iter().any(has),
            });
            let has_listed_part = ware.tag == MiscItem::TAG && ware.components.iter().any(has);
            // Without keywords, and without a part that is in the list, nobody trades it.
            (keywords.is_some() || has_listed_part) && (is_listed || has_listed_part) != vendor.list_is_exceptions
        }
    };
    is_meant
        && match trade {
            Trade::Any => true,
            Trade::BuysOwned => vendor.buys_owned,
            Trade::BuysStolen => vendor.buys_stolen,
        }
}
