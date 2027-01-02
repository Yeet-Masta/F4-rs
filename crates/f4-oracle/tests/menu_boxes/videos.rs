//! Videos.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_core::{name::Name, random::Random};
use f4_ui::{
    Reaction,
    menu::Action,
    menus::video::{self, Video},
    movie::screen::Fit,
};
use f4_world::Payload;

use super::{
    boxes::NOTE,
    engine::Engine,
    fading,
    pair::{Keys, Original, Pair, field},
    stage::{
        Address, Replacement, begin_anew, call, change, facts, heard, name, name_at, nothing, read, same, say, text_at,
        with_menus, write, zeros,
    },
};

const VIDEO: Original = Original {
    make: 0x1_40ba_12a0,
    destroy: 0x1_40ba_13b0,
    receive: Some(0x1_40ba_1410),
    advance: Some(0x1_40ba_16b0),
    functions: None,
    // Nothing answers, as the movie can call nothing.
    call: 0,
};
const KEYS: Keys = Keys::Event { wants: 0x1_40ba_1780, handle: 0x1_40ba_1810, tells: false };

/// Where the game keeps its player of videos.
const PLAYER: usize = 0x1_4659_3be8;
/// What the player has of a video that runs, and where a video says so.
const PLAYING: usize = 0x18;
const IS_RUNNING: usize = 0x30;
/// Whether the player is to stop.
const STOPS: usize = 0x41;
/// Whether the systems of the game go on.
const GOES_ON: usize = 0x1_45aa_425c;
/// The numbers of the contexts for menus and for videos.
const CONTEXTS: [u32; 2] = [3, 30];

