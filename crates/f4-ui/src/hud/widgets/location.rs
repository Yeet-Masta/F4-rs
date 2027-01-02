//! The name of the place where the player is.

use std::{collections::VecDeque, sync::Arc};

use f4_core::{name::Name, settings::settings};

use super::super::{Host, Scene, Widget, message::Order, modes::Part, panel::Panel};
use crate::objects::Clip;

settings! {
    /// When one reads the name of a place. Both are in milliseconds.
    pub struct Naming {
        /// How long one sees it.
        stays: u32 = Ini("uLocationTextDisplayTime:Interface", 4000),
        /// How long it does not come again. Only time in which one sees this part of the HUD counts.
        pause: u32 = Ini("uLocationTextThrottleTimeMS:Interface", 30_000),
    }
}

/// Shows the name of a place for a while when the player comes there, but not the same one again and again.
#[derive(Debug)]
pub struct Location {
    panel: Panel,
    /// The one that was shown last. It does not come twice in a row.
    last: Option<Name>,
    /// How many seconds one still sees the name.
    remaining: Option<f32>,
    /// Names that were shown, each with the seconds in which it does not come again. The oldest is first.
    pausing: VecDeque<(Name, f32)>,
}

impl Location {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let panel = scene.panel(clip, Part::LocationText);
        scene.reach.movie.set_member(panel.clip().object(), "autoSize", "left".into());
        panel.clip().show_text(scene.reach.movie, "");
        Self { panel, last: None, remaining: None, pausing: VecDeque::new() }
    }

    fn arrive<E: Host>(&mut self, text: &Arc<str>, scene: &mut Scene<'_, '_, E>) {
        let name = Name::new(text);
        if text.is_empty() || self.last == Some(name) || self.pausing.iter().any(|(other, _)| *other == name) {
            return;
        }
        let Naming { stays, pause } = scene.settings().naming;
        self.pausing.push_back((name, seconds(pause)));
        self.last = Some(name);
        self.remaining = Some(seconds(stays));
        self.panel.clip().show_text(scene.reach.movie, text);
        self.panel.show();
    }

    fn forget_old(&mut self, elapsed: f32) {
        for (_, remaining) in &mut self.pausing {
            *remaining = (*remaining - elapsed).max(0.0);
        }
        while self.pausing.pop_front_if(|(_, remaining)| *remaining == 0.0).is_some() {}
    }
}

impl<E: Host> Widget<E> for Location {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn take(&mut self, order: &Order, scene: &mut Scene<'_, '_, E>) -> bool {
        let Order::ShowLocation(text) = order else { return false };
        self.arrive(text, scene);
        true
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        if self.panel.can_be_seen(&scene.now) {
            self.forget_old(scene.now.seconds);
            // A time of 0 never ends, as in the original.
            if let Some(remaining) = self.remaining.filter(|remaining| *remaining > 0.0) {
                let remaining = remaining - scene.now.seconds;
                self.remaining = (remaining > 0.0).then_some(remaining);
                if self.remaining.is_none() {
                    self.panel.clip().show_text(scene.reach.movie, "");
                    self.panel.hide();
                }
            }
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}

fn seconds(milliseconds: u32) -> f32 {
    milliseconds as f32 * 0.001
}
