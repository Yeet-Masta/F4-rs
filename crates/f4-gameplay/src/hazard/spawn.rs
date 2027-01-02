//! How hazards begin.

use f4_core::maths;
use f4_forms::{Forms, Link, explosion::Hazard as Record};
use f4_world::ReferenceKey;
use glam::{Mat3, Vec3};

use super::{Hazard, HazardKey, Hazards, Rules, State};

/// What begins a hazard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spawn {
    /// Its record.
    pub hazard: Link<Record>,
    /// Where.
    pub place: Vec3,
    /// The direction away from the surface that it is on. Some are turned like it.
    pub normal: Vec3,
    /// Where it came from, for those that are turned like the surface. At 0, they can be turned in any way around it.
    pub forward: Vec3,
    /// Who causes it.
    pub owner: Option<ReferenceKey>,
    /// How many seconds it stays. At 0, its record counts.
    pub duration: f32,
    /// How far it reaches, in feet. At 0, its record counts.
    pub radius: f32,
    /// How strong its spell is. At 0, the spell says that itself.
    pub magnitude: f32,
    /// Whether it is there however new the last one is.
    pub is_needed: bool,
    /// Whether it stays for good.
    pub is_permanent: bool,
    /// Whether it is there even if there is one like it near.
    pub ignores_others: bool,
}

/// What a hazard takes over from the spell that makes it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FromSpell {
    /// The longest time that one of its effects works, in seconds.
    pub longest_duration: u32,
    /// The largest area of one of its effects, in feet.
    pub largest_area: u32,
    /// How much stronger it is, if it was cast with both hands.
    pub dual_casting: Option<DualCast>,
}

/// What casting with both hands does to the effect that makes a hazard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DualCast {
    /// The factor.
    pub factor: f32,
    /// Whether the effect lasts longer.
    pub is_longer: bool,
    /// Whether it is stronger.
    pub is_stronger: bool,
}

impl Spawn {
    /// A hazard at a place that nobody causes, as its record says.
    pub fn new(hazard: Link<Record>, place: Vec3) -> Self {
        Self {
            hazard,
            place,
            normal: Vec3::ZERO,
            forward: Vec3::ZERO,
            owner: None,
            duration: 0.0,
            radius: 0.0,
            magnitude: 0.0,
            is_needed: false,
            is_permanent: false,
            ignores_others: false,
        }
    }

    /// Takes over from a spell what the record of the hazard wants from it.
    pub fn inherit(&mut self, spell: &FromSpell, forms: &Forms) {
        let Some(record) = forms.get(self.hazard) else { return };
        if record.data.flags & Record::DURATION_OF_SPELL != 0 {
            self.duration = spell.longest_duration as f32;
        }
        if record.data.flags & Record::RADIUS_OF_SPELL != 0 {
            self.radius = spell.largest_area as f32;
        }
        if let Some(both_hands) = spell.dual_casting {
            if both_hands.is_longer {
                self.duration *= both_hands.factor;
            }
            if both_hands.is_stronger {
                self.magnitude *= both_hands.factor;
            }
        }
    }

    /// How a hazard on a surface is turned.
    fn rotation(&self, record: &Record) -> Mat3 {
        if record.flags & Record::LIKE_SURFACE == 0 || self.normal == Vec3::ZERO {
            return Mat3::IDENTITY;
        }
        if self.forward == Vec3::ZERO {
            return facing(self.normal);
        }
        let left = maths::direction(self.normal.cross(self.forward));
        Mat3::from_cols(-left, maths::direction(left.cross(self.normal)), self.normal)
    }
}

impl Hazards {
    /// Begins a hazard at `now`, in seconds since the game did. Nothing happens if the last one is too new, or if the same
    /// owner has one of the same kind near.
    ///
    /// The player has no more of one kind than its record says: the oldest one ends.
    pub fn spawn(
        &mut self,
        spawn: &Spawn,
        now: f32,
        player: Option<ReferenceKey>,
        forms: &Forms,
        rules: &Rules,
    ) -> Option<HazardKey> {
        let record = &forms.get(spawn.hazard)?.data;
        let is_time = spawn.is_needed || now - self.last_spawn >= rules.least_interval;
        if !is_time || self.has_one_near(spawn, rules) {
            return None;
        }
        if spawn.owner.is_some() && spawn.owner == player {
            self.end_oldest(spawn, record.limit);
        }
        self.last_spawn = now;
        let lifetime = if spawn.is_permanent {
            -1.0
        } else if spawn.duration > 0.0 {
            spawn.duration
        } else {
            record.lifetime
        };
        Some(self.add(Hazard {
            record: spawn.hazard,
            place: spawn.place,
            rotation: spawn.rotation(record),
            owner: spawn.owner,
            age: 0.0,
            lifetime,
            timer: 0.0,
            radius: if spawn.radius > 0.0 { spawn.radius } else { record.radius },
            magnitude: spawn.magnitude,
            state: State::empty(),
        }))
    }

    /// Whether the owner has one of the same kind so near that a second one is not needed.
    fn has_one_near(&self, spawn: &Spawn, rules: &Rules) -> bool {
        if spawn.owner.is_none() || spawn.ignores_others {
            return false;
        }
        self.iter().any(|(_, hazard)| {
            let radius = rules.units_per_foot * hazard.radius;
            hazard.owner == spawn.owner
                && hazard.record == spawn.hazard
                && spawn.place.distance_squared(hazard.place) < radius * radius * rules.spacing
        })
    }

    /// Ends the oldest of the owner's hazards of one kind, if there are as many as there can be.
    fn end_oldest(&mut self, spawn: &Spawn, limit: u32) {
        let mut count = 0;
        let mut oldest: Option<(HazardKey, f32)> = None;
        for (key, hazard) in self.iter() {
            let is_same = hazard.owner == spawn.owner && hazard.record == spawn.hazard;
            if !is_same || hazard.state.contains(State::ENDS) {
                continue;
            }
            count += 1;
            if oldest.is_none_or(|(_, age)| hazard.age > age) {
                oldest = Some((key, hazard.age));
            }
        }
        if let Some((key, _)) = oldest.filter(|_| limit > 0 && count >= limit) {
            self.end(key);
        }
    }
}

/// A rotation whose z axis points along `direction`. Where the other two point is up to the largest part of it.
fn facing(direction: Vec3) -> Mat3 {
    let forward = maths::direction(direction);
    let parts = forward.abs();
    let level = if parts.x <= parts.y && parts.x <= parts.z {
        Vec3::new(0.0, -forward.z, forward.y)
    } else if parts.y <= parts.x && parts.y <= parts.z {
        Vec3::new(-forward.z, 0.0, forward.x)
    } else {
        Vec3::new(-forward.y, forward.x, 0.0)
    };
    let side = maths::direction(maths::direction(level).cross(forward));
    Mat3::from_cols(maths::direction(side.cross(forward)), side, forward)
}
