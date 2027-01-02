use f4_platform::input::layers::{Actions, Change, Sender};
use f4_world::{MessageKind, Payload};

use super::{News, for_change, looked, tell};

fn change(before: Actions, now: Actions, sender: Sender) -> Change {
    Change::Actions { before, now, sender }
}

#[test]
fn it_closes_when_somebody_else_stops_the_player() {
    let (walking, nothing) = (Actions::MOVEMENT, Actions::empty());
    let closes = |before, now, sender| for_change(&change(before, now, sender)).is_some();
    assert!(closes(walking, nothing, Sender::Script));
    assert!(!closes(walking, nothing, Sender::Menu), "the menu itself does so for its keys");
    assert!(!closes(nothing, nothing, Sender::Script));
    assert!(!closes(nothing, walking, Sender::Script));
    let message = for_change(&change(walking, nothing, Sender::Gameplay)).unwrap();
    assert_eq!((&*message.menu, message.kind), ("WorkshopMenu", MessageKind::Hide));
}

#[test]
fn others_tell_it_what_is_new() {
    assert_eq!(tell(News::Buttons).payload, Payload::Text("Update Buttons".into()));
    assert_ne!(looked(true), looked(false));
}
