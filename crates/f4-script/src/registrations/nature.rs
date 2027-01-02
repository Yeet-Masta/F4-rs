//! What filters of scripts ask about things.

use f4_forms::FormId;

use crate::Handle;

/// What a form does as a filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterKind {
    /// A list. It lets through what one of its forms lets through.
    List,
    /// A keyword. It lets through what has it.
    Keyword,
    /// A faction. It lets through its members.
    Faction,
    /// A component. It lets through what can be taken apart to get it.
    Component,
    /// Anything else lets through itself, and for some filters all that is made from it.
    Other,
}

/// What has to be known about things to ask a filter.
pub trait Nature {
    /// What a form is as a filter. Nothing means that it is gone. Then it lets through everything.
    fn kind(&self, filter: FormId) -> Option<FilterKind>;

    /// The forms of a list, in order.
    fn items(&self, list: FormId) -> Vec<FormId>;

    /// Whether a form has a keyword. A reference has those of its base and those that it has got since.
    fn has_keyword(&self, form: FormId, keyword: FormId) -> bool;

    /// Whether somebody is in a faction.
    fn is_member(&self, person: FormId, faction: FormId) -> bool;

    /// Whether a reference has this base, or had it before a list of leveled people chose another one.
    fn is_made_from(&self, reference: FormId, base: FormId) -> bool;

    /// Whether a miscellaneous item has a component.
    fn contains(&self, item: FormId, component: FormId) -> bool;

    /// Whether a reference fills an alias, or is in an alias for many.
    fn fills(&self, reference: FormId, alias: Handle) -> bool;
}

/// Whether a filter lets a form through, or one of the forms in it if it is a list. Lists in a list are not opened.
pub(super) fn lets_through(nature: &impl Nature, filter: FormId, passes: impl Fn(FormId, FilterKind) -> bool) -> bool {
    match nature.kind(filter) {
        None => true,
        Some(FilterKind::List) => {
            nature.items(filter).into_iter().any(|item| nature.kind(item).is_some_and(|kind| passes(item, kind)))
        }
        Some(kind) => passes(filter, kind),
    }
}
