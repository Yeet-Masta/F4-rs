//! How well one aims with each weapon of the owner's plugins, and the chance to hit each part of their bodies.

use std::{collections::HashMap, ffi::c_void, sync::Mutex};

use f4_ai::{combat::weapons::rating::AttackRates, values::Known};
use f4_forms::{
    body::{BodyPart, BodyPartNumbers, BodyParts},
    instance::{Assembly, MadeWeapon},
};
use f4_gameplay::vats::chance::{Arm, ChanceSettings, Mark, Marksman, WeaponAccuracy, crippled_arms, places};
use f4_oracle::numbers::same;
use glam::{Vec3, Vec3Swizzles};

use super::{
    functions, kept,
    owned::{GameWeapon, owned},
    perks::{self, ASK_PERKS, Perks},
    prepared, set_player, with_all,
};

/// What the game asks about people, by the address of the actor value.
static VALUES: Mutex<Option<HashMap<usize, f32>>> = Mutex::new(None);
/// The parts of the player's body.
static BODY: Mutex<usize> = Mutex::new(0);

/// Where the list of actor values has some that matter here.
const PERCEPTION: usize = 0x170;
const ARMS: [usize; 4] = [0x1f8, 0x118, 0x328, 0x330];
/// The same of ours.
const OUR_ARMS: [Known; 4] =
    [Known::RightAttackCondition, Known::LeftAttackCondition, Known::AttackConditionAlt1, Known::AttackConditionAlt2];
const IGNORES_WOUNDS: usize = 0xf8;

/// What stands for the address of an actor value, which only is a name here.
fn value_at(place: usize) -> usize {
    0x10_0000 + place
}

mod stand_ins {
    use super::*;

    pub extern "win64" fn actor_values() -> usize {
        static LIST: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();
        LIST.get_or_init(|| (0..0x200).map(|index| value_at(index * 8)).collect()).as_ptr().addr()
    }
    pub extern "win64" fn actor_value(_: usize, value: usize) -> f32 {
        let values = VALUES.lock().unwrap();
        values.as_ref().unwrap().get(&value).copied().unwrap_or(0.0)
    }
    pub extern "win64" fn body(_: usize) -> usize {
        *BODY.lock().unwrap()
    }
    pub unsafe extern "win64" fn uses_something(who: *const u8) -> bool {
        // SAFETY: the place for it in the object of the test.
        unsafe { who.add(super::USES).read() == 1 }
    }
}

/// Where somebody here says whether they use a piece of furniture.
const USES: usize = 0x3000;

const REPLACED: [(usize, *const c_void); 4] = [
    ASK_PERKS,
    (0x1_4006_b1f0, stand_ins::actor_values as *const c_void),
    (0x1_40d6_fdc0, stand_ins::body as *const c_void),
    (0x1_4002_3f90, stand_ins::uses_something as *const c_void),
];

/// What gives the chance to hit.
type Chance = unsafe extern "win64" fn(usize, *const [usize; 2], usize, f32) -> f32;
type Accuracy = unsafe extern "win64" fn(*const [usize; 2], usize) -> f32;

const ACCURACY: usize = 0x1_4065_f6d0;
const CHANCE: usize = 0x1_4066_0e70;

