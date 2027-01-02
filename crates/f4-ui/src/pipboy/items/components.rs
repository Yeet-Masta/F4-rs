//! What all junk of the player together is made of, for the list of components on the page.
//!
//! The original gets the numbers wrong: see `CHANGES.md`. Here, each line of the list adds what it is made of, and takes
//! the same away again.

use f4_forms::{Forms, Link, component::Component};

use super::{line::Line, names};
use crate::{
    items::Judge,
    pipboy::data::{Entry, Group, New, Tree},
};

/// The components of one thing, and how many of each.
type Parts = [(Link<Component>, u32)];

/// Adds what a new line of `count` things with this name is made of.
pub(super) fn add(tree: &mut Tree, parts: &Parts, count: u32, name: &str, judge: &dyn Judge, forms: &Forms) {
    for &(link, each) in parts {
        let added = count.wrapping_mul(each);
        let component = match find(tree, link) {
            Some((_, component)) => {
                raise(tree, component, added);
                component
            }
            None => create(tree, link, added, judge, forms),
        };
        if let Some(owners) = tree.member(component, *names::OWNERS) {
            let owner = tree.push(owners, New::Object);
            tree.insert(owner, *names::TEXT, name);
        }
    }
}

/// Adds what `count` more things in a line are made of.
pub(super) fn add_more(tree: &mut Tree, parts: &Parts, count: u32) {
    for &(link, each) in parts {
        if let Some((_, component)) = find(tree, link) {
            raise(tree, component, count.wrapping_mul(each));
        }
    }
}

/// Takes away what a line of `count` things with this name was made of.
pub(super) fn remove(tree: &mut Tree, parts: &Parts, count: u32, name: &str) {
    for &(link, each) in parts {
        let Some((place, component)) = find(tree, link) else { continue };
        raise(tree, component, count.wrapping_mul(each).wrapping_neg());
        let Some(owners) = tree.member(component, *names::OWNERS) else { continue };
        if let Some(owner) = tree.items(owners).iter().position(|owner| Line::new(tree, *owner).text() == name) {
            tree.remove_at(owners, owner);
        }
        if tree.items(owners).is_empty()
            && let Some(all) = list(tree)
        {
            tree.remove_at(all, place);
        }
    }
}

/// Marks a component that the player looks for now, or does not any more.
pub(super) fn tag(tree: &mut Tree, link: Link<Component>, is_tagged: bool) {
    if let Some((_, component)) = find(tree, link)
        && let Some(mark) = tree.member(component, *names::IS_TAGGED)
    {
        tree.set(mark, is_tagged);
    }
}

fn list(tree: &Tree) -> Option<Entry> {
    tree.member(tree.group(Group::Inventory), *names::COMPONENTS_OF_ALL)
}

/// The place of a component in the list, and what it is there.
fn find(tree: &Tree, link: Link<Component>) -> Option<(usize, Entry)> {
    let all = tree.items(list(tree)?).iter().copied().enumerate();
    all.into_iter().find(|(_, component)| Line::new(tree, *component).unsigned(*names::COMPONENT) == link.id.0)
}

fn raise(tree: &mut Tree, component: Entry, more: u32) {
    if let Some(count) = tree.member(component, *names::COUNT) {
        let sum = Line::new(tree, component).unsigned(*names::COUNT).wrapping_add(more);
        tree.set(count, sum);
    }
}

fn create(tree: &mut Tree, link: Link<Component>, count: u32, judge: &dyn Judge, forms: &Forms) -> Entry {
    let group = tree.group(Group::Inventory);
    let all = list(tree).unwrap_or_else(|| tree.insert(group, *names::COMPONENTS_OF_ALL, New::List));
    let component = tree.push(all, New::Object);
    tree.insert(component, *names::TEXT, title(link, forms));
    tree.insert(component, *names::COMPONENT, link.id.0);
    tree.insert(component, *names::COUNT, count);
    tree.insert(component, *names::IS_TAGGED, judge.is_tagged(link));
    tree.insert(component, *names::OWNERS, New::List);
    component
}

/// The name of a component.
pub(super) fn title(link: Link<Component>, forms: &Forms) -> &str {
    forms.get(link).and_then(|component| component.data.title.as_deref()).unwrap_or_default()
}
