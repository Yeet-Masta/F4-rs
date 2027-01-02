//! Shots and weapons that hum sound the same: both ask for the same sounds, and play and end them in the same order.

use std::{cell::RefCell, collections::BTreeSet};

use f4_core::random::Random;
use f4_forms::{
    FormId, Link,
    sound::{Sound, SoundMapping},
};
use f4_gameplay::armed::sounds::{Firing, Hearing, Hum, Speaker};
use f4_oracle::game::{Game, game};

use super::{
    forms::loaded,
    scene::{self, Person, chance, pick},
    stage::{Object, replaced},
};

/// One thing that was asked of whoever plays sounds.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Note {
    Prepared { sound: u32, distance: u32 },
    Played(u32),
    FadedOut(u32),
    Stopped(u32),
    Released(u32),
}

/// A player of sounds that only keeps their state. Both sides have one that gets the same.
#[derive(Clone, Debug, Default)]
struct Audio {
    next: u32,
    known: BTreeSet<u32>,
    playing: BTreeSet<u32>,
    notes: Vec<Note>,
    hearing: Hearing,
}

/// The sounds here are numbers from this one on. Those that are odd go on until somebody ends them.
const SOUNDS: u32 = 0x1000;

impl Audio {
    fn prepare(&mut self, sound: u32, distance: f32) -> Option<u32> {
        self.notes.push(Note::Prepared { sound, distance: distance.to_bits() });
        self.next += 1;
        // Some cannot be heard.
        let is_heard = !self.next.is_multiple_of(7);
        if is_heard {
            self.known.insert(self.next);
        }
        is_heard.then_some(self.next)
    }

    fn end(&mut self, voice: u32, note: Note) {
        self.notes.push(note);
        self.playing.remove(&voice);
        if note != Note::Stopped(voice) {
            self.known.remove(&voice);
        }
    }

    fn play(&mut self, voice: u32) {
        self.notes.push(Note::Played(voice));
        self.playing.insert(voice);
    }
}

impl Speaker for Audio {
    type Voice = u32;

    fn prepare(&mut self, sound: Link<Sound>, distance: f32) -> Option<u32> {
        self.prepare(sound.id.0, distance)
    }

    fn play(&mut self, voice: u32) {
        self.play(voice);
    }

    fn fade_out(&mut self, voice: u32) {
        self.end(voice, Note::FadedOut(voice));
    }

    fn stop(&mut self, voice: u32) {
        self.end(voice, Note::Stopped(voice));
    }

    fn release(&mut self, voice: u32) {
        self.end(voice, Note::Released(voice));
    }

    fn is_known(&self, voice: u32) -> bool {
        self.known.contains(&voice)
    }

    fn is_playing(&self, voice: u32) -> bool {
        self.playing.contains(&voice)
    }

    fn is_endless(&self, voice: u32) -> bool {
        !voice.is_multiple_of(3)
    }
}

thread_local! {
    static AUDIO: RefCell<Audio> = RefCell::new(Audio::default());
    static MAPPING: RefCell<SoundMapping> = RefCell::new(SoundMapping::default());
}

fn audio<R>(action: impl FnOnce(&mut Audio) -> R) -> R {
    AUDIO.with_borrow_mut(action)
}

/// The number of no sound in the game.
const NONE: u32 = u32::MAX;

/// Does something with a voice of the game, and makes its handle empty if that lets go of it.
fn with(handle: &mut u32, lets_go: bool, action: impl FnOnce(&mut Audio, u32)) -> bool {
    let voice = *handle;
    if voice == NONE {
        return false;
    }
    if lets_go {
        *handle = NONE;
    }
    audio(|audio| action(audio, voice));
    true
}

fn has(handle: &u32, question: impl FnOnce(&Audio, u32) -> bool) -> bool {
    *handle != NONE && audio(|audio| question(audio, *handle))
}

macro_rules! answers {
    ($($address:literal $name:ident($($argument:tt: $type:ty),*) $(-> $result:ty)? $body:block)*) => {
        $(extern "win64" fn $name($($argument: $type),*) $(-> $result)? $body)*

        const ANSWERS: &[(usize, *const std::ffi::c_void)] = &[$(($address, $name as *const _)),*];
    };
}

