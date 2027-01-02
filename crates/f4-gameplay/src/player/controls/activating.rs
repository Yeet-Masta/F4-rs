//! The key for using things: what one looks at, carrying it, commands, and leaving power armor.

use super::{Action, Deed, Flow, Hold, Layer, Now, Person, Play, Press, Scene, Surroundings};

/// What the key for using things remembers.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Activating {
    /// It went down here, and nothing came of it yet.
    is_pressed: bool,
    /// It was held for long enough to pick something up.
    tried_to_carry: bool,
    /// It was held for long enough to leave power armor.
    tried_to_leave: bool,
    /// Holding it did something, so letting go does nothing.
    is_done: bool,
    /// Something is used for as long as it is held.
    is_in_use: bool,
    /// The Pip-Boy stays closed until the next frame.
    pub(super) is_pip_boy_forbidden: bool,
}

impl Activating {
    pub(super) fn press(
        &mut self,
        press: Press,
        is_list_open: bool,
        is_toggling_view: bool,
        scene: &mut Scene<'_, impl Surroundings>,
    ) -> Flow {
        let now = scene.now();
        if !now.may_use_things {
            if now.has_bound_hands {
                scene.act(Deed::SayBound);
            }
            return Flow::GoesOn;
        }
        if self.is_in_use || now.picked.is_some_and(|picked| picked.is_held_for_use) {
            self.press_for_long_use(press, scene)
        } else if press.action == Action::ForceRelease {
            Flow::GoesOn
        } else {
            self.press_once(press, is_list_open, is_toggling_view, scene)
        }
    }

    fn press_for_long_use(&mut self, press: Press, scene: &mut Scene<'_, impl Surroundings>) -> Flow {
        if press.is_new() {
            scene.play(Play::BeginLongUse);
            self.is_in_use = true;
            scene.act(Deed::RememberUsed(true));
            self.forbid_pip_boy(scene);
            Flow::Ends
        } else if press.is_released() {
            scene.play(Play::EndLongUse);
            self.is_in_use = false;
            scene.act(Deed::RememberUsed(false));
            self.allow_pip_boy(scene.around);
            Flow::Ends
        } else {
            Flow::GoesOn
        }
    }

    fn press_once(
        &mut self,
        press: Press,
        is_list_open: bool,
        is_toggling_view: bool,
        scene: &mut Scene<'_, impl Surroundings>,
    ) -> Flow {
        let mut flow = Flow::GoesOn;
        if press.is_new() {
            (self.tried_to_carry, self.tried_to_leave, self.is_done) = (false, false, false);
        }
        if press.is_new() && !is_list_open {
            self.is_pressed = true;
        } else if !self.tried_to_carry && press.is_held_for(scene.settings.pick_up) {
            let now = scene.now();
            if !now.commands && now.may_carry {
                if now.hold.is_none() {
                    scene.act(Deed::PickUp);
                    self.is_done = scene.now().hold.is_some();
                    flow = Flow::Ends;
                }
                self.tried_to_carry = true;
            }
        }
        if !self.tried_to_leave && press.is_held_for(scene.settings.leave_power_armor) && !scene.now().commands {
            if !self.is_done && may_leave(&scene.now()) {
                self.leave(is_toggling_view, scene);
                flow = Flow::Ends;
            }
            self.tried_to_leave = true;
        }
        if press.is_released() {
            flow = self.let_go(scene).unwrap_or(flow);
            self.is_pressed = false;
        }
        flow
    }

    fn leave(&mut self, is_toggling_view: bool, scene: &mut Scene<'_, impl Surroundings>) {
        let now = scene.now();
        if !now.is_aiming() && !is_toggling_view {
            if now.has_room_to_leave {
                scene.act(Deed::LeavePowerArmor);
                self.is_pressed = false;
            } else {
                scene.act(Deed::SayNoRoom);
            }
        }
        self.is_done = true;
    }

    /// The key is let go after it was down for a short time. Gives nothing if that means nothing.
    fn let_go(&mut self, scene: &mut Scene<'_, impl Surroundings>) -> Option<Flow> {
        let companion = to_command(&scene.now());
        if scene.now().commands && scene.act(Deed::UsePicked) {
            return Some(Flow::Ends);
        }
        if let Some(companion) = companion {
            if !companion.is_down && !scene.now().is_talking {
                scene.act(Deed::BeginCommand(companion.key));
                self.is_done = scene.now().commands;
                if scene.now().hold == Some(Hold::Carried) {
                    scene.act(Deed::PutDown);
                }
            }
            return Some(Flow::Ends);
        }
        if self.is_done {
            return None;
        }
        let now = scene.now();
        if now.hold == Some(Hold::Carried) {
            scene.act(Deed::PutDown);
            Some(Flow::Ends)
        } else if self.is_pressed && !now.is_aiming() {
            self.forbid_pip_boy(scene);
            Some(if scene.act(Deed::UsePicked) { Flow::Ends } else { Flow::GoesOn })
        } else {
            None
        }
    }

    /// Keeps the Pip-Boy closed in this frame, as on gamepads one button is for both.
    fn forbid_pip_boy(&mut self, scene: &mut Scene<'_, impl Surroundings>) {
        if !self.is_pip_boy_forbidden {
            self.is_pip_boy_forbidden = true;
            scene.act(Deed::ForbidPipBoy(Layer::Using));
        }
    }

    pub(super) fn allow_pip_boy(&mut self, around: &mut impl Surroundings) {
        if self.is_pip_boy_forbidden {
            self.is_pip_boy_forbidden = false;
            around.act(Deed::AllowPipBoy(Layer::Using));
        }
    }
}

/// Whether the player can get out of power armor, without asking if there is room.
fn may_leave(now: &Now) -> bool {
    now.hold.is_none()
        && now.picked.is_none_or(|picked| picked.person.is_some())
        && now.has_power_armor
        && !now.is_in_air
        && !now.is_riding
        && !now.is_in_vats
}

/// Whom the player looks at to give them a command.
fn to_command(now: &Now) -> Option<Person> {
    let person = now.picked?.person?;
    let is_meant = now.aimed_at.is_none_or(|aimed_at| aimed_at == person.key);
    (is_meant && person.takes_commands && !person.needs_healing).then_some(person)
}
