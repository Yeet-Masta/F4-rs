//! The 140 kinds of paths, and the numbers of their classes.

use f4_ai::combat::path::{AskKind, CombatPath, DestinationKind, Kind, Search, Walk};
use f4_oracle::game::game;

/// The functions of the game that give the number of a class: for who goes alone without and with cover, and with a partner
/// without and with cover.
const CLASSES: [(AskKind, DestinationKind, [usize; 4]); 35] = [
    (AskKind::Covered, DestinationKind::None, [0x1_408b_8ff0, 0x1_408b_8f10, 0x1_408b_8e60, 0x1_408b_8db0]),
    (AskKind::Flight, DestinationKind::Actor, [0x1_4122_4010, 0x1_4122_3160, 0x1_4122_25b0, 0x1_4122_1a20]),
    (AskKind::Flight, DestinationKind::Location, [0x1_4122_40f0, 0x1_4122_3240, 0x1_4122_2660, 0x1_4122_1ad0]),
    (AskKind::Flight, DestinationKind::Ref, [0x1_4122_41d0, 0x1_4122_3320, 0x1_4122_2710, 0x1_4122_1b80]),
    (AskKind::FlyingAttack, DestinationKind::None, [0x1_4122_42b0, 0x1_4122_3400, 0x1_4122_27c0, 0x1_4122_1c30]),
    (AskKind::Hover, DestinationKind::None, [0x1_4122_4390, 0x1_4122_34e0, 0x1_4122_2870, 0x1_4122_1ce0]),
    (AskKind::Landing, DestinationKind::Location, [0x1_4122_4470, 0x1_4122_35c0, 0x1_4122_2920, 0x1_4122_1d90]),
    (AskKind::MultiGoal, DestinationKind::Locations, [0x1_4122_4550, 0x1_4122_36a0, 0x1_4122_29d0, 0x1_4122_1e40]),
    (AskKind::MultiGoal, DestinationKind::Refs, [0x1_4122_4630, 0x1_4122_3780, 0x1_4122_2a80, 0x1_4122_1ef0]),
    (AskKind::Orbit, DestinationKind::Location, [0x1_4122_4710, 0x1_4122_3860, 0x1_4122_2b30, 0x1_4122_1fa0]),
    (AskKind::RotatePath, DestinationKind::Location, [0x1_4122_47f0, 0x1_4122_3940, 0x1_4122_2be0, 0x1_4122_2050]),
    (
        AskKind::Search(Search::AvoidThreat),
        DestinationKind::None,
        [0x1_410e_d670, 0x1_410e_d5c0, 0x1_410e_d530, 0x1_410e_d4a0],
    ),
    (
        AskKind::Search(Search::Charge),
        DestinationKind::Actor,
        [0x1_4087_1ca0, 0x1_4087_1b40, 0x1_4087_1a20, 0x1_4087_1900],
    ),
    (
        AskKind::Search(Search::Distract),
        DestinationKind::Actor,
        [0x1_4112_f8d0, 0x1_4112_f6c0, 0x1_4112_f510, 0x1_4112_f360],
    ),
    (
        AskKind::Search(Search::FindAttackLocation),
        DestinationKind::Location,
        [0x1_4111_29b0, 0x1_4111_2900, 0x1_4111_2870, 0x1_4111_27e0],
    ),
    (
        AskKind::Search(Search::FindCover),
        DestinationKind::None,
        [0x1_4101_e220, 0x1_4101_e170, 0x1_4101_e0e0, 0x1_4101_e050],
    ),
    (
        AskKind::Search(Search::FindFlankCover),
        DestinationKind::None,
        [0x1_411d_1e50, 0x1_411d_1da0, 0x1_411d_1d10, 0x1_411d_1c80],
    ),
    (
        AskKind::Search(Search::FindTargetLocation),
        DestinationKind::Actor,
        [0x1_4109_e9e0, 0x1_4109_e930, 0x1_4109_e8a0, 0x1_4109_e810],
    ),
    (
        AskKind::Search(Search::FindValidLocation),
        DestinationKind::None,
        [0x1_4117_cec0, 0x1_4117_cd60, 0x1_4117_cc40, 0x1_4117_cb20],
    ),
    (
        AskKind::Search(Search::Flank),
        DestinationKind::Actor,
        [0x1_4112_f980, 0x1_4112_f770, 0x1_4112_f5a0, 0x1_4112_f3f0],
    ),
    (
        AskKind::Search(Search::FlankDistant),
        DestinationKind::Location,
        [0x1_4112_fa30, 0x1_4112_f820, 0x1_4112_f630, 0x1_4112_f480],
    ),
    (
        AskKind::Search(Search::Flee),
        DestinationKind::None,
        [0x1_4114_a4f0, 0x1_4114_a440, 0x1_4114_a3b0, 0x1_4114_a320],
    ),
    (
        AskKind::Search(Search::Follow),
        DestinationKind::FollowActor,
        [0x1_4122_3f60, 0x1_4122_30b0, 0x1_4122_2520, 0x1_4122_1990],
    ),
    (
        AskKind::Search(Search::InvestigateLocation),
        DestinationKind::Location,
        [0x1_411a_f430, 0x1_411a_f220, 0x1_411a_f070, 0x1_411a_eec0],
    ),
    (
        AskKind::Search(Search::Retreat),
        DestinationKind::None,
        [0x1_4110_27e0, 0x1_4110_2730, 0x1_4110_26a0, 0x1_4110_2610],
    ),
    (
        AskKind::Search(Search::ReturnToCombatArea),
        DestinationKind::Location,
        [0x1_4117_cf70, 0x1_4117_ce10, 0x1_4117_ccd0, 0x1_4117_cbb0],
    ),
    (
        AskKind::Search(Search::Search),
        DestinationKind::None,
        [0x1_411a_f4e0, 0x1_411a_f2d0, 0x1_411a_f100, 0x1_411a_ef50],
    ),
    (
        AskKind::Search(Search::SearchWander),
        DestinationKind::None,
        [0x1_411a_f590, 0x1_411a_f380, 0x1_411a_f190, 0x1_411a_efe0],
    ),
    (
        AskKind::Search(Search::Withdraw),
        DestinationKind::Location,
        [0x1_4087_1d50, 0x1_4087_1bf0, 0x1_4087_1ab0, 0x1_4087_1990],
    ),
    (AskKind::Standard, DestinationKind::Actor, [0x1_4122_48d0, 0x1_4122_3a20, 0x1_4122_2c90, 0x1_4122_2100]),
    (AskKind::Standard, DestinationKind::Location, [0x1_4122_49b0, 0x1_4122_3b00, 0x1_4122_2d40, 0x1_4122_21b0]),
    (AskKind::Standard, DestinationKind::Ref, [0x1_4122_4a90, 0x1_4122_3be0, 0x1_4122_2df0, 0x1_4122_2260]),
    (AskKind::StraightPath, DestinationKind::Location, [0x1_4122_4b70, 0x1_4122_3cc0, 0x1_4122_2ea0, 0x1_4122_2310]),
    (
        AskKind::WeightedMultiGoal,
        DestinationKind::Locations,
        [0x1_4122_4c50, 0x1_4122_3da0, 0x1_4122_2f50, 0x1_4122_23c0],
    ),
    (AskKind::WeightedMultiGoal, DestinationKind::Refs, [0x1_4122_4d30, 0x1_4122_3e80, 0x1_4122_3000, 0x1_4122_2470]),
];

/// All numbers are those of the game, and there are no others.
#[test]
#[ignore = "needs the game's executable"]
fn all_kinds_have_the_numbers_of_the_game() {
    let game = game();
    let mut count = 0;
    for (ask, destination, functions) in CLASSES {
        for (walk, address) in Walk::ALL.into_iter().zip(functions) {
            // SAFETY: the functions take nothing and give a number.
            let theirs = unsafe { game.function::<unsafe extern "win64" fn() -> u32>(address)() };
            let kind = Kind { walk, ask, destination };
            assert_eq!(kind.class().0, theirs, "{kind:?}");
            assert_eq!(Kind::of_class(kind.class()), Some(kind));
            count += 1;
        }
    }
    assert_eq!(count, Kind::all().count());
    // The one that is made of nothing else.
    // SAFETY: as above.
    let animated = unsafe { game.function::<unsafe extern "win64" fn() -> u32>(0x1_411e_1b70)() };
    let actor = f4_world::ActorKey::from(slotmap::KeyData::from_ffi(1 << 32 | 1));
    let path = CombatPath::animated(actor, glam::Vec3::ZERO, f4_ai::combat::path::Rules::empty());
    assert_eq!(path.class().0, animated);
}
