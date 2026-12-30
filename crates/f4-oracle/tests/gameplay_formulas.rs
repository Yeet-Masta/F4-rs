//! `f4_core::formulas` for everything but combat against the game.

use std::{
    ptr,
    sync::atomic::{AtomicU16, Ordering::Relaxed},
};

use f4_core::formulas::{
    BodySize,
    activities::{DailyRoutine, Pastime, Pastimes, Routine, Wandering},
    body::{Bleedout, Derived, Fatigue, IntelligenceLevels, Radiation},
    difficulty::{Difficulty, DifficultyFactors, EffectFactors},
    experience::{Levels, Rewards, SkillUse},
    following::Following,
    hits::HitFlash,
    items::{Condition, CriticalCharge, Scrapping},
    locks::{self, ForcedLocks, HackingWords, LockExperience, LockLevel, Lockpicking},
    movement::{Diving, Footing, Movement, SprintCost},
    persuasion::{Challenge, Persuasion},
    stealing::{Loot, Pickpocketing},
    trade::{Barter, Deal, EnchantedValue},
};
use f4_oracle::{
    assert_same,
    game::game,
    numbers::{many_cases, number},
    stand_ins::{ActorValueInfo, Kind, Perk, Values, value},
};
use proptest::{
    array::{uniform2, uniform5},
    prelude::*,
    sample::select,
};

type Float0 = unsafe extern "win64" fn() -> f32;
type Float1 = unsafe extern "win64" fn(f32) -> f32;
type Float2 = unsafe extern "win64" fn(f32, f32) -> f32;
type Float3 = unsafe extern "win64" fn(f32, f32, f32) -> f32;

/// The first bytes of an object of the game's data, whose kind is at a fixed place.
fn form(kind: u8) -> [u8; 0x100] {
    let mut form = [0; 0x100];
    form[0x1a] = kind;
    form
}

fn size() -> impl Strategy<Value = BodySize> {
    select(vec![BodySize::Small, BodySize::Medium, BodySize::Large, BodySize::VeryLarge])
}

fn lock_level() -> impl Strategy<Value = LockLevel> {
    select(vec![LockLevel::Easy, LockLevel::Average, LockLevel::Hard, LockLevel::VeryHard])
}

