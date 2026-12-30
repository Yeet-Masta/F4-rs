//! `f4_core::formulas::perception` against the game.

use f4_core::formulas::{
    BodySize,
    perception::{DetectionRange, Encounter, Observer, Senses, SoundLevel, SoundLevels, Surroundings, Target},
};
use f4_oracle::{
    assert_same,
    game::game,
    numbers::{many_cases, number},
    stand_ins::Perk,
};
use proptest::{prelude::*, sample::select};

/// What the game puts together to work out who detects whom.
#[repr(C)]
#[derive(Clone, Debug, Default)]
struct Data {
    line_of_sight_from: i32,
    time: f32,
    ambush: i32,
    target_size: i32,
    target_action_sound: i32,
    light: f32,
    modified_light: f32,
    visual_distance: f32,
    sound_distance: f32,
    perception: f32,
    base_perception: f32,
    blindness: f32,
    deafness: f32,
    target_distance: f32,
    target_angle: f32,
    target_vertical_angle: f32,
    target_agility: f32,
    target_sneak_skill: f32,
    target_base_stealth: f32,
    target_equipped_weight: f32,
    target_noise_factor: f32,
    target_stealth: f32,
    target_visibility: f32,
    visual_level: f32,
    sound_level: f32,
    line_of_sight: bool,
    line_of_sight_all_around: bool,
    exterior: bool,
    alert: bool,
    sleeping: bool,
    night_eye: bool,
    target_moving: bool,
    target_running: bool,
    target_sneaking: bool,
    target_invisible: bool,
    target_in_cover: bool,
    target_observed: bool,
    combat_target: bool,
    flying: bool,
}

impl Data {
    fn new(observer: Observer, target: Target, around: Surroundings) -> Self {
        Self {
            ambush: around.ambush,
            target_size: target.size as i32,
            target_action_sound: around.sound,
            modified_light: around.light,
            visual_distance: around.sight_range,
            sound_distance: around.hearing_range,
            perception: observer.perception,
            blindness: observer.blindness,
            deafness: observer.deafness,
            target_distance: around.distance,
            target_angle: around.angle,
            target_agility: target.agility,
            target_sneak_skill: target.sneak_skill,
            target_equipped_weight: target.equipped_weight,
            target_noise_factor: target.noise_factor,
            line_of_sight: around.in_sight,
            line_of_sight_all_around: around.unobstructed,
            exterior: around.exterior,
            alert: observer.alert,
            sleeping: observer.asleep,
            target_moving: target.moving,
            target_running: target.running,
            target_sneaking: target.sneaking,
            target_invisible: target.invisible,
            combat_target: observer.fights_target,
            ..Self::default()
        }
    }
}

fn size() -> impl Strategy<Value = BodySize> {
    select(vec![BodySize::Small, BodySize::Medium, BodySize::Large, BodySize::VeryLarge])
}

fn percent() -> impl Strategy<Value = f32> {
    prop_oneof![Just(0.0f32), Just(100.0), 0.0f32..120.0]
}

prop_compose! {
    fn observer()(
        perception in number(),
        blindness in percent(),
        deafness in percent(),
        [alert, asleep, fights_target] in any::<[bool; 3]>(),
    ) -> Observer {
        Observer { perception, blindness, deafness, alert, asleep, fights_target }
    }
}

prop_compose! {
    fn target()(
        [agility, sneak_skill, equipped_weight, noise_factor] in [number(); 4],
        size in size(),
        [sneaking, moving, running, invisible] in any::<[bool; 4]>(),
    ) -> Target {
        Target { agility, sneak_skill, equipped_weight, noise_factor, size, sneaking, moving, running, invisible }
    }
}

