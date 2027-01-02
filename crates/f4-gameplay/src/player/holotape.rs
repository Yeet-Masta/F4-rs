//! Holotapes with a voice: a scene that only the player hears, while the radio of the Pip-Boy is silent.

use f4_forms::{Link, item::Holotape};

/// What a holotape does, as its scene says. Some holotapes have no scene, such as those with a program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TapeScene {
    /// Whether the scene runs, also if it pauses.
    pub is_running: bool,
    /// Whether it pauses.
    pub is_paused: bool,
    /// Whether it was told to end.
    pub is_ending: bool,
}

impl TapeScene {
    /// Whether the holotape counts as playing. It does so while it pauses.
    pub fn is_playing(self) -> bool {
        self.is_running && !self.is_ending
    }
}

/// What has to be done for a holotape, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Begin the scene.
    Begin,
    /// Let the scene pause.
    Pause,
    /// Let the scene go on.
    Continue,
    /// Begin all actions of the phase anew, as what was being said was cut off.
    RepeatPhase,
    /// Let the scene count as one that has to be told when it goes on.
    MarkResumed,
    /// End the scene, and let it pause no longer.
    End,
    /// Cut off what the player's own voice says, which holotapes speak with.
    CutVoice,
    /// Turn the radio of the Pip-Boy on or off, without the sound of the switch.
    Radio(bool),
    /// Let one hear the tape run, if one does not hear it yet.
    BeginHum,
    /// Let it fall silent.
    EndHum,
    /// End the sound on the tape.
    EndSound,
    /// Tell the Pip-Boy that something changed about holotapes.
    Tell,
}

/// What plays holotapes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TapePlayer {
    /// The holotape that is in it.
    pub tape: Option<Link<Holotape>>,
    /// Whether the radio comes back when the holotape is over.
    pub returns_to_radio: bool,
}

impl TapePlayer {
    /// Plays a holotape from its beginning, or from where it paused.
    ///
    /// For all of these, `scene` is that of the holotape that somebody asks for, and else of the one that is
    /// [in the player](Self::tape).
    pub fn play(&mut self, scene: Option<TapeScene>, is_radio_on: bool) -> Vec<Order> {
        let mut orders = Vec::new();
        if let Some(scene) = scene {
            if !scene.is_running {
                orders.push(Order::Begin);
            } else if scene.is_paused {
                orders.push(Order::Continue);
            }
            orders.push(Order::MarkResumed);
            self.silence_radio(is_radio_on, &mut orders);
            orders.push(Order::BeginHum);
        }
        orders.push(Order::Tell);
        orders
    }

    /// Lets a holotape pause, or go on if it does. Says whether it goes on now.
    pub fn toggle_pause(&mut self, scene: Option<TapeScene>, is_radio_on: bool) -> (Vec<Order>, bool) {
        let mut orders = Vec::new();
        match scene {
            Some(scene) if scene.is_paused => {
                orders.extend([Order::MarkResumed, Order::Continue, Order::RepeatPhase]);
                self.silence_radio(is_radio_on, &mut orders);
                orders.push(Order::BeginHum);
            }
            Some(_) => {
                orders.extend([Order::CutVoice, Order::Pause]);
                self.return_to_radio(&mut orders);
                orders.extend([Order::EndHum, Order::EndSound]);
            }
            None => {}
        }
        orders.push(Order::Tell);
        (orders, scene.is_some_and(|scene| scene.is_paused))
    }

    /// Ends a holotape.
    pub fn stop(&mut self, scene: Option<TapeScene>) -> Vec<Order> {
        let mut orders = Vec::new();
        if let Some(scene) = scene {
            if scene.is_running {
                orders.push(Order::CutVoice);
                self.return_to_radio(&mut orders);
            }
            orders.push(Order::End);
        }
        orders.extend([Order::EndHum, Order::EndSound, Order::Tell]);
        orders
    }

    /// Turns the radio off for as long as something else is to be heard.
    pub fn silence_radio(&mut self, is_radio_on: bool, orders: &mut Vec<Order>) {
        if is_radio_on {
            orders.push(Order::Radio(false));
            self.returns_to_radio = true;
        }
    }

    /// Turns the radio on again if it was turned [off](Self::silence_radio) for that.
    pub fn return_to_radio(&mut self, orders: &mut Vec<Order>) {
        if std::mem::take(&mut self.returns_to_radio) {
            orders.push(Order::Radio(true));
        }
    }
}