fn difficulty() -> impl Strategy<Value = Difficulty> {
    use Difficulty::{Easy, Hard, Normal, Survival, TrueSurvival, VeryEasy, VeryHard};
    select(vec![VeryEasy, Easy, Normal, Hard, VeryHard, Survival, TrueSurvival])
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn movement(seed: u32, [weight, percent, seconds, endurance] in [number(); 4], sprinting: bool, size in size()) {
        let game = game();
        let movement: Movement = game.settings(seed);
        game.actor_value(value::SPEED, Kind::Plain);
        let mut actor = Values::new(false);
        actor.now[value::SPEED] = percent;
        let cost: SprintCost = game.settings(seed);
        let footing: Footing = game.settings(seed);
        // SAFETY: the signatures of `GetHavokMovementMult`, `GetActorRunSpeed` (whose third argument has no
        // effect), `CalcSprintingActionPoints` and `GetWaterKnockdownMult`.
        unsafe {
            assert_same!(movement.drawn_weapon_factor(weight), game.function::<Float1>(0x140663bc0)(weight));
            let run_speed: unsafe extern "win64" fn(&Values, f32, bool, bool) -> f32 = game.function(0x140663cd0);
            assert_same!(
                movement.run_speed(weight, percent, sprinting),
                run_speed(&actor, weight, !sprinting, sprinting)
            );
            assert_same!(
                cost.action_points(weight, seconds, endurance),
                game.function::<Float3>(0x140664980)(weight, seconds, endurance)
            );
            let knockdown: unsafe extern "win64" fn(u32) -> f32 = game.function(0x14065cf60);
            assert_same!(footing.factor(size), knockdown(size as u32));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn diving(seed: u32, health: i32, factor in number(), bonus in number(), is_actor: bool) {
        const ACTOR: u8 = 0x41;

        let mut game = game();
        let diving: Diving = game.settings(seed);
        let perk = Perk { entry_point: 0, before_value: 0, factor, bonus };
        game.set_perk(perk);
        let breath = if is_actor { perk.change(diving.breath) } else { diving.breath };
        // SAFETY: the signatures of `SwimBreathTime` and `SwimBreathDamage`.
        unsafe {
            let time: unsafe extern "win64" fn(&[u8; 0x100]) -> f32 = game.function(0x1406646f0);
            assert_same!(breath, time(&form(if is_actor { ACTOR } else { 0 })));
            let damage: unsafe extern "win64" fn(i32) -> f32 = game.function(0x140664730);
            assert_same!(diving.drowning_damage(health), damage(health));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn hit_flash(seed: u32, distance in number()) {
        let game = game();
        let flash: HitFlash = game.settings(seed);
        // SAFETY: the signature of `CalcImpactShaderAmount`.
        assert_same!(flash.strength(distance), unsafe { game.function::<Float1>(0x140664750)(distance) });
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn following(seed: u32, distance in number()) {
        let game = game();
        let following: Following = game.settings(seed);
        // SAFETY: the signatures of four functions of `AiFormulas`.
        unsafe {
            assert_same!(following.stop(distance), game.function::<Float1>(0x14065cfb0)(distance));
            assert_same!(following.start(distance), game.function::<Float1>(0x14065cff0)(distance));
            assert_same!(following.match_speed(distance), game.function::<Float1>(0x14065d010)(distance));
            assert_same!(following.walk(distance), game.function::<Float1>(0x14065d030)(distance));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn lock_gates(level in lock_level(), allowed in -1.0f32..4.0) {
        let mut game = game();
        for (entry_point, address) in [(62, 0x1406647f0), (98, 0x1406648f0)] {
            let perk = Perk { entry_point, before_value: 0, factor: 0.0, bonus: allowed.round() };
            game.set_perk(perk);
            // SAFETY: the signature of `CanPickLockGateCheck` and `CanHackGateCheck`.
            let original = unsafe { game.function::<unsafe extern "win64" fn(i32) -> bool>(address)(level as i32) };
            prop_assert_eq!(locks::perks_allow(level, |value| perk.change(value)), original);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn lockpicking(
        seed: u32,
        [skill, perks, factor] in [number(); 3],
        level in lock_level(),
        broken_picks: u32,
        difficulty: i32,
    ) {
        let game = game();
        let picking: Lockpicking = game.settings(seed);
        let forced: ForcedLocks = game.settings(seed);
        let experience: LockExperience = game.settings(seed);
        // SAFETY: the signatures of `GetSweetSpotAngle`, `GetPartialPickAngle`, `GetPickBreakSeconds`,
        // `GetForceLockChance` and `GetLockXPReward`.
        unsafe {
            let sweet_spot: unsafe extern "win64" fn(f32, i32, u32, f32) -> f32 = game.function(0x140664e20);
            assert_same!(
                picking.sweet_spot(skill, level, broken_picks, perks),
                sweet_spot(skill, level as i32, broken_picks, perks)
            );
            let partial: unsafe extern "win64" fn(f32, i32) -> f32 = game.function(0x140664eb0);
            assert_same!(picking.partial_range(skill, level), partial(skill, level as i32));
            let seconds: unsafe extern "win64" fn(f32, i32, f32) -> f32 = game.function(0x140664f20);
            assert_same!(
                picking.seconds_until_break(skill, level, factor),
                seconds(skill, level as i32, factor)
            );
            let chance: unsafe extern "win64" fn(f32, i32) -> f32 = game.function(0x1406647a0);
            assert_same!(forced.chance(skill, difficulty), chance(skill, difficulty));
            let points: unsafe extern "win64" fn(i32) -> f32 = game.function(0x140664940);
            assert_same!(experience.points(level), points(level as i32));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn hacking(seed: u32, intelligence in prop_oneof![0.0f32..12.0, number()], level in 0u32..8, longer: bool) {
        let game = game();
        let words: HackingWords = game.settings(seed);
        // SAFETY: the signatures of `GetHackingWordCount` and `GetClampedSlot`.
        unsafe {
            let count: unsafe extern "win64" fn(f32) -> u32 = game.function(0x140664840);
            prop_assert_eq!(words.count(intelligence), count(intelligence));
            let length: unsafe extern "win64" fn(u32, bool) -> u32 = game.function(0x1406648d0);
            prop_assert_eq!(locks::password_length(level, longer), length(level, longer));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn experience(
        seed: u32,
        level in prop_oneof![0u32..100, any::<u32>()],
        [points, intelligence, damage, health] in [number(); 4],
        detection in prop_oneof![Just(0), Just(-1000), -100i32..200],
    ) {
        let game = game();
        let levels: Levels = game.settings(seed);
        let rewards: Rewards = game.settings(seed);
        let skill_use: SkillUse = game.settings(seed);
        // SAFETY: the signatures of `GetRequiredExperiencePoints`, `ModEarnedExperience`,
        // `ShouldRewardExperienceForKill`, `GetSneakPerSecondSkillUsage` and
        // `GetLockPickBrokenSkillUsage`.
        unsafe {
            assert_same!(
                levels.points(level),
                game.function::<unsafe extern "win64" fn(u32) -> f32>(0x140664b30)(level)
            );
            let mut earned = points;
            game.function::<unsafe extern "win64" fn(f32, &mut f32)>(0x14065dd80)(intelligence, &mut earned);
            assert_same!(rewards.earned(points, intelligence), earned);
            let counts: unsafe extern "win64" fn(f32, f32) -> bool = game.function(0x140664db0);
            prop_assert_eq!(rewards.counts_as_kill(damage, health), counts(damage, health));
            let sneaking: unsafe extern "win64" fn(i32) -> f32 = game.function(0x140664f80);
            assert_same!(skill_use.sneaking(detection), sneaking(detection));
            assert_same!(skill_use.broken_pick, game.function::<Float0>(0x140664e10)());
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn difficulties(seed: u32, difficulty in difficulty(), points in number(), flag: bool) {
        const KILL: u32 = 0;
        const HACK: u32 = 1;

        let game = game();
        let factors: DifficultyFactors = game.settings(seed);
        let rewards: Rewards = game.settings(seed);
        let number = difficulty as u32;
        // SAFETY: the signatures of `GetExperienceReward`, `GetDifficultyMultiplier`,
        // `GetDifficultyLegendaryMultipliers` and `GetDifficultyEffectMultipliers`.
        unsafe {
            let reward: unsafe extern "win64" fn(u32, u32, f32) -> f32 = game.function(0x140664b80);
            assert_same!(factors.experience(points, difficulty), reward(KILL, number, points));
            assert_same!(factors.experience(rewards.hacking, difficulty), reward(HACK, number, -1.0));

            let factor: unsafe extern "win64" fn(u32, *const ActorValueInfo, bool) -> f32 =
                game.function(0x140664c50);
            let health = game.actor_value(value::HEALTH, Kind::Plain);
            assert_same!(factors.damage(difficulty, flag), factor(number, health, flag));
            let experience = game.actor_value(value::EXPERIENCE, Kind::Plain);
            assert_same!(factors.experience[difficulty as usize], factor(number, experience, flag));

            let (mut chance, mut rarity) = (0.0, 0.0);
            let legendary: unsafe extern "win64" fn(u32, &mut f32, &mut f32) = game.function(0x140664d10);
            legendary(number, &mut chance, &mut rarity);
            assert_same!(factors.legendary_chance[difficulty as usize], chance);
            assert_same!(factors.legendary_rarity[difficulty as usize], rarity);

            let mut original = EffectFactors { magnitude: 0.0, duration: 0.0 };
            let effects: unsafe extern "win64" fn(u32, bool, &mut f32, &mut f32) = game.function(0x140664d40);
            effects(number, flag, &mut original.magnitude, &mut original.duration);
            prop_assert_eq!(factors.effects(difficulty, flag), original);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn trade(seed: u32, [value, factor, bonus, charge, cost] in [number(); 5], charisma in 0.0f32..20.0, buy: bool) {
        let mut game = game();
        let barter: Barter = game.settings(seed);
        let deal = if buy { Deal::Buy } else { Deal::Sell };
        let perk = Perk { entry_point: if buy { 8 } else { 60 }, before_value: 1, factor, bonus };
        game.set_perk(perk);
        let enchanted: EnchantedValue = game.settings(seed);
        // SAFETY: the signatures of `GetBarterValue`, which works without a merchant, and
        // `CalculateEnchantmentCost`.
        unsafe {
            let price: unsafe extern "win64" fn(f32, f32, bool, usize) -> f32 = game.function(0x14065cdc0);
            assert_same!(
                barter.price(value, charisma, deal, |price| perk.change(price)),
                price(value, charisma, !buy, 0)
            );
            assert_same!(
                enchanted.of(value, charge, cost),
                game.function::<Float3>(0x140663f00)(value, charge, cost)
            );
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn condition(seed: u32, item_value in number(), condition in prop_oneof![0.0f32..3.0, number()], is_for_chest: bool) {
        #[repr(C)]
        struct Keywords {
            functions: *const [extern "win64" fn(&Keywords, usize, usize) -> bool; 2],
            is_for_chest: bool,
        }
        #[repr(C)]
        struct Armor {
            before: [u8; 0x210],
            keywords: Keywords,
        }
        extern "win64" fn has_keyword(keywords: &Keywords, keyword: usize, _data: usize) -> bool {
            assert_eq!(keyword, 1);
            keywords.is_for_chest
        }

        let game = game();
        let rust: Condition = game.settings(seed);
        let functions = [has_keyword as _; 2];
        let armor = Armor { before: [0; 0x210], keywords: Keywords { functions: &raw const functions, is_for_chest } };
        // SAFETY: the signatures of `CalculateItemValue`, `CalculateItemHealthDamageBonus`,
        // `CalculateItemHealthArmorBonus` and `BGSDefaultObjectManager::QInstance`.
        unsafe {
            assert_same!(rust.value(item_value, condition), game.function::<Float2>(0x1406649f0)(item_value, condition));
            assert_same!(rust.weapon_factor(condition), game.function::<Float1>(0x1406650e0)(condition));
            let default_objects: unsafe extern "win64" fn() -> *mut [usize; 0xe00 / 8] = game.function(0x14006b2a0);
            (*default_objects())[0xb28 / 8] = 1;
            let armor_factor: unsafe extern "win64" fn(f32, &Armor, usize) -> f32 = game.function(0x140665150);
            assert_same!(rust.armor_factor(condition, is_for_chest), armor_factor(condition, &armor, 0));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn critical_charge(
        seed: u32,
        [luck, weapon_bonus, factor, bonus] in [number(); 4],
        has_weapon: bool,
        has_instance: bool,
    ) {
        let mut game = game();
        let charge: CriticalCharge = game.settings(seed);
        game.actor_value(value::LUCK, Kind::Plain);
        let mut actor = Values::new(true);
        actor.now[value::LUCK] = luck;
        let perk = Perk { entry_point: 119, before_value: 0, factor, bonus };
        game.set_perk(perk);
        let (mut weapon, mut instance) = ([0.0f32; 0x300 / 4], [0.0f32; 0x100 / 4]);
        weapon[0x280 / 4] = if has_instance { -1.0 } else { weapon_bonus };
        instance[0xe8 / 4] = weapon_bonus;
        let object: [*const f32; 2] = [
            if has_weapon { weapon.as_ptr() } else { ptr::null() },
            if has_instance { instance.as_ptr() } else { ptr::null() },
        ];
        let rust = perk.change(charge.of_hit(luck, has_weapon.then_some(weapon_bonus)));
        // SAFETY: the signature of `CalculateVATSCriticalChargeReward`, which reads one number of the
        // weapon or of its instance data.
        assert_same!(rust, unsafe {
            game.function::<unsafe extern "win64" fn(&Values, &[*const f32; 2]) -> f32>(0x1406652b0)(&actor, &object)
        });
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn scrapping(
        seed: u32,
        count in prop_oneof![0u32..100, any::<u32>()],
        can_be_built: bool,
        is_component: bool,
        is_misc: bool,
        component_factor in proptest::option::of(number()),
        [factor, bonus] in uniform2(0.0f32..2.0),
    ) {
        const COMPONENT: u8 = 8;

        let mut game = game();
        let scrapping: Scrapping = game.settings(seed);
        let perk = Perk { entry_point: 49, before_value: 0, factor, bonus };
        game.set_perk(perk);
        // The component points to a global value, which has its number at 0x30.
        let global = component_factor.map(|factor| {
            let mut global = [0.0f32; 0x40 / 4];
            global[0x30 / 4] = factor;
            global
        });
        let mut item = form(if is_component { COMPONENT } else { 0 });
        let address = global.as_ref().map_or(0, |global| global.as_ptr().expose_provenance());
        item[0xa0..0xa8].copy_from_slice(&address.to_ne_bytes());
        let component_factor = (is_component && !is_misc).then_some(component_factor.unwrap_or(1.0));
        // SAFETY: the signature of `GetAdjustedScrapCount`.
        let original = unsafe {
            let function: unsafe extern "win64" fn(&[u8; 0x100], u32, bool, bool) -> u32 = game.function(0x140665370);
            function(&item, count, can_be_built, is_misc)
        };
        let rust = scrapping.count(count, can_be_built, component_factor, |factor| perk.change(factor));
        prop_assert_eq!(rust, original);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn pickpocketing(
        seed: u32,
        [thief_skill, victim_skill, weight, factor, bonus] in uniform5(-20.0f32..100.0),
        value in 0u32..500,
        placing: bool,
    ) {
        type Function = unsafe extern "win64" fn(f32, f32, u32, f32, usize, usize, usize, bool) -> i32;

        let mut game = game();
        let pockets: Pickpocketing = game.settings(seed);
        let perk = Perk { entry_point: 56, before_value: 2, factor: factor * 0.02, bonus };
        game.set_perk(perk);
        let loot = Loot { value, weight };
        let rust = pockets.chance([thief_skill, victim_skill], loot, placing, |chance| perk.change(chance));
        // SAFETY: the signature of `ComputePickpocketSuccess`, which works without a thief, a victim and
        // an item.
        let original = unsafe {
            game.function::<Function>(0x14065d360)(thief_skill, victim_skill, value, weight, 0, 0, 0, placing)
        };
        prop_assert_eq!(rust, original);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn persuasion(seed: u32, charisma in number(), which in 0usize..7, factor in number(), bonus in number()) {
        const CHALLENGES: [Option<Challenge>; 7] = [
            Some(Challenge::Easy),
            Some(Challenge::Medium),
            Some(Challenge::Hard),
            None,
            Some(Challenge::Easy),
            Some(Challenge::Medium),
            Some(Challenge::Hard),
        ];

        let mut game = game();
        let persuasion: Persuasion = game.settings(seed);
        let number = which as u32 + 1;
        let can_repeat = number > 4;
        let perk = Perk { entry_point: 95, before_value: 1, factor, bonus };
        game.set_perk(perk);
        // SAFETY: the signatures of `GetSpeechChallengeChance` and `GetSpeechChallangeXP`, which work without
        // somebody to talk to.
        unsafe {
            let chance: unsafe extern "win64" fn(f32, u32, usize) -> f32 = game.function(0x14065cbf0);
            assert_same!(perk.change(persuasion.chance(charisma, CHALLENGES[which])), chance(charisma, number, 0));
            let perk = Perk { entry_point: 121, ..perk };
            game.set_perk(perk);
            let points = if can_repeat { 0.0 } else { persuasion.experience(CHALLENGES[which]) };
            let experience: unsafe extern "win64" fn(u32, usize) -> f32 = game.function(0x14065cd20);
            assert_same!(perk.change(points), experience(number, 0));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn activities(seed: u32, routine in 0usize..4, pastime in 0usize..7, energy in number(), energy_level: i32) {
        const ROUTINES: [Routine; 4] = [Routine::Sleep, Routine::Breakfast, Routine::Lunch, Routine::Dinner];
        const PASTIMES: [Pastime; 7] = [
            Pastime::Sitting,
            Pastime::Sleeping,
            Pastime::EatStanding,
            Pastime::EatSitting,
            Pastime::Wandering,
            Pastime::IdleMarker,
            Pastime::Furniture,
        ];

        let game = game();
        let daily: DailyRoutine = game.settings(seed);
        let pastimes: Pastimes = game.settings(seed);
        let wandering: Wandering = game.settings(seed);
        let mut random = game.random(seed);
        // SAFETY: the signatures of `ComputeRandomSandboxActivityStartAndDuration`,
        // `ComputeRandomSandboxSubProcessDuration` and `ComputeTimeTillNextWander`.
        unsafe {
            let appointment = daily.plan(ROUTINES[routine], &mut random);
            let (mut start, mut duration) = (0.0, 0.0);
            let plan: unsafe extern "win64" fn(usize, &mut f32, &mut f32) = game.function(0x14065d5c0);
            plan(routine, &mut start, &mut duration);
            assert_same!(appointment.start, start);
            assert_same!(appointment.duration, duration);

            let duration: unsafe extern "win64" fn(f32, usize) -> f32 = game.function(0x14065d660);
            assert_same!(pastimes.duration(PASTIMES[pastime], energy, &mut random), duration(energy, pastime));
            let pause: unsafe extern "win64" fn(i32) -> f32 = game.function(0x14065d510);
            assert_same!(wandering.pause(energy_level, &mut random), pause(energy_level));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn body(seed: u32, [strength, agility, endurance, full, harm] in [number(); 5], factor in 0.0f32..2.0, level in prop_oneof![0u16..3, any::<u16>()]) {
        type Derive = unsafe extern "win64" fn(&Values, usize) -> f32;
        /// Where the game has the address of the player.
        const PLAYER: usize = 0x1459d6fd0;
        /// Where an actor has its actor values.
        const VALUES: usize = 0x58;

        static LEVEL: AtomicU16 = AtomicU16::new(0);
        extern "win64" fn actor_level(_: usize) -> u16 {
            LEVEL.load(Relaxed)
        }

        let mut game = game();
        let derived: Derived = game.settings(seed);
        let radiation: Radiation = game.settings(seed);
        let fatigue: Fatigue = game.settings(seed);
        let mut actor = Values::new(true);
        for (index, now) in [
            (value::STRENGTH, strength),
            (value::AGILITY, agility),
            (value::RADS, harm),
            (value::FATIGUE, harm),
        ] {
            game.actor_value(index, Kind::Plain);
            actor.now[index] = now;
        }
        actor.permanent[value::ENDURANCE] = endurance;
        actor.permanent[value::HEALTH] = full;
        actor.permanent[value::ACTION_POINTS] = full * 0.75;
        actor.modifiers[value::ACTION_POINTS] = full * 0.25;
        LEVEL.store(level, Relaxed);
        // SAFETY: the signatures of functions that derive actor values, which ignore the value that they
        // derive, and of `Actor::GetLevel`. The address of the player is only compared.
        unsafe {
            assert_same!(strength * derived.unarmed_damage, game.function::<Derive>(0x14065d6d0)(&actor, 0));
            assert_same!(strength * derived.melee_damage, game.function::<Derive>(0x14065d720)(&actor, 0));
            assert_same!(derived.voice_rate, game.function::<Derive>(0x14065d7e0)(&actor, 0));
            assert_same!(derived.bow_speed_bonus, game.function::<Derive>(0x14065d7f0)(&actor, 0));
            assert_same!(derived.action_points(agility), game.function::<Derive>(0x14065da30)(&actor, 0));
            assert_same!(derived.carry_weight(strength), game.function::<Derive>(0x14065da90)(&actor, 0));

            game.replace(0x140d79e90, actor_level as *const _);
            assert_same!(0.0, game.function::<Derive>(0x14065daf0)(&actor, 0));
            *game.global::<usize>(PLAYER) = (&raw const actor).addr() - VALUES;
            let health = game.function::<Derive>(0x14065daf0)(&actor, 0);
            *game.global::<usize>(PLAYER) = 0;
            assert_same!(derived.player_health(endurance, level), health);

            let perk = Perk { entry_point: 106, before_value: 0, factor, bonus: 1.0 };
            game.set_perk(perk);
            assert_same!(
                radiation.health(full, perk.change(harm)),
                game.function::<Derive>(0x14065dcc0)(&actor, 0)
            );
            let perk = Perk { entry_point: 156, ..perk };
            game.set_perk(perk);
            assert_same!(
                fatigue.action_points(full * 0.25 + full * 0.75, perk.change(harm)),
                game.function::<Derive>(0x14065dbe0)(&actor, 0)
            );
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn bleedout(
        seed: u32,
        health in number(),
        own in proptest::option::of(any::<i16>()),
        class_part in proptest::option::of(prop_oneof![Just(0.0), number()]),
        intelligence in 0u32..12,
    ) {
        let game = game();
        let bleedout: Bleedout = game.settings(seed);
        let levels: IntelligenceLevels = game.settings(seed);
        game.actor_value(value::HEALTH, Kind::Plain);
        let mut actor = Values::new(false);
        actor.permanent[value::HEALTH] = health;
        let mut base = [0u32; 0x90 / 4];
        base[0x70 / 4] = if own.is_some() { 1 << 18 } else { !(1 << 18) };
        base[0x80 / 4] = own.map_or(7, |own| u32::from(own as u16));
        let mut class = [0.0f32; 0x80 / 4];
        class[0x6c / 4] = class_part.unwrap_or(0.0);
        // SAFETY: the signatures of `CalcBleedoutHealth`, which reads two numbers of the actor's base and
        // one of the class, and `GetIntelligenceLevel`.
        unsafe {
            type Function = unsafe extern "win64" fn(&Values, *const u32, *const f32) -> f32;
            assert_same!(
                bleedout.health(health, own, class_part.unwrap_or(0.0)),
                game.function::<Function>(0x14065d800)(
                    &actor,
                    base.as_ptr(),
                    if class_part.is_some() { class.as_ptr() } else { ptr::null() },
                )
            );
            let level: unsafe extern "win64" fn(u32) -> u32 = game.function(0x14065ddc0);
            prop_assert_eq!(levels.level(intelligence) as u32, level(intelligence));
        }
    }
}
