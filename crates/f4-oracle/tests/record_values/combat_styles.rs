//! Combat styles.

use f4_forms::combat::CombatStyle;

use crate::{Special, compare};

pub const SPECIAL: Special = Special::NONE;

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn combat_styles_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of `TESCombatStyle`.
    compare::<CombatStyle>(&[], &[], true, |ours, theirs| unsafe {
        let ours = &ours.data;
        let same = |ours: Vec<f32>, offset: usize| {
            let theirs: Vec<u32> = (0..ours.len()).map(|place| theirs.get(offset + place * 4)).collect();
            assert_eq!(ours.into_iter().map(f32::to_bits).collect::<Vec<_>>(), theirs);
        };
        same(ours.general.numbers(), 0x20);
        same(ours.melee.numbers(), 0x50);
        same(vec![ours.accuracy], 0x78);
        let close = &ours.close;
        same(vec![close.circle, close.fallback, close.flank_distance, close.stalk_time, close.charge_distance], 0x7c);
        same(vec![close.flip_throw_chance, close.sprint_charge_chance, close.sideswipe_chance], 0x90);
        same(vec![close.disengage_chance], 0x9c);
        assert_eq!((close.most_throw_targets, close.flank_variance.to_bits()), (theirs.get(0xa0), theirs.get(0xa4)));
        same(ours.far.numbers(), 0xa8);
        same(vec![ours.cover_distance], 0xbc);
        same(ours.flight.numbers(), 0xc0);
        assert_eq!(ours.flags, theirs.get::<u32>(0xe0));
    });
}
