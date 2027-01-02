//! A place behind cover that somebody has found, and what they can do there.

use bitflags::bitflags;
use f4_core::maths;
use f4_navigation::Meshes;
use f4_world::ActorKey;
use glam::Vec3;

use super::{CoverSettings, Edge, Heights, Kind, Offset, Seeker, Side, Stretch, Wishes, edges::LEDGE_HEIGHT};
use crate::{
    combat::formulas::{Range, stretch, stretch_bent},
    detection::cones::turn,
};

slotmap::new_key_type! {
    /// Identifies a place in [`Reservations`](super::Reservations).
    pub struct PlaceKey;
}

bitflags! {
    /// More about a place. Saves have these numbers.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct PlaceFlags: u32 {
        /// One cannot stand there without being seen.
        const IS_LOW = 1;
        /// One hides by stepping back from a ledge.
        const IS_LEDGE = 1 << 1;
        /// One fights on the left side of it.
        const IS_LEFT = 1 << 3;
        /// It is at an end of the cover, so one can shoot past it.
        const IS_AT_END = 1 << 4;
        /// One can shoot over it without rising.
        const IS_VERY_LOW = 1 << 5;
        /// One can shoot over it.
        const CAN_SHOOT_OVER = 1 << 6;
        /// One can stand behind it.
        const HIDES_STANDING = 1 << 7;
        /// One can shoot without looking.
        const ALLOWS_BLIND_FIRE = 1 << 8;
        /// It can move, such as something in a settlement.
        const CAN_MOVE = 1 << 9;
        /// It hides only a part of somebody.
        const IS_PARTIAL = 1 << 10;
        /// One can attack from there.
        const ALLOWS_ATTACKS = 1 << 11;
        /// Nobody else can have it.
        const IS_RESERVED = 1 << 12;
        /// The fighter is there.
        const IS_ENTERED = 1 << 13;
        /// The fighter does not change the side there.
        const KEEPS_SIDE = 1 << 14;
        /// The edge is not there any more.
        const IS_GONE = 1 << 15;
    }
}

/// How somebody stands. Saves have these numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Stance {
    /// Upright.
    Standing,
    /// Crouched.
    Crouched,
    /// Leaning on very low cover.
    VeryLow,
    /// Leaning on low cover.
    Low,
    /// Crouched beside an end of cover.
    Mid,
    /// Standing beside an end of cover.
    High,
}

impl Stance {
    /// Whether one leans on the cover.
    pub fn is_leaning(self) -> bool {
        self >= Self::VeryLow
    }

    /// Whether one shoots past an end of the cover.
    pub fn is_past_end(self) -> bool {
        self >= Self::Mid
    }
}

/// A place behind cover.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoverPlace {
    /// Who found it.
    pub actor: ActorKey,
    /// The edge that protects them.
    pub edge: Edge,
    /// The stretch of it that is high enough.
    pub stretch: Stretch,
    /// Where one hides.
    pub hides_at: Vec3,
    /// Where one goes to attack. For who [leans](Stance::is_leaning) on the cover, this is where they stand all the time.
    pub attacks_from: Vec3,
    /// Where the enemy was.
    pub threat: Vec3,
    /// How one stands there.
    pub stance: Stance,
    /// More about it.
    pub flags: PlaceFlags,
    /// How far from the left end of the edge one hides.
    pub offset: Offset,
    /// The same for where one attacks from.
    pub attack_offset: f32,
    /// The least and the greatest height of the cover around the place.
    pub heights: [u8; 2],
}

/// Where somebody hides and attacks, before it is known whether it is any good.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spots {
    pub hides_at: Vec3,
    pub attacks_from: Vec3,
    /// How far from the left end of the edge one attacks. Nothing if one shoots over the cover.
    pub attack_offset: Option<f32>,
}

/// What somebody has to know of a fighter to choose the side on which they lean out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaner {
    /// Half the room that they need.
    pub radius: f32,
    /// How far to the side their weapon is in a stance on a side.
    pub reach: f32,
}

/// What has to be known to say whether cover still protects somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hidden {
    /// How they stand now, and on which side they lean out. It only counts for who is there already.
    pub stands: (Stance, Side),
    /// How tall they are crouched, or standing if they cannot crouch.
    pub height: f32,
}

/// Whom somebody hides from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Enemy {
    /// Where they will be in a moment, or where they are thought to be.
    pub place: Vec3,
    /// How high their eyes are.
    pub eye_height: f32,
    /// Whether the fighter is in front of them, within a quarter of a turn.
    pub looks_here: bool,
}

