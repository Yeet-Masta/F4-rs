//! How sounds are mixed, compared with the game's own functions and with the parts of `XAudio2` that are linked into it.

use std::{
    env,
    ffi::c_void,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::Duration,
};

use f4_audio::{
    Categories, Clip, Listener, Mixer, Place, Repeat, Route, Samples, SoundKey, Speakers, Start,
    category::Scope,
    effect::{Effect, Frame},
    fade::{AttenuationFade, VolumeFade},
    falloff::Falloff,
    loudness,
    matrix::mix,
    reverb::{Echo, Room},
    space::{brightness, directions, doppler},
    speakers::Matrix,
};
use f4_core::random::Random;
use f4_formats::{
    archive::{Archive, Entry},
    plugin::{Record, Tag},
    sound::{Coding, Sound},
};
use f4_forms::{
    Form, FormType, Link,
    acoustics::{self, EffectChain, SoundEffect, SoundSnapshot},
    form::FormId,
    load_order::{Plugin, Slot},
    record::Origin,
    sound::{SoundCategory, SoundOutput},
};
use f4_oracle::{
    data::{each, folder, path_of},
    game::{self, Game},
    records::GameForm,
};
use glam::Vec3;

/// The game, with a function of the C runtime that only its sounds use.
fn game() -> MutexGuard<'static, Game> {
    /// Where the game has the address of `log10f`.
    const LOG10F: usize = 0x1_42c1_7cd0;
    unsafe extern "win64" fn log10f(number: f32) -> f32 {
        number.log10()
    }
    let game = game::game();
    // SAFETY: the signature is that of the C runtime, and no other thread runs the game's code.
    unsafe { *game.global::<*const c_void>(LOG10F) = log10f as *const c_void };
    game
}

/// Reads a record as both do.
fn both<T: FormType>(game: &Game, fields: &[(&[u8; 4], Vec<u8>)]) -> (T, GameForm) {
    let field = |(tag, value): &(&[u8; 4], Vec<u8>)| [&tag[..], &(value.len() as u16).to_le_bytes(), value].concat();
    let data: Vec<u8> = fields.iter().flat_map(field).collect();
    let plugin = Plugin {
        name: String::new(),
        header: f4_formats::plugin::Header::default(),
        slot: Slot::Normal(0),
        masters: vec![Slot::Normal(0)],
    };
    let record = Record::new(T::TAG, 0x800, 131, &data);
    let (form, unread): (Form<T>, Vec<Tag>) =
        Form::read(&record, Origin { plugin: &plugin, texts: None }, None).unwrap();
    assert!(unread.is_empty(), "{unread:?}");
    (form.data, game.load_form(T::TAG, 131, &data))
}

/// The little-endian bytes of some numbers.
fn bytes<const SIZE: usize>(numbers: impl IntoIterator<Item = [u8; SIZE]>) -> Vec<u8> {
    numbers.into_iter().flatten().collect()
}

fn floats(numbers: &[f32]) -> Vec<u8> {
    bytes(numbers.iter().map(|number| number.to_le_bytes()))
}

fn percent(random: &mut Random) -> u8 {
    random.below(101) as u8
}

