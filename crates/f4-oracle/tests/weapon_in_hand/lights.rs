//! People take out lights and put them away, and shouts end, as in the game.

use std::cell::{Cell, RefCell};

use f4_core::random::Random;
use f4_forms::FormId;
use f4_gameplay::armed::{
    shouts::{Shout, Voice},
    torch::{Bearer, Light, LightDeed, Lights, TorchRules, TorchTime},
};
use f4_oracle::game::{Game, game};

use super::{
    forms::loaded,
    scene::{self, Person, at, chance},
    stage::{Object, replaced},
};

/// What the stand-ins answer.
#[derive(Clone, Copy, Debug, Default)]
struct Known {
    uses_furniture: bool,
    player_sneaks: bool,
    follows: bool,
    is_dark: bool,
    seconds: f32,
    best: Option<Light>,
    player_wears_power_armor: bool,
    player_rides: bool,
    is_in_combat: bool,
}

thread_local! {
    static KNOWN: Cell<Known> = Cell::new(Known::default());
    static NOTES: RefCell<Vec<LightDeed>> = const { RefCell::new(Vec::new()) };
}

/// Our side.
struct Ours;

impl Lights for Ours {
    fn wish(&mut self) -> (bool, f32) {
        (KNOWN.get().is_dark, KNOWN.get().seconds)
    }

    fn best(&mut self) -> Option<Light> {
        KNOWN.get().best
    }

    fn act(&mut self, deed: LightDeed) {
        NOTES.with_borrow_mut(|notes| notes.push(deed));
    }
}

/// Where somebody near has for how long they do not think about lights.
const TIME: usize = 0x444;
/// Where a form has its number.
const NUMBER: usize = 0x14;

fn note(deed: LightDeed) {
    Ours.act(deed);
}

/// Whether a light can be taken off: those with an even number.
fn can_come_off(light: usize) -> bool {
    at::<u32>(light + NUMBER).is_multiple_of(2)
}

macro_rules! answers {
    ($($address:literal $name:ident($($argument:tt: $type:ty),*) $(-> $result:ty)? $body:block)*) => {
        $(extern "win64" fn $name($($argument: $type),*) $(-> $result)? $body)*

        const ANSWERS: &[(usize, *const std::ffi::c_void)] = &[$(($address, $name as *const _)),*];
    };
}

thread_local! {
    /// The best light, for the game.
    static BEST: Cell<usize> = const { Cell::new(0) };
}

extern "win64" fn slot_of(_light: usize, _: usize) -> usize {
    0
}

extern "win64" fn is_in_combat(_actor: usize) -> bool {
    KNOWN.get().is_in_combat
}