impl CoverPlace {
    /// A place that nobody has looked at yet.
    fn new(seeker: &Seeker, edge: &Edge, stretch: &Stretch, offset: Offset, can_move: bool, meshes: &Meshes) -> Self {
        let Heights { very_low, low, mid, high, standing, crouched, .. } = seeker.heights;
        let along = offset.along();
        let is_ledge = stretch.kind == Kind::Ledge;
        let heights = if is_ledge {
            [LEDGE_HEIGHT; 2]
        } else {
            edge.heights_within(meshes, [along - seeker.radius, seeker.radius + along])
        };
        let [least, greatest] = heights;
        // Who does not get smaller cannot shoot over anything.
        let can_shoot_over = !is_ledge && crouched < standing && !stretch.is_narrow();
        let mut flags = PlaceFlags::empty();
        flags.set(PlaceFlags::IS_LEDGE, is_ledge);
        flags.set(PlaceFlags::IS_LOW, stretch.kind != Kind::High);
        flags.set(PlaceFlags::IS_LEFT, offset.side() == Side::Left);
        flags.set(PlaceFlags::KEEPS_SIDE, seeker.wishes.contains(Wishes::KEEP_SIDE));
        flags.set(PlaceFlags::IS_VERY_LOW, can_shoot_over && greatest <= low && greatest <= very_low);
        flags.set(PlaceFlags::CAN_SHOOT_OVER, can_shoot_over && greatest < mid);
        flags.set(PlaceFlags::HIDES_STANDING, !is_ledge && least >= high);
        flags.set(PlaceFlags::CAN_MOVE, can_move);
        Self {
            actor: seeker.actor,
            edge: *edge,
            stretch: *stretch,
            hides_at: Vec3::ZERO,
            attacks_from: Vec3::ZERO,
            threat: seeker.threat,
            stance: Stance::Standing,
            flags,
            offset,
            attack_offset: 0.0,
            heights,
        }
    }

    /// A place that is good.
    pub(super) fn found(
        seeker: &Seeker,
        edge: &Edge,
        stretch: &Stretch,
        offset: Offset,
        spots: &Spots,
        can_move: bool,
        meshes: &Meshes,
    ) -> Self {
        let mut place = Self::new(seeker, edge, stretch, offset, can_move, meshes);
        place.hides_at = spots.hides_at;
        place.attacks_from = spots.attacks_from;
        place.stance = stretch.stance(seeker, offset);
        place.attack_offset = spots.attack_offset.unwrap_or(offset.along());
        let (along, side) = (offset.along(), offset.side());
        let is_partial = match stretch.kind {
            Kind::Crouch => true,
            _ if stretch.is_narrow() && !stretch.goes_on(side.other()) => true,
            Kind::Ledge => place.hides_at == place.attacks_from,
            _ => false,
        };
        let reach = seeker.low_reach.unwrap_or(f32::MAX);
        let sight = stretch.sight[side.index()].unwrap_or(f32::MAX);
        let is_at_end = offset.is_at_end()
            || stretch.uses(side)
                && match side {
                    Side::Left => along - reach <= sight,
                    Side::Right => along + reach >= sight,
                };
        let flags = place.flags;
        let allows_attacks = is_at_end
            || !stretch.kind.is_past_end()
            || flags.intersects(PlaceFlags::IS_VERY_LOW | PlaceFlags::CAN_SHOOT_OVER) && place.stance != Stance::Mid;
        let allows_blind_fire = match stretch.kind {
            Kind::Ledge | Kind::Crouch => false,
            Kind::VeryLow | Kind::Low => is_at_end,
            Kind::Mid => {
                flags.intersects(PlaceFlags::IS_VERY_LOW | PlaceFlags::CAN_SHOOT_OVER | PlaceFlags::HIDES_STANDING)
            }
            Kind::High => true,
        };
        place.flags.set(PlaceFlags::IS_PARTIAL, is_partial);
        place.flags.set(PlaceFlags::IS_AT_END, is_at_end);
        place.flags.set(PlaceFlags::ALLOWS_ATTACKS, allows_attacks);
        place.flags.set(PlaceFlags::ALLOWS_BLIND_FIRE, allows_blind_fire);
        place
    }

    /// The side on which one fights.
    pub fn side(&self) -> Side {
        if self.flags.contains(PlaceFlags::IS_LEFT) { Side::Left } else { Side::Right }
    }

    /// Where one is while one hides.
    pub fn stands_at(&self) -> Vec3 {
        if self.stance.is_leaning() { self.attacks_from } else { self.hides_at }
    }

