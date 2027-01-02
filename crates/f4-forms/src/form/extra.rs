//! Lists that have a value for each of several forms.

use super::Link;

/// Takes a form and its value out of a list, such as [`Equipment::damage_types`](crate::equipment::Equipment).
pub fn remove_form<T, V>(values: &mut Vec<(Link<T>, V)>, form: Link<T>) {
    if let Some(place) = values.iter().position(|(other, _)| *other == form) {
        values.remove(place);
    }
}
