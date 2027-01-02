//! The keys that do a few things each: jumping, sneaking, the weapon, throwing, and the view.

use super::{Action, Deed, Flow, Hold, Layer, Lesson, Play, Press, Scene, Surroundings, Tape};

/// What the key for jumping remembers.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Jumping {
    /// It was held for long enough to leave furniture.
    has_left: bool,
}

impl Jumping {
    pub(super) fn press(&mut self, press: Press, scene: &mut Scene<'_, impl Surroundings>) -> Flow {
        if press.is_new() {
            let now = scene.now();
            if now.can_jump || now.is_riding || now.is_swimming {
                scene.act(Deed::Jump);
            }
        } else if !self.has_left && press.is_held_for(scene.settings.leave_furniture) {
            scene.play(Play::LeaveOtherWay);
            self.has_left = true;
        } else if press.is_released() {
            self.has_left = false;
        }
        Flow::GoesOn
    }
}

/// The key for sneaking.
pub(super) fn sneak(press: Press, scene: &mut Scene<'_, impl Surroundings>) {
    if press.is_released() && scene.play(Play::Sneak) {
        // The player has not begun yet, as an animation does that.
        let lesson = if scene.now().is_sneaking { Lesson::StopsSneaking } else { Lesson::Sneaks };
        scene.act(Deed::Teach(lesson));
    }
}

/// What the key for reloading remembers.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Readying {
    /// It was held for long enough to draw the weapon or to put it away.
    is_done: bool,
}

impl Readying {
    pub(super) fn press(&mut self, press: Press, is_list_open: bool, scene: &mut Scene<'_, impl Surroundings>) -> Flow {
        let now = scene.now();
        if !self.is_done && press.is_held_for(scene.settings.put_away) && now.hold.is_none() {
            if now.holds_attack {
                scene.play(Play::RightInterrupt);
            } else {
                scene.act(Deed::Draw(!now.is_drawn()));
            }
            self.is_done = true;
            return Flow::Ends;
        }
        if !press.is_released() {
            return Flow::GoesOn;
        }
        if std::mem::take(&mut self.is_done) || is_list_open {
            return Flow::GoesOn;
        }
        if let Some(tape) = now.picked.and_then(|picked| picked.tape) {
            // In power armor there is no Pip-Boy to put it in, but one has to see some of them.
            let plays_at_once = now.has_power_armor && tape == Tape::Sound;
            scene.act(Deed::StopTape);
            scene.act(Deed::PlayTape(plays_at_once));
            scene.act(Deed::UsePicked);
            scene.act(Deed::TellPickedChanged);
        } else if now.hold == Some(Hold::Carried) {
            scene.act(Deed::ThrowCarried(press.held));
        } else if !now.is_drawn() {
            scene.act(Deed::Draw(true));
        } else if now.has_ammunition || now.held.is_some_and(|weapon| weapon.takes_any_thing) {
            scene.play(Play::Reload);
        }
        Flow::Ends
    }
}

/// What the key for blows and for throwing remembers.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Throwing {
    /// It went down here.
    is_pressed: bool,
    /// Holding it did something already.
    is_done: bool,
    /// Something is thrown when it is let go.
    throws: bool,
}

impl Throwing {
    pub(super) fn press(&mut self, press: Press, scene: &mut Scene<'_, impl Surroundings>) {
        if press.is_new() {
            (self.is_pressed, self.is_done) = (true, false);
        }
        if self.is_pressed && !self.is_done && press.is_held_for(scene.settings.throw) {
            self.hold(scene);
        }
        if press.is_released() {
            if press.action != Action::ForceRelease {
                self.let_go(scene);
            } else if self.throws {
                scene.act(Deed::HideWay);
            }
            *self = Self::default();
        }
    }

    /// The key was held for long enough to throw.
    fn hold(&mut self, scene: &mut Scene<'_, impl Surroundings>) {
        let now = scene.now();
        if let Some(thrown) = now.thrown {
            if now.can_throw {
                if thrown.shows_way {
                    scene.act(Deed::ShowWay);
                }
                scene.act(Deed::SoundArmed);
                (self.is_done, self.throws) = (true, true);
            }
        } else if now.has_power_armor && now.can_launch_core {
            scene.act(Deed::LaunchCore);
            self.is_done = true;
        } else if !now.is_drawn() {
            scene.act(Deed::Draw(true));
        } else if !scene.play(Play::RightSyncAttack) {
            self.is_done = scene.play(Play::Melee);
        }
    }

    fn let_go(self, scene: &mut Scene<'_, impl Surroundings>) {
        if !self.is_done && self.is_pressed && !scene.play(Play::RightSyncAttack) {
            if scene.now().is_drawn() {
                scene.play(Play::Melee);
            } else {
                scene.act(Deed::Draw(true));
            }
        } else if self.throws && !scene.play(Play::Throw) {
            scene.act(Deed::HideWay);
        }
        if self.is_pressed {
            scene.act(Deed::TellOfBlow);
        }
    }
}

/// What the key for the view remembers.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Viewing {
    /// It went down here.
    is_pressed: bool,
    /// A workshop was near when it went down.
    opens_workshop: bool,
    /// The Pip-Boy stays closed while it is held.
    pub(super) forbids_pip_boy: bool,
}

/// What the key for the view means for the camera.
#[derive(Clone, Copy, Debug)]
pub(super) struct View {
    /// It is held, so that the player only looks around.
    pub(super) is_toggling: bool,
    /// The camera may move around the player.
    pub(super) may_look_around: bool,
}

impl Viewing {
    /// The key does not count as down any more.
    pub(super) fn forget(&mut self) {
        (self.is_pressed, self.opens_workshop) = (false, false);
    }

    pub(super) fn press(&mut self, press: Press, scene: &mut Scene<'_, impl Surroundings>) -> View {
        let settings = scene.settings;
        let now = scene.now();
        if press.is_new() {
            self.is_pressed = true;
            // Otherwise it stays as it was the last time.
            if now.may_open_pip_boy {
                self.opens_workshop = now.has_workshop;
            }
            if now.is_aiming() && now.is_scope_open {
                scene.act(Deed::Aim(false));
            }
        }
        let now = scene.now();
        let mut view = View {
            is_toggling: self.is_pressed && press.is_held_for(settings.toggle_view) && !now.is_moving,
            may_look_around: !now.is_building
                && (!self.opens_workshop || (!press.is_down() && press.held >= settings.toggle_view)),
        };
        if self.is_pressed
            && now.may_move
            && self.opens_workshop
            && press.is_held_for(settings.open_workshop)
            && !now.is_seated
        {
            scene.act(Deed::LeaveDialogue);
            if scene.act(Deed::OpenWorkshop) {
                view.is_toggling = false;
            }
            self.opens_workshop = false;
        }
        if view.is_toggling != self.forbids_pip_boy {
            self.forbids_pip_boy = view.is_toggling;
            let deed = if view.is_toggling { Deed::ForbidPipBoy } else { Deed::AllowPipBoy };
            scene.act(deed(Layer::Viewing));
        }
        if press.is_released() {
            self.is_pressed = false;
        }
        view
    }
}