answers! {
    0x1_402f_7b50 as_instance(to: &mut [usize; 2], form: usize, _data: usize) -> usize {
        *to = [form, 0];
        std::ptr::from_mut(to) as usize
    }
    0x1_40d7_9b00 uses_furniture(_actor: usize, _: bool) -> bool { KNOWN.get().uses_furniture }
    0x1_4002_43e0 is_sneaking(_player: usize) -> bool { KNOWN.get().player_sneaks }
    0x1_40da_6f10 follows(_actor: usize, _player: usize) -> bool { KNOWN.get().follows }
    0x1_409c_c980 wears_power_armor(_player: usize) -> bool { KNOWN.get().player_wears_power_armor }
    0x1_4002_4370 rides(_player: usize) -> bool { KNOWN.get().player_rides }
    0x1_40e8_72e0 stays(_who: usize, item: &usize) -> u32 { u32::from(can_come_off(*item)) }
    0x1_40e8_7120 put_away(_who: usize, item: &usize) -> u32 {
        if can_come_off(*item) {
            note(LightDeed::PutAway(FormId(at(*item + NUMBER))));
        }
        1
    }
    0x1_40d9_66c0 is_dark(actor: usize) -> bool {
        let near: usize = at(at::<usize>(actor + 0x300) + 8);
        // SAFETY: whoever is near has the time there, which the original sets too.
        unsafe { ((near + TIME) as *mut f32).write(KNOWN.get().seconds) };
        KNOWN.get().is_dark
    }
    0x1_403f_fbd0 best(_actor: usize) -> usize { BEST.get() }
    0x1_40e2_bf70 in_slot(_process: usize, to: &mut [usize; 5], _slot: usize) -> usize {
        let is_full = KNOWN.get().best.is_some_and(|light| light.has_no_room);
        *to = [usize::from(is_full), 0, 0, 0, 0];
        std::ptr::from_mut(to) as usize
    }
    0x1_40e1_bcd0 hold(_: usize, _actor: usize, what: &usize) -> bool {
        note(LightDeed::Hold(FormId(at(*what + NUMBER))));
        true
    }
    0x1_40e1_c650 put_all_away(_: usize, _actor: usize, _lights: usize, _: bool) { note(LightDeed::PutAllAway); }
    0x1_403f_6960 switch(_node: usize, is_on: bool, is_without_shadows: bool) {
        note(LightDeed::Switch { is_on, has_shadows: is_on && !is_without_shadows });
    }
}

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
#[expect(clippy::too_many_lines, reason = "most of it sets up what the game reads")]
fn lights_come_out_the_same() {
    /// `AIProcess::ComputeShouldUseTorch`.
    const UPDATE: usize = 0x1_40e7_6f60;
    const SECONDS: usize = 0x1_45b5_b6d0;
    const FURNITURE_IDLE: usize = 0x3c0;
    const ITEMS: usize = 0x288;
    const ITEM: usize = 0x28;
    const THROWS_SHADOWS: usize = 0x1_4379_51a0;
    const KIND: usize = 0x1a;
    const LIGHT: u8 = 0x22;
    /// What a light has for its slot, and the function for it.
    const SLOT: usize = 0x100;
    const MOVEMENT: usize = 0x130;
    const SWIMS: u32 = 1 << 10;

    let mut game = game();
    let forms = loaded(&mut game);
    let game = &mut *game;
    let functions: *const Game = game;
    let mut random = Random::new(17);
    let slots = [slot_of as *const () as usize; 16];
    let lights: Vec<_> = (0..6_u32)
        .map(|number| {
            let mut light = Object::new(0x200);
            light.set(NUMBER, 0x500 + number);
            light.set(KIND, LIGHT);
            light.set(SLOT, slots.as_ptr());
            light
        })
        .collect();
    let mut counts = [0; 4];
    // SAFETY: as for drawing. The two numbers are the game's own.
    unsafe {
        replaced(game, ANSWERS, || {
            let game = &*functions;
            for round in 0..super::rounds(3000) {
                let mut player = Person::new(forms, game, 0, &mut random);
                let mut person = Person::new(forms, game, 0, &mut random);
                player.become_player(game);
                person.body.functions[0x7f0 / 8] = is_in_combat as *const _;
                let mut time = TorchTime::new(scene::pick(&[0.0, -0.1, 0.05], &mut random));
                person.body.middle_high.set(TIME, time.left());
                for step in 0..12 {
                    let held: Vec<_> =
                        lights.iter().filter(|_| chance(&mut random, 8)).map(|light| light.address()).collect();
                    let mut items = Object::new(ITEM * held.len().max(1));
                    for (place, light) in held.iter().enumerate() {
                        items.set(place * ITEM, *light);
                    }
                    person.body.middle_high.set(ITEMS, items.address());
                    person.body.middle_high.set(ITEMS + 0x10, held.len() as u32);
                    let best = (!chance(&mut random, 4)).then(|| scene::pick(&[0, 1, 2, 3], &mut random));
                    let light = |place: usize, has_no_room| Light { form: FormId(0x500 + place as u32), has_no_room };
                    BEST.set(best.map_or(0, |place| lights[place].address()));
                    let known = Known {
                        uses_furniture: chance(&mut random, 8),
                        player_sneaks: chance(&mut random, 2),
                        follows: chance(&mut random, 2),
                        is_dark: chance(&mut random, 2),
                        seconds: scene::pick(&[-0.01, 0.0, 0.1, 0.2], &mut random),
                        best: best.map(|place| light(place, chance(&mut random, 2))),
                        player_wears_power_armor: chance(&mut random, 2),
                        player_rides: chance(&mut random, 4),
                        is_in_combat: chance(&mut random, 6),
                    };
                    KNOWN.set(known);
                    let (acts_at_furniture, player_swims) = (chance(&mut random, 8), chance(&mut random, 2));
                    person.body.middle_high.set(FURNITURE_IDLE, usize::from(acts_at_furniture));
                    player.body.actor.set(MOVEMENT, if player_swims { SWIMS } else { 0 });
                    let stance = u32::from(known.player_sneaks);
                    player.body.actor.set(MOVEMENT + 4, stance << 11);
                    let posture = scene::posture(&mut random);
                    person.set_posture(&posture);
                    let throws_shadows = chance(&mut random, 2);
                    let seconds = random.between(0.0, 0.1);
                    *game.global::<f32>(SECONDS) = seconds;
                    *game.global::<bool>(THROWS_SHADOWS) = throws_shadows;

                    let (process, actor) = (person.body.process.address(), person.body.address());
                    game.function::<unsafe extern "win64" fn(usize, usize)>(UPDATE)(process, actor);
                    let theirs = NOTES.take();

                    use f4_ai::life::Weapon as Out;
                    let held: Vec<_> =
                        held.iter().map(|&light| (FormId(at(light + NUMBER)), can_come_off(light))).collect();
                    let on_foot = (!player_swims || known.player_wears_power_armor) && !known.player_rides;
                    let bearer = Bearer {
                        uses_furniture: known.uses_furniture,
                        acts_at_furniture,
                        sneaks_with_player: known.player_sneaks && known.follows,
                        must_not_shine: known.player_sneaks && known.follows && on_foot,
                        is_in_combat: known.is_in_combat,
                        has_weapon_out: matches!(posture.weapon, Out::Out | Out::WantsToPutAway | Out::PuttingAway),
                        held: &held,
                    };
                    time.update(TorchRules { throws_shadows }, &bearer, seconds, &mut Ours);
                    let context = format!("round {round}, step {step}: {known:?} {bearer:?}");
                    assert_eq!(NOTES.take(), theirs, "{context}");
                    let left: f32 = person.body.middle_high.get(TIME);
                    assert_eq!(time.left().to_bits(), left.to_bits(), "{context}");
                    for deed in theirs {
                        let kind = match deed {
                            LightDeed::Hold(_) => 0,
                            LightDeed::PutAway(_) => 1,
                            LightDeed::PutAllAway => 2,
                            LightDeed::Switch { .. } => 3,
                        };
                        counts[kind] += 1;
                    }
                }
            }
        });
    }
    assert!(counts.iter().all(|&count| count > 100), "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
fn shouts_end_the_same() {
    /// `AIProcess::FinishCurrentShout`, and the two things that it may end.
    const FINISH: usize = 0x1_40e4_6d90;
    const VOICE: usize = 0x40;
    const SHOUT: usize = 0x48;
    const WORDS: usize = 0x50;
    const SECONDS: usize = 0x54;
    const IS_ENDLESS: usize = 0x586;
    thread_local! {
        static ENDED: Cell<u32> = const { Cell::new(0) };
    }
    extern "win64" fn end(_: usize, _: bool) {
        ENDED.set(ENDED.get() + 1);
    }

    let mut game = game();
    let forms = loaded(&mut game);
    let functions: *const Game = &raw const *game;
    let mut random = Random::new(6);
    let mut person = Person::new(forms, &game, 0, &mut random);
    let answers = [(0x1_41ac_8110, end as *const std::ffi::c_void), (0x1_40e6_5f50, end as *const _)];
    // SAFETY: as above.
    unsafe {
        replaced(&mut game, &answers, || {
            let finish = (*functions).function::<unsafe extern "win64" fn(usize, bool)>(FINISH);
            for case in 0..16 {
                let [is_done, has_shout, has_endless_sound, is_shouting] = [0, 1, 2, 3].map(|bit| case >> bit & 1 != 0);
                let mut ours = Shout {
                    current: has_shout.then_some(FormId(0x700)),
                    words: has_shout.then_some(2),
                    seconds: 1.5,
                    voice: if is_shouting { Voice::Shouting } else { Voice::Silent },
                    has_endless_sound,
                };
                let high = &mut person.body.high;
                high.set(VOICE, if is_shouting { 3_u32 } else { 0 });
                high.set(SHOUT, if has_shout { 0x700_usize } else { 0 });
                high.set(WORDS, if has_shout { 2_i32 } else { -1 });
                high.set(SECONDS, 1.5_f32);
                high.set(IS_ENDLESS, has_endless_sound);
                ENDED.set(0);
                finish(person.body.process.address(), is_done);
                let stops = ours.finish(is_done);
                let high = &person.body.high;
                assert_eq!(if stops { 2 } else { 0 }, ENDED.get(), "{case:#b}");
                let voice = match high.get::<u32>(VOICE) {
                    0 => Voice::Silent,
                    6 => Voice::BrokenOff,
                    _ => Voice::Shouting,
                };
                let shout: usize = high.get(SHOUT);
                let theirs = Shout {
                    current: (shout != 0).then_some(FormId(shout as u32)),
                    words: u32::try_from(high.get::<i32>(WORDS)).ok(),
                    seconds: high.get(SECONDS),
                    voice,
                    has_endless_sound: high.get(IS_ENDLESS),
                };
                assert_eq!(ours, theirs, "{case:#b}");
            }
        });
    }
}
