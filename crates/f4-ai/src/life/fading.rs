//! Coming into view and going out of it: at doors, and when bodies are removed.

use f4_core::settings::settings;

settings! {
    /// How long it takes.
    pub struct FadeTimes {
        /// Seconds for everybody else.
        others: f32 = Game("fActorTeleportFadeSeconds", 0.5),
        /// Seconds for the player.
        player: f32 = Game("fPlayerTeleportFadeSeconds", 0.001),
        /// Seconds for a summoned creature that goes away.
        summoned: f32 = Game("fSummonedCreatureFadeOutSeconds", 3.0),
    }
}

/// What changes how well somebody can be seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fading {
    /// Nothing.
    #[default]
    None,
    /// They appear.
    In,
    /// They vanish, and stay as they are otherwise.
    Out,
    /// They have come through a door, and appear.
    Arriving,
    /// They vanish, and go through a door then.
    Leaving,
    /// They vanish, and are disabled then.
    OutAndDisable,
    /// They vanish, and are deleted then.
    OutAndDelete,
}

impl Fading {
    /// Whether they cannot do anything else meanwhile.
    pub fn prevents_actions(self) -> bool {
        matches!(self, Self::Arriving | Self::Leaving) || self.is_for_good()
    }

    /// Whether they will be gone. Nothing stops that.
    fn is_for_good(self) -> bool {
        matches!(self, Self::OutAndDisable | Self::OutAndDelete)
    }
}

/// How well somebody can be seen, and what changes that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visibility<D> {
    /// What changes it.
    pub fading: Fading,
    /// How much there is to see: 1 for all, 0 for nothing.
    pub part: f32,
    /// The door that they go through when they have vanished.
    pub door: Option<D>,
}

impl<D> Default for Visibility<D> {
    fn default() -> Self {
        Self { fading: Fading::None, part: 1.0, door: None }
    }
}

/// Who fades.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fader {
    /// The player.
    pub is_player: bool,
    /// Somebody whom magic has summoned.
    pub is_summoned: bool,
    /// Whether they have a model.
    pub has_model: bool,
    /// Whether the part of them that is drawn is not 1, for any reason.
    pub is_drawn_in_part: bool,
    /// Whether the game should look at them [most closely](f4_save::actor::Attention::High) where they are. Asked
    /// after they went through the door.
    pub stays_near: bool,
}

/// What has to happen after some time of fading, in this order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Faded<D> {
    /// They go through this door. Everybody but the player first forgets what kept them from walking, and which door
    /// they used last.
    pub goes_through: Option<D>,
    /// Their model is taken away, and they are deleted.
    pub is_deleted: bool,
    /// They are disabled.
    pub is_disabled: bool,
    /// They have to be drawn with the new [part](Visibility::part).
    pub is_drawn_anew: bool,
    /// Whether they cannot do anything else now.
    pub prevents_actions: bool,
}

impl<D> Visibility<D> {
    /// Lets them appear, unless they are about to be gone for good.
    pub fn appear(&mut self, after_door: bool) {
        if self.fading.is_for_good() {
            return;
        }
        self.fading = if after_door { Fading::Arriving } else { Fading::In };
        self.door = None;
        if self.part >= 1.0 {
            self.part = 0.0;
        }
    }

    /// Lets them vanish, and go through `door` then if they are to leave. They still vanish if they are about to be
    /// gone for good.
    pub fn vanish(&mut self, door: Option<D>, leaves: bool) {
        if self.fading.is_for_good() {
            return;
        }
        self.fading = if leaves { Fading::Leaving } else { Fading::Out };
        if door.is_some() {
            self.door = door;
        }
        self.show_if_gone();
    }

    /// Lets them vanish, and be disabled. They have to stop moving.
    pub fn vanish_and_disable(&mut self) {
        self.vanish_for_good(Fading::OutAndDisable);
    }

    /// Lets them vanish, and be deleted. They have to stop fighting and moving.
    pub fn vanish_and_delete(&mut self) {
        self.vanish_for_good(Fading::OutAndDelete);
    }

    fn vanish_for_good(&mut self, fading: Fading) {
        self.fading = fading;
        self.door = None;
        self.show_if_gone();
    }

    /// Who cannot be seen cannot vanish, so they begin as if they could.
    fn show_if_gone(&mut self) {
        if self.part <= 0.0 {
            self.part = 1.0;
        }
    }

    /// Ends appearing at once. True if they have to be drawn anew.
    #[must_use]
    pub fn skip_appearing(&mut self) -> bool {
        let appears = matches!(self.fading, Fading::In | Fading::Arriving);
        if appears {
            self.show();
        }
        appears
    }

    /// Ends all fading, and shows them. They have to be drawn anew.
    pub fn show(&mut self) {
        self.fading = Fading::None;
        self.part = 1.0;
    }

    /// Lets `seconds` pass. `duration` is how long all of it takes, if something else than the settings says so.
    #[must_use]
    pub fn update(&mut self, seconds: f32, duration: Option<f32>, who: &Fader, times: &FadeTimes) -> Faded<D> {
        let duration = duration.unwrap_or(match self.fading {
            _ if who.is_player => times.player,
            Fading::OutAndDelete if who.is_summoned => times.summoned,
            _ => times.others,
        });
        let step = seconds / duration;
        let mut result = Faded {
            goes_through: None,
            is_deleted: false,
            is_disabled: false,
            is_drawn_anew: true,
            prevents_actions: false,
        };
        match self.fading {
            Fading::None => {
                result.is_drawn_anew = self.part < 1.0 || who.is_drawn_in_part;
                self.part = self.part.max(1.0);
                return result;
            }
            Fading::In | Fading::Arriving => {
                self.part += step;
                if self.part > 1.0 {
                    self.show();
                }
            }
            Fading::Out => {
                if self.part > 0.0 && self.sink(step) {
                    self.door = None;
                }
            }
            Fading::Leaving if who.is_player => {
                self.show();
                // Not drawn anew, as the door takes the player elsewhere.
                return Faded {
                    goes_through: self.door.take(),
                    is_drawn_anew: false,
                    prevents_actions: true,
                    ..result
                };
            }
            Fading::Leaving => {
                if self.sink(step) {
                    result.goes_through = self.door.take();
                    if !who.stays_near {
                        self.fading = Fading::None;
                        return Faded { is_drawn_anew: false, prevents_actions: true, ..result };
                    }
                    self.appear(true);
                }
            }
            Fading::OutAndDelete => {
                self.part -= step;
                if self.part < 0.0 && who.has_model {
                    self.part = 0.0;
                    result.is_deleted = true;
                }
            }
            Fading::OutAndDisable => result.is_disabled = self.sink(step),
        }
        result.prevents_actions = self.fading.prevents_actions();
        result
    }

    /// Takes from what can be seen. True if nothing is left, and the time was not just enough for that.
    fn sink(&mut self, step: f32) -> bool {
        self.part -= step;
        let is_gone = self.part < 0.0;
        if is_gone {
            self.part = 0.0;
        }
        is_gone
    }
}
