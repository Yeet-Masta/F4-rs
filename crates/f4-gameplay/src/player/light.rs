//! The light of the Pip-Boy, which is a lamp on the head for who wears one.

use f4_core::settings::settings;

settings! {
    /// The color of the Pip-Boy, and how much of it its light has.
    pub struct LightColor {
        /// Whether the light has the color of the screen.
        follows_screen: bool = Ini("bPipboyEffectColorOnLight:Pipboy", true),
        /// How colorful the light is, from 0 for gray to 1 for the color of the screen.
        saturation: f32 = Ini("fPipboyEffectColorSaturationOnLight:Pipboy", 0.39),
        /// How much red the screen has, from 0 to 1.
        red: f32 = Preferences("fPipboyEffectColorR:Pipboy", 0.08),
        /// How much green.
        green: f32 = Preferences("fPipboyEffectColorG:Pipboy", 1.0),
        /// How much blue.
        blue: f32 = Preferences("fPipboyEffectColorB:Pipboy", 0.09),
    }
}

impl LightColor {
    /// The color of the light: red, green and blue.
    pub fn light(&self) -> [u8; 3] {
        /// How bright the eye finds each color. Their sum is not 1, so gray becomes brighter.
        const BRIGHTNESS: [f32; 3] = [0.75, 0.89, 0.8];
        const FULL: f32 = 255.0;

        let [red, green, blue] = [self.red, self.green, self.blue].map(|share| share * FULL);
        let [for_red, for_green, for_blue] = BRIGHTNESS;
        let gray = (green * green * for_green + red * red * for_red + blue * blue * for_blue).sqrt();
        [red, green, blue].map(|share| ((share - gray) * self.saturation + gray).clamp(0.0, FULL) as u8)
    }
}

/// What the player wears that matters for the light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wearer {
    /// Whether the player's body is there. It is not while it is being loaded.
    pub has_body: bool,
    /// Whether a part of what they wear is a lamp, which the model says.
    pub has_lamp: bool,
    /// Whether something that they wear has the keyword for another light than that of the Pip-Boy.
    pub has_other_light: bool,
    /// Whether they are in power armor.
    pub is_in_power_armor: bool,
}

/// Which light is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightSource {
    /// That of the lamp, which is part of a model.
    Lamp,
    /// That for power armor, `LightOverride`.
    PowerArmor,
    /// That of the Pip-Boy, in its [color](LightColor).
    PipBoy,
}

/// What has to be done with the light, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightOrder {
    /// Make a light. One does not see it on the player's own hands.
    Make(LightSource),
    /// Take the light away.
    Remove,
    /// Show the glow of the lamp, or hide it.
    LampGlow(bool),
    /// Show the glow of the Pip-Boy's screen, or hide it.
    ScreenGlow(bool),
    /// Show what glows on everything that the player wears, or hide it.
    WornGlow(bool),
    /// Tell the others whether the light is on.
    Tell(bool),
}

/// The light of the Pip-Boy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PipBoyLight {
    /// Whether it is on.
    is_on: bool,
    /// Whether it goes on as soon as the player's body is there.
    pub waits: bool,
}

impl PipBoyLight {
    /// The sounds of the switch, by their editor IDs.
    pub const SOUNDS: [&str; 2] = ["UIPipBoyLightOff", "UIPipBoyLightOn"];

    /// Whether it is on.
    pub fn is_on(&self) -> bool {
        self.is_on
    }

    /// Switches it, as the player does. Gives the sound for that too, which comes first.
    ///
    /// Afterwards the color of the gamepad's light has to follow it.
    pub fn toggle(
        &mut self,
        wearer: &Wearer,
        has_source: impl FnOnce(LightSource) -> bool,
    ) -> (&'static str, Vec<LightOrder>) {
        let turns_on = !self.is_on;
        (Self::SOUNDS[usize::from(turns_on)], self.switch(turns_on, false, wearer, has_source))
    }

    /// Turns it on or off. `has_source` says whether the plugins have a light.
    ///
    /// Nothing glows if it is done `quietly`, as for saving the settings. All that glows changes even if there is no
    /// light to turn on.
    pub fn switch(
        &mut self,
        turns_on: bool,
        quietly: bool,
        wearer: &Wearer,
        has_source: impl FnOnce(LightSource) -> bool,
    ) -> Vec<LightOrder> {
        let mut orders = Vec::new();
        if turns_on != self.is_on {
            if turns_on && !wearer.has_body && !wearer.has_lamp {
                self.waits = true;
            } else {
                self.change(turns_on, wearer, has_source, &mut orders);
                if !quietly {
                    orders.extend(wearer.glow(turns_on));
                }
            }
        }
        orders.push(LightOrder::Tell(self.is_on));
        orders
    }

    fn change(
        &mut self,
        turns_on: bool,
        wearer: &Wearer,
        has_source: impl FnOnce(LightSource) -> bool,
        orders: &mut Vec<LightOrder>,
    ) {
        if turns_on {
            let source = wearer.source();
            self.is_on = has_source(source);
            orders.extend(self.is_on.then_some(LightOrder::Make(source)));
        } else {
            self.is_on = false;
            orders.push(LightOrder::Remove);
        }
    }
}

impl Wearer {
    fn source(&self) -> LightSource {
        if self.has_lamp {
            LightSource::Lamp
        } else if self.has_other_light {
            LightSource::PowerArmor
        } else {
            LightSource::PipBoy
        }
    }

    /// What glows once the light is on or off.
    fn glow(&self, is_on: bool) -> impl Iterator<Item = LightOrder> {
        let orders = if self.has_lamp {
            // With a lamp, the screen does not light anything.
            [Some(LightOrder::LampGlow(is_on)), (!self.is_in_power_armor).then_some(LightOrder::ScreenGlow(false))]
        } else if self.has_other_light {
            [Some(LightOrder::WornGlow(is_on)), None]
        } else {
            [Some(LightOrder::ScreenGlow(is_on)), None]
        };
        orders.into_iter().flatten()
    }
}
