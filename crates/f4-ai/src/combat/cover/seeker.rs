//! Somebody who looks for cover: how large they are, what they can do there, and what they are afraid of.

use bitflags::bitflags;
use f4_world::ActorKey;
use glam::Vec3;

use super::{CoverSettings, Kind, edges::LEDGE_HEIGHT};
use crate::combat::formulas::Range;

bitflags! {
    /// What somebody wants of cover, and what they can do there. Saves have these numbers.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Wishes: u32 {
        /// They want to shoot from there, so they have to be able to hit the enemy.
        const SHOOT = 1;
        /// They also hide behind the middle of cover past whose ends one shoots.
        const USE_MIDDLE = 1 << 1;
        /// They want to look past it at least, if they cannot shoot.
        const LOOK = 1 << 2;
        /// They do not lean on it.
        const KEEP_OFF = 1 << 8;
        /// All places behind an edge are as good, and not only the nearest one.
        const ALL_PLACES = 1 << 9;
        /// Only what is as high as they are will do.
        const ONLY_HIGH = 1 << 11;
        /// They can lean on cover. This follows from what they are.
        const CAN_LEAN = 1 << 16;
        /// They go from cover to cover on a way. The enemy counts as being a little ahead on it.
        const IS_ON_WAY = 1 << 17;
        /// Once they are there, they do not change the side.
        const KEEP_SIDE = 1 << 18;
    }
}

/// How high cover has to be, in the steps in which meshes have it. 255 stands for what nobody gets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Heights {
    /// Enough to crouch behind it.
    pub least: u8,
    /// Not more than this, or one cannot shoot over it.
    pub very_low: u8,
    /// Enough to lean on it.
    pub low: u8,
    /// The same if it is narrow.
    pub low_narrow: u8,
    /// So high that one cannot shoot over it any more.
    pub mid: u8,
    /// Enough to stand and lean on it.
    pub high: u8,
    /// As high as somebody who stands.
    pub standing: u8,
    /// As high as somebody who crouches.
    pub crouched: u8,
}

/// A height in the steps in which meshes have it. One that is missing or negative is the greatest number.
///
/// `is_needed` is for what cover has to hide: that is rounded up, unless it is nearly the lower step.
pub fn height_in_steps(height: f32, is_needed: bool) -> u8 {
    /// The size of a step in game units.
    const STEP: f32 = 8.0;
    /// So much of a step does not count.
    const SLACK: f32 = 0.25;
    /// The greatest height that a mesh can have.
    const MOST: u32 = 0xf8;
    if !(0.0..f32::MAX).contains(&height) {
        return u8::MAX;
    }
    let steps = height * (1.0 / STEP);
    let below = steps.floor();
    let steps = if is_needed && steps - below >= SLACK { steps.ceil() } else { below };
    (steps as u32).saturating_mul(STEP as u32).min(MOST) as u8
}

impl Heights {
    /// The heights for an actor who is so tall in each [stance](super::Stance). `over` is how high they shoot over very
    /// low cover and over low cover, if they can.
    pub fn new(tall: [f32; 6], over: [Option<f32>; 2], leans: bool, settings: &CoverSettings) -> Self {
        let [standing, crouched, _, low, _, high] = tall;
        let needed = |height| height_in_steps(height, true);
        let [very_low, mid] = over.map(|height| height_in_steps(height.unwrap_or(-1.0), false));
        let as_crouched = needed(crouched);
        let low_height = if leans { needed(low) } else { as_crouched };
        // At least a step higher than what one can shoot over.
        let least_mid = low_height.wrapping_add(8);
        Self {
            least: needed(settings.least_part * crouched),
            very_low,
            low: low_height,
            low_narrow: if leans { needed(settings.narrow_part * low) } else { as_crouched },
            mid: mid.max(least_mid),
            high: if leans { needed(high) } else { needed(standing) },
            standing: needed(standing),
            crouched: as_crouched,
        }
    }
}

