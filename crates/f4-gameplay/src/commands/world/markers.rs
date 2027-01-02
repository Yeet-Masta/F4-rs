//! What the map shows.

use f4_core::name::Name;
use f4_forms::FormId;
use f4_save::ReferenceChanges;
use f4_script::console::Call;
use f4_world::{
    Message, ReferenceKey, References,
    cells::{Place, PlacedThing},
    extra::MapMarker,
    message::{MessageKind, Payload},
};

use super::{Given, Running};
use crate::Engine;

/// Changes what the map shows of a marker, and notes that a save has to have it.
fn change(references: &mut References, key: ReferenceKey, change: impl FnOnce(u8) -> u8) {
    if let Some(marker) = references.extra.map_markers.get_mut(key) {
        marker.flags = change(marker.flags);
        if let Some(reference) = references.get_mut(key) {
            reference.changes |= ReferenceChanges::GAME_ONLY;
        }
    }
}

/// `AddToMap marker can_travel`. Nothing takes away that one can travel there.
///
/// The original tells the player at the edge of the screen. Nothing shows that yet, so the console does.
pub fn show(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    const SUCCEEDED: Option<f32> = Some(1.0);
    let given = Given::to(call);
    let references = &mut game.engine.references;
    let Some(key) = given.form(0).and_then(|marker| references.key(marker)) else { return SUCCEEDED };
    let Some(&MapMarker { flags: before }) = references.extra.map_markers.get(key) else { return SUCCEEDED };
    let travel = if given.whole(1, 0) == 0 { 0 } else { MapMarker::CAN_TRAVEL };
    let after = before | MapMarker::IS_VISIBLE | travel;
    change(references, key, |_| after);
    if after != before {
        let line = news(game.engine, key);
        game.lines.push(line);
    }
    SUCCEEDED
}

/// What the player is told about a marker that is new on the map.
fn news(engine: &Engine, marker: ReferenceKey) -> String {
    const SETTING: (&str, &str) = ("sMapMarkerAdded", "Map marker added.");
    let text = engine.forms.settings.text(Name::new(SETTING.0)).unwrap_or(SETTING.1);
    let name = match engine.cells.record(marker).map(|record| &**record) {
        Some(PlacedThing::Object(record)) => record.data.marker.as_ref().and_then(|marker| marker.name.as_deref()),
        _ => None,
    };
    text.replacen("%s", name.unwrap_or_default(), 1)
}

/// `ShowAllMapMarkers is_shown can_travel without_hidden`, for all worlds.
///
/// Only with a 0 at the end it is also about those that the map hides.
pub fn show_all(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    /// What markers on the map are one of.
    const MARKER: FormId = FormId(0x10);
    const SHOWN: u8 = MapMarker::IS_VISIBLE | MapMarker::CAN_TRAVEL;

    let given = Given::to(call);
    let [is_shown, can_travel, without_hidden] = [0, 1, 2].map(|place| given.whole(place, 1));
    let Engine { references, cells, messages, .. } = &mut *game.engine;
    let is_outside = |key| matches!(cells.place(key), Some(Place::Square(..)));
    let counts = |key: ReferenceKey, marker: &MapMarker| {
        let base = references.get(key).and_then(|reference| reference.base);
        base.is_some_and(|base| base.id == MARKER)
            && is_outside(key)
            && (without_hidden == 0 || marker.flags & MapMarker::IS_HIDDEN == 0)
    };
    let markers: Vec<_> = references.extra.map_markers.iter().filter(|&(key, marker)| counts(key, marker)).collect();
    let markers: Vec<_> = markers.into_iter().map(|(key, _)| key).collect();
    for key in markers {
        change(references, key, |flags| match (is_shown != 0, can_travel != 0) {
            (false, _) => flags & !SHOWN,
            (true, false) => flags | MapMarker::IS_VISIBLE,
            (true, true) => flags | SHOWN,
        });
    }
    messages.push(Message { menu: Name::new("MapMenu"), kind: MessageKind::Update, payload: Payload::None });
    // Less than none shows them as well, but this is what the original says.
    game.lines.push(format!("All map markers {}", if is_shown > 0 { "shown." } else { "hidden." }));
    super::DONE
}
