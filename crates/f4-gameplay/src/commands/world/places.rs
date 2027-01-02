//! Cells and locations.

use f4_forms::{Form, Link, cell::Cell, message::Message};
use f4_script::console::Call;
use f4_world::{
    cells::{Place, reset::AT_ONCE},
    places,
};

use super::{DONE, Given, Running};

/// Where a cell is.
pub(super) fn place_of(cell: &Form<Cell>) -> Place {
    match (cell.data.world, cell.data.position()) {
        (Some(world), Some(square)) if !cell.data.is_room() => Place::Square(world, square.map(|at| at as i16)),
        _ => Place::Room(Link::new(cell.id)),
    }
}

/// `SetCellPublicFlag cell is_public`. Everybody may enter public cells.
pub fn set_public(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    const IS_PUBLIC: u16 = 1 << 5;
    let given = Given::to(call);
    if let Some(cell) = given.link(0).and_then(|cell| game.engine.forms.get::<Cell>(cell)) {
        let flags = &mut game.engine.cells.states.get_or_add(cell).flags;
        *flags = if given.whole(1, 0) > 0 { *flags | IS_PUBLIC } else { *flags & !IS_PUBLIC };
    }
    DONE
}

/// `SetCellFullName cell message`, which gives it the title of a message.
pub fn rename(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let (given, forms) = (Given::to(call), &game.engine.forms);
    let cell = given.link(0).and_then(|cell| forms.get::<Cell>(cell));
    let message = given.link(1).and_then(|message| forms.get::<Message>(message));
    if let Some((cell, message)) = cell.zip(message) {
        game.engine.cells.states.get_or_add(cell).title.clone_from(&message.data.title);
    }
    DONE
}

/// `ResetInterior cell`. Everything in it comes back when the player comes there again, if they ever were there.
pub fn reset(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    const NEVER: u32 = 0;
    let (cell, states) = (Given::to(call).link::<Cell>(0), &mut game.engine.cells.states);
    let was_there = |cell| states.get(cell).is_some_and(|state| state.left_at != NEVER);
    if let Some(cell) = cell.filter(|&cell| was_there(cell)).and_then(|cell| game.engine.forms.get(cell)) {
        states.get_or_add(cell).left_at = AT_ONCE;
    }
    DONE
}

/// Changes something about locations, if somebody lends what is known of them.
fn change(game: &mut Running<'_>, call: &Call<'_>, change: impl FnOnce(&mut places::Places)) -> Option<f32> {
    let Some(places) = game.world_parts.places.as_deref_mut() else { return game.not_there_yet(call) };
    change(places);
    DONE
}

/// `SetLocationCleared location is_cleared`
pub fn set_cleared(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let given = Given::to(call);
    change(game, call, |places| {
        if let Some(location) = given.link(0) {
            places.locations.get_or_add(location).set_cleared(given.whole(1, 0) != 0);
        }
    })
}

/// `SetKeywordDataForLocation location keyword number`
pub fn set_value(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let given = Given::to(call);
    change(game, call, |places| {
        if let Some((location, keyword)) = given.link(0).zip(given.link(1)) {
            places.locations.get_or_add(location).set_value(keyword, given.number(2, 0.0));
        }
    })
}

/// `LinkLocations location location keyword`, as settlements are that share their supplies.
pub fn link(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let given = Given::to(call);
    change(game, call, |places| {
        if let (Some(one), Some(other), Some(keyword)) = (given.link(0), given.link(1), given.link(2)) {
            // The original tells others of it even if they were linked already. Nobody listens here yet.
            _ = places.links.add(one, other, keyword);
        }
    })
}
