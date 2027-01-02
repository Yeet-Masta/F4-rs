//! Which line comes first.

use std::cmp::Ordering;

use f4_forms::Forms;

use super::{
    Stock,
    card::rows,
    line::{self, Line, order},
    names,
};
use crate::{
    items::{Thing, figures::Kind, order::SortBy, shown::Pages},
    pipboy::data::{Entry, Group, Tree, Value},
};

/// All ways to sort, in the order in which the button goes through them, and by which the movie numbers them.
pub(super) const ALL: [SortBy; 7] =
    [SortBy::Name, SortBy::Damage, SortBy::Rate, SortBy::Range, SortBy::Accuracy, SortBy::Price, SortBy::Weight];

/// The next way to sort that says something about the things of a tab.
///
/// Unlike other menus, the Pip-Boy offers the range of weapons too.
pub(super) fn next(sorting: SortBy, tab: Pages) -> SortBy {
    let fits = |sorting: &SortBy| match sorting {
        SortBy::Name | SortBy::Price | SortBy::Weight => true,
        SortBy::Damage => tab.intersects(Pages::WEAPONS | Pages::APPAREL),
        SortBy::Rate | SortBy::Range | SortBy::Accuracy => tab.intersects(Pages::WEAPONS),
    };
    let others = ALL.into_iter().cycle().skip(sorting as usize + 1).take(ALL.len());
    others.into_iter().find(fits).unwrap_or(sorting)
}

/// Sorts all lines anew.
pub fn sort(tree: &mut Tree, sorting: SortBy, stock: &impl Stock) {
    let Some(list) = order(tree) else { return };
    let things = stock.things();
    let mut lines: Vec<_> = Line::all(tree).collect();
    lines.sort_by(|one, other| compare(sorting, one, other, &things, stock.forms()));
    let numbers: Vec<_> = lines.iter().map(|line| line.entry.number()).collect();
    tree.clear(list);
    for number in numbers {
        tree.push(list, number);
    }
    if let Some(shown) = tree.member(tree.group(Group::Inventory), *names::SORT_BY) {
        tree.set(shown, sorting as i32);
    }
}

/// Puts a new line into the order, which the others have already.
pub(super) fn insert(tree: &mut Tree, new: Entry, things: &[Thing<'_>], forms: &Forms) {
    let Some(list) = order(tree) else { return };
    let sorting = line::sorting(tree);
    let place = place_for(tree.items(list).len(), |place| {
        let old = i32::try_from(place).ok().and_then(|place| Line::at(tree, place));
        old.map_or(Ordering::Greater, |old| compare(sorting, &Line::new(tree, new), &old, things, forms))
    });
    tree.insert_at(list, place, new.number());
}

/// Takes a line out of the order.
pub(super) fn remove(tree: &mut Tree, line: Entry) {
    let Some(list) = order(tree) else { return };
    let is_it = |entry: &Entry| tree.value(*entry) == Some(&Value::Unsigned(line.number()));
    if let Some(place) = tree.items(list).iter().position(is_it) {
        tree.remove_at(list, place);
    }
}

/// The place for a new one among `count` others, where `compare` says how the new one compares with the one at a place.
///
/// Cards can change after the list was sorted, and then another way to search finds another place.
fn place_for(count: usize, compare: impl Fn(usize) -> Ordering) -> usize {
    let mut places = 0..count;
    while !places.is_empty() {
        let middle = places.start + (places.len() - 1) / 2;
        match compare(middle) {
            Ordering::Less => places.end = middle,
            Ordering::Equal => return middle,
            Ordering::Greater => places.start = middle + 1,
        }
    }
    places.start
}

/// Which of two lines comes first.
///
/// Where they are the same by what the player chose, the name decides, then the price, the number in the first stack, the
/// form, and at last the health of armor.
fn compare(sorting: SortBy, one: &Line<'_>, other: &Line<'_>, things: &[Thing<'_>], forms: &Forms) -> Ordering {
    let first = match sorting {
        SortBy::Name => Ordering::Equal,
        SortBy::Damage => most_first(strength(one), strength(other)),
        SortBy::Rate => compare_rows(rows::RATE, one, other),
        SortBy::Range => compare_rows(rows::RANGE, one, other),
        SortBy::Accuracy => compare_rows(rows::ACCURACY, one, other),
        SortBy::Price => compare_rows(rows::PRICE, one, other),
        SortBy::Weight => compare_rows(rows::WEIGHT, one, other),
    };
    first
        .then_with(|| one.text().as_bytes().cmp(other.text().as_bytes()))
        .then_with(|| compare_rows(rows::PRICE, one, other))
        .then_with(|| compare_things(one.first(things), other.first(things), forms))
}

/// All damage that a weapon does, or all that armor stops, of each kind that has a picture.
fn strength(line: &Line<'_>) -> f32 {
    let kinds = Kind::ALL.into_iter().filter_map(|kind| line.damage_row(kind as u32));
    kinds.fold(0.0, |sum, row| sum + row.number(*names::VALUE))
}

/// Compares the rows with a name on both cards, the most first. What has no such row comes last.
fn compare_rows(name: &str, one: &Line<'_>, other: &Line<'_>) -> Ordering {
    match (one.row(name), other.row(name)) {
        (Some(one), Some(other)) => most_first(one.number(*names::VALUE), other.number(*names::VALUE)),
        (one, other) => other.is_some().cmp(&one.is_some()),
    }
}

/// Numbers that are none compare the same as all others, as in the original.
fn most_first(one: f32, other: f32) -> Ordering {
    other.partial_cmp(&one).unwrap_or(Ordering::Equal)
}

fn compare_things(one: Option<&Thing<'_>>, other: Option<&Thing<'_>>, forms: &Forms) -> Ordering {
    let (Some(one), Some(other)) = (one, other) else { return Ordering::Equal };
    let health = |thing: &Thing<'_>| thing.assembly.and_then(|_| thing.armor(forms)).map(|armor| armor.health);
    other.count.cmp(&one.count).then_with(|| one.object.id().cmp(&other.object.id())).then_with(|| {
        match (health(one), health(other)) {
            (Some(one), Some(other)) => other.cmp(&one),
            _ => Ordering::Equal,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{Pages, SortBy, next};
    use crate::pipboy::items::TABS;

    #[test]
    fn the_button_goes_through_what_fits_to_the_tab() {
        let all = |tab: Pages| {
            let mut sorting = SortBy::Name;
            let mut seen = vec![sorting];
            while next(sorting, tab) != SortBy::Name {
                sorting = next(sorting, tab);
                seen.push(sorting);
            }
            seen
        };
        assert_eq!(all(TABS[0]), super::ALL);
        assert_eq!(all(TABS[1]), [SortBy::Name, SortBy::Damage, SortBy::Price, SortBy::Weight]);
        for tab in &TABS[2..] {
            assert_eq!(all(*tab), [SortBy::Name, SortBy::Price, SortBy::Weight]);
        }
    }
}
