//! Sorting as the original does it.

use std::cmp::Ordering;

/// Sorts a list so that it ends up in the order of the original, also where the comparison has no answer.
///
/// That matters, as it decides which of two things with the same price is used up, and menus show the order. Things
/// that are equal can change places, and not all comparisons of the original fit together.
pub(super) fn sort<T>(mut items: &mut [T], compare: impl Fn(&T, &T) -> Ordering) {
    fn by_halves<T>(mut items: &mut [T], compare: &impl Fn(&T, &T) -> Ordering) {
        while items.len() > 1 {
            let middle = divide(items, compare);
            let (before, rest) = items.split_at_mut(middle);
            let after = &mut rest[1..];
            // The halves do not depend on each other. With the smaller one first, this does not get deep.
            let (smaller, larger) = if before.len() < after.len() { (before, after) } else { (after, before) };
            by_halves(smaller, compare);
            items = larger;
        }
    }
    by_halves(std::mem::take(&mut items), &compare);
}

/// Brings the first item to its place, with what is not greater before it and what is greater behind. Gives the place.
fn divide<T>(items: &mut [T], compare: &impl Fn(&T, &T) -> Ordering) -> usize {
    let (mut left, mut right) = (0, items.len() - 1);
    while left < right {
        while left < right && compare(&items[right], &items[0]).is_gt() {
            right -= 1;
        }
        while left < right && compare(&items[left], &items[0]).is_le() {
            left += 1;
        }
        items.swap(left, right);
    }
    items.swap(0, right);
    right
}

#[cfg(test)]
mod tests {
    use super::sort;

    #[test]
    fn equal_items_change_places() {
        // By hand: 2a is the first to be placed. From the right, 2c is not greater, and from the left all are not.
        let mut items = [(2, 'a'), (1, 'b'), (2, 'c'), (3, 'd')];
        sort(&mut items, |left, right| left.0.cmp(&right.0));
        assert_eq!(items, [(1, 'b'), (2, 'c'), (2, 'a'), (3, 'd')]);
    }

    #[test]
    fn long_lists_that_are_sorted_already_are_no_problem() {
        let mut items: Vec<_> = (0..20_000).collect();
        sort(&mut items, Ord::cmp);
        assert!(items.is_sorted());
    }
}
