//! When somebody other than the player takes a light into their hand, or switches on the one at their helmet.

use f4_core::settings::settings;
use f4_forms::FormId;

settings! {
    /// Lights that people carry.
    pub struct TorchRules {
        /// Whether the lights at the clothes of people throw shadows.
        throws_shadows: bool = Preferences("bAllowShadowcasterNPCLights:Display", false),
    }
}

/// What others do for the lights of somebody.
pub trait Lights {
    /// Whether it is so dark that they want a light, and how many seconds later to ask again:
    /// [`Torches::wish`](f4_ai::detection::light::Torches::wish).
    fn wish(&mut self) -> (bool, f32);

    /// The best light among their things.
    fn best(&mut self) -> Option<Light>;

    /// Does one thing.
    fn act(&mut self, deed: LightDeed);
}

/// A light that one can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Light {
    /// What it is.
    pub form: FormId,
    /// Whether something else is in the hand that it needs.
    pub has_no_room: bool,
}

/// What has to be done for a light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightDeed {
    /// Take a light into the hand.
    Hold(FormId),
    /// Put a light away. Lights that cannot be taken off stay.
    PutAway(FormId),
    /// Put all lights away at once.
    PutAllAway,
    /// Switch the lights at their clothes on or off, such as those of a miner's helmet.
    Switch {
        /// Whether they shine.
        is_on: bool,
        /// Whether those that would throw shadows do so.
        has_shadows: bool,
    },
}

/// What one has to know about somebody who may want a light.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[expect(clippy::struct_excessive_bools, reason = "each of them is a fact of its own")]
pub struct Bearer<'a> {
    /// Whether they sit or sleep.
    pub uses_furniture: bool,
    /// Whether they do what some furniture wants them to do.
    pub acts_at_furniture: bool,
    /// Whether the player sneaks, and they follow them.
    pub sneaks_with_player: bool,
    /// Whether they follow the player, who sneaks on foot: in power armor, or not swimming, and on no mount.
    pub must_not_shine: bool,
    /// Whether they fight. Then nothing changes.
    pub is_in_combat: bool,
    /// Whether their weapon is out, or about to be put away.
    pub has_weapon_out: bool,
    /// The lights that they hold, and whether each can be taken off.
    pub held: &'a [(FormId, bool)],
}

/// When somebody thinks about a light again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TorchTime {
    /// How many seconds are left.
    left: f32,
}

impl TorchTime {
    /// So many seconds from now.
    pub fn new(seconds: f32) -> Self {
        Self { left: seconds }
    }

    /// How many seconds are left. Once it is negative, they think about it.
    pub fn left(self) -> f32 {
        self.left
    }

    /// Takes out a light, or puts it away. Once in each frame, with its seconds.
    pub fn update(&mut self, rules: TorchRules, bearer: &Bearer<'_>, seconds: f32, others: &mut impl Lights) {
        if bearer.uses_furniture || bearer.acts_at_furniture || bearer.sneaks_with_player {
            for &(light, _) in bearer.held.iter().filter(|(_, can_come_off)| *can_come_off) {
                others.act(LightDeed::PutAway(light));
            }
            if bearer.must_not_shine {
                others.act(LightDeed::Switch { is_on: false, has_shadows: false });
            }
            return;
        }
        if bearer.is_in_combat || bearer.held.iter().any(|(_, can_come_off)| !can_come_off) {
            return;
        }
        if self.left >= 0.0 {
            self.left -= seconds;
            return;
        }

        let is_dark;
        (is_dark, self.left) = others.wish();
        let holds_light = !bearer.held.is_empty();
        if !is_dark {
            if holds_light {
                others.act(LightDeed::PutAllAway);
            }
            others.act(LightDeed::Switch { is_on: false, has_shadows: false });
            return;
        }
        if !holds_light {
            let light = others.best();
            // With a weapon in the hands, there may be no room for it.
            if bearer.has_weapon_out && light.is_some_and(|light| light.has_no_room) {
                others.act(LightDeed::Switch { is_on: false, has_shadows: false });
                return;
            }
            if let Some(light) = light {
                others.act(LightDeed::Hold(light.form));
            }
        }
        others.act(LightDeed::Switch { is_on: true, has_shadows: rules.throws_shadows });
    }
}