thread_local! {
    static SENT: Cell<Address> = const { Cell::new(0) };
    static KEYS_THERE: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

extern "win64" fn send(_: Address, menu: Address, kind: u32, data: Address) {
    say(format!("{} {kind}", name_at(menu)));
    SENT.set(read(data, 0));
    write(data, 0, 0_usize);
}
extern "win64" fn push_keys(_: Address, context: u32) {
    KEYS_THERE.with_borrow_mut(|keys| keys.push(context));
}
extern "win64" fn pop_keys(_: Address, context: u32) -> bool {
    KEYS_THERE.with_borrow_mut(|keys| keys.retain(|other| *other != context));
    true
}
/// Lets the game's player of videos have what the facts say.
fn tell_player() {
    let player = read::<Address>(PLAYER, 0);
    write(read(player, PLAYING), IS_RUNNING, u32::from(facts(|facts| facts.is_video_running)));
}
extern "win64" fn play(_: Address, settings: Address) -> bool {
    let is_skippable = read::<u8>(settings, 0x18) & 8 != 0;
    say(format!("video {} {is_skippable}", text_at(read(settings, 8))));
    change(|facts| facts.is_video_running = facts.has_videos);
    tell_player();
    true
}
extern "win64" fn stop(_: Address) {
    say("stop video");
    change(|facts| facts.is_video_running = false);
    tell_player();
}
/// The player stops in its next frame.
extern "win64" fn stop_sequence(player: Address) {
    say("stop video");
    write(player, STOPS, true);
}

extern "win64" fn no_sounds(_: Address) {
    say("silence true");
}
extern "win64" fn sounds(_: Address) {
    say("silence false");
}
extern "win64" fn no_music(_: Address) {
    say("no music true");
}
extern "win64" fn music(_: Address) {
    say("no music false");
}

const VIDEOS: [Replacement; 12] = [
    NOTE,
    (0x1_40ba_1c20, send as *const c_void),
    (0x1_412b_aa10, fading::send as *const c_void),
    (0x1_41b2_85a0, push_keys as *const c_void),
    (0x1_41b2_8690, pop_keys as *const c_void),
    (0x1_4248_3f20, play as *const c_void),
    (0x1_4248_41c0, stop as *const c_void),
    (0x1_4248_4530, stop_sequence as *const c_void),
    // What the system says about languages: the first one.
    (0x1_4292_cfc0, nothing as *const c_void),
    (0x1_4292_cf20, nothing as *const c_void),
    (0x1_4148_13f0, nothing as *const c_void),
    (0x1_4292_d030, nothing as *const c_void),
];

#[test]
#[ignore = "needs the game's executable and files"]
fn videos_run_and_are_skipped_the_same() {
    let counts = Cell::new([0_u32; 3]);
    with_menus(&VIDEOS, || {
        let player = zeros(0x100);
        let table: Address = zeros(0x28);
        for (place, function) in [same as extern "win64" fn(Address) -> Address as usize]
            .into_iter()
            .chain([no_sounds, sounds, no_music, music].map(|function| function as extern "win64" fn(Address) as usize))
            .enumerate()
        {
            write(table, place * 8, function);
        }
        write(player, 0, table);
        write(player, PLAYING, zeros(0x40));
        let before = (read::<Address>(PLAYER, 0), read::<bool>(GOES_ON, 0));
        write(PLAYER, 0, player);

        for round in 0..200 {
            begin_anew();
            let random = &mut Random::new(round + 1);
            let flags = random.below(32);
            let has = |bit: u32| flags & 1 << bit != 0;
            let video = Video {
                file: format!("Video{round}.bk2").into(),
                can_be_skipped: has(0),
                can_player_end_it: has(1),
                pauses_sounds: has(2),
                pauses_music: has(3),
                ends_white: has(4),
            };
            write(player, STOPS, false);
            change(|facts| facts.has_videos = round % 10 != 9);

            let mut engine = Engine::default();
            let about = zeros(0x10);
            write(about, 0, read::<Address>(name(&video.file), 0));
            write(about, 8, flags);
            call!(0x1_40ba_11a0, fn(Address), about);
            video::play(video, &mut engine);
            assert_eq!(heard(), ["PlayBinkMenu 1"; 2]);
            let payload = engine.messages.pop().unwrap().payload;

            let mut pair = Pair::new(("PlayBinkMenu", Fit::ShowAll), VIDEO, video::kind(), engine, SENT.get());
            // The game's menu adds its keys by itself, and not through this field.
            write(pair.theirs.menu, field::KEYS, CONTEXTS[1]);
            assert_eq!(pair.open(SENT.get(), payload), Reaction::Handled);
            assert_eq!(KEYS_THERE.with_borrow(Vec::clone), CONTEXTS);
            let mut is_over = false;
            for frame in 0..40 {
                match random.below(6) {
                    // Without a frame, the game does not know the time at which a key is pressed.
                    0 if frame > 0 => {
                        let keys = ["YButton", "Accept", "Cancel"];
                        let action = Action {
                            name: Name::new(keys[random.below(3) as usize]),
                            value: random.below(2) as f32,
                            held: 0.1,
                            is_forbidden: false,
                        };
                        pair.press(KEYS, &action);
                        let mut now = counts.get();
                        now[0] += u32::from(read::<bool>(player, STOPS));
                        counts.set(now);
                    }
                    1 if random.below(8) == 0 => change(|facts| facts.is_video_running = false),
                    _ => {}
                }
                if read(player, STOPS) {
                    change(|facts| facts.is_video_running = false);
                }
                tell_player();
                if !facts(|facts| facts.is_video_running) && !is_over {
                    is_over = true;
                    // `BinkMovieStoppedPlayingEvent`, which ours sees by itself.
                    call!(0x1_40ba_18d0, fn(Address) -> u32, pair.theirs.menu + 0xe0);
                    let mut now = counts.get();
                    now[1] += 1;
                    counts.set(now);
                }
                pair.advance([0.125, 0.5, 1.0][random.below(3) as usize]);
            }
            let mut now = counts.get();
            now[2] += pair.compared;
            counts.set(now);
            pair.close(0, Payload::None);
            assert!(KEYS_THERE.with_borrow(Vec::is_empty));
        }
        write(PLAYER, 0, before.0);
        write(GOES_ON, 0, before.1);
    });
    let counts = counts.get();
    println!("{counts:?}");
    assert!(counts.iter().zip([20, 50, 8000]).all(|(count, least)| *count >= least));
}
