//! Aims for shots, as the trees for guns, bows and throwing make them.

use f4_forms::FormId;
use f4_world::time::TimeStamp;
use glam::Vec3;

use super::{EquipIndex, Rules};
use crate::combat::{
    aim::{Aim, Manner, Purpose, Rank, Shooting, Shot},
    formulas::Range,
    weapons::{Item, Object, Use},
};

/// An aim for a shot with something in somebody's hands.
pub(super) fn shooting(shot: Shot, object: Object, index: EquipIndex, rank: Rank, rules: &Rules) -> Aim {
    let mut aim = Aim::shoot(shot, rank, &rules.aims);
    aim.purpose = purpose(object, index);
    aim
}

/// What an aim is for that belongs to an object in a place.
fn purpose(object: Object, index: EquipIndex) -> Purpose {
    let EquipIndex(index) = index;
    // There are never so many places that the number does not fit.
    Purpose::new(FormId(object.form.id.0), u8::try_from(index).unwrap_or(u8::MAX))
}

/// Changes what an aim for a shot knows.
pub(super) fn change(aim: &mut Aim, change: impl FnOnce(&mut Shooting)) {
    if let Manner::Shoot(shooting) = &mut aim.manner {
        change(shooting);
    }
}

/// How near and how far the target of a shot can be, and since when something is in the way.
pub(super) fn range_and_block(aim: &Aim) -> (Range, TimeStamp) {
    match &aim.manner {
        Manner::Shoot(shooting) => (shooting.range, shooting.blocked_at),
        _ => (Range::default(), TimeStamp::NEVER),
    }
}

/// Where a shot should hit, and how many seconds after it was done.
pub(super) fn target_place_and_time(aim: &Aim) -> Option<(Vec3, f32)> {
    match &aim.manner {
        Manner::Shoot(shooting) => Some((shooting.target_place, shooting.flight_time)),
        _ => None,
    }
}

/// Where a shot should hit.
pub(super) fn target_place(aim: &Aim) -> Option<Vec3> {
    target_place_and_time(aim).map(|(place, _)| place)
}

/// How near and how far a target of an item can be.
pub(super) fn item_range(item: &Item) -> Range {
    match &item.usage {
        Use::Near(_, reach) => Range { min: 0.0, max: *reach },
        Use::Far(gun) => gun.range,
        Use::Magic(magic) => magic.range,
    }
}

/// How far an item reaches.
pub(super) fn max_range(item: &Item) -> f32 {
    item_range(item).max
}
