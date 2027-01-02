//! What the menu calls the thing that is chosen, or the one in the player's hands.

use std::sync::Arc;

use super::{
    WorkshopMenu,
    host::{Host, Moment, Place, Row, Thing, Traits},
};
use crate::menu::Reach;

/// What the movie expects between two labels.
const SEPARATOR: &str = ";";

impl WorkshopMenu {
    /// Tells the movie what is chosen, and the labels that lead there.
    pub(super) fn show_title<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let (rows, row, moment) = (reach.engine.rows(), reach.engine.row(), reach.engine.moment());
        let path = path(reach.engine, &rows, row);
        self.set(reach, "displayPath", path.as_str().into());
        let title = title(reach.engine, rows.get(row).and_then(Row::chosen_place), &moment);
        self.set(reach, "displayName", title.into());
    }
}

/// The labels that lead to where the player is.
fn path(host: &impl Host, rows: &[Row], row: usize) -> String {
    let chosen = rows.iter().take(row + 1).filter_map(Row::chosen_place).filter(|place| place.has_row);
    let labels = chosen.filter_map(|place| Some(host.title(place.label?.id)));
    labels.fold(String::new(), |mut path, label| {
        // Labels without names at the beginning leave nothing behind.
        if !path.is_empty() {
            path.push_str(SEPARATOR);
        }
        path + &label
    })
}

fn title(host: &impl Host, chosen: Option<&Place>, moment: &Moment) -> Arc<str> {
    let held = moment.held.as_ref();
    let held_name =
        || held.map_or_else(Arc::default, |held| wire_name(host, held).unwrap_or_else(|| held.name.clone()));
    let Some(place) = chosen else { return held.map_or_else(Arc::default, |held| held.name.clone()) };
    if place.has_row {
        return held_name();
    }
    if place.recipe.is_none() && !held.is_some_and(|held| held.is(Traits::NEEDS_REPAIR)) {
        return place.label.map_or_else(|| host.texts().unsorted, |label| host.title(label.id));
    }
    let count = place.recipe.map_or(0, |_| host.possible(place));
    match held {
        _ if count > 0 => format!("{} ({count})", name(host, place)).into(),
        Some(held) => held.name.clone(),
        None => name(host, place),
    }
}

/// A wire is called by what it connects, if both ends are fixed.
fn wire_name(host: &impl Host, held: &Thing) -> Option<Arc<str>> {
    let [from, to] = held.ends.as_ref().filter(|_| held.is(Traits::IS_WIRE))?;
    let texts = host.texts();
    Some(format!("{}: {from} {} {to}", texts.wire, texts.to).into())
}

/// The name of what is built at a place, or else that of what the recipe makes.
fn name(host: &impl Host, place: &Place) -> Arc<str> {
    let own = place.form.map(|form| host.title(form)).filter(|name| !name.is_empty());
    own.or_else(|| {
        let product = host.forms().get(place.recipe?)?.data.product?.id;
        Some(if Some(product) == host.wire_icon() { host.texts().wire } else { host.title(product) })
    })
    .unwrap_or_default()
}