#[test]
#[ignore = "needs the game's executable and plugins"]
#[expect(clippy::too_many_lines, reason = "most of it sets up what the game reads")]
fn all_weapons_against_all_parts() {
    /// The places of people: their type, where they are, and how they move and sit.
    const TYPE: usize = 0x1a;
    const POSITION: usize = 0xd0;
    const STATE: usize = 0x130;
    const HOLDS: usize = 0x43c;
    /// Where a body has its parts, and a part its actor value.
    const PARTS: usize = 0x58;
    const VALUE: usize = 0x100;

    let mut game = prepared();
    let owned = owned();
    let weapons: Vec<_> = owned.forms.weapons.iter().map(|form| (form, GameWeapon::read(&game, form))).collect();
    let bodies: Vec<_> = owned.forms.body_parts.iter().map(|form| (form, owned.read(&game, form.id))).collect();
    let (mut weapons, mut chances) = (weapons, [0; 3]);
    // SAFETY: the signatures are those of the originals, and the objects have all that they look at.
    unsafe {
        with_all(&mut game, &REPLACED, |game| {
            let (player, target) = (kept(), kept());
            set_player(game, player);
            player.set(0x58, functions(&[(8, stand_ins::actor_value as *const c_void)]));
            let own_body = kept();
            *BODY.lock().unwrap() = own_body.address();
            for round in 0..40 {
                // The defaults first, and then others.
                let seed = if round < 10 { 0 } else { round };
                let accuracy: WeaponAccuracy = game.settings(seed);
                let chance: ChanceSettings = game.settings(seed);
                let rates: AttackRates = game.settings(seed);
                let mut random = f4_core::random::Random::new(round + 1);
                for (form, theirs) in &mut weapons {
                    let perks = match random.below(3) {
                        0 => Perks { factor: 1.0, bonus: 0.0 },
                        _ => Perks { factor: random.unit() * 2.0, bonus: random.unit() * 0.5 },
                    };
                    perks::set(perks);
                    let made = MadeWeapon::new(form, &Assembly::default(), &owned.forms);
                    let object = theirs.object(random.below(2) == 0);
                    let game_accuracy = game.function::<Accuracy>(ACCURACY)(&object, player.address());
                    let ours = accuracy.of(&made, &rates, perks.change(places::CONE, 1.0));
                    assert!(same(ours, game_accuracy), "{}: {ours} here, {game_accuracy} in the game", form.id);

                    let (body, game_body) = &bodies[random.below(bodies.len() as u32) as usize];
                    let parts = &body.data.parts;
                    let part = match random.below(8) {
                        0 => None,
                        _ => parts.get(random.below(parts.len().max(1) as u32) as usize),
                    };
                    let game_part =
                        part.map_or(0, |part| game_body.get::<usize>(PARTS + usize::from(part.numbers.kind) * 8));
                    let perception = random.below(16) as f32;
                    let mut values = HashMap::from([(value_at(PERCEPTION), perception)]);
                    let ignores_wounds = random.below(8) == 0;
                    values.insert(value_at(IGNORES_WOUNDS), f32::from(u8::from(ignores_wounds)));
                    let wounds = ARMS.map(|_| random.below(4) == 0);
                    for (place, is_crippled) in ARMS.into_iter().zip(wounds) {
                        values.insert(value_at(place), if is_crippled { -1.0 } else { 20.0 });
                    }
                    *VALUES.lock().unwrap() = Some(values);
                    let mut body = BodyParts::default();
                    for kind in 0..26 {
                        let limb = random.below(6) as usize;
                        let part = kept_part(kind);
                        *((part + VALUE) as *mut usize) = ARMS.get(limb).map_or(value_at(0x10), |&arm| value_at(arm));
                        own_body.set(PARTS + kind * 8, if limb == 5 { 0 } else { part });
                        if limb < 5 {
                            let value = OUR_ARMS.get(limb).copied().unwrap_or(Known::Health);
                            let numbers = BodyPartNumbers {
                                kind: kind as u8,
                                actor_value: Some(value.link()),
                                ..BodyPartNumbers::default()
                            };
                            body.parts.push(BodyPart { numbers, ..BodyPart::default() });
                        }
                    }
                    let crippled_arms = crippled_arms(&body, |value| {
                        let limb = OUR_ARMS.iter().position(|arm| arm.link() == value).unwrap();
                        wounds[limb] && !ignores_wounds
                    });

                    let way = Vec3::new(random.unit(), random.unit(), random.unit() * 0.2);
                    let way = way * if random.below(4) == 0 { 300.0 } else { 5000.0 };
                    let place = Vec3::new(1000.0, -3000.0, 200.0);
                    player.set(POSITION, place);
                    target.set(POSITION, place + way);
                    // The original adds them up in this order.
                    let distance = (place - (place + way)).xzy().length();
                    let is_actor = random.below(6) != 0;
                    let [swims, uses, holds, sits] = [6, 4, 4, 4].map(|one_of| random.below(one_of) == 0);
                    target.set(TYPE, if is_actor { 0x41u8 } else { 0x2c });
                    target.set(STATE, if swims { 0x400u32 } else { 0 } | if sits { 0x4000 } else { 0 });
                    target.set(HOLDS, if holds { 2u32 } else { 0 });
                    target.set(USES, u8::from(uses));
                    let cannot_be_struck = is_actor && (swims || if holds { sits } else { uses });

                    let visible = match random.below(4) {
                        0 => 0.0,
                        1 => 1.0,
                        _ => random.unit(),
                    };
                    let has_weapon = random.below(12) != 0;
                    let (arm, object) = if has_weapon { (Arm::new(&made, ours), object) } else { (Arm::HANDS, [0; 2]) };
                    perks::set(perks);
                    let theirs = game.function::<Chance>(CHANCE)(target.address(), &object, game_part, visible);
                    let limb = part.map(|part| (part.numbers.hit_chance, part.numbers.kind));
                    let mark = Mark { distance, limb, visible, cannot_be_struck };
                    let mut asked = Vec::new();
                    let marksman = Marksman { perception, crippled_arms };
                    let ours = chance.of(marksman, &mark, &arm, |place, number| {
                        asked.push(place);
                        perks.change(place, number)
                    });
                    assert!(
                        same(ours, theirs),
                        "{}: {ours} here, {theirs} in the game for {marksman:?} {mark:?} {arm:?} {perks:?}",
                        form.id
                    );
                    let mut of_game = perks::asked();
                    of_game.retain(|&place| place != places::CONE);
                    // Our side only asks about the reach if it can matter.
                    assert!(asked == of_game, "{asked:?} here, {of_game:?} in the game");
                    chances[if ours <= 0.0 {
                        0
                    } else if ours < 1.0 {
                        1
                    } else {
                        2
                    }] += 1;
                }
            }
        });
    }
    println!("{chances:?} times no chance, some, and a sure hit");
    assert!(chances.iter().all(|&count| count > 300), "{chances:?}");
}

/// A part of the player's body, always the same for a kind.
fn kept_part(kind: usize) -> usize {
    static PARTS: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| (0..26).map(|_| kept().address()).collect())[kind]
}
