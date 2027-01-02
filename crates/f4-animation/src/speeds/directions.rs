//! Directions, and a speed for each of some directions.

use std::{
    cmp::Ordering,
    f32::consts::{FRAC_PI_2, PI, TAU},
};

/// Directions that differ by less are the same one.
const SAME: f32 = 1_f32.to_radians();
/// Something for only one direction can be used for others that differ by less.
const ALIGNED: f32 = 15_f32.to_radians();
/// A direction can be made out of others that differ by less.
const CLOSE: f32 = FRAC_PI_2;
/// Further back than this, directions are counted from 0 to a full turn, as half a turn to the left is the same as half a
/// turn to the right.
const BACK: f32 = 120_f32.to_radians();

/// A direction and the speed for it.
pub type Entry = (f32, f32);

/// An angle from half a turn to the left to half a turn to the right.
pub fn signed(angle: f32) -> f32 {
    within(angle, -PI, PI)
}

/// An angle from 0 to a full turn.
pub fn positive(angle: f32) -> f32 {
    within(angle, 0.0, TAU)
}

/// Adds or takes away full turns. Both limits stay as they are.
fn within(angle: f32, least: f32, most: f32) -> f32 {
    if angle > most {
        (angle - least) % TAU + least
    } else if angle < least {
        (angle - least) % TAU + most
    } else {
        angle
    }
}

fn difference(one: f32, other: f32) -> f32 {
    signed(one - other).abs()
}

/// Whether two directions count as the same one.
pub fn are_same(one: f32, other: f32) -> bool {
    difference(one, other) < SAME
}

/// Like [`are_same`], for directions that differ by exactly one degree too.
pub fn are_same_or_next(one: f32, other: f32) -> bool {
    difference(one, other) <= SAME
}

/// Whether something for one direction can be used for the other as it is.
pub fn are_aligned(one: f32, other: f32) -> bool {
    difference(one, other) < ALIGNED
}

/// Whether something for one direction says anything about the other.
pub fn are_close(one: f32, other: f32) -> bool {
    difference(one, other) < CLOSE
}

/// The first item that is not below `value`, or their number if all are. They should be in order.
///
/// Of equal ones, it is the one that the original's search meets first.
pub fn first_from<T>(items: &[T], value: f32, key: impl Fn(&T) -> f32) -> usize {
    let (mut start, mut end) = (0, items.len());
    while start < end {
        let middle = start + (end - 1 - start) / 2;
        let there = key(&items[middle]);
        if value > there {
            start = middle + 1;
        } else if there > value {
            end = middle;
        } else {
            return middle;
        }
    }
    start
}

/// The speed for a direction, out of those for other directions.
pub fn speed_for(entries: &[Entry], direction: f32) -> Option<f32> {
    if let [(only, speed)] = *entries {
        return are_aligned(direction, only).then_some(speed);
    }
    let mut direction = signed(direction);
    let mut entries = entries.to_vec();
    if direction.abs() > BACK {
        entries.iter_mut().for_each(|(there, _)| *there = positive(*there));
        sort(&mut entries);
        direction = positive(direction);
    }
    let &(last, last_speed) = entries.last()?;
    let next = first_from(&entries, direction, |entry| entry.0);
    let Some(&(after, after_speed)) = entries.get(next) else {
        return are_aligned(direction, last).then_some(last_speed);
    };
    let before = match next.checked_sub(1) {
        Some(before) => before,
        None if are_aligned(direction, after) => return Some(after_speed),
        // The original takes the remainder of the highest number here, and not the last entry.
        None => (u32::MAX as usize) % entries.len(),
    };
    let (before, before_speed) = entries[before];
    match (are_close(direction, before), are_close(direction, after)) {
        (true, true) => {
            let step = positive(after - before);
            let part = if step > f32::EPSILON { positive(direction - before) / step } else { 1.0 };
            Some((after_speed - before_speed) * part + before_speed)
        }
        (true, false) => Some(before_speed),
        (false, true) => Some(after_speed),
        (false, false) => None,
    }
}

/// Sorts by direction. Entries for the same direction end up as in the original, because one of them counts.
fn sort(entries: &mut [Entry]) {
    let order = |one: Entry, other: Entry| one.0.partial_cmp(&other.0).unwrap_or(Ordering::Equal);
    if entries.len() < 2 {
        return;
    }
    let middle = entries[0];
    let (mut low, mut high) = (0, entries.len() - 1);
    while low < high {
        while low < high && order(entries[high], middle).is_gt() {
            high -= 1;
        }
        while low < high && order(entries[low], middle).is_le() {
            low += 1;
        }
        entries.swap(low, high);
    }
    entries.swap(0, high);
    let (before, after) = entries.split_at_mut(high);
    sort(before);
    sort(&mut after[1..]);
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};

    use super::{first_from, positive, signed, sort, speed_for};

    #[test]
    fn angles_stay_within_a_turn() {
        assert_eq!([PI, -PI, 0.5].map(signed), [PI, -PI, 0.5]);
        assert!((signed(1.5 * PI) + FRAC_PI_2).abs() < 1e-5);
        assert!((signed(-1.5 * PI) - FRAC_PI_2).abs() < 1e-5);
        assert_eq!([0.0, TAU, 1.0].map(positive), [0.0, TAU, 1.0]);
        assert!((positive(-FRAC_PI_2) - 1.5 * PI).abs() < 1e-5);
    }

    #[test]
    fn a_search_gives_the_first_that_is_not_below() {
        let find = |items: &[f32], value| first_from(items, value, |&item| item);
        assert_eq!(find(&[], 1.0), 0);
        assert_eq!([0.0, 1.0, 1.5, 3.0, 4.0].map(|value| find(&[1.0, 2.0, 3.0], value)), [0, 0, 1, 2, 3]);
    }

    #[test]
    fn speeds_lie_between_their_neighbors() {
        let all = [(-FRAC_PI_2, 100.0), (0.0, 200.0), (FRAC_PI_2, 300.0)];
        let speed = |direction| speed_for(&all, direction).unwrap();
        assert!((speed(FRAC_PI_2 / 2.0) - 250.0).abs() < 0.01);
        assert!((speed(FRAC_PI_2 + 0.1) - 300.0).abs() < 0.01, "less than 15 degrees from the last");
        assert_eq!(speed_for(&all, FRAC_PI_2 + 0.5), None);
        assert_eq!(speed_for(&[(0.0, 5.0)], 0.2), Some(5.0));
        assert_eq!(speed_for(&[(0.0, 5.0)], 0.3), None);
        assert_eq!(speed_for(&[], 0.0), None);
    }

    #[test]
    fn backward_is_between_both_sides() {
        let all = [(-0.75 * PI, 100.0), (0.0, 0.0), (0.75 * PI, 300.0)];
        assert!((speed_for(&all, PI).unwrap() - 200.0).abs() < 0.01);
        assert!((speed_for(&all, -PI).unwrap() - 200.0).abs() < 0.01);
    }

    #[test]
    fn sorting_works_for_any_order() {
        let mut entries = [3.0, 1.0, 2.0, 1.0, 5.0, 0.0].map(|direction| (direction, -direction));
        sort(&mut entries);
        assert_eq!(entries.map(|entry| entry.0), [0.0, 1.0, 1.0, 2.0, 3.0, 5.0]);
        assert!(entries.iter().all(|entry| entry.1 == -entry.0));
    }
}