/// Somebody who looks for cover.
#[derive(Clone, Debug, PartialEq)]
pub struct Seeker {
    /// Who it is.
    pub actor: ActorKey,
    /// What they want.
    pub wishes: Wishes,
    /// How far from the enemy they would like to be.
    pub liked: Range,
    /// How far from the enemy they can be.
    pub possible: Range,
    /// Half the room that they need.
    pub radius: f32,
    /// How far to the side their weapon is when they lean past the end of high cover. Nothing if they cannot.
    pub high_reach: Option<f32>,
    /// The same for lower cover.
    pub low_reach: Option<f32>,
    /// How fast they run, in game units in a second.
    pub speed: f32,
    /// How high cover has to be for them.
    pub heights: Heights,
    /// Where they are.
    pub place: Vec3,
    /// Where the enemy is from whom they hide.
    pub threat: Vec3,
    /// The point at which they aim.
    pub aims_at: Vec3,
    /// Where other enemies were seen a short while ago.
    pub other_threats: Vec<Vec3>,
}

impl Seeker {
    pub(super) fn can_lean(&self) -> bool {
        self.wishes.contains(Wishes::CAN_LEAN)
    }

    /// Whether they care for the ends of cover.
    pub(super) fn uses_ends(&self, kind: Kind) -> bool {
        self.wishes.intersects(Wishes::SHOOT | Wishes::LOOK) && kind.is_past_end()
    }

    /// Whether they hide behind the middle of such cover, if it is not narrow.
    pub(super) fn uses_middle(&self, kind: Kind) -> bool {
        self.wishes.contains(Wishes::USE_MIDDLE) || !kind.is_past_end()
    }

    /// How far to the side their weapon is when they lean past an end.
    pub(super) fn reach(&self, kind: Kind) -> Option<f32> {
        if kind == Kind::High { self.high_reach } else { self.low_reach }
    }

    /// How wide they are.
    pub(super) fn width(&self) -> f32 {
        self.radius * 2.0
    }

    /// Whether there can be cover of a kind for them at all.
    pub(super) fn uses(&self, kind: Kind) -> bool {
        let Heights { very_low, low, mid, high, standing, crouched, .. } = self.heights;
        let least = match kind {
            Kind::Ledge if crouched < standing => LEDGE_HEIGHT,
            Kind::Crouch => very_low,
            Kind::VeryLow if very_low >= low => low,
            Kind::Ledge | Kind::VeryLow => u8::MAX,
            Kind::Low => low,
            Kind::Mid => mid,
            Kind::High => high,
        };
        let is_wanted = if self.wishes.contains(Wishes::ONLY_HIGH) {
            kind == Kind::High
        } else {
            self.wishes.intersects(Wishes::SHOOT | Wishes::LOOK) || kind >= Kind::VeryLow
        };
        least < u8::MAX && is_wanted
    }

    /// What kind of cover something is that has this height and width.
    pub(super) fn kind_of(&self, height: u8, width: f32) -> Option<Kind> {
        let Heights { least, very_low, low, low_narrow, mid, high, .. } = self.heights;
        if width >= self.width() {
            match height {
                LEDGE_HEIGHT => Some(Kind::Ledge),
                _ if height >= high => Some(Kind::High),
                _ if height >= mid => Some(Kind::Mid),
                _ if height >= low && height <= very_low => Some(Kind::VeryLow),
                _ if height >= low => Some(Kind::Low),
                _ if height <= very_low && height >= least => Some(Kind::Crouch),
                _ => None,
            }
        } else if width >= self.radius {
            match height {
                _ if height >= high => Some(Kind::High),
                _ if height >= low_narrow => Some(Kind::Mid),
                _ => None,
            }
        } else {
            None
        }
    }

    /// Whether the enemy is at a distance from a place that the fighter wants. It can be more by `margin`.
    pub(super) fn is_in_range(&self, place: Vec3, margin: f32) -> bool {
        let squared = (place - self.threat).length_squared();
        let farthest = margin + self.possible.max;
        squared >= self.possible.min * self.possible.min && squared <= farthest * farthest
    }

    /// Whether a place is so far away from all other enemies.
    pub(super) fn is_away_from_others(&self, place: Vec3, distance: f32) -> bool {
        self.other_threats.iter().all(|&threat| (place - threat).length_squared() >= distance * distance)
    }
}
