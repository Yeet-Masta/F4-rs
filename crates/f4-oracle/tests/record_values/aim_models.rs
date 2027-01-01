//! Aim models and splines.

use f4_formats::plugin::Tag;
use f4_forms::{Form, effect::Spline, equipment::AimModel};
use f4_oracle::records::GameForm;

use crate::{Special, compare, compare_one, field, raw};

pub const SPECIAL: Special = Special { size_in_version, ..Special::NONE };

fn size_in_version(record: Tag, field: Tag, version: u16, _: usize) -> Option<usize> {
    let has = |since, size| if version >= since { size } else { 0 };
    match (&record.0, &field.0) {
        (b"BNDS", b"DNAM") => Some(20 + has(131, 8)),
        _ => None,
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn aim_models_and_splines_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare::<AimModel>(&[], &[], true, |ours, theirs| unsafe {
        let ours = &ours.data;
        let angles = [ours.least_angle, ours.greatest_angle, ours.angle_per_shot, ours.recovery];
        assert_eq!((angles.map(f32::to_bits), ours.recovery_delay), (theirs.get(0x20), theirs.get(0x30)));
        let springs = [ours.sneaking, ours.recoil_spring, ours.recoil_spring_aiming];
        let recoil = [ours.greatest_recoil, ours.least_recoil, ours.recoil_from_hip];
        assert_eq!((springs.map(f32::to_bits), recoil.map(f32::to_bits)), (theirs.get(0x34), theirs.get(0x40)));
        let last = [ours.recoil_arc, ours.recoil_arc_turn, ours.aiming, ours.stability];
        assert_eq!((ours.runaway_shots, last.map(f32::to_bits)), (theirs.get(0x4c), theirs.get(0x50)));
    });
    let same_spline = |ours: &Form<Spline>, theirs: &GameForm| unsafe {
        let ours = &ours.data;
        assert_eq!((ours.tiles.to_bits(), [ours.slices, ours.flags]), (theirs.get(0x68), theirs.get(0x6c)));
        let [red, green, blue] = ours.color;
        let numbers = [red, green, blue, ours.wind_sensibility, ours.flexibility].map(f32::to_bits);
        assert_eq!((numbers, raw(ours.textures)), (theirs.get(0x70), theirs.get(0x88)));
    };
    compare::<Spline>(&[], &[b"TNAM"], true, same_spline);
    // Right before and after a change, with fields of the same length. The original sets the last byte that it reads to
    // 0 if there are more.
    let mut numbers = [1; 28];
    numbers[19] = 0;
    for version in [130, 131] {
        compare_one(version, &field(Tag(*b"DNAM"), &numbers), same_spline);
    }
}
