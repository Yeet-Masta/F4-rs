//! Changes of what is in a container.

use super::{ContainedItem, Contents, Ownership};
use crate::{Any, Link};

impl Ownership {
    /// Whether it says nothing: nobody owns the items, and they are whole.
    fn is_empty(&self) -> bool {
        self.owner.is_none() && self.health == 1.0
    }
}

impl Contents {
    /// Puts more of an item in. It joins the first items of its kind that are as whole and belong to the same owner, or
    /// else comes before all others.
    ///
    /// `count` can be negative. What is none then stays in the list.
    pub fn add(&mut self, item: Link<Any>, count: i32, ownership: Option<Ownership>) {
        if count == 0 {
            return;
        }
        let ownership = ownership.filter(|ownership| !ownership.is_empty());
        let is_alike = |other: &&mut ContainedItem| other.item == Some(item) && other.ownership == ownership;
        match self.items.iter_mut().find(is_alike) {
            Some(other) => other.count = other.count.wrapping_add(count),
            None => self.add_first(ContainedItem { item: Some(item), count, ownership }),
        }
    }

    /// Puts items in before all others, also if there are some of their kind.
    pub fn add_first(&mut self, mut item: ContainedItem) {
        item.ownership = item.ownership.filter(|ownership| !ownership.is_empty());
        self.items.insert(0, item);
    }

    /// Takes the items at a place out, if there are some.
    pub fn remove(&mut self, place: usize) -> Option<ContainedItem> {
        (place < self.items.len()).then(|| self.items.remove(place))
    }

    /// Adds its items to a list, but for those of which the list already had some.
    pub fn add_missing_to<'a>(&'a self, list: &mut Vec<&'a ContainedItem>) {
        let had: Vec<_> = list.iter().map(|known| known.item).collect();
        list.extend(self.items.iter().filter(|item| !had.contains(&item.item)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FormId;

    #[test]
    fn only_what_a_list_lacks_is_added() {
        let item = |id, count| ContainedItem { item: FormId(id).link(), count, ownership: None };
        let [first, second] = [vec![item(1, 1), item(2, 2), item(2, 3)], vec![item(2, 4), item(3, 5)]]
            .map(|items| Contents { items, is_open: false });
        let mut list = Vec::new();
        first.add_missing_to(&mut list);
        second.add_missing_to(&mut list);
        assert_eq!(list.iter().map(|item| item.count).collect::<Vec<_>>(), [1, 2, 3, 5]);
    }
}
