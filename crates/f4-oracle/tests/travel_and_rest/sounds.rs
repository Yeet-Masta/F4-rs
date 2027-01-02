//! The sounds of regions, as they begin, end and come from somewhere near.

use std::{cell::RefCell, collections::BTreeSet, ffi::c_void};

use f4_forms::{FormId, Link, region::RegionSound, sound::Sound};
use f4_gameplay::player::region::{RegionSounds, SoundOrder, SoundSettings, Speaker};
use f4_oracle::game::game;
use glam::Vec3;

use crate::{
    original::{Address, Choices, begin, bits, get, memory, part, put, set_functions},
    stand_ins::{Restored, global, nothing},
};

/// How many sounds there are. The bits of a number say which of them can be played, and which are heard.
const SOUNDS: u32 = 6;

/// What the player of sounds says and hears. Handles have the numbers of their sounds.
#[derive(Clone, Debug, Default)]
struct Loudspeaker {
    can_play: u32,
    is_playing: u32,
    listener: Vec3,
    now: u64,
    from: Vec3,
    /// What the game does, with milliseconds.
    orders: Vec<Order>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Order {
    Begin(u32, u32),
    End(u32, u32),
    Play(u32, [u32; 3]),
}

thread_local! {
    static SPEAKER: RefCell<Loudspeaker> = RefCell::default();
}

fn speaker<R>(ask: impl FnOnce(&mut Loudspeaker) -> R) -> R {
    SPEAKER.with_borrow_mut(ask)
}

impl Speaker for Loudspeaker {
    fn can_play(&self, sound: Link<Sound>, distance: f32) -> bool {
        assert_eq!(distance, SoundSettings::default().distance);
        self.can_play >> sound.id.0 & 1 != 0
    }

    fn is_playing(&self, sound: Link<Sound>) -> bool {
        self.is_playing >> sound.id.0 & 1 != 0
    }

    fn listener(&self) -> Vec3 {
        self.listener
    }
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn manager() -> Address {
        part(SPEAKER_OBJECT.with_borrow(|object| *object), 0)
    }

    pub unsafe extern "win64" fn now() -> u64 {
        speaker(|speaker| speaker.now)
    }

    /// Whether the description of a sound can be played, which is a part of the sound.
    pub unsafe extern "win64" fn can_play(descriptor: Address, distance: f32) -> bool {
        assert_eq!(distance, 100.0);
        let number: u32 = get(descriptor.wrapping_byte_sub(0x20), 0x14);
        speaker(|speaker| speaker.can_play >> number & 1 != 0)
    }

    pub unsafe extern "win64" fn handle(_: Address, handle: Address, descriptor: Address) -> bool {
        put(handle, 0, get::<u32>(descriptor.wrapping_byte_sub(0x20), 0x14));
        true
    }

    pub unsafe extern "win64" fn begin(handle: Address, milliseconds: u16) {
        speaker(|speaker| speaker.orders.push(Order::Begin(get(handle, 0), milliseconds.into())));
    }

    pub unsafe extern "win64" fn end(handle: Address, milliseconds: u16) {
        speaker(|speaker| speaker.orders.push(Order::End(get(handle, 0), milliseconds.into())));
    }

    pub unsafe extern "win64" fn is_playing(handle: Address) -> bool {
        let number: u32 = get(handle, 0);
        speaker(|speaker| speaker.is_playing >> number & 1 != 0)
    }

    pub unsafe extern "win64" fn listener(_: Address) -> Address {
        let place = memory(0x10);
        put(place, 0, speaker(|speaker| speaker.listener).to_array());
        place
    }

    pub unsafe extern "win64" fn distance(_: Address, _: Address) -> f32 {
        0.0
    }

    pub unsafe extern "win64" fn place(_: Address, from: *const [f32; 3]) {
        // SAFETY: the game passes a place.
        speaker(|speaker| speaker.from = unsafe { *from }.into());
    }

