//! Lines of the list, as the tree has them.

use f4_core::name::Name;
use f4_forms::FormId;

use super::names;
use crate::{
    items::{Thing, order::SortBy},
    pipboy::data::{Entry, Group, Tree, Value},
};

/// A line of the list, or a part of one, such as a row of its card.
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    tree: &'a Tree,
    /// What it is in the tree.
    pub entry: Entry,
}

impl<'a> Line<'a> {
    /// What is at an entry of the tree.
    pub fn new(tree: &'a Tree, entry: Entry) -> Self {
        Self { tree, entry }
    }

    /// The line at a place in the whole list, as a movie counts them. Movies say -1 if nothing is chosen.
    pub fn at(tree: &'a Tree, place: i32) -> Option<Self> {
        let order = tree.items(order(tree)?);
        let number = tree.value(*order.get(usize::try_from(place).ok()?)?)?;
        let &Value::Unsigned(number) = number else { return None };
        Some(Self::new(tree, Entry::from_number(number)))
    }

    /// All lines, in the order in which the player sees them.
    pub fn all(tree: &'a Tree) -> impl Iterator<Item = Self> {
        (0..).map_while(|place| Self::at(tree, place))
    }

    fn value(&self, name: Name) -> Option<&'a Value> {
        self.tree.value(self.tree.member(self.entry, name)?)
    }

    /// The parts in a list that it has. There are none if it has no such list.
    pub(super) fn parts(&self, list: Name) -> impl Iterator<Item = Self> + use<'a> {
        let tree = self.tree;
        let parts = tree.member(self.entry, list).map_or(&[][..], |list| tree.items(list));
        parts.iter().map(|part| Self::new(tree, *part))
    }

    /// Whether it has a value or a list with a name.
    pub(super) fn has(&self, name: Name) -> bool {
        self.tree.member(self.entry, name).is_some()
    }

    /// A value as it is in the tree.
    pub(super) fn any(&self, name: Name) -> Option<&'a Value> {
        self.value(name)
    }

    /// A whole number, or 0.
    pub(super) fn unsigned(&self, name: Name) -> u32 {
        match self.value(name) {
            Some(Value::Unsigned(number)) => *number,
            Some(Value::Integer(number)) => number.cast_unsigned(),
            _ => 0,
        }
    }

    /// Any number, or 0.
    pub(super) fn number(&self, name: Name) -> f32 {
        match self.value(name) {
            Some(Value::Number(number)) => *number,
            Some(Value::Integer(number)) => *number as f32,
            _ => 0.0,
        }
    }

    /// Whether something is true.
    pub(super) fn is(&self, name: Name) -> bool {
        self.value(name) == Some(&Value::Bool(true))
    }

    /// What is true in a list that it has.
    pub(super) fn flags(&self, list: Name) -> impl Iterator<Item = bool> + use<'a> {
        let tree = self.tree;
        let flags = tree.member(self.entry, list).map_or(&[][..], |list| tree.items(list));
        flags.iter().map(|flag| tree.value(*flag) == Some(&Value::Bool(true)))
    }

    /// Its name, or the name of a row.
    pub fn text(&self) -> &'a str {
        if let Some(Value::Text(text)) = self.value(*names::TEXT) { text } else { "" }
    }

    /// The form of its things.
    pub fn object(&self) -> FormId {
        FormId(self.unsigned(*names::FORM))
    }

    /// The places of its stacks among those of the same form. The first one stands for all.
    pub fn stacks(&self) -> impl Iterator<Item = u16> + use<'a> {
        let tree = self.tree;
        let stacks = tree.member(self.entry, *names::STACKS).map_or(&[][..], |list| tree.items(list));
        stacks.iter().filter_map(|stack| match tree.value(*stack) {
            Some(Value::Unsigned(stack)) => u16::try_from(*stack).ok(),
            _ => None,
        })
    }

    /// The stack that stands for all, if the player still has it.
    pub fn first<'b, 'c>(&self, things: &'b [Thing<'c>]) -> Option<&'b Thing<'c>> {
        let stack = self.stacks().next()?;
        super::stacks_of(self.object(), things).iter().find(|thing| thing.stack == stack)
    }

    /// The row of its card with a name.
    pub(super) fn row(&self, name: &str) -> Option<Self> {
        self.parts(*names::CARD).find(|row| row.text() == name)
    }

    /// The row of its card about a kind of damage, by the number that movies have for it.
    pub(super) fn damage_row(&self, kind: u32) -> Option<Self> {
        self.parts(*names::CARD).find(|row| row.has(*names::DAMAGE_KIND) && row.unsigned(*names::DAMAGE_KIND) == kind)
    }
}

/// The list with the numbers of all lines in their order, once the group is filled.
pub(super) fn order(tree: &Tree) -> Option<Entry> {
    tree.member(tree.group(Group::Inventory), *names::ORDER)
}

/// What the list is sorted by.
pub(super) fn sorting(tree: &Tree) -> SortBy {
    let number = Line::new(tree, tree.group(Group::Inventory)).unsigned(*names::SORT_BY);
    super::order::ALL.get(number as usize).copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{Line, names};
    use crate::pipboy::data::{Group, New, Tree};

    #[test]
    fn places_without_a_line_have_none() {
        let mut tree = Tree::default();
        assert!(Line::at(&tree, 0).is_none(), "the group is not filled yet");
        let group = tree.group(Group::Inventory);
        let line = tree.insert(group, *names::CARD, New::Object);
        let order = tree.insert(group, *names::ORDER, New::List);
        tree.push(order, line.number());
        let found = [-1, 0, 1, i32::MIN].map(|place| Line::at(&tree, place).map(|line| line.entry));
        assert_eq!(found, [None, Some(line), None, None]);
    }
}