prop_compose! {
    fn surroundings()(
        distance in number(),
        angle in 0.0f32..3.2,
        light in number(),
        sound in -10i32..200,
        [sight_range, hearing_range] in [number(); 2],
        [in_sight, unobstructed, exterior] in any::<[bool; 3]>(),
        ambush in prop_oneof![Just(0), 0i32..4],
    ) -> Surroundings {
        Surroundings {
            distance, angle, light, sound, sight_range, hearing_range, in_sight, unobstructed, exterior, ambush,
        }
    }
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn range(seed: u32, target_size in size(), exterior: bool, flying: bool, target_observed: bool) {
        let game = game();
        let range: DetectionRange = game.settings(seed);
        // SAFETY: the signature of `AiFormulas::GetDetectionDistance`.
        let original = unsafe {
            let function: unsafe extern "win64" fn(u32, bool, bool, bool) -> f32 = game.function(0x14065c0c0);
            function(target_size as u32, exterior, flying, target_observed)
        };
        assert_same!(range.of(Encounter { target_size, exterior, flying, target_observed }), original);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn loudness(seed: u32, level in 0usize..5, factor in -100.0f32..100.0) {
        const LEVELS: [SoundLevel; 5] =
            [SoundLevel::Loud, SoundLevel::Normal, SoundLevel::Silent, SoundLevel::VeryLoud, SoundLevel::Quiet];

        let game = game();
        let levels: SoundLevels = game.settings(seed);
        // SAFETY: the signature of `AiFormulas::GetSoundLevelValue`.
        let original =
            unsafe { game.function::<unsafe extern "win64" fn(usize, f32) -> i32>(0x14065cb60)(level, factor) };
        prop_assert_eq!(levels.loudness(LEVELS[level], factor), original);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn detection(
        seed: u32,
        observer in observer(),
        target in target(),
        around in surroundings(),
        factor in 0.0f32..2.0,
        bonus in -1.0f32..1.0,
        wanted in number(),
    ) {
        type Actor<'a> = &'a [usize; 0x80];
        type Detect = unsafe extern "win64" fn(Actor, Actor, &mut Data);
        type Distance = unsafe extern "win64" fn(&Data, f32) -> f32;

        extern "win64" fn nothing() -> usize {
            0
        }
        let mut actor = [0; 0x80];
        let functions = [nothing as extern "win64" fn() -> usize; 0x40];
        actor[0] = functions.as_ptr().expose_provenance();

        let mut game = game();
        let senses: Senses = game.settings(seed);
        let perk = Perk { entry_point: 48, before_value: 1, factor, bonus };
        game.set_perk(perk);
        let mut data = Data::new(observer, target, around);
        // SAFETY: the signatures of `CalculateDetectionFormula`, which only asks the actors for extra data
        // of their items, `CalculateDetectionRange` and `CalculateSoundDetectionRange`.
        let distances = unsafe {
            game.function::<Detect>(0x14065c500)(&actor, &actor, &mut data);
            [0x14065ca10, 0x14065cac0].map(|address| game.function::<Distance>(address)(&data, wanted))
        };
        let rust = senses.detect(observer, target, around, |offset| perk.change(offset));
        assert_same!(rust.sight, data.visual_level);
        assert_same!(rust.sound, data.sound_level);
        assert_same!(rust.base_stealth, data.target_base_stealth);
        assert_same!(rust.stealth.unwrap_or(0.0), data.target_stealth);
        // The game's answer for somebody who notices nothing is the lowest number.
        assert_same!(senses.sight_distance(rust, around, wanted).unwrap_or(f32::MIN), distances[0]);
        assert_same!(senses.hearing_distance(rust, around, wanted).unwrap_or(f32::MIN), distances[1]);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn events(seed: u32, observer in observer(), target in target(), around in surroundings()) {
        let game = game();
        let senses: Senses = game.settings(seed);
        let mut data = Data::new(observer, target, around);
        // SAFETY: the signature of `CalculateDetectionEventFormula`.
        unsafe { game.function::<unsafe extern "win64" fn(&mut Data)>(0x14065c300)(&mut data) };
        let [sight, sound] = senses.detect_event(observer, around);
        assert_same!(sight, data.visual_level);
        assert_same!(sound, data.sound_level);
    }
}
