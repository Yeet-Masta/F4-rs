//! Distances from the target.

use f4_ai::combat::formulas::{
    Range,
    ranges::{
        DetectionRange, GroupView, Mobility, NeededRange, OptimalRange, PlaceSearch, RangeFactor, RangePreference,
        Reach, Scavenger, Scavenging, TargetDistance,
    },
    temper::Restraint,
};
use f4_oracle::{assert_same, game::Game};
use proptest::test_runner::TestCaseResult;

use crate::scene::{Fight, Person, Scene};

/// What the weapons of a fighter allow.
pub fn reach(fight: &Fight) -> Reach {
    Reach {
        max: fight.max_range,
        optimal: Range { min: fight.optimal[0], max: fight.optimal[1] },
        sight: fight.sight,
        extent: fight.extent,
        collision_extent: fight.collision_extent,
    }
}

pub fn compare(game: &Game, scene: &Scene, settings: u32) -> TestCaseResult {
    let temper = scene.temper(&game.settings::<Restraint>(settings));
    let own = &scene.fighter.answers;
    let fight = scene.fight.as_ref();

    if let Some(fight) = fight {
        let optimal: OptimalRange = game.settings(settings);
        let place = Scene::position(&scene.target);
        let height = place[2] - Scene::position(&scene.fighter)[2];
        let (acceptable, wanted) =
            (optimal.acceptable(&temper, &reach(fight), height), optimal.wanted(&temper, &reach(fight), height));
        for (rust, address) in [(acceptable, 0x1_4124_16b0), (wanted, 0x1_4124_1570)] {
            let [min, max] = scene.ask_range(game, address, Some(place));
            assert_same!(rust.min, min);
            assert_same!(rust.max, max);
        }
        // SAFETY: the signature of `CalcOptimalMaxRange`.
        let max = unsafe {
            let function: unsafe extern "win64" fn(*const Person, &[f32; 3]) -> f32 = game.function(0x1_4124_1830);
            function(&raw const *scene.fighter, &place)
        };
        assert_same!(wanted.max, max);
    }

    let view = fight.map(|fight| GroupView { members: fight.members, visibility: fight.visibility });
    let factor: RangeFactor = game.settings(settings);
    assert_same!(factor.of(&temper, &scene.style.far, view), scene.ask(game, 0x1_4123_ec40));
    assert_same!(game.settings::<RangePreference>(settings).factor(&temper), scene.ask(game, 0x1_4123_eeb0));
    assert_same!(game.settings::<PlaceSearch>(settings).distance(&temper), scene.ask(game, 0x1_4124_1860));

    let detection: DetectionRange = game.settings(settings);
    assert_same!(detection.limited(own.detection_range), scene.ask(game, 0x1_4123_eb60));

    let mobility = if !own.can_move {
        Mobility::Fixed
    } else if scene.flying() != 0 || own.is_mounted_in_air {
        Mobility::InAir
    } else {
        Mobility::OnGround
    };
    let needed: NeededRange = game.settings(settings);
    let needed = fight.map_or(0.0, |fight| needed.of(mobility, fight.unreachable_distance, fight.soon_distance[1]));
    assert_same!(needed, scene.ask(game, 0x1_4123_ebb0));
    target_distance(game, scene, settings)?;
    scavenging(game, scene, settings)
}

fn target_distance(game: &Game, scene: &Scene, settings: u32) -> TestCaseResult {
    /// An actor who sits on a perch does not count as flying.
    const PERCHED: u32 = 5;

    let (own, target) = (&scene.fighter.answers, &scene.target.answers);
    let distance: TargetDistance = game.settings(settings);
    let flies = !matches!(scene.flying(), 0 | PERCHED) && !own.hovers;
    let range = if flies {
        distance.range_in_flight()
    } else {
        let [x, y, z]: [f32; 3] = std::array::from_fn(|axis| own.soon[axis] - target.soon[axis]);
        distance.range([own.distance_squared, own.distance_to_point_squared, x * x + y * y + z * z])
    };
    let (mut min, mut max) = (0.0, 0.0);
    // SAFETY: the signature of `CalcEffectiveDistance`.
    unsafe {
        type Function = unsafe extern "win64" fn(*const Person, *const Person, &mut f32, &mut f32);
        let function: Function = game.function(0x1_4123_ed60);
        function(&raw const *scene.fighter, &raw const *scene.target, &mut min, &mut max);
    }
    assert_same!(range.min, min);
    assert_same!(range.max, max);
    if !flies {
        assert_same!(distance.look_ahead(), own.look_ahead.get());
        assert_same!(distance.look_ahead(), target.look_ahead.get());
    }
    Ok(())
}

fn scavenging(game: &Game, scene: &Scene, settings: u32) -> TestCaseResult {
    let fight = scene.fight.as_ref();
    let own = &scene.fighter.answers;
    let scavenger = Scavenger {
        since_disarmed: fight.map(|fight| fight.since_disarmed()),
        target_is_unreachable: fight.is_some_and(|fight| fight.unreachable_distance > 0.0),
        reach: own.reach,
        is_unarmed: own.is_unarmed,
        optimal_min: fight.map_or(0.0, |fight| fight.optimal[0]),
        target_distance_squared: own.distance_squared,
    };
    let range = game.settings::<Scavenging>(settings).range(&scavenger);
    let [min, max] = scene.ask_range(game, 0x1_4123_eee0, None);
    assert_same!(range.min, min);
    assert_same!(range.max, max);
    Ok(())
}
