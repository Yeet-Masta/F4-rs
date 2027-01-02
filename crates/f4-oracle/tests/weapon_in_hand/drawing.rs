//! Weapons come out and go away.

use f4_core::random::Random;
use f4_forms::equipment::WeaponKind;
use f4_gameplay::armed::{
    Hidden, Reason,
    drawing::{Armament, Bearer, Carried, DrawingRules, Patience, can_draw},
};
use f4_oracle::game::game;

use super::{
    forms::loaded,
    scene::{self, Held, Person, STAND_INS, Scene, chance, played},
    stage::{Object, replaced},
};

/// Where somebody near has why their weapons are hidden.
const HIDDEN: usize = 0x498;
/// Where the process has whether a command changes what they hold.
const OBEYS: usize = 0x599;
/// Where an actor has the spells in both hands, and what casts them.
const SPELLS: usize = 0x3e8;
const CASTERS: usize = 0x3c8;
const INVENTORY: usize = 0xf8;
/// Where the player has for how long they wait.
const PATIENCE: usize = 0xcc0;

const CAMERA: usize = 0x1_458c_eb28;
/// Whom the camera looks at.
const TARGET: usize = 0x64;

fn carried(held: &Held) -> Carried {
    let is_charged = held.stats.kind == Some(WeaponKind::Bow) || held.stats.full_power_seconds > 0.0;
    Carried { index: held.index, hum: held.hum, power: is_charged.then(|| scene::power_at(held.index.0)) }
}

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
#[expect(clippy::too_many_lines, reason = "most of it sets up what the game reads")]
fn weapons_come_out_the_same() {
    /// `Actor::UpdateWeaponState`, `WeaponDrawHandler` and `WeaponSheatheHandler`.
    const UPDATE: usize = 0x1_40d7_44b0;
    const DRAWN: usize = 0x1_40d6_dc70;
    const PUT_AWAY: usize = 0x1_40d6_ddb0;
    /// The virtual functions for wanting a weapon out, and for having it out.
    const WANT: [usize; 2] = [0x1_40d7_4260, 0x1_40ef_b9d0];
    const FINISH: [usize; 2] = [0x1_40e1_5820, 0x1_40eb_f3f0];

    let mut game = game();
    let forms = loaded(&mut game);
    let game = &mut *game;
    let functions: *const f4_oracle::game::Game = game;
    let rules: DrawingRules = game.settings(7);
    let mut random = Random::new(18);
    let mut camera = Object::new(0x200);
    // SAFETY: the game has pointers there, and its memory stays where it is. All stand-ins have the right signatures.
    unsafe {
        *game.global::<usize>(CAMERA) = camera.address();
        *game.global::<usize>(0x1_458d_4f40) = 0x7777;
        replaced(game, STAND_INS, || {
            let game = &*functions;
            for round in 0..super::rounds(3000) {
                let weapons = random.below(4) as usize;
                let mut person = Person::new(forms, game, weapons, &mut random);
                let is_player = chance(&mut random, 3);
                if is_player {
                    person.become_player(game);
                }
                let [thinks, is_near, obeys_command, is_followed_by_camera] =
                    [!chance(&mut random, 8), !chance(&mut random, 8), chance(&mut random, 4), chance(&mut random, 2)];
                let spells = [chance(&mut random, 3), chance(&mut random, 3)];
                camera.set(TARGET, if is_followed_by_camera { person.body.handle() } else { 99 });
                person.body.high.set(OBEYS, obeys_command);
                person.body.actor.set(INVENTORY, 0x100_usize);
                for (hand, has_spell) in spells.into_iter().enumerate() {
                    let spell = if has_spell { 0x10_usize } else { 0 };
                    person.body.actor.set(SPELLS + hand * 8, spell);
                    person.body.actor.set(CASTERS + hand * 8, 0xc000 + hand);
                }
                if !is_near {
                    person.body.process.set(8, 0_usize);
                }
                if !thinks {
                    person.body.actor.set(0x300, 0_usize);
                }
                let carried: Vec<_> = person.held.iter().map(carried).collect();
                let in_hands = if thinks && is_near { &carried[..] } else { &[] };
                let bearer = Bearer {
                    is_player,
                    thinks,
                    is_near,
                    obeys_command: obeys_command && thinks,
                    is_followed_by_camera,
                    weapons: in_hands,
                    spells,
                };
                let mut posture = scene::posture(&mut random);
                let mut hidden = Hidden::from_saved(random.below(12) as u8);
                let mut patience = Patience::default();
                person.set_posture(&posture);
                person.body.middle_high.set(HIDDEN, hidden.saved());
                person.body.actor.set(PATIENCE, f32::MIN);

                for step in 0..6 {
                    let at = format!("round {round}, step {step}");
                    let mut scene = Scene::random(&mut random);
                    let actor = person.body.address();
                    let who = usize::from(is_player);
                    let (what, is_out) = (random.below(5), chance(&mut random, 2));
                    let theirs = played(&scene, || {
                        let run = |address| game.function::<unsafe extern "win64" fn(usize)>(address)(actor);
                        let set = |address, actor| {
                            game.function::<unsafe extern "win64" fn(usize, bool)>(address)(actor, is_out);
                        };
                        match what {
                            0 => set(WANT[who], actor),
                            1 => run(UPDATE),
                            2 => run(DRAWN),
                            3 => run(PUT_AWAY),
                            _ => set(FINISH[who], actor + 0x128),
                        }
                    });
                    let mut armament = Armament {
                        bearer,
                        posture: &mut posture,
                        hidden: &mut hidden,
                        patience: &mut patience,
                        others: &mut scene,
                    };
                    match what {
                        0 => armament.want(&rules, is_out),
                        1 => armament.update(&rules),
                        2 => armament.drawn(),
                        3 => armament.put_away(),
                        _ => armament.finish(is_out),
                    }
                    assert_eq!(scene.notes, theirs, "{at}: {what} {is_out} {bearer:?}");
                    assert_eq!(posture.weapon, person.posture().weapon, "{at}");
                    if is_near {
                        assert_eq!(hidden.saved(), person.body.middle_high.get::<u8>(HIDDEN), "{at}");
                    }
                    if is_player {
                        assert_eq!(patience.left(), person.body.actor.get::<f32>(PATIENCE), "{at}");
                    }
                }
            }
        });
    }
}

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
fn weapons_are_hidden_for_the_same_reasons() {
    const SET: usize = 0x1_40e7_a7d0;
    const IS_HIDDEN: usize = 0x1_40e7_a8a0;
    const UPDATE: usize = 0x1_40e7_a830;
    const SAVED: usize = 0x1_40e7_a8e0;
    const RESET: usize = 0x1_40e7_a870;

    let mut game = game();
    let forms = loaded(&mut game);
    let functions: *const f4_oracle::game::Game = &raw const *game;
    let mut random = Random::new(3);
    // SAFETY: as above.
    unsafe {
        replaced(&mut game, STAND_INS, || {
            let game = &*functions;
            let mut person = Person::new(forms, game, 1, &mut random);
            let (actor, process) = (person.body.address(), person.body.process.address());
            for saved in 0..=u8::MAX {
                for (number, reason) in (0..).zip([Reason::Passing, Reason::Animation, Reason::PutAway]) {
                    for hides in [false, true] {
                        person.body.middle_high.set(HIDDEN, saved);
                        let set = game.function::<unsafe extern "win64" fn(usize, usize, bool, u32) -> bool>(SET);
                        let theirs = played(&Scene::default(), || {
                            set(process, actor, hides, number);
                        });
                        let mut ours = Hidden::from_saved(saved);
                        let changes = if hides { ours.hide(reason) } else { ours.show(reason) };
                        let (new, is_hidden) = (
                            game.function::<unsafe extern "win64" fn(usize) -> u8>(SAVED)(process),
                            game.function::<unsafe extern "win64" fn(usize) -> bool>(IS_HIDDEN)(process),
                        );
                        assert_eq!((ours.saved(), ours.is_hidden()), (new, is_hidden), "{saved} {reason:?} {hides}");
                        let deed = f4_gameplay::armed::Deed::ShowWeapons(!hides);
                        assert_eq!(theirs, if changes { vec![scene::Note::Did(deed)] } else { vec![] });
                    }
                }
                person.body.middle_high.set(HIDDEN, saved);
                let theirs = played(&Scene::default(), || {
                    game.function::<unsafe extern "win64" fn(usize, usize)>(UPDATE)(process, actor);
                });
                let is_hidden = Hidden::from_saved(saved).is_hidden();
                assert_eq!(theirs, [scene::Note::Did(f4_gameplay::armed::Deed::ShowWeapons(!is_hidden))]);
            }
            game.function::<unsafe extern "win64" fn(usize)>(RESET)(process);
            assert_eq!(person.body.middle_high.get::<u8>(HIDDEN), Hidden::default().saved());
        });
    }
}

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
fn the_same_people_can_draw() {
    const CAN_DRAW: usize = 0x1_40d7_41e0;
    const RACE: usize = 0x418;
    const MOVEMENT: usize = 0x130;
    const SWIMS: u32 = 1 << 10;
    const RACE_FLAGS: usize = 0x1a0;

    extern "win64" fn is_seated(_state: usize) -> u32 {
        SEATED.get()
    }
    thread_local! {
        static SEATED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }

    let mut game = game();
    let forms = loaded(&mut game);
    let mut random = Random::new(1);
    let mut person = Person::new(forms, &game, 0, &mut random);
    let mut race = Object::new(0x200);
    person.body.actor.set(RACE, race.address());
    person.state_functions[0x120 / 8] = is_seated as *const _;
    for case in 0..32_u32 {
        let [swims, first, second] = [0, 1, 2].map(|bit| case >> bit & 1 != 0);
        let seated = case >> 3;
        person.body.actor.set(MOVEMENT, if swims { SWIMS } else { 0 });
        race.set(RACE_FLAGS, u32::from(first) << 6 | u32::from(second) << 11);
        SEATED.set(seated);
        // SAFETY: the signature of the original.
        let theirs =
            unsafe { game.function::<unsafe extern "win64" fn(usize) -> bool>(CAN_DRAW)(person.body.address()) };
        assert_eq!(can_draw(swims, first && !second, seated != 0), theirs, "{case}");
    }
}
