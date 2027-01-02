//! Somebody who looks for cover: how large they are, what they can do there, and what they are afraid of.

use bitflags::bitflags;
use f4_world::{ActorKey, time::Clock};
use glam::{Vec2, Vec3};

use super::{CoverSettings, Kind, Stance, edges::LEDGE_HEIGHT};
use crate::combat::{
    formulas::Range,
    state::{TargetSight, Traces},
};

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
        /// The enemy got lost. Whoever goes from cover to cover then hides from what is ahead on the way.
        const ENEMY_IS_LOST = 1 << 17;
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

/// The size of a step of heights, in game units.
const STEP: f32 = 8.0;

/// A height in the steps in which meshes have it. One that is missing or negative is the greatest number.
///
/// `is_needed` is for what cover has to hide: that is rounded up, unless it is nearly the lower step.
pub fn height_in_steps(height: f32, is_needed: bool) -> u8 {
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
    /// The heights for somebody who `leans` on cover, or does as if. Their weapon or eyes are `over` very low and low cover.
    fn new(build: &Build, over: [f32; 2], leans: bool, settings: &CoverSettings) -> Self {
        let tall = |stance: Stance| build.tall[stance as usize] + build.hovers.max(0.0);
        let needed = |height| height_in_steps(height, true);
        let [very_low, mid] = over.map(|height| height_in_steps(height, false));
        let (standing, crouched) = (needed(tall(Stance::Standing)), needed(tall(Stance::Crouched)));
        let low = if leans { needed(tall(Stance::Low)) } else { crouched };
        // At least a step higher than what one can lean on.
        let least_mid = low.wrapping_add(STEP as u8);
        Self {
            least: needed(settings.least_part * tall(Stance::Crouched)),
            very_low,
            low,
            low_narrow: if leans { needed(settings.narrow_part * tall(Stance::Low)) } else { crouched },
            mid: mid.max(least_mid),
            high: if leans { needed(tall(Stance::High)) } else { standing },
            standing,
            crouched,
        }
    }
}

/// How somebody is built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Build {
    /// How tall they are in each [`Stance`].
    pub tall: [f32; 6],
    /// How high above the ground they fly, or 0.
    pub hovers: f32,
    /// How wide they are.
    pub width: f32,
    /// How far they reach forward.
    pub length: f32,
    /// How fast they run, in game units in a second.
    pub speed: f32,
    /// Whether there are animations that let them lean on cover.
    pub can_lean: bool,
    /// Where their weapon is in each [`Stance`]: how far to the side in those past an end of cover, and how high in all
    /// others. Nothing above 0 stands for no weapon.
    pub weapon: [f32; 6],
    /// The same for their head, as far as the animations say so.
    pub head: [Option<f32>; 6],
}

impl Build {
    /// Where their weapon is in a stance, or their head if it is enough to look. It is negative if there is neither.
    fn reach(&self, stance: Stance, wishes: Wishes) -> f32 {
        let (weapon, head) = (self.weapon[stance as usize], self.head[stance as usize]);
        let head = head.filter(|&head| wishes.contains(Wishes::LOOK) && head > 0.0);
        if weapon > 0.0 { weapon } else { head.unwrap_or(-1.0) }
    }
}

/// What a fighter knows of the enemy from whom they want to hide.
#[derive(Clone, Copy, Debug)]
pub struct Quarry<'a> {
    /// Where the enemy is.
    pub place: Vec3,
    /// What the fighter knows of them.
    pub sight: &'a TargetSight,
    /// Where the group had them last.
    pub traces: Option<&'a Traces>,
    /// Where somebody of the group saw a part of them, at most [so many seconds](CoverSettings::aim_time) ago.
    pub seen_by_group: Option<Vec3>,
    /// Where one aims at them, as seen from where they stand.
    pub aim_offset: Vec3,
    /// Where other enemies were seen, at most [so many seconds](CoverSettings::others_time) ago.
    pub others: &'a [Vec3],
    /// Now.
    pub now: Clock,
}

impl Quarry<'_> {
    /// The point at which somebody aims who believes the enemy to be at a place. A part of them that was seen a short while ago
    /// counts if it is still about there.
    fn aims_at(&self, threat: Vec3, settings: &CoverSettings) -> Vec3 {
        let seen = if !self.sight.report.is_known {
            None
        } else if self.sight.seen_at.elapsed(self.now) < settings.aim_time {
            Some(self.sight.visible_place)
        } else {
            self.seen_by_group
        };
        let is_near = |seen: &Vec3| {
            *seen != Vec3::ZERO && (*seen - threat).truncate().abs().cmplt(Vec2::splat(settings.aim_distance)).all()
        };
        seen.filter(is_near).unwrap_or(threat + self.aim_offset)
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
    /// Somebody with wishes, who would like to be in one range from the enemy, and can be in another one.
    pub fn new(
        actor: ActorKey,
        place: Vec3,
        mut wishes: Wishes,
        [mut liked, mut possible]: [Range; 2],
        build: &Build,
        enemy: &Quarry<'_>,
        settings: &CoverSettings,
    ) -> Self {
        let report = &enemy.sight.report;
        let can_lean = build.can_lean && !wishes.contains(Wishes::KEEP_OFF);
        wishes.set(Wishes::CAN_LEAN, can_lean);
        wishes.set(Wishes::ENEMY_IS_LOST, report.is_lost && !report.is_suspected);
        let reach = |stance| build.reach(stance, wishes);
        let leaning_reach = |stance| can_lean.then(|| reach(stance));
        let over = [reach(Stance::Crouched), leaning_reach(Stance::Low).unwrap_or(f32::MAX)];
        if !report.is_known {
            (liked.min, possible.min) = (0.0, 0.0);
        }
        let threat = enemy.sight.place(enemy.place, enemy.traces);
        Self {
            actor,
            wishes,
            liked,
            possible,
            radius: (build.width * 0.5).max(build.length),
            high_reach: leaning_reach(Stance::High),
            low_reach: leaning_reach(Stance::Mid),
            speed: build.speed,
            heights: Heights::new(build, over, can_lean || wishes.contains(Wishes::SHOOT), settings),
            place,
            threat,
            aims_at: if wishes.contains(Wishes::SHOOT) { enemy.aims_at(threat, settings) } else { Vec3::ZERO },
            other_threats: enemy.others.to_vec(),
        }
    }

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