answers! {
    0x1_40fe_3da0 pace(_vats: usize, _actor: usize) -> f32 { audio(|audio| audio.hearing.pace) }
    0x1_41ac_9a70 mixer() -> usize { 0x10 }
    0x1_41ac_cf10 distance(_mixer: usize, _place: usize) -> f32 { audio(|audio| audio.hearing.distance) }
    0x1_404b_f080 goes_on(sound: usize) -> bool { sound % 2 == 1 }
    0x1_402c_b3e0 prepare_shot(to: &mut u32, sound: usize, distance: f32, _flags: u32, _weapon: usize) -> bool {
        *to = audio(|audio| audio.prepare(sound as u32, distance)).unwrap_or(NONE);
        *to != NONE
    }
    0x1_41ac_a5d0 prepare_hum(
        _mixer: usize, to: &mut u32, sound: usize, distance: f32, _flags: u32, _: usize
    ) -> bool {
        /// Where a sound has what the mixer wants of it.
        const DESCRIPTOR: usize = 0x20;
        *to = audio(|audio| audio.prepare((sound - DESCRIPTOR) as u32, distance)).unwrap_or(NONE);
        *to != NONE
    }
    0x1_41ac_8720 follow(_handle: &u32, _node: usize) -> bool { true }
    0x1_41ac_8040 play(handle: &mut u32) -> bool { with(handle, false, Audio::play) }
    0x1_41ac_8110 stop(handle: &mut u32) -> bool { with(handle, false, Speaker::stop) }
    0x1_41ac_8a60 fade_out(handle: &mut u32, milliseconds: u16) -> bool {
        assert_eq!(milliseconds, 500);
        with(handle, true, |audio, voice| audio.fade_out(voice))
    }
    0x1_41ac_88c0 release(handle: &mut u32, _: bool) -> bool {
        with(handle, true, |audio, voice| audio.release(voice))
    }
    0x1_41ac_81f0 is_known(handle: &u32) -> bool { has(handle, |audio, voice| audio.is_known(voice)) }
    0x1_41ac_8150 is_playing(handle: &u32) -> bool { has(handle, |audio, voice| audio.is_playing(voice)) }
    0x1_41ac_8250 is_endless(handle: &u32) -> u32 { u32::from(has(handle, |audio, voice| audio.is_endless(voice))) }
    0x1_40c8_d8b0 echo(_: usize) -> u32 { audio(|audio| audio.hearing.echo) }
    0x1_402d_ae30 tail(_mapping: usize, kind: u32) -> usize {
        MAPPING.with_borrow(|mapping| {
            let tail = mapping.indoor_tails.iter().find(|(other, _)| *other == kind);
            tail.and_then(|(_, sound)| *sound).map_or(0, |sound| sound.id.0 as usize)
        })
    }
    0x1_40c8_d5d0 is_outdoors() -> bool { audio(|audio| audio.hearing.is_outdoors) }
    0x1_4124_e7f0 camera_is(_camera: usize, _state: u32) -> bool { false }
}

extern "win64" fn get_model(_actor: usize) -> usize {
    static MODEL: std::sync::LazyLock<usize> = std::sync::LazyLock::new(|| scene::leaked(0x200));
    *MODEL
}

fn any_sound(random: &mut Random) -> Option<Link<Sound>> {
    (!chance(random, 4)).then(|| Link::new(FormId(SOUNDS + random.below(6))))
}

fn any_mapping(random: &mut Random) -> SoundMapping {
    SoundMapping {
        keywords: Vec::new(),
        sound: any_sound(random),
        outdoor_tail: any_sound(random),
        indoor_tails: vec![(1, any_sound(random)), (2, any_sound(random))],
        vats_sound: any_sound(random),
        vats_threshold: 0.3,
    }
}