    /// Whether the place can still be used, as far as the edge goes.
    pub fn is_there(&self, meshes: &Meshes, settings: &CoverSettings) -> bool {
        self.flags.contains(PlaceFlags::IS_RESERVED)
            && !self.flags.contains(PlaceFlags::IS_GONE)
            && (!self.flags.contains(PlaceFlags::CAN_MOVE) || self.edge.is_there(meshes, settings))
    }

    /// Whether somebody can still use it, for whom an enemy may be at a distance within a range.
    pub fn is_good(
        &self,
        hidden: &Hidden,
        enemy: Option<&Enemy>,
        range: Range,
        meshes: &Meshes,
        settings: &CoverSettings,
    ) -> bool {
        let is_behind = |enemy: &Enemy| {
            let offset = enemy.place - self.stands_at();
            let squared = offset.length_squared();
            let is_in_range = squared >= range.min * range.min && squared <= range.max * range.max;
            is_in_range && offset.dot(self.edge.back) <= 0.0
        };
        // Who is there already only minds enemies who look at them.
        let protects = |enemy: &Enemy| {
            self.flags.contains(PlaceFlags::IS_ENTERED) && !enemy.looks_here
                || self.is_safe(hidden, enemy.place + Vec3::Z * enemy.eye_height, settings)
        };
        self.is_there(meshes, settings) && enemy.is_none_or(|enemy| is_behind(enemy) && protects(enemy))
    }

    /// Whether it still protects somebody from a threat, such as the eyes of an enemy.
    pub fn is_safe(&self, hidden: &Hidden, threat: Vec3, settings: &CoverSettings) -> bool {
        let is_partial = self.flags.contains(PlaceFlags::IS_PARTIAL);
        let is_narrow = self.stretch.is_narrow();
        let (stance, side) =
            if self.flags.contains(PlaceFlags::IS_ENTERED) { hidden.stands } else { (self.stance, self.side()) };
        if !(is_partial && is_narrow) && !self.stretch.protects(&self.edge, self.stands_at(), side, threat, settings) {
            return false;
        }
        if is_narrow {
            let angle = if is_partial { settings.angle_in_use_partial } else { settings.angle_in_use };
            let side = stance.is_past_end().then_some(side);
            if !can_aim(&self.edge, self.attacks_from, threat, side, angle, settings) {
                return false;
            }
        }
        if !self.flags.contains(PlaceFlags::IS_LEDGE) {
            return true;
        }
        let part = if is_partial { settings.ledge_part_height } else { 1.0 };
        // Who cannot hide completely has to see the enemy at least.
        hides_behind_ledge(&self.edge, self.stands_at(), threat, part * hidden.height) != is_partial
    }

    /// Where somebody hides and attacks who leans out on a side. Gives the places, and how far these are from the left end of
    /// the edge.
    pub fn leaning(&self, leaner: &Leaner, side: Side, enemy: Vec3, settings: &CoverSettings) -> ([Vec3; 2], [f32; 2]) {
        let Leaner { radius, reach } = *leaner;
        let sight = self.stretch.sight[side.index()].unwrap_or(f32::MAX);
        let hides = self.stretch.beside_end(side, sight, reach, radius);
        let at = |offset: f32| self.edge.along * (offset - self.offset.along()) + self.hides_at;
        let lean = Lean { side, reach: Some(reach), radius, enemy };
        let attacks = lean.from(&self.edge, &self.stretch, at(hides), hides, settings);
        ([at(hides), at(attacks)], [hides, attacks])
    }

    /// Chooses the better side for somebody who is about to lean on this cover, as the enemy may have moved. `can_hit` says
    /// whether they could hit the enemy from a place, if they lean out on a side.
    pub fn choose_side(
        &mut self,
        leaner: impl FnOnce(Side) -> Leaner,
        enemy: Vec3,
        can_hit: impl FnOnce(Side, Vec3) -> bool,
        settings: &CoverSettings,
    ) {
        let other = self.side().other();
        if self.flags.contains(PlaceFlags::KEEPS_SIDE) || !self.stance.is_leaning() {
            return;
        }
        let is_on_side = |from: Vec3, edge: &Edge| {
            let angle = edge.angle_to(from, enemy);
            if other == Side::Left { angle > 0.0 } else { angle < 0.0 }
        };
        if !self.stance.is_past_end() {
            if !is_on_side(self.attacks_from, &self.edge) || !can_hit(other, self.attacks_from) {
                return;
            }
        } else {
            let leaner = leaner(other);
            let [start, end] = self.stretch.ends;
            let is_small = end - start < settings.side_change_width * leaner.radius;
            let uses_both = Side::BOTH.into_iter().all(|side| self.stretch.uses(side));
            if !uses_both || !is_small || !is_on_side(self.edge.at((start + end) * 0.5), &self.edge) {
                return;
            }
            let (places, offsets) = self.leaning(&leaner, other, enemy, settings);
            if !can_hit(other, places[1]) {
                return;
            }
            ([self.hides_at, self.attacks_from], self.attack_offset) = (places, offsets[1]);
            self.offset = Offset::from_saved(offsets[0]);
        }
        self.flags.set(PlaceFlags::IS_LEFT, other == Side::Left);
    }

