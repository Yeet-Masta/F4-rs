//! What ends first.

/// Items with the times at which they end.
///
/// This is a heap, in which each item ends no later than the two below it. Scripts can notice in which order those end
/// that have the same time, and that depends on every step here. So it is written out as the original has it, and not
/// taken from `std`.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Queue<T>(Vec<(u32, T)>);

// A derived one would need `T` to have the same trait.
impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> Queue<T> {
    /// Adds an item that ends at a time.
    pub fn push(&mut self, end: u32, item: T) {
        self.0.push((end, item));
        self.move_up(self.0.len() - 1);
    }

    /// Takes an item whose time has come, if there is one.
    pub fn pop(&mut self, now: u32) -> Option<T> {
        self.0.first().filter(|(end, _)| *end <= now)?;
        let (_, item) = self.0.swap_remove(0);
        self.move_down(0);
        Some(item)
    }

    /// Gives an item another time. Returns whether it is there.
    pub fn put_off(&mut self, end: u32, is_wanted: impl Fn(&T) -> bool) -> bool {
        let Some(place) = self.0.iter().position(|(_, item)| is_wanted(item)) else { return false };
        self.0[place].0 = end;
        if self.move_up(place) == place {
            self.move_down(place);
        }
        true
    }

    /// Removes the first item that is wanted. What takes its place only moves down, also if it ends before the item
    /// above it, which can then be late.
    pub fn remove_first(&mut self, is_wanted: impl Fn(&T) -> bool) {
        if let Some(place) = self.0.iter().position(|(_, item)| is_wanted(item)) {
            self.remove(place);
        }
    }

    /// Removes all items that are wanted, but for those that take the place of another one.
    pub fn remove_all(&mut self, is_wanted: impl Fn(&T) -> bool) {
        let mut place = 0;
        while let Some((_, item)) = self.0.get(place) {
            if is_wanted(item) {
                self.remove(place);
            }
            place += 1;
        }
    }

    /// All items, in no order that means something.
    pub fn items_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.0.iter_mut().map(|(_, item)| item)
    }

    /// All items with their ends, in no order that means something.
    pub fn iter(&self) -> impl Iterator<Item = &(u32, T)> {
        self.0.iter()
    }

    fn remove(&mut self, place: usize) {
        self.0.swap_remove(place);
        self.move_down(place);
    }

    /// Lets an item change places with those above it that end later. Gives its new place.
    fn move_up(&mut self, mut place: usize) -> usize {
        while place > 0 {
            let above = (place - 1) / 2;
            if self.0[above].0 <= self.0[place].0 {
                break;
            }
            self.0.swap(above, place);
            place = above;
        }
        place
    }

    /// Lets an item change places with those below it that do not end later.
    fn move_down(&mut self, mut place: usize) {
        while place < self.0.len() / 2 {
            let left = 2 * place + 1;
            let is_right_first = self.0.get(left + 1).is_some_and(|right| self.0[left].0 > right.0);
            let first = if is_right_first { left + 1 } else { left };
            if self.0[first].0 > self.0[place].0 {
                break;
            }
            self.0.swap(first, place);
            place = first;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Queue;

    #[test]
    fn a_removed_item_can_hide_another() {
        let mut queue = Queue::default();
        for end in [1, 2, 3, 4] {
            queue.push(end, 'a');
        }
        // The last one takes the place of the first, and nobody looks at what is there then. So two are left.
        queue.remove_all(|_| true);
        assert_eq!([queue.pop(9), queue.pop(9), queue.pop(9)], [Some('a'), Some('a'), None]);
    }

    #[test]
    fn the_last_of_equal_ones_goes_to_the_top() {
        let mut queue = Queue::default();
        for name in ['a', 'b', 'c'] {
            queue.push(5, name);
        }
        assert_eq!([(); 4].map(|()| queue.pop(5)), [Some('a'), Some('b'), Some('c'), None]);
        for name in ['a', 'b', 'c', 'd'] {
            queue.push(5, name);
        }
        // d, b, c: d changes places with b, which is not later.
        assert_eq!([(); 4].map(|()| queue.pop(5)), [Some('a'), Some('b'), Some('d'), Some('c')]);
    }
}