fn address<T>(link: Option<Link<T>>) -> usize {
    link.map_or(0, |link| link.id.0 as usize)
}

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
#[expect(clippy::too_many_lines, reason = "most of it sets up what the game reads")]
fn weapons_sound_the_same() {
    /// `EquippedWeaponData::PlayFireSounds`, `StopLoopingFireSounds` and `ReleaseSounds`.
    const SHOOT: usize = 0x1_40e6_f3c0;
    const STOP: usize = 0x1_40e6_f5d0;
    const RELEASE: usize = 0x1_40e6_f680;
    /// `ActorSounds::PlayWeaponIdleSound` and `RefreshWeaponIdleSound`.
    const HUM: usize = 0x1_40d6_df70;
    const RENEW: usize = 0x1_40d6_e1a0;
    /// Where what is kept of a weapon has its voices, and its sounds.
    const VOICES: usize = 0x70;
    const SOUNDS_OF_WEAPON: usize = 0x98;
    const HELD_FUNCTIONS: usize = 0x1_42d4_2758;
    /// Where sounds of a weapon have those for shots, outdoors and in V.A.T.S.
    const SHOT: usize = 0x80;
    const OUTDOORS: usize = 0x88;
    const VATS: usize = 0x90;
    const THRESHOLD: usize = 0x98;
    /// How fast the time goes for all.
    const PACE: usize = 0x1_4384_57d4;
    const NO_VOICE: usize = 0x1_4384_1aa8;

    let mut game = game();
    let forms = loaded(&mut game);
    let game = &mut *game;
    let functions: *const Game = game;
    let mut random = Random::new(13);
    let mut counts = [0; 5];
    // SAFETY: as for drawing. The two numbers are the game's own.
    unsafe {
        *game.global::<f32>(PACE) = 1.0;
        *game.global::<u64>(NO_VOICE) = u64::from(NONE);
        replaced(game, ANSWERS, || {
            let game = &*functions;
            for round in 0..super::rounds(1500) {
                let mut person = Person::new(forms, game, 1, &mut random);
                let is_player = chance(&mut random, 3);
                if is_player {
                    person.become_player(game);
                }
                person.body.functions[0x460 / 8] = get_model as *const _;
                let mapping = any_mapping(&mut random);
                let mut theirs = Object::new(0xa0);
                theirs.set(SHOT, address(mapping.sound));
                theirs.set(OUTDOORS, address(mapping.outdoor_tail));
                theirs.set(VATS, address(mapping.vats_sound));
                theirs.set(THRESHOLD, mapping.vats_threshold);
                MAPPING.set(mapping.clone());
                let weapon = person.held[0].instance(forms);
                let index = person.held[0].index.0;
                let hum_sound = person.held[0].hum;
                let data = &mut person.held[0].data;
                data.set(0, HELD_FUNCTIONS);
                data.set(SOUNDS_OF_WEAPON, theirs.address());
                data.set(VOICES, [u64::from(NONE); 5]);
                let (actor, data) = (person.body.address(), person.held[0].data.address());

                let mut ours = Audio::default();
                let (mut firing, mut hum) = (Firing::default(), Hum::default());
                AUDIO.set(Audio::default());
                for step in 0..30 {
                    let hearing = Hearing {
                        distance: random.between(0.0, 5000.0),
                        pace: pick(&[1.0, 0.3, 0.1, f32::NAN], &mut random),
                        echo: random.below(3),
                        is_outdoors: chance(&mut random, 2),
                    };
                    // Sounds end by themselves now and then, and some are forgotten.
                    let (ends, is_forgotten) = (random.below(4), chance(&mut random, 3));
                    let pass = |audio: &mut Audio| {
                        audio.hearing = hearing;
                        audio.notes.clear();
                        if ends == 0 {
                            audio.playing.clear();
                            if is_forgotten {
                                audio.known.clear();
                            }
                        }
                    };
                    pass(&mut ours);
                    audio(pass);
                    let distance = if is_player { 0.0 } else { hearing.distance };
                    let heard = Hearing { distance, ..hearing };
                    let what = random.below(8);
                    match what {
                        0 => {
                            game.function::<unsafe extern "win64" fn(usize)>(STOP)(data);
                            firing.stop(&mut ours);
                        }
                        1 => {
                            let at_once = chance(&mut random, 2);
                            game.function::<unsafe extern "win64" fn(usize, bool)>(RELEASE)(data, at_once);
                            hum.stop(at_once, &mut ours);
                        }
                        2 => {
                            type Hum = unsafe extern "win64" fn(usize, u32, usize);
                            let sound = Link::new(FormId(SOUNDS + random.below(6)));
                            game.function::<Hum>(HUM)(actor, index, sound.id.0 as usize);
                            hum.start(sound, distance, &mut ours);
                        }
                        3 => {
                            type Renew = unsafe extern "win64" fn(usize, &[usize; 2], u32);
                            game.function::<Renew>(RENEW)(actor, &weapon, index);
                            hum.renew(hum_sound, distance, &mut ours);
                        }
                        _ => {
                            type Shoot = unsafe extern "win64" fn(usize, usize, &[usize; 2]);
                            game.function::<Shoot>(SHOOT)(data, actor, &weapon);
                            let goes_on = |sound: Link<Sound>| sound.id.0 % 2 == 1;
                            firing.play(&mapping, &heard, goes_on, &mut ours);
                        }
                    }
                    let theirs = audio(|audio| audio.notes.clone());
                    assert_eq!(ours.notes, theirs, "round {round}, step {step}: {what} {mapping:?} {heard:?}");
                    for note in theirs {
                        let kind = match note {
                            Note::Prepared { .. } => 0,
                            Note::Played(_) => 1,
                            Note::FadedOut(_) => 2,
                            Note::Stopped(_) => 3,
                            Note::Released(_) => 4,
                        };
                        counts[kind] += 1;
                    }
                }
            }
        });
    }
    assert!(counts.iter().all(|&count| count > 100), "{counts:?}");
}