    /// How many degrees somebody who leans on this cover can aim to their left and right.
    pub fn aim_angles(
        &self,
        stance: Stance,
        side: Side,
        leaner: &Leaner,
        settings: &CoverSettings,
    ) -> Option<[f32; 2]> {
        let Leaner { radius, reach } = *leaner;
        if !stance.is_leaning() {
            return None;
        }
        if !stance.is_past_end() {
            return Some([settings.aim_angle; 2]);
        }
        let hides = if self.stretch.is_narrow() {
            self.stretch.sight[side.index()].unwrap_or(f32::MAX) - reach
        } else {
            self.offset.along()
        };
        let beyond = match side {
            Side::Left => hides - self.attack_offset,
            Side::Right => self.attack_offset - hides,
        };
        let inward = [settings.aim_hidden_angle, settings.aim_usual_angle, settings.aim_inner_angle];
        let inward = stretch_bent(beyond, [-radius, 0.0, radius], inward);
        Some(match side {
            Side::Left => [settings.aim_outer_angle, inward],
            Side::Right => [inward, settings.aim_outer_angle],
        })
    }
}

/// Somebody who leans past an end of cover.
#[derive(Clone, Copy, Debug)]
pub(super) struct Lean {
    pub side: Side,
    /// How far to the side their weapon is. Nothing if they cannot lean.
    pub reach: Option<f32>,
    pub radius: f32,
    pub enemy: Vec3,
}

impl Lean {
    /// How far from the left end of the edge they go to attack, if they hide at a place. The farther the enemy is to one
    /// side, the more they step to the other one.
    pub(super) fn from(
        &self,
        edge: &Edge,
        stretch_: &Stretch,
        place: Vec3,
        offset: f32,
        settings: &CoverSettings,
    ) -> f32 {
        let sight = stretch_.sight[self.side.index()].unwrap_or(f32::MAX);
        let Some(reach) = self.reach else { return sight };
        let reach = if self.side == Side::Left { -reach } else { reach };
        let offset = if stretch_.is_narrow() { sight - reach } else { offset };
        let weapon = place + edge.along * reach;
        let heading = maths::heading(self.enemy - weapon).unwrap_or(f32::MAX);
        let angle = turn(edge.heading(), heading);
        let is_right = angle > 0.0;
        let most =
            if is_right == (self.side == Side::Left) { settings.lean_inner_angle } else { settings.lean_outer_angle };
        let step = stretch(angle.abs(), [0.0, most.to_radians()], [0.0, self.radius]);
        offset - step * if angle == 0.0 { 0.0 } else { angle.signum() }
    }
}

/// Whether somebody can aim at a threat from a place, past an end of the cover or over it. `less` is by how many degrees they
/// have to stay inside of what is possible.
pub(super) fn can_aim(
    edge: &Edge,
    from: Vec3,
    threat: Vec3,
    past: Option<Side>,
    less: f32,
    settings: &CoverSettings,
) -> bool {
    let less = less.to_radians();
    let heading = |vector: Vec3| maths::raw_heading(vector).unwrap_or(f32::MAX);
    let angle = turn(heading(threat - from), heading(edge.back) - std::f32::consts::PI);
    match past {
        Some(side) => {
            let angle = if side == Side::Right { -angle } else { angle };
            angle >= less - settings.aim_inner_angle.to_radians()
                && angle <= settings.aim_outer_angle.to_radians() - less
        }
        None => {
            let most = settings.aim_angle.to_radians();
            angle >= less - most && angle <= most - less
        }
    }
}

/// How far back from a ledge somebody of a height has to be so that a threat below does not see them.
pub(super) fn distance_behind_ledge(edge: &Edge, at: Vec3, threat: Vec3, height: f32) -> Option<f32> {
    let ledge = edge.ends[0].z.min(edge.ends[1].z);
    (threat.z < ledge + height).then(|| (at - threat).truncate().length() * height / (ledge - threat.z))
}

fn hides_behind_ledge(edge: &Edge, place: Vec3, threat: Vec3, height: f32) -> bool {
    let nearest = edge.at(edge.offset_of(place).min(edge.length).max(0.0));
    let distance = distance_behind_ledge(edge, nearest, threat, height).unwrap_or(f32::MAX);
    (place - nearest).length_squared() >= distance * distance
}
