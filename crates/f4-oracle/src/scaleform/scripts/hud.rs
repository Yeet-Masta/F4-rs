//! Health, ammunition and a message while somebody plays.

use crate::player::{Action, Data, Opening, Script, Step, Target};

/// The game shows 64 percent of health, 12 rounds with 87 more, and a message. It is looked at once the message is there,
/// and again when it is gone.
pub fn hud() -> Script {
    /// The message fades in, stays, and fades out.
    const FRAMES: [usize; 2] = [20, 150];

    let text = |path: &str, text: &str| {
        let field = Target::movie("root1").at(path);
        Step::Game(Action::set(field, [("text", text.into())]))
    };
    let messages = Target::movie("root1.HUDNotificationsGroup_mc.Messages_mc");
    let message = Data::New {
        class: "HUDMessageItemData".to_owned(),
        // Neither a warning nor a radio station.
        arguments: vec!["Stimpak added.".into(), false.into(), false.into()],
    };
    let mut steps = vec![
        text("LeftMeters_mc.HPMeter_mc.DisplayText_tf", "$HP"),
        Step::Game(Action::set(
            Target::movie("root1.LeftMeters_mc.HPMeter_mc.MeterBar_mc"),
            [("Percent", Data::Number(0.64))],
        )),
        text("RightMeters_mc.AmmoCount_mc.ClipCount_tf", "012"),
        text("RightMeters_mc.AmmoCount_mc.ReserveCount_tf", "087"),
        // Each part of it is shown when the game wants it.
        Step::Game(Action::set(messages.clone(), [("visible", true.into())])),
        Step::Game(Action::call(messages.clone().at("MessageArray"), "push", vec![message])),
    ];
    for frames in FRAMES {
        // The game asks the messages to go on in every frame.
        let go_on = [Step::Game(Action::call(messages.clone(), "Update", vec![])), Step::Frames(1)];
        steps.extend(std::iter::repeat_n(go_on, frames).flatten());
        steps.push(Step::Look);
    }
    Script { menu: "HUDMenu", opening: Opening::default(), steps }
}
