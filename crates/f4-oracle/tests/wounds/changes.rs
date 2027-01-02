//! Bodies that turn to ash, goo and ice.

use f4_ai::life::LifeState;
use f4_core::random::Random;
use f4_gameplay::wounds::{Change, Deed, Remains, Rules};
use f4_oracle::game::game;
use f4_save::extra::{LostLimb, LostLimbs};

use super::{
    falls::call,
    game_side::{LOST, at, near, prepare, write, zeros},
    stage::{Note, Stage, chance, set_stage, stage},
};

/// Writes limbs as the game has them, and returns where each is.
///
/// # Safety
///
/// `extra` has room for an `ExtraDismemberedLimbs`.
pub unsafe fn write_lost(extra: usize, lost: &LostLimbs) -> Vec<usize> {
    let limbs: Vec<usize> = lost.lost.iter().map(|_| zeros(0x30)).collect();
    // SAFETY: as the caller says, and the limbs have just been made.
    unsafe {
        write(extra + 0x18, lost.limbs);
        write(extra + 0x20, limbs.clone().leak().as_ptr().addr());
        write(extra + 0x30, limbs.len() as u32);
        for (address, limb) in limbs.iter().zip(&lost.lost) {
            write(address + 0x20, limb.offset);
            let flags = [limb.is_exploded, limb.wears_the_same, limb.is_removed, limb.is_disintegrating];
            write(address + 0x24, limb.limb);
            write(address + 0x25, flags);
        }
    }
    limbs
}

pub fn random_lost(random: &mut Random) -> LostLimbs {
    let limbs = (0..random.below(4)).map(|_| LostLimb {
        limb: random.below(16) as u8,
        offset: random.between(-10.0, 30.0),
        is_exploded: chance(random, 2),
        wears_the_same: false,
        is_removed: chance(random, 3),
        is_disintegrating: chance(random, 2),
        bone: Default::default(),
        worn: Vec::new(),
    });
    let lost: Vec<_> = limbs.collect();
    LostLimbs {
        limbs: lost.iter().fold(0, |all, limb| all | 1 << limb.limb),
        cause_of_death: -1,
        last_hit: -1,
        is_eaten: false,
        killed_by: f4_forms::FormId(0),
        lost,
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn bodies_turn_to_the_same() {
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let mut random = Random::new(9);
    let mut counts = [0usize; 5];
    for case in 0..20_000 {
        let mut mine = Stage::random(&mut random);
        let number = random.below(7) as u8;
        mine.wounds.change = Change::from_number(number).expect("a change");
        assert_eq!(mine.wounds.change.number(), number);
        if chance(&mut random, 3) {
            mine.body.life = LifeState::Dying;
        }
        let mut lost = (!chance(&mut random, 3)).then(|| random_lost(&mut random));
        let bones = random.below(1 << 16);
        let extra = zeros(0x50);
        cast.set(&game, &mine);
        // SAFETY: the memory of the test, with places of the original's fields.
        let limbs = unsafe {
            for (kind, bone) in cast.bones.iter().enumerate() {
                let is_there = kind >= 16 || bones >> kind & 1 != 0;
                write(
                    cast.near + near::BONES + kind * 8,
                    if is_there && mine.wounds.near.is_some() { *bone } else { 0 },
                );
            }
            LOST.set(if lost.is_some() { extra } else { 0 });
            lost.as_ref().map(|lost| write_lost(extra, lost)).unwrap_or_default()
        };
        let before = mine.clone();
        set_stage(before.clone());
        call!(game, 0x1_40db_49c0, fn(usize), cast.actor);
        let (is_near, paralysis) = (mine.wounds.near.is_some(), f32::from(mine.strength) / 2.0);
        mine.hurt(&Rules::default(), |hurt| {
            hurt.apply_change(lost.as_mut(), |kind| is_near && bones >> kind & 1 != 0, paralysis);
        });
        let about = || format!("case {case}: {lost:?}\n{before:#?}");
        assert_eq!(stage(|stage| stage.notes.clone()), mine.notes, "{}", about());
        cast.compare(&mine, about);
        for (address, limb) in limbs.iter().zip(lost.iter().flat_map(|lost| &lost.lost)) {
            // SAFETY: as above.
            assert_eq!(unsafe { at::<u8>(address + 0x25) } != 0, limb.is_exploded, "{}", about());
        }
        for note in &mine.notes {
            counts[match note {
                Note::Did(Deed::Hide(Remains::Limb(_))) => 0,
                Note::Did(Deed::Hide(Remains::Body)) => 1,
                Note::Did(Deed::FinishDeath) => 2,
                Note::Did(Deed::QueueParalyze) => 3,
                Note::Did(Deed::SeparateParts) => 4,
                _ => continue,
            }] += 1;
        }
    }
    LOST.set(0);
    assert!(counts.iter().all(|count| *count > 200), "{counts:?}");
}