#[track_caller]
fn assert_same_bits(ours: &[f32], theirs: &[f32]) {
    let is_same = |(ours, theirs): (&f32, &f32)| ours.to_bits() == theirs.to_bits() || ours == theirs;
    assert!(ours.len() == theirs.len() && ours.iter().zip(theirs).all(is_same), "{ours:?}, not {theirs:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn volumes_and_decibels_are_the_same() {
    type OfNumber<R> = unsafe extern "win64" fn(f32) -> R;
    let game = game();
    // SAFETY: all of them take a number and give one, and use nothing else.
    let (attenuation, decibels, to_volume, to_slider) = unsafe {
        (
            game.function::<OfNumber<i16>>(0x1_41ae_df70),
            game.function::<OfNumber<f32>>(0x1_41ae_dfd0),
            game.function::<OfNumber<f32>>(0x1_41ae_e030),
            game.function::<OfNumber<f32>>(0x1_41ae_e060),
        )
    };
    let mut random = Random::new(1);
    let special = [0.0, 1.0, 1e-5, 9e-6, 1.1, -1.0, f32::INFINITY, f32::MIN_POSITIVE];
    let others: Vec<f32> = (0..20_000).map(|index| random.unit().powi(1 + index % 6) * 1.1).collect();
    for volume in special.into_iter().chain(others) {
        // SAFETY: as above.
        unsafe {
            assert_eq!(loudness::attenuation_of(volume) as i16, -attenuation(volume), "{volume}");
            let (level, place) = (volume.min(2.0) * 100.0 - 100.0, volume.clamp(0.0, 1.0));
            assert_same_bits(&[loudness::volume_of_decibels(level)], &[decibels(level)]);
            assert_same_bits(&[loudness::volume_of_slider(place)], &[to_volume(place)]);
            assert_same_bits(&[loudness::slider_of_volume(place)], &[to_slider(place)]);
        }
    }
}

/// A message that lets one sound fade.
#[repr(C)]
struct FadeMessage {
    attenuations: [u16; 2],
    _others: [u32; 3],
    start: u64,
    end: u64,
}

/// The places of `VolumeFadeDesc`.
#[repr(C)]
#[derive(Default)]
struct GameFade {
    _references: u64,
    elapsed: u64,
    numbers: [u32; 6],
}

#[test]
#[ignore = "needs the game's executable"]
fn fades_are_the_same() {
    type Construct = unsafe extern "win64" fn(*mut GameFade, f32, f32, u16, u16, u16, f32) -> *mut GameFade;
    let game = game();
    // SAFETY: these are the signatures of the constructor and the three functions.
    let (construct, volume, attenuation, of_message) = unsafe {
        (
            game.function::<Construct>(0x1_41ad_d4c0),
            game.function::<unsafe extern "win64" fn(*const GameFade) -> f32>(0x1_41ae_1ee0),
            game.function::<unsafe extern "win64" fn(*const [f32; 5]) -> i64>(0x1_41ae_1ea0),
            game.function::<unsafe extern "win64" fn(*const *const FadeMessage, u64) -> i64>(0x1_41ae_41d0),
        )
    };
    let ms = |time: u16| Duration::from_millis(time.into());
    let mut random = Random::new(2);
    for _ in 0..20_000 {
        let [from, to, back] = std::array::from_fn(|_| random.unit());
        let [duration, stay, returning, elapsed] = std::array::from_fn(|_| random.below(12) as u16 * 10);
        let mut theirs = GameFade::default();
        let mut ours = VolumeFade::new(from, to, ms(duration));
        if stay > 0 {
            ours = ours.and_back(ms(stay), ms(returning), back);
        }
        ours.advance(ms(elapsed * 3));
        // SAFETY: the object has all that the game's functions use of it.
        let theirs = unsafe {
            construct(&raw mut theirs, from, to, duration, stay, returning, back);
            theirs.elapsed = u64::from(elapsed) * 3;
            volume(&raw const theirs)
        };
        assert_same_bits(&[ours.volume()], &[theirs]);

        let [from, to] = std::array::from_fn(|_| random.below(10_001) as u16);
        let mut ours = AttenuationFade::new(from, to, ms(duration));
        ours.advance(ms(elapsed));
        // `CategoryFadeDesc` has these numbers behind its count of references.
        let theirs = [0.0, from.into(), to.into(), elapsed.into(), duration.into()];
        // SAFETY: as above.
        assert_eq!(i64::from(ours.attenuation()), unsafe { attenuation(&raw const theirs) });
        // The game takes a message away when its time is over.
        if elapsed < duration {
            let message = FadeMessage { attenuations: [from, to], _others: [0; 3], start: 0, end: duration.into() };
            // SAFETY: as above.
            let theirs = unsafe { of_message(&(&raw const message), elapsed.into()) };
            assert_eq!(i64::from(ours.attenuation()), theirs);
        }
    }
}

/// An output with everything that a file can say, except effects.
fn output_fields(random: &mut Random, mode: u32) -> Vec<(&'static [u8; 4], Vec<u8>)> {
    let fades = {
        let mut places = [0.0; 4].map(|_| random.below(10_000) as f32);
        places.sort_by(f32::total_cmp);
        match random.below(3) {
            // Most of the game's sounds do not fade in, and some fade out from where they have faded in.
            0 => places[1] = 0.0,
            1 => places[2] = places[1],
            _ => {}
        }
        if places[1] == 0.0 {
            places[0] = 0.0;
        }
        floats(&places)
    };
    let mut curves: [u8; 8] = std::array::from_fn(|_| percent(random));
    if random.below(4) > 0 {
        curves[7] = 0;
    }
    let speakers = (0..24).map(|_| percent(random)).collect();
    vec![
        (b"NAM1", vec![SoundOutput::DEPENDS_ON_DISTANCE as u8, 0, 0, percent(random)]),
        (b"MNAM", mode.to_le_bytes().into()),
        (b"VNAM", (random.below(2000) as u16).to_le_bytes().into()),
        (b"ONAM", speakers),
        (b"ATTN", [fades, curves.into()].concat()),
    ]
}

#[test]
#[ignore = "needs the game's executable"]
fn sounds_get_quieter_with_the_same_distance() {
    let game = game();
    let mut random = Random::new(3);
    // SAFETY: both are methods of the numbers for how loud a sound is far away.
    let (volume, reach) = unsafe {
        (
            game.function::<unsafe extern "win64" fn(usize, f32) -> f32>(0x1_404c_05d0),
            game.function::<unsafe extern "win64" fn(usize) -> f32>(0x1_404c_0220),
        )
    };
    for _ in 0..500 {
        let (ours, theirs) = both::<SoundOutput>(&game, &output_fields(&mut random, 0));
        let curve = ours.distance.unwrap();
        let falloff = Falloff::new(&curve);
        // SAFETY: an output has the address of these numbers here.
        let theirs = unsafe { theirs.get::<usize>(0x28) };
        let borders = [curve.fade_in, curve.fade_out].into_iter().flatten().flat_map(|at| [at, at + 1.0]);
        let others = [0.0; 40].map(|_| random.between(0.0, 12_000.0));
        for distance in borders.chain(others) {
            // SAFETY: as above.
            unsafe {
                assert_same_bits(&[falloff.reach()], &[reach(theirs)]);
                // The original also takes the last volume where it does not fade out any more.
                assert_same_bits(&[falloff.volume_at(distance)], &[volume(theirs, distance)]);
            }
        }
    }
}

/// The masks that Windows has for the loudspeakers.
const SPEAKERS: [(Speakers, u32); 5] = [
    (Speakers::Mono, 0x4),
    (Speakers::Stereo, 0x3),
    (Speakers::Quad, 0x33),
    (Speakers::FivePointOne, 0x60f),
    (Speakers::SevenPointOne, 0x63f),
];

#[test]
#[ignore = "needs the game's executable"]
fn eight_volumes_fit_the_same_on_fewer_loudspeakers() {
    let game = game();
    // SAFETY: it takes eight volumes, the mask, and room for as many volumes as there are loudspeakers.
    let fit = unsafe { game.function::<unsafe extern "win64" fn(*const [f32; 8], u32, *mut [f32; 8])>(0x1_41af_dc60) };
    let theirs = |levels: &[f32; 8], mask| {
        let mut theirs = [0.0; 8];
        // SAFETY: as above.
        unsafe { fit(levels, mask, &raw mut theirs) };
        theirs
    };
    let mut random = Random::new(4);
    for (speakers, mask) in SPEAKERS {
        for index in 0..1000 {
            let mut levels = [0.0; 8].map(|_| random.unit());
            if index % 3 == 0 {
                levels[..2].fill(0.0);
            }
            assert_same_bits(&speakers.fit(levels), &theirs(&levels, mask));
        }
        // What is used if nothing says how loud each one is: for mono, and for left and right.
        let [mono, left, right] = [0x1_42e0_9e50, 0x1_42e0_9e70, 0x1_42e0_9e90].map(|address| {
            // SAFETY: the game has eight numbers at each of these addresses.
            theirs(unsafe { &*game.global::<[f32; 8]>(address) }, mask)
        });
        assert_eq!(speakers.usual(1), [mono, [0.0; 8]]);
        assert_eq!(speakers.usual(2), [left, right]);
    }
}

/// `OAPIPELINE::SMatrixMixParameters`.
#[repr(C, packed(4))]
struct MixParameters {
    from: *const f32,
    to: *mut f32,
    volumes: *const f32,
    steps: *const f32,
    format: i32,
    samples: u64,
    channels: u64,
    speakers: u64,
    adds: i32,
    is_single: i32,
}

/// `XAudio2` has one function for all numbers of channels, and faster ones for some. Those add up the steps of the
/// volume, which gives other last bits.
#[test]
#[ignore = "needs the game's executable"]
fn samples_are_mixed_as_by_xaudio2() {
    type Mix = unsafe extern "win64" fn(*const MixParameters);
    type Choose = unsafe extern "win64" fn(i32, u64, u64, u32) -> Option<Mix>;
    const FLOATS: i32 = 7;
    const FRAMES: usize = 480;
    /// The steps of a block add up to an error of this at most, with volumes and samples up to 1.
    const TOLERANCE: f32 = 2e-5;

    let game = game();
    // SAFETY: the signatures are those of the library.
    let (general, choose) = unsafe { (game.function::<Mix>(0x1_41b0_937c), game.function::<Choose>(0x1_41b0_9a54)) };
    let mut random = Random::new(5);
    for round in 0..200 {
        let (speakers, _) = SPEAKERS[round % SPEAKERS.len()];
        let speakers = speakers.count();
        let channels = 1 + round / SPEAKERS.len() % 2;
        let changes = round % 4 < 2;
        let mut matrix = || -> Matrix {
            let mut matrix = Matrix::default();
            for channel in &mut matrix[..channels] {
                channel[..speakers].fill_with(|| random.unit());
            }
            matrix
        };
        let from = matrix();
        let to = if changes { matrix() } else { from };
        let mut frames = vec![[0.0; 2]; FRAMES];
        for frame in &mut frames {
            frame[..channels].fill_with(|| random.signed_unit());
        }
        let before: Vec<f32> = (0..FRAMES * speakers).map(|_| random.signed_unit()).collect();

        let mut ours = before.clone();
        mix(&frames, &from, &to, speakers, &mut ours);

        let samples: Vec<f32> = frames.iter().flat_map(|frame| &frame[..channels]).copied().collect();
        // The library has the volumes of all channels for one loudspeaker together.
        let places = || (0..speakers).flat_map(|speaker| (0..channels).map(move |channel| (channel, speaker)));
        let volumes: Vec<f32> = places().map(|(channel, speaker)| from[channel][speaker]).collect();
        let steps: Vec<f32> = places()
            .map(|(channel, speaker)| (to[channel][speaker] - from[channel][speaker]) / FRAMES as f32)
            .collect();
        let mixed_by = |function: Mix| {
            let mut mixed = before.clone();
            let parameters = MixParameters {
                from: samples.as_ptr(),
                to: mixed.as_mut_ptr(),
                volumes: volumes.as_ptr(),
                steps: if changes { steps.as_ptr() } else { std::ptr::null() },
                format: FLOATS,
                samples: samples.len() as u64,
                channels: channels as u64,
                speakers: speakers as u64,
                adds: 1,
                is_single: 0,
            };
            // SAFETY: all lists are as long as the numbers say.
            unsafe { function(&raw const parameters) };
            mixed
        };
        assert_same_bits(&ours, &mixed_by(general));
        // SAFETY: it only compares its arguments.
        let chosen = unsafe { choose(FLOATS, channels as u64, speakers as u64, 0) }.unwrap();
        for (ours, theirs) in ours.iter().zip(mixed_by(chosen)) {
            assert!((ours - theirs).abs() <= TOLERANCE, "{ours}, not {theirs}");
        }
    }
}

/// Samples of other kinds become numbers from -1 to 1 before they are mixed.
#[test]
#[ignore = "needs the game's executable"]
fn samples_of_each_size_mean_the_same() {
    type Convert = unsafe extern "win64" fn(*const u8) -> f32;
    let game = game();
    let mut random = Random::new(11);
    for (bits, address) in [(8, 0x1_41b0_58f0), (16, 0x1_41b0_58e0), (24, 0x1_41b0_5880), (32, 0x1_41b0_5830)] {
        // SAFETY: all of them take the address of a sample.
        let convert = unsafe { game.function::<Convert>(address) };
        let size = bits / 8;
        let mut data = [[0; 4], [0xff; 4], [0, 0, 0, 0x80], [0xff, 0xff, 0xff, 0x7f]].as_flattened().to_vec();
        data.extend((0..size * 1000).map(|_| random.number() as u8));
        data.truncate(data.len() / size * size);
        let sound = Sound {
            coding: Coding::Plain(bits as u16),
            channels: 1,
            rate: 48_000,
            bytes_per_second: 48_000 * size as u32,
            block: size as u16,
            repeat: None,
            marks: Vec::new(),
            data: &data,
        };
        // SAFETY: there are as many bytes as the function reads.
        let theirs: Vec<f32> = data.chunks(size).map(|sample| unsafe { convert(sample.as_ptr()) }).collect();
        assert_same_bits(&Samples::decode(&sound).unwrap().channels()[0], &theirs);
    }
}

/// `XAPO_PROCESS_BUFFER_PARAMETERS`.
#[repr(C)]
struct EffectBuffer {
    samples: *mut f32,
    is_valid: u32,
    count: u32,
}

/// One of the game's own effects for `XAudio2`, which the game has constructed.
struct GameEffect {
    /// The effect for echoes has room for its samples in itself.
    object: Box<[u64; 0x1400]>,
    apply: unsafe extern "win64" fn(*mut u64, u32, *const EffectBuffer, u32, *const EffectBuffer, i32),
}

impl GameEffect {
    /// Lets the game construct an effect and give it its numbers, as it does for a sound with these channels.
    fn new(game: &Game, effect: &SoundEffect, parameters: usize, channels: usize) -> Self {
        let (construct, set, apply) = match effect {
            SoundEffect::Overdrive { .. } => (0x1_41b0_4080, 0x1_41b0_4690, 0x1_41b0_4da0),
            SoundEffect::Filter { .. } => (0x1_41b0_40e0, 0x1_41b0_46e0, 0x1_41b0_5090),
            SoundEffect::Delay { .. } => (0x1_41b0_4020, 0x1_41b0_4670, 0x1_41b0_4af0),
        };
        let mut object = Box::new([0_u64; 0x1400]);
        let address = object.as_mut_ptr();
        // SAFETY: the object has room for the largest effect, and the signatures are those of the functions.
        let apply = unsafe {
            game.function::<unsafe extern "win64" fn(*mut u64) -> *mut u64>(construct)(address);
            game.function::<unsafe extern "win64" fn(*mut u64, usize)>(set)(address, parameters);
            game.function(apply)
        };
        // What the effects do when `XAudio2` tells them the format, before they call the library.
        let at = |offset: usize| address.wrapping_byte_add(offset);
        // SAFETY: these are the places that the effects have for these numbers.
        unsafe {
            match effect {
                SoundEffect::Overdrive { .. } => at(0x30).cast::<u32>().write(channels as u32),
                SoundEffect::Filter { frequency, .. } => {
                    at(0x7c).cast::<u32>().write(channels as u32);
                    let set_frequency: unsafe extern "win64" fn(*mut u64, f32, f32) = game.function(0x1_41b0_57d0);
                    set_frequency(address, *frequency, 48_000.0);
                }
                SoundEffect::Delay { delay, .. } => {
                    at(0x964c).cast::<u32>().write(channels as u32);
                    let end = at(0x30).cast::<f32>().add(channels * *delay as usize * 48);
                    at(0x9630).cast::<*mut f32>().write(end);
                }
            }
        }
        Self { object, apply }
    }

    fn apply(&mut self, samples: &mut [f32], channels: usize) {
        let buffer =
            EffectBuffer { samples: samples.as_mut_ptr(), is_valid: 1, count: (samples.len() / channels) as u32 };
        // SAFETY: the effect changes the samples in their place, and has all numbers that it needs.
        unsafe { (self.apply)(self.object.as_mut_ptr(), 1, &raw const buffer, 1, &raw const buffer, 1) };
    }
}

/// The record of a chain with one effect.
fn effect_fields(effect: &SoundEffect) -> Vec<(&'static [u8; 4], Vec<u8>)> {
    let (kind, numbers): (u32, [u32; 4]) = match *effect {
        SoundEffect::Overdrive { gain_before, gain_after, low_threshold, high_threshold } => {
            (0x8648_04be, [gain_before, gain_after, high_threshold, low_threshold].map(f32::to_bits))
        }
        SoundEffect::Filter { frequency, sharpness, mode } => {
            (0xef57_5f7f, [frequency.to_bits(), sharpness.to_bits(), mode, 0])
        }
        SoundEffect::Delay { wet, feedback, delay } => (0x1883_7b4f, [wet.to_bits(), feedback.to_bits(), delay, 0]),
    };
    let count = if matches!(effect, SoundEffect::Overdrive { .. }) { 4 } else { 3 };
    let numbers = [1].into_iter().chain(numbers.into_iter().take(count)).map(u32::to_le_bytes);
    vec![(b"KNAM", kind.to_le_bytes().into()), (b"DNAM", bytes(numbers))]
}

#[test]
#[ignore = "needs the game's executable"]
fn effects_change_samples_as_the_game_does() {
    let game = game();
    let mut random = Random::new(6);
    for round in 0..600 {
        let channels = 1 + round % 2;
        let effect = match round % 3 {
            0 => {
                let low_threshold = random.between(0.0625, 0.5);
                SoundEffect::Overdrive {
                    gain_before: random.between(0.1, 4.0),
                    gain_after: random.between(0.1, 2.0),
                    low_threshold,
                    high_threshold: low_threshold + random.between(0.0625, 0.5),
                }
            }
            1 => SoundEffect::Filter {
                frequency: random.between(20.0, 7000.0),
                sharpness: random.between(0.5, 4.0),
                mode: random.below(4),
            },
            _ => SoundEffect::Delay {
                wet: random.between(0.0, 1.0),
                feedback: random.between(0.0, 0.9),
                delay: 1 + random.below(99),
            },
        };
        let (chain, form) = both::<EffectChain>(&game, &effect_fields(&effect));
        assert_eq!(chain.effects, [effect]);
        // SAFETY: the form has a list of the addresses of its effects here.
        let parameters = unsafe { form.array::<usize>(0x28) }[0];
        let mut theirs = GameEffect::new(&game, &effect, parameters, channels);
        let mut ours = Effect::new(&effect, channels);
        // More than the longest echo takes, so that it comes back changed.
        for _ in 0..12 {
            let mut frames: Vec<Frame> = vec![[0.0; 2]; 480];
            frames.iter_mut().for_each(|frame| frame[..channels].fill_with(|| random.signed_unit()));
            let mut samples: Vec<f32> = frames.iter().flat_map(|frame| &frame[..channels]).copied().collect();
            ours.apply(&mut frames);
            theirs.apply(&mut samples, channels);
            let ours: Vec<f32> = frames.iter().flat_map(|frame| &frame[..channels]).copied().collect();
            assert_same_bits(&ours, &samples);
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn an_echo_has_the_same_numbers() {
    /// The graph of `XAudio2` objects, of which only the numbers of the echoes are used.
    type Graph = [u32; 0x138 / 4];
    /// Where the graph has the numbers that the second echo goes to.
    const TARGET: usize = (0x4c + 0x88) / 4;

    let game = game();
    // SAFETY: these are the signatures of the two functions.
    let (take_over, convert) = unsafe {
        (
            game.function::<unsafe extern "win64" fn(*mut Graph, u8, usize, u64)>(0x1_41af_3040),
            game.function::<unsafe extern "win64" fn(*const u32, *mut [u8; 52])>(0x1_41af_4560),
        )
    };
    let mut random = Random::new(7);
    for _ in 0..5000 {
        let mut numbers = [0_u8; 14];
        numbers[..2].copy_from_slice(&(100 + random.below(19_901) as u16).to_le_bytes());
        numbers[2..4].copy_from_slice(&(20 + random.below(19_981) as u16).to_le_bytes());
        numbers[4..8].fill_with(|| random.number() as u8);
        numbers[8] = 1 + random.below(200) as u8;
        numbers[9..11].fill_with(|| random.number() as u8);
        numbers[11..13].fill_with(|| percent(&mut random));
        let (ours, form) = both::<acoustics::Reverb>(&game, &[(b"DATA", numbers.into())]);
        let ours = Echo::from(&Room::from(&ours));

        let mut graph: Graph = [0; _];
        let mut native = [0_u8; 52];
        // SAFETY: the graph is as large as the original's, and the form has the object that the function wants here.
        unsafe {
            take_over(&raw mut graph, 1, form.address + 0x20, 0);
            convert(graph[TARGET..].as_ptr(), &raw mut native);
        }
        let float = |offset: usize| f32::from_le_bytes(*native[offset..].first_chunk().unwrap());
        // The places are those of `XAUDIO2FX_REVERB_PARAMETERS`.
        let theirs = Echo {
            reflection_delay: u32::from_le_bytes(*native[4..].first_chunk().unwrap()),
            reverb_delay: native[8],
            diffusion: native[14],
            low_decay: native[16],
            high_decay: native[18],
            high_frequency: float(20),
            level: float(24),
            high_level: float(28),
            reflections: float(32),
            reverb: float(36),
            decay_time: float(40),
            density: float(44),
        };
        assert_eq!(ours, theirs, "{numbers:?}");
    }
}

/// Methods that a category has for everything that plays, at this place in the form.
const CATEGORY: usize = 0x30;

#[test]
#[ignore = "needs the game's executable"]
fn categories_have_the_same_volumes_and_speeds() {
    type Get<R> = unsafe extern "win64" fn(usize) -> R;
    let game = game();
    // SAFETY: these are the signatures of these methods.
    let (volume, attenuation, speed, least_speed, is_paused, set_volume, set_speed, set_fade, set_paused, set_muted) = unsafe {
        (
            game.function::<Get<f32>>(0x1_404b_d570),
            game.function::<unsafe extern "win64" fn(usize, u32) -> u16>(0x1_404b_d670),
            game.function::<Get<f32>>(0x1_404b_d630),
            game.function::<Get<f32>>(0x1_404b_d860),
            game.function::<Get<bool>>(0x1_404b_d770),
            game.function::<unsafe extern "win64" fn(usize, f32)>(0x1_404b_d5f0),
            game.function::<unsafe extern "win64" fn(usize, f32)>(0x1_404b_d660),
            game.function::<unsafe extern "win64" fn(usize, u32, u16)>(0x1_404b_d750),
            game.function::<unsafe extern "win64" fn(usize, bool, bool)>(0x1_404b_d7f0),
            game.function::<unsafe extern "win64" fn(usize, bool, bool)>(0x1_404b_d830),
        )
    };
    const ALL_REASONS: u32 = 6;
    let mut random = Random::new(8);
    for _ in 0..1000 {
        // Each one is a part of one before, and has its control there too.
        let mut ours = Vec::new();
        let mut theirs: Vec<usize> = Vec::new();
        for index in 0..5_u32 {
            let before = |random: &mut Random| random.below(index + 1);
            let (parent, slider) = (before(&mut random), before(&mut random));
            let number = |random: &mut Random| (random.number() as u16).to_le_bytes().to_vec();
            let fields = [
                (b"PNAM", parent.to_le_bytes().into()),
                (b"ONAM", slider.to_le_bytes().into()),
                (b"VNAM", number(&mut random)),
                (b"CNAM", floats(&[random.unit()])),
                (b"MNAM", floats(&[random.unit() * 0.5])),
            ];
            let (category, form) = both::<SoundCategory>(&game, &fields);
            for (offset, link) in [(0x38, parent), (0x40, slider)] {
                let address = link.checked_sub(1).map_or(0, |link| theirs[link as usize]);
                // SAFETY: the form has its parent and the category with its control here, as addresses once all are
                // loaded.
                unsafe { ((form.address + offset) as *mut usize).write(address) };
            }
            theirs.push(form.address);
            ours.push((Link::new(FormId(index + 1)), category));
        }
        let links: Vec<Link<SoundCategory>> = ours.iter().map(|(link, _)| *link).collect();
        let mut categories = Categories::new(ours.iter().map(|(link, category)| (*link, category)));

        let compression = random.unit();
        categories.compress(compression);
        let snapshot = SoundSnapshot {
            volumes: links.iter().map(|&link| (Some(link), random.unit())).collect(),
            ..SoundSnapshot::default()
        };
        categories.snap_to(Some(&snapshot), Duration::ZERO);
        for ((&link, &form), (_, category)) in links.iter().zip(&theirs).zip(&ours) {
            // SAFETY: the form has these two factors here, which other parts of the game work out in this way.
            unsafe {
                let [snapshot_volume, compressed] = [0x4c, 0x50].map(|offset| (form + offset) as *mut f32);
                *snapshot_volume = snapshot.volumes.iter().find(|(other, _)| *other == Some(link)).unwrap().1;
                *compressed = (category.compressed_volume - 1.0) * compression + 1.0;
            }
            let this = form + CATEGORY;
            let (new_volume, new_speed) = (random.unit(), random.between(0.25, 2.0));
            categories.set_volume(link, new_volume);
            categories.set_speed(link, new_speed);
            // SAFETY: the signatures are right, and the form is a category.
            unsafe {
                set_volume(this, new_volume);
                set_speed(this, new_speed);
            }
            for (index, scope) in [Scope::Alone, Scope::WithParts].into_iter().enumerate() {
                let index = index as u32 * 3;
                let attenuation = random.below(1500) as u16;
                categories.fade_to(link, scope, attenuation, Duration::ZERO);
                // SAFETY: as above.
                unsafe { set_fade(this, index, attenuation) };
                if random.below(8) == 0 {
                    categories.pause(link, scope, Duration::ZERO);
                    // SAFETY: as above.
                    unsafe { set_paused(this, true, scope == Scope::Alone) };
                }
                if random.below(8) == 0 {
                    categories.mute(link, scope, Duration::ZERO);
                    // SAFETY: as above.
                    unsafe { set_muted(this, true, scope == Scope::Alone) };
                }
            }
        }
        for (&link, &form) in links.iter().zip(&theirs) {
            let this = form + CATEGORY;
            // SAFETY: as above.
            unsafe {
                assert_same_bits(&[categories.volume(link)], &[volume(this)]);
                assert_same_bits(&[categories.speed(link)], &[speed(this).max(least_speed(this))]);
                assert_eq!(categories.attenuation(link), attenuation(this, ALL_REASONS));
                assert_eq!(categories.is_paused(link), is_paused(this));
            }
        }
    }
}

/// What the game told `XAudio2` about a sound.
#[derive(Clone, Debug, Default)]
struct Told {
    volume: f32,
    speed: f32,
    /// How fast the filter on the way to the loudspeakers follows.
    filter: f32,
    /// By channel and loudspeaker, and by channel and side of the echo.
    direct: Matrix,
    echo: f32,
}

static TOLD: Mutex<Option<Told>> = Mutex::new(None);

fn tell(change: impl FnOnce(&mut Told)) {
    change(TOLD.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default());
}

/// Stand-ins for the objects of `XAudio2` that sounds are sent to. Only their addresses count.
static MASTER: u64 = 0;
static ECHO: u64 = 0;

/// Stands in for `IXAudio2SourceVoice`: a table with its functions.
struct FakeVoice;

impl FakeVoice {
    fn table() -> [usize; 32] {
        unsafe extern "win64" fn nothing() -> i32 {
            0
        }
        unsafe extern "win64" fn set_filter(_: usize, _: usize, numbers: *const [f32; 3], _: u32) -> i32 {
            // SAFETY: the game passes the kind of filter, its speed and its damping.
            let [kind, speed, damping] = unsafe { *numbers };
            assert_eq!([kind, damping], [0.0, 1.0]);
            tell(|told| told.filter = speed);
            0
        }
        unsafe extern "win64" fn set_volume(_: usize, volume: f32, _: u32) -> i32 {
            tell(|told| told.volume = volume);
            0
        }
        unsafe extern "win64" fn set_speed(_: usize, speed: f32, _: u32) -> i32 {
            tell(|told| told.speed = speed);
            0
        }
        unsafe extern "win64" fn set_matrix(
            _: usize,
            to: *const u64,
            channels: u32,
            speakers: u32,
            levels: *const f32,
            _: u32,
        ) -> i32 {
            let (channels, speakers) = (channels as usize, speakers as usize);
            // SAFETY: there are as many volumes as the numbers say.
            let levels = unsafe { std::slice::from_raw_parts(levels, channels * speakers) };
            tell(|told| {
                if std::ptr::eq(to, &raw const ECHO) {
                    assert!(speakers == 2 && levels.iter().all(|level| *level == levels[0]));
                    told.echo = levels[0];
                } else {
                    told.direct = Matrix::default();
                    for (index, &level) in levels.iter().enumerate() {
                        told.direct[index % channels][index / channels] = level;
                    }
                }
            });
            0
        }

        let mut table = [nothing as *const () as usize; 32];
        table[0x50 / 8] = set_filter as *const () as usize;
        table[0x60 / 8] = set_volume as *const () as usize;
        table[0x80 / 8] = set_matrix as *const () as usize;
        table[0xd0 / 8] = set_speed as *const () as usize;
        table
    }
}

/// The front half of `X3DAUDIO_LISTENER`.
#[repr(C, packed)]
#[derive(Clone, Copy)]
struct Ears {
    front: [f32; 3],
    top: [f32; 3],
    position: [f32; 3],
    velocity: [f32; 3],
}

/// `X3DAUDIO_EMITTER`.
#[repr(C, packed)]
struct Emitter {
    cone: *const c_void,
    front: [f32; 3],
    top: [f32; 3],
    position: [f32; 3],
    velocity: [f32; 3],
    inner_radius: f32,
    inner_radius_angle: f32,
    channels: u32,
    channel_radius: f32,
    channel_angles: *const f32,
    volume_curve: *const (*const [f32; 2], u32),
    other_curves: [*const c_void; 4],
    curve_scale: f32,
    doppler_scale: f32,
}

/// `X3DAUDIO_DSP_SETTINGS`, as far as the game uses it.
#[repr(C, packed)]
struct Settings {
    matrix: *mut f32,
    delays: *mut f32,
    channels: u32,
    speakers: u32,
    filter: f32,
    echo_filter: f32,
    echo: f32,
    doppler: f32,
}

/// What `X3DAudio` is told at the start, in game units in a second.
const SPEED_OF_SOUND: f32 = 10_000.0;

/// What `X3DAudio` does when the speakers are these.
static LAYOUT: Mutex<Speakers> = Mutex::new(Speakers::Stereo);

/// Stands in for `X3DAudioCalculate`, which belongs to Windows: its directions are ours, which were compared with
/// `FAudio`, but it uses them, the curve and all distances only as the game says.
unsafe extern "win64" fn x3d_audio(
    _: usize,
    ears: *const Ears,
    emitter: *const Emitter,
    _flags: u32,
    settings: *mut Settings,
) {
    // SAFETY: the game passes its own objects, of which nothing else has a reference now.
    let (ears, emitter, settings) = unsafe { (*ears, &*emitter, &mut *settings) };
    // Its y axis points up.
    let turned = |[x, y, z]: [f32; 3]| Vec3::new(x, z, y);
    let listener = Listener {
        position: turned(ears.position),
        front: turned(ears.front),
        top: turned(ears.top),
        // The game has north and up the wrong way round here. That is repaired in ours, so it is repaired here too.
        velocity: Vec3::from_array(ears.velocity),
    };
    let (inner_radius, channel_radius, others) = (emitter.inner_radius, emitter.channel_radius, emitter.other_curves);
    assert_eq!((inner_radius, channel_radius), (f4_audio::space::NEAR, 0.0));
    assert!(others.iter().all(|curve| curve.is_null()));

    let point = turned(emitter.position);
    let share = point.distance(listener.position) / emitter.curve_scale;
    // SAFETY: the game passes a curve with this many points.
    let curve = unsafe {
        let (points, count) = emitter.volume_curve.read_unaligned();
        std::slice::from_raw_parts(points, count as usize)
    };
    let next = curve.iter().position(|[at, _]| *at >= share);
    let volume = match next {
        Some(0) => curve[0][1],
        Some(next) => {
            let ([from, quiet], [to, loud]) = (curve[next - 1], curve[next]);
            (share - from) / (to - from) * (loud - quiet) + quiet
        }
        None => curve[curve.len() - 1][1],
    };
    let speakers = *LAYOUT.lock().unwrap_or_else(PoisonError::into_inner);
    let levels = directions(speakers, &listener, point);
    let channels = settings.channels as usize;
    for (index, level) in levels.iter().take(settings.speakers as usize).enumerate() {
        for channel in 0..channels {
            // SAFETY: the matrix has a volume for each channel and loudspeaker.
            unsafe { settings.matrix.add(index * channels + channel).write_unaligned(level * volume) };
        }
    }
    let share = share.min(1.0);
    settings.filter = 1.0 - 0.25 * share;
    settings.echo = 1.0 - share;
    settings.doppler = doppler(&listener, point, turned(emitter.velocity), SPEED_OF_SOUND);
}

/// The game's own sound, with stand-ins for everything of Windows that it uses.
struct GameSound {
    object: Box<[u64; 0x60]>,
    #[expect(clippy::vec_box, reason = "the game has their addresses, so they must not move")]
    _parts: Vec<Box<[u64; 0x80]>>,
}

impl GameSound {
    /// Lets the game construct a sound with one or two channels, and everything around it that it asks for its volume.
    fn new(game: &Game, mask: u32, speakers: usize, channels: usize) -> Self {
        type Construct = unsafe extern "win64" fn(*mut u64) -> *mut u64;
        let mut parts = Vec::new();
        let mut part = || {
            parts.push(Box::new([0_u64; 0x80]));
            parts.last_mut().unwrap().as_mut_ptr()
        };
        let (manager, platform, listener, graph, source, voice, matrix, default) =
            (part(), part(), part(), part(), part(), part(), part(), part());
        let table = part().cast::<[usize; 32]>();
        let mut object = Box::new([0_u64; 0x60]);
        let sound = object.as_mut_ptr();
        // SAFETY: all objects are large enough, the constructors are those of their classes, and the places are those
        // that the classes have.
        unsafe {
            game.function::<Construct>(0x1_41ac_d8b0)(manager);
            game.function::<Construct>(0x1_41af_1280)(platform);
            game.function::<Construct>(0x1_41af_5580)(listener);
            platform.byte_add(8).cast::<*mut u64>().write(listener);
            platform.byte_add(0x10).cast::<u32>().write(speakers as u32);
            graph.byte_add(0x10).cast::<*const u64>().write(&raw const MASTER);
            for index in 1..=2 {
                graph.byte_add(0x88 * index).cast::<*const u64>().write(&raw const ECHO);
            }
            graph.byte_add(0x128).cast::<[u32; 2]>().write([mask, speakers as u32]);
            *game.global::<*mut u64>(0x1_45b0_d208) = manager;
            *game.global::<*mut u64>(0x1_45b0_d210) = platform;
            *game.global::<*mut u64>(0x1_45b0_d6c0) = graph;
            *game.global::<*mut u64>(0x1_45b0_d738) = platform;
            // Where the listener has what `X3DAudio` needs.
            *game.global::<*mut u64>(0x1_45b0_d740) = listener.byte_add(0x48);
            *game.global::<*const c_void>(0x1_42c1_83c8) = x3d_audio as *const c_void;
            // Makes the volumes for sounds without an output.
            game.function::<unsafe extern "win64" fn()>(0x1_41af_c260)();

            let id = default;
            game.function::<unsafe extern "win64" fn(*mut u64, *const u64) -> *mut u64>(0x1_41af_ab40)(sound, id);
            table.write(FakeVoice::table());
            voice.cast::<*const [usize; 32]>().write(table);
            source.byte_add(0x22).cast::<u16>().write(channels as u16);
            sound.byte_add(0x68).cast::<*mut u64>().write(source);
            sound.byte_add(0x220).cast::<*mut u64>().write(voice);
            sound.byte_add(0x144).cast::<*mut u64>().write_unaligned(matrix);
            sound.byte_add(0x154).cast::<[u32; 2]>().write([channels as u32, speakers as u32]);
        }
        Self { object, _parts: parts }
    }

    fn set<T>(&mut self, offset: usize, value: T) {
        assert!(offset + size_of::<T>() <= size_of_val(&*self.object));
        // SAFETY: that is within the object.
        unsafe { self.object.as_mut_ptr().byte_add(offset).cast::<T>().write_unaligned(value) };
    }

    /// Calls a method without arguments or with one.
    fn call(&mut self, game: &Game, address: usize, argument: usize) {
        // SAFETY: the callers pass methods of sounds. One without an argument does not look at it.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut u64, usize)>(address)(self.object.as_mut_ptr(), argument);
        };
    }
}

fn clip(channels: usize) -> Arc<Clip> {
    let data = vec![0; 4800 * channels];
    let sound = Sound {
        coding: Coding::Plain(16),
        channels: channels as u16,
        rate: 48_000,
        bytes_per_second: 96_000 * channels as u32,
        block: 2 * channels as u16,
        repeat: None,
        marks: Vec::new(),
        data: &data,
    };
    Clip::new(&sound).unwrap()
}

fn any_place(random: &mut Random, reach: f32) -> Vec3 {
    Vec3::new(random.signed_unit(), random.signed_unit(), random.signed_unit() * 0.5) * reach
}

/// A whole sound, from its records, its place and its category up to what `XAudio2` is told.
#[test]
#[ignore = "needs the game's executable"]
fn sounds_are_as_loud_from_each_loudspeaker_as_in_the_game() {
    const SET_OUTPUT: usize = 0x1_41ae_f850;
    const SET_PLACE: usize = 0x1_41ae_f6f0;
    const UPDATE_PLACE: usize = 0x1_41af_b760;
    const UPDATE_SPEED: usize = 0x1_41af_bc90;

    let game = game();
    // SAFETY: the signatures are those of the methods of the listener.
    let (move_listener, turn_listener) = unsafe {
        (
            game.function::<unsafe extern "win64" fn(usize, *const Vec3)>(0x1_41af_55f0),
            game.function::<unsafe extern "win64" fn(usize, *const Vec3, *const Vec3)>(0x1_41af_56e0),
        )
    };
    let mut random = Random::new(9);
    let mut heard = 0;
    for round in 0..3000 {
        let (speakers, mask) = SPEAKERS[round % SPEAKERS.len()];
        let channels = 1 + round / 5 % 2;
        let mode = u32::from(random.below(3) == 0);
        let (output, output_form) = both::<SoundOutput>(&game, &output_fields(&mut random, mode));
        let volume = (random.number() as u16).to_le_bytes().to_vec();
        let (category, category_form) = both::<SoundCategory>(&game, &[(b"VNAM", volume), (b"MNAM", floats(&[0.1]))]);

        let category_link = Link::new(FormId(1));
        let mut mixer = Mixer::new(speakers, Categories::new([(category_link, &category)]));
        mixer.volume = 1.0;
        let position = any_place(&mut random, 5000.0);
        let front = any_place(&mut random, 1.0).normalize();
        let top = front.cross(Vec3::Z).cross(front).normalize();
        mixer.listen_from(position, front, top);

        let offset = [20.0, 70.0, 3000.0, 9000.0][random.below(4) as usize];
        let near = position + any_place(&mut random, offset);
        let (place, flags, end) = match random.below(5) {
            0 => (Place::Listener, 1 << 10, None),
            1 => {
                let end = near + any_place(&mut random, 3000.0);
                (Place::Line(near, end), 0, Some(end))
            }
            _ => (Place::Point(near), 0, None),
        };
        let category_speed = random.between(0.05, 1.5);
        mixer.categories.set_speed(category_link, category_speed);
        let start = Start {
            category: Some(category_link),
            route: Some(Arc::new(Route::new(&output, None))),
            place: Some(place),
            volume: random.unit(),
            attenuation: random.below(1000) as u16,
            speed: random.between(0.5, 2.0),
            ..Start::default()
        };

        *LAYOUT.lock().unwrap() = speakers;
        *TOLD.lock().unwrap() = None;
        let mut theirs = GameSound::new(&game, mask, speakers.count(), channels);
        // SAFETY: the manager has the volume of everything here, and the listener is the game's own.
        unsafe {
            let manager = *game.global::<usize>(0x1_45b0_d208);
            ((manager + 0x210) as *mut f32).write(1.0);
            let listener = *game.global::<usize>(0x1_45b0_d740) - 0x48;
            move_listener(listener, &raw const position);
            turn_listener(listener, &raw const front, &raw const top);
            ((category_form.address + CATEGORY + 0x28) as *mut f32).write(category_speed);
        }
        theirs.set(0x70, category_form.address + CATEGORY);
        theirs.set(0xa4, start.volume);
        theirs.set(0xac, start.speed);
        theirs.set(0xb4, start.attenuation);
        theirs.call(&game, SET_OUTPUT, output_form.address + 0x20);
        // SAFETY: the number is in the object.
        let kind = unsafe { theirs.object.as_ptr().byte_add(0x94).cast::<u32>().read() };
        theirs.set(0x94, kind | flags);
        theirs.call(&game, SET_PLACE, &raw const near as usize);
        if let Some(end) = end {
            // SAFETY: as above.
            let state = unsafe { theirs.object.as_ptr().byte_add(0x98).cast::<u32>().read() };
            theirs.set(0x98, state | 1 << 6);
            theirs.set(0x30, end);
        }
        theirs.call(&game, UPDATE_PLACE, 0);
        theirs.call(&game, UPDATE_SPEED, 0);
        let told = TOLD.lock().unwrap().clone().unwrap();

        let (key, start_volume): (SoundKey, _) = (mixer.play(clip(channels), start.clone()), start.volume);
        let ours = mixer.heard(key).unwrap();
        assert_eq!(ours.step as f32, told.speed, "round {round}");
        // At 100 decibels less, we say that nothing is heard.
        let is_silent = told.volume <= loudness::SILENCE * 1.001;
        let told_direct =
            told.direct.map(|channel| channel.map(|level| if is_silent { 0.0 } else { level * told.volume }));
        let reach = output.distance.as_ref().map(|curve| Falloff::new(curve).reach()).unwrap();
        let distance = place.heard_from(mixer.listener()).distance(position);
        for (ours, theirs) in ours.loudness.direct.as_flattened().iter().zip(told_direct.as_flattened()) {
            // The game's curve for `X3DAudio` has shares of the greatest distance, which gives other last bits.
            assert!((ours - theirs).abs() < 2e-5, "round {round}: {ours:?}, not {theirs}, {start_volume}");
        }
        heard += usize::from(!ours.loudness.is_silent());
        if mode == 0 && distance < reach {
            let echo = if is_silent { 0.0 } else { told.echo * told.volume };
            assert!((ours.loudness.echo - echo).abs() < 2e-5, "round {round}: {ours:?}, not {echo}");
            assert!((ours.brightness - told.filter).abs() < 1e-6, "round {round}: {ours:?}, not {}", told.filter);
            assert_eq!(ours.brightness, brightness(distance / reach));
        }
    }
    assert!(heard > 1000, "only {heard} sounds were heard");
}

/// Where a sound that repeats goes on when it is to end, if its file has marks for that.
#[test]
#[ignore = "needs the game's executable"]
fn a_sound_that_repeats_ends_from_the_same_sample() {
    /// `BSTArray` of numbers: where they are, for how many there is room, and how many there are.
    #[repr(C)]
    struct Marks(*const u32, u64, u32);
    type Ending = unsafe extern "win64" fn(u32, u32, u32, u32, *const Marks) -> u32;
    const BLOCK: u32 = 480;
    const LENGTH: u32 = 20_000;

    let game = game();
    // SAFETY: this is the signature of the function.
    let ending = unsafe { game.function::<Ending>(0x1_41ae_efa0) };
    let data = vec![0; LENGTH as usize * 2];
    let mut random = Random::new(10);
    for _ in 0..500 {
        let start = random.below(5000);
        let end = start + 1000 + random.below(8000);
        let mut marks: Vec<u32> = (0..1 + random.below(5)).map(|_| random.below(end)).collect();
        marks.sort_unstable();
        let heard = start + random.below(end - start);
        let list = Marks(marks.as_ptr(), 0, marks.len() as u32);
        // SAFETY: the list is as the game has it.
        let theirs = unsafe { ending(heard, LENGTH, start, end, &raw const list) };

        let sound = Sound {
            coding: Coding::Plain(16),
            channels: 1,
            rate: 48_000,
            bytes_per_second: 96_000,
            block: 2,
            repeat: Some([start, end]),
            marks,
            data: &data,
        };
        let mut mixer = Mixer::new(Speakers::Stereo, Categories::default());
        let start = Start { repeat: Repeat::JumpToEnding, ..Start::default() };
        let key = mixer.play(Clip::new(&sound).unwrap(), start);
        // Only one that has begun can go to its end.
        mixer.render(&mut [0.0; 2 * BLOCK as usize]);
        let sound = mixer.sound_mut(key).unwrap();
        let time = |sample: u32| Duration::from_secs_f64((f64::from(sample) + 0.5) / 48_000.0);
        sound.seek(time(heard));
        sound.finish();
        assert_eq!((sound.time().as_secs_f64() * 48_000.0).round() as u32, theirs);
    }
}

/// A sound that is decoded while it plays has the same samples as one that is decoded before, also from the middle on.
#[test]
#[ignore = "needs the game's sounds"]
fn long_sounds_are_the_same_when_they_are_decoded_in_parts() {
    /// How many sounds are compared, and how much of each in seconds, unless `F4_ALL_SOUNDS` is set.
    const SOME: (usize, usize) = (12, 20);
    /// A short block can use the loudness of bands from long before, which one who starts in the middle did not hear. The
    /// block is silent then. So one of so many sounds may differ from the middle on, by samples as quiet as this.
    const ONE_OF: usize = 100;
    const QUIET: f32 = 0.001;

    let differing = AtomicUsize::new(0);
    let archive = Archive::open(folder().join("Fallout4 - Sounds.ba2")).unwrap();
    let is_long = |entry: &&Entry| path_of(entry).to_ascii_lowercase().ends_with(".xwm") && entry.size() > 100_000;
    let all: Vec<&Entry> = archive.entries().iter().filter(is_long).collect();
    let (count, seconds) = if env::var_os("F4_ALL_SOUNDS").is_some() { (all.len(), 3600) } else { SOME };
    let chosen: Vec<&Entry> = (0..count).map(|index| all[index * all.len() / count]).collect();
    each(&chosen, |entry| {
        let contents = archive.read(entry).map_err(|error| error.to_string())?;
        let sound = Sound::read(&contents).map_err(|error| error.to_string())?;
        let in_parts = Clip::new(&sound).unwrap();
        let samples = Samples::decode(&sound).unwrap();
        let length = samples.len();
        assert!(in_parts.is_packed());
        let at_once = Clip::from_samples(samples, Vec::new()).unwrap();
        assert_eq!((in_parts.len(), in_parts.channels()), (length, at_once.channels()));

        let samples_from = |clip: &Arc<Clip>, sample: usize| {
            let mut mixer = Mixer::new(Speakers::Stereo, Categories::default());
            let key = mixer.play(clip.clone(), Start::default());
            let time = Duration::from_secs_f64((sample as f64 + 0.5) / f64::from(clip.rate()));
            mixer.sound_mut(key).unwrap().seek(time);
            let mut mixed = vec![0.0; (48_000 * seconds * 2).min(length * 5 / 2)];
            mixer.render(&mut mixed);
            assert!(mixer.take_errors().is_empty());
            mixed
        };
        // The start, the middle, and right before the end.
        for sample in [0, length / 2 + 1, length - 5000] {
            let (ours, whole) = (samples_from(&in_parts, sample), samples_from(&at_once, sample));
            if ours != whole {
                let is_quiet = ours.iter().zip(&whole).all(|(ours, whole)| (ours - whole).abs() < QUIET);
                if sample == 0 || !is_quiet {
                    return Err(format!("{}: other samples from {sample} on", path_of(entry)));
                }
                differing.fetch_add(1, Ordering::Relaxed);
            }
        }
        Ok(())
    });
    let differing = differing.into_inner();
    assert!(differing <= count / ONE_OF, "{differing} of {count} sounds differ from the middle on");
}

/// A sound and a listener that move, each with a velocity that follows from where they were before.
#[test]
#[ignore = "needs the game's executable"]
fn moving_sounds_are_as_high_as_in_the_game() {
    /// Where the game has the address of `GetTickCount64`.
    const TICKS: usize = 0x1_42c1_7510;
    const HAS_DOPPLER: u32 = 1 << 2;
    static NOW: AtomicU64 = AtomicU64::new(0);
    unsafe extern "win64" fn ticks() -> u64 {
        NOW.load(Ordering::Relaxed)
    }

    let game = game();
    // SAFETY: the signature is that of Windows, and of the method of the listener.
    let (old_ticks, move_listener) = unsafe {
        let slot = game.global::<*const c_void>(TICKS);
        let old = *slot;
        *slot = ticks as *const c_void;
        (old, game.function::<unsafe extern "win64" fn(usize, *const Vec3)>(0x1_41af_55f0))
    };
    let mut random = Random::new(12);
    let mut changed = 0;
    for _ in 0..200 {
        let mut fields = output_fields(&mut random, 0);
        fields[0].1[0] |= HAS_DOPPLER as u8;
        let (output, form) = both::<SoundOutput>(&game, &fields);
        *LAYOUT.lock().unwrap() = Speakers::Stereo;
        NOW.store(1000, Ordering::Relaxed);
        let mut theirs = GameSound::new(&game, 0x3, 2, 1);
        theirs.call(&game, 0x1_41ae_f850, form.address + 0x20);
        // SAFETY: the test made the listener just now.
        let listener = unsafe { *game.global::<usize>(0x1_45b0_d740) } - 0x48;

        let mut mixer = Mixer::new(Speakers::Stereo, Categories::default());
        mixer.speed_of_sound = SPEED_OF_SOUND;
        let (mut ears, mut place) = (any_place(&mut random, 1000.0), any_place(&mut random, 1000.0));
        mixer.listen_from(ears, Vec3::Y, Vec3::Z);
        let route = Some(Arc::new(Route::new(&output, None)));
        let start = Start { route, place: Some(Place::Point(place)), repeat: Repeat::Plain, ..Start::default() };
        let key = mixer.play(clip(1), start);
        // SAFETY: the signature is right.
        unsafe { move_listener(listener, &raw const ears) };
        theirs.call(&game, 0x1_41ae_f6f0, &raw const place as usize);
        for _ in 0..4 {
            let blocks = 1 + random.below(5) as usize;
            NOW.fetch_add(blocks as u64 * 10, Ordering::Relaxed);
            mixer.render(&mut vec![0.0; 960 * blocks]);
            ears += any_place(&mut random, 100.0);
            place += any_place(&mut random, 100.0);
            mixer.listen_from(ears, Vec3::Y, Vec3::Z);
            mixer.sound_mut(key).unwrap().set_place(Place::Point(place));
            // SAFETY: as above.
            unsafe { move_listener(listener, &raw const ears) };
            theirs.call(&game, 0x1_41ae_f6f0, &raw const place as usize);
            theirs.call(&game, 0x1_41af_b760, 0);
            theirs.call(&game, 0x1_41af_bc90, 0);
            let (ours, told) = (mixer.heard(key).unwrap(), TOLD.lock().unwrap().clone().unwrap());
            // Farther away than it is heard, the game does not look at how fast it is.
            if ears.distance(place) < Falloff::new(output.distance.as_ref().unwrap()).reach() {
                assert!((ours.step as f32 - told.speed).abs() < 1e-5, "{ours:?}, not {told:?}");
                changed += usize::from(told.speed != 1.0);
            }
        }
    }
    // SAFETY: as it was.
    unsafe { *game.global::<*const c_void>(TICKS) = old_ticks };
    assert!(changed > 400, "only {changed} had another speed");
}

/// A sound that changes its category is between the fades of both for a time.
#[test]
#[ignore = "needs the game's executable"]
fn a_change_of_category_takes_the_same_way() {
    /// `CategoryChangeCrossfade`.
    #[repr(C)]
    struct Crossfade {
        _references: u64,
        from: usize,
        to: usize,
        elapsed: f32,
        duration: f32,
    }
    let game = game();
    // SAFETY: these are the signatures of the two methods.
    let (now, set_fade) = unsafe {
        (
            game.function::<unsafe extern "win64" fn(*const Crossfade) -> i64>(0x1_41ae_4270),
            game.function::<unsafe extern "win64" fn(usize, u32, u16)>(0x1_404b_d750),
        )
    };
    let mut random = Random::new(13);
    for _ in 0..500 {
        let links = [1, 2].map(|id| Link::new(FormId(id)));
        let records = links.map(|_| both::<SoundCategory>(&game, &[(b"VNAM", vec![0xff; 2])]));
        let mut categories = Categories::new(links.iter().copied().zip(records.iter().map(|(ours, _)| ours)));
        for (link, (_, form)) in links.iter().zip(&records) {
            let attenuation = random.below(4000) as u16;
            categories.fade_to(*link, Scope::Alone, attenuation, Duration::ZERO);
            // SAFETY: the form is a category.
            unsafe { set_fade(form.address + CATEGORY, 0, attenuation) };
        }
        let mut mixer = Mixer::new(Speakers::Mono, categories);
        let (duration, blocks) = (20 + random.below(200), 1 + random.below(20));
        let start = Start { category: Some(links[0]), repeat: Repeat::Plain, ..Start::default() };
        let key = mixer.play(clip(1), start);
        mixer.sound_mut(key).unwrap().set_category(Some(links[1]), Duration::from_millis(duration.into()));
        mixer.render(&mut vec![0.0; 480 * blocks as usize]);
        let [from, to] = records.map(|(_, form)| form.address + CATEGORY);
        // The game takes it away when its time is over.
        let elapsed = (blocks * 10).min(duration) as f32;
        let crossfade = Crossfade { _references: 0, from, to, elapsed, duration: duration as f32 };
        // SAFETY: the object has what the method uses.
        let theirs = unsafe { now(&raw const crossfade) } as u16;
        assert_same_bits(&[mixer.heard(key).unwrap().loudness.direct[0][0]], &[loudness::volume_of(theirs)]);
    }
}
