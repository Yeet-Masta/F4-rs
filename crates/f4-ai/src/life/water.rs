//! Being under water: holding the breath, and drowning.

use f4_core::{formulas::movement::Diving, settings::settings};

settings! {
    /// How deep somebody has to be for what. 0 is when the water touches the feet, and 1 when it covers the head.
    pub struct Depths {
        /// For being in the water.
        feet: f32 = Game("fFeetUnderwaterThreshold", 0.3),
        /// For swimming.
        shoulders: f32 = Game("fShouldersUnderwaterThreshold", 0.7),
        /// For holding the breath.
        neck: f32 = Game("fNeckUnderwaterThreshold", 0.875),
        /// Seconds under water after which one gasps for air.
        gasp: f32 = Game("fActorLeaveWaterBreathTimer", 4.0),
    }
}

impl Depths {
    /// How deep a point of somebody with `height` is under the surface.
    pub fn depth(surface: f32, point: f32, height: f32) -> f32 {
        if surface > point && height != 0.0 { (surface - point) / height } else { 0.0 }
    }

    /// Whether somebody at `depth` has to swim.
    pub fn has_to_swim(&self, depth: f32) -> bool {
        depth >= self.shoulders
    }
}

/// How somebody is in water, from frame to frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wetness {
    /// Whether their feet are in the water.
    pub is_in_water: bool,
    /// Whether their neck is under it.
    pub is_under_water: bool,
    /// For how many seconds their neck has been under it.
    pub seconds: f32,
}

/// Somebody in water, for one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Swimmer {
    /// Whether this is the player.
    pub is_player: bool,
    /// How deep they are. See [`Depths::depth`].
    pub depth: f32,
    /// How many seconds they can hold their breath. See [`Diving::breath`], which perks change.
    pub longest_breath: f32,
    /// Whether they can only live in water.
    pub only_swims: bool,
    /// Whether magic or perks let them breathe under water.
    pub breathes_water: bool,
    /// Whether nothing can harm them.
    pub is_invulnerable: bool,
    /// Their health when nothing has hurt them.
    pub full_health: f32,
    /// How far above their feet the surface is.
    pub way_up: f32,
    /// How fast they walk.
    pub walk_speed: f32,
    /// Whether they are on the way up already.
    pub is_surfacing: bool,
}

/// What has to happen because of water.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Splash {
    /// The player begins to swim: scripts hear of it, and nobody waits for an order any more.
    PlayerSwims,
    /// The water's magic begins, such as its radiation.
    Enters,
    /// It ends.
    Leaves,
    /// They gasp for air.
    Gasps,
    /// They lose health, with a sound and a sign of pain.
    Drowns {
        /// How much, before the difficulty changes it.
        damage: f32,
    },
    /// They need to get up to the surface.
    Surfaces,
}

impl Wetness {
    /// Lets a frame pass. `breath` is for how many seconds they can still hold it.
    ///
    /// Only the player drowns: others turn back in time if they can, and nothing happens if they cannot.
    #[must_use]
    pub fn update(
        &mut self,
        seconds: f32,
        breath: &mut f32,
        who: &Swimmer,
        depths: &Depths,
        diving: &Diving,
    ) -> Vec<Splash> {
        let mut splashes = Vec::new();
        let is_in_water = who.depth >= depths.feet;
        let is_under_water = who.depth >= depths.neck;
        let was_under_water = self.is_under_water;
        if who.is_player && is_under_water && !was_under_water {
            splashes.push(Splash::PlayerSwims);
        }
        match (self.is_in_water, is_in_water) {
            (false, true) => splashes.push(Splash::Enters),
            (true, false) => splashes.push(Splash::Leaves),
            (true, true) | (false, false) => {}
        }
        if was_under_water && !is_under_water && self.seconds >= depths.gasp && !who.breathes_water {
            splashes.push(Splash::Gasps);
        }
        self.seconds = if was_under_water && is_under_water { self.seconds + seconds } else { 0.0 };
        self.is_in_water = is_in_water;
        self.is_under_water = is_under_water;

        let can_breathe = if who.depth <= 0.0 {
            !who.only_swims
        } else {
            !is_under_water || who.is_invulnerable || who.breathes_water
        };
        if can_breathe {
            *breath = who.longest_breath;
        } else {
            splashes.extend(who.hold_breath(seconds, breath, diving));
        }
        splashes
    }
}

impl Swimmer {
    fn hold_breath(&self, seconds: f32, breath: &mut f32, diving: &Diving) -> Option<Splash> {
        /// How much longer than straight up the way may be, and the seconds that are left then.
        const DETOUR: f32 = 1.5;
        const RESERVE: f32 = 1.0;

        let left = *breath - seconds;
        if left < 0.0 && self.is_player {
            *breath = 0.0;
            let damage = diving.drowning_damage(self.full_health as i32) * seconds;
            return Some(Splash::Drowns { damage });
        }
        *breath = if left < 0.0 { 0.0 } else { left.min(self.longest_breath) };
        let needed = self.way_up / self.walk_speed * DETOUR + RESERVE;
        (*breath < needed && !self.only_swims && !self.is_surfacing).then_some(Splash::Surfaces)
    }
}

/// What decides whether somebody may go where they have to swim.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwimTraits {
    /// Whether their race swims.
    pub swims: bool,
    /// Whether it walks.
    pub walks: bool,
    /// Whether it flies.
    pub flies: bool,
    /// Whether they are in the water, or where ways lead through water.
    pub is_in_water: bool,
    /// Whether they fight or are alarmed.
    pub is_alarmed: bool,
    /// Whether they fight, and do not flee.
    pub is_fighting: bool,
    /// Whether their race does not fight in water, though it swims.
    pub avoids_fights_in_water: bool,
    /// Whether their package lets them swim, if they have one.
    pub package: Option<bool>,
}

impl SwimTraits {
    /// Whether they can only live in water.
    pub fn only_swims(self) -> bool {
        self.swims && !self.walks && !self.flies
    }

    /// Whether they fight in water.
    pub fn fights_in_water(self) -> bool {
        self.swims && !self.avoids_fights_in_water
    }

    /// Whether they may go where they have to swim.
    pub fn may_swim(self) -> bool {
        if self.is_in_water || self.only_swims() {
            true
        } else if self.is_alarmed {
            self.swims && (!self.is_fighting || self.fights_in_water())
        } else {
            self.swims && self.package.unwrap_or(true)
        }
    }
}
