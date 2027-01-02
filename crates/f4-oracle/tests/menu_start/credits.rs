//! The names of those who made the game, as the game shows them and as ours does, side by side.

use f4_core::name::Name;
use f4_ui::menus::credits::{self, CreditsMenu};
use f4_world::{Message, MessageKind, Payload};

use super::{
    border::World,
    pause::{Step, with_both},
    theirs::CREDITS,
};

/// A made-up file with names: titles, empty lines, letters that are not English, and a line that is too long.
pub fn text() -> Vec<u8> {
    let long = "and everybody else ".repeat(20);
    let lines = ["[1]The Game", "", "[2]Directed by", "J\u{f6}rg Somebody", "Anna N.", "", &*long, "The End"];
    let mut text = lines.join("\r\n");
    text.push_str("\r\n");
    text.into_bytes()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_credits_go_by_the_same() {
    // The last one sees all of it, until the menu closes itself.
    for (last, runs) in [(Step::Act("Cancel"), 3), (Step::Act("Accept"), 3), (Step::Key(13), 3), (Step::Frames(1), 60)]
    {
        let show = Message { menu: Name::new("CreditsMenu"), kind: MessageKind::Show, payload: Payload::None };
        with_both::<CreditsMenu>(CREDITS, credits::kind(), (show, false), World::default(), 0, |pair| {
            pair.frames(1);
            for _ in 0..runs {
                if pair.ours.is_open() {
                    pair.frames(20);
                }
            }
            if pair.ours.is_open() {
                pair.step(&last);
            }
        });
    }
}
