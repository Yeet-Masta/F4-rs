//! How the old screen of the Pip-Boy flickers when something happens on it.

use f4_core::settings;

settings! {
    /// Settings for disturbances of the picture.
    pub struct Settings {
        /// How often, in percent, another disturbance than the usual one comes with a new tab or a question.
        tab_variation: i32 = Game("iPipboyTabVariationChance", 5),
        /// How often, in percent, another disturbance than the usual one comes with a new page.
        page_variation: i32 = Game("iPipboyCategoryVariationChance", 5),
        /// How strong a large burst of static is.
        large_burst: f32 = Ini("fPipboyLargeBurstIntensity:Pipboy", 1.0),
        /// How fast it goes away.
        large_burst_fading: f32 = Ini("fPipboyLargeBurstFadeRate:Pipboy", 4.0),
        /// How strong a small burst of static is.
        small_burst: f32 = Ini("fPipboySmallBurstIntensity:Pipboy", 0.25),
        /// How fast it goes away.
        small_burst_fading: f32 = Ini("fPipboySmallBurstFadeRate:Pipboy", 2.0),
        /// How far the picture shakes.
        shudder: f32 = Ini("fPipboyShudderIntensity:Pipboy", 0.2),
        /// For how long it shakes.
        shudder_duration: f32 = Ini("fPipboyShudderDuration:Pipboy", 16.0),
        /// How often the picture rolls over.
        rolls: f32 = Ini("fPipboyVerticalHoldCount:Pipboy", 3.0),
        /// How fast it rolls.
        roll_rate: f32 = Ini("fPipboyVerticalHoldRate:Pipboy", 8.0),
    }
}

/// Something that happens on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    /// The menu opened.
    Opened,
    /// Another tab is shown.
    Tab,
    /// Another page is shown.
    Page,
    /// Something small changed, such as a question that came up.
    Detail,
    /// The map of the world is shown in the place of the local one, or the other way around.
    OtherMap,
}

/// A disturbance of the picture, which goes away by itself. The renderer knows what its numbers mean in detail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Disturbance {
    /// Static.
    Burst {
        /// How strong it is.
        intensity: f32,
        /// How fast it goes away.
        fading: f32,
    },
    /// The picture shakes.
    Shudder {
        /// How far.
        intensity: f32,
        /// For how long.
        duration: f32,
    },
    /// The picture rolls over from top to bottom.
    Roll {
        /// How often.
        count: f32,
        /// How fast.
        rate: f32,
    },
}

impl Settings {
    /// What disturbs the picture when something happens, and whether one can hear it. `roll` is a random number from 0
    /// to 99.
    pub fn disturbance(&self, event: Event, roll: i32) -> (Option<Disturbance>, bool) {
        let rolling = Disturbance::Roll { count: self.rolls, rate: self.roll_rate };
        let shudder = Disturbance::Shudder { intensity: self.shudder, duration: self.shudder_duration };
        let small = Disturbance::Burst { intensity: self.small_burst, fading: self.small_burst_fading };
        let large = Disturbance::Burst { intensity: self.large_burst, fading: self.large_burst_fading };
        match event {
            Event::Opened => (Some(rolling), false),
            Event::Tab => (Some(if roll < self.tab_variation { shudder } else { small }), true),
            Event::Page => (Some(if roll < self.page_variation { rolling } else { large }), true),
            Event::Detail => ((roll < self.tab_variation).then_some(shudder), false),
            Event::OtherMap => (Some(rolling), true),
        }
    }
}