    pub unsafe extern "win64" fn play(handle: Address) {
        speaker(|speaker| speaker.orders.push(Order::Play(get(handle, 0), bits(speaker.from))));
    }
}

thread_local! {
    static SPEAKER_OBJECT: RefCell<Address> = const { RefCell::new(std::ptr::null_mut()) };
}

fn milliseconds(seconds: f32) -> u32 {
    (seconds * 1000.0) as u32
}

/// What the game has for the sounds of a region.
fn entries(region: &[RegionSound], sounds: &[Address]) -> Vec<Address> {
    let entry = |entry: &RegionSound| {
        let theirs = memory(0x10);
        put(theirs, 0, entry.sound.map_or(std::ptr::null_mut(), |sound| sounds[sound.id.0 as usize]));
        put(theirs, 8, entry.flags);
        put(theirs, 0xc, entry.chance);
        theirs
    };
    region.iter().map(entry).collect()
}

fn orders(ours: Vec<SoundOrder>) -> Vec<Order> {
    let order = |order| match order {
        SoundOrder::Begin { sound, seconds } => Order::Begin(sound.id.0, milliseconds(seconds)),
        SoundOrder::End { sound, seconds } => Order::End(sound.id.0, milliseconds(seconds)),
        SoundOrder::Play { sound, from } => Order::Play(sound.id.0, bits(from)),
    };
    ours.into_iter().map(order).collect()
}

/// The orders in their order, and the sounds that end, which can do so in any.
fn sorted(orders: &[Order]) -> (Vec<Order>, BTreeSet<Order>) {
    let (ends, others): (Vec<_>, Vec<_>) = orders.iter().partition(|order| matches!(order, Order::End(..)));
    (others, ends.into_iter().collect())
}

/// 20,000 looks at regions that change, in weather that changes.
#[test]
#[ignore = "needs the game in private/"]
fn regions_sound_the_same() {
    const LOOK: usize = 0x1_40c8_c6b0;
    const REGIONS: usize = 0x1_458d_3300;
    /// The import that gives the time, the last time, what forbids sounds, and how many begin at once.
    const TIME: usize = 0x1_42c1_7510;
    const LAST: usize = 0x1_45a6_b0a8;
    const FORBIDS: usize = 0x1_45a6_b0d4;
    const SECONDS: usize = 0x1_45a6_b108;
    const AT_ONCE: usize = 0x1_4378_7d28;
    let mut game = game();
    begin();
    let _replaced = Restored::replace(
        &mut game,
        &[
            (0x1_41ac_9a70, answers::manager as *const c_void),
            (0x1_41ac_d610, nothing as *const c_void),
            (0x1_41ac_a5d0, answers::handle as *const c_void),
            (0x1_41ac_8ae0, nothing as *const c_void),
            (0x1_41ac_89f0, answers::begin as *const c_void),
            (0x1_41ac_8150, answers::is_playing as *const c_void),
            (0x1_41ac_8a60, answers::end as *const c_void),
            (0x1_41ac_ceb0, answers::listener as *const c_void),
            (0x1_41ac_cf10, answers::distance as *const c_void),
            (0x1_41ac_8680, answers::place as *const c_void),
            (0x1_41ac_8040, answers::play as *const c_void),
        ],
    );
    let (manager, state, cells, sky, weather) =
        (memory(0x400), memory(0x80), memory(0x200), memory(0x100), memory(0x1000));
    put(manager, 0x20c, 1_u8);
    put(cells, 0x98, sky);
    SPEAKER_OBJECT.replace(manager);
    SPEAKER.take();
    // SAFETY: variables of the game with these types.
    let old_time = unsafe {
        game.global::<Address>(REGIONS).write(state);
        game.global::<Address>(global::CELLS).write(cells);
        game.global::<u64>(LAST).write(0);
        game.global::<u32>(FORBIDS).write(0);
        assert_eq!(game.global::<f32>(SECONDS).read(), 0.5);
        game.global::<*const c_void>(TIME).replace(answers::now as *const c_void)
    };
    let sounds: Vec<_> = (0..SOUNDS)
        .map(|number| {
            let sound = memory(0x80);
            put(sound, 0x14, number);
            set_functions(sound, 0x20, &[(3, answers::can_play as *const c_void)]);
            sound
        })
        .collect();

    let mut choices = Choices::new(12);
    let mut dice = game.random(99);
    let mut ours = RegionSounds::default();
    let mut region: Vec<RegionSound> = Vec::new();
    let mut counts = [0; 3];
    for step in 0..20_000 {
        if choices.one_in(6) {
            let mut sound = |_| RegionSound {
                sound: Some(Link::new(FormId(choices.0.below(SOUNDS)))),
                flags: choices.0.below(32),
                chance: choices.one_of(&[1.0, 1.0, 1.5, 0.0, 0.3, 0.99]),
            };
            region = (0..sound(0).flags % 5).map(&mut sound).collect();
        }
        let entries = entries(&region, &sounds);
        put(state, 0x18, entries.as_ptr());
        put(state, 0x28, entries.len() as u32);
        let flags = choices.one_of(&[None, Some(0), Some(1), Some(2), Some(4), Some(8), Some(0x31)]);
        put(sky, 0x48, flags.map_or(std::ptr::null_mut(), |_| weather));
        put(weather, 0xa77, flags.unwrap_or(0_u8));
        let most_at_once = choices.one_of(&[1, 1, 2, 9]);
        let pause = choices.one_of(&[100, 500, 501, 2000]);
        let settings = SoundSettings { most_at_once, ..SoundSettings::default() };
        speaker(|speaker| {
            speaker.now += pause;
            speaker.can_play = choices.0.number() | choices.0.number();
            speaker.is_playing = choices.0.number() | choices.0.number();
            speaker.listener = choices.vector(50_000.0);
        });
        // SAFETY: a number of the game, and the signature is that of the original.
        unsafe {
            game.global::<u32>(AT_ONCE).write(most_at_once);
            game.function::<unsafe extern "win64" fn()>(LOOK)();
        }
        let theirs = speaker(|speaker| std::mem::take(&mut speaker.orders));
        let now = speaker(|speaker| speaker.clone());
        let did = ours.go_on(now.now, &region, flags, &settings, &now, &mut dice);
        let did = orders(did);
        // What goes on is in a table, so several sounds that end at once do so in another order.
        assert_eq!(sorted(&did), sorted(&theirs), "step {step}: {region:?}, {now:?}");
        for order in did {
            counts[match order {
                Order::Begin(..) => 0,
                Order::End(..) => 1,
                Order::Play(..) => 2,
            }] += 1;
        }
    }
    // SAFETY: as above. The sounds end, and the game gets its clock back.
    unsafe {
        put(state, 0x28, 0_u32);
        game.function::<unsafe extern "win64" fn()>(LOOK)();
        game.global::<*const c_void>(TIME).write(old_time);
    }
    assert!(counts.iter().all(|&count| count > 500), "{counts:?}");
}
