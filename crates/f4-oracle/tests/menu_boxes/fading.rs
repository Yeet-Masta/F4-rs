//! Darkening the picture.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_core::random::Random;
use f4_ui::{
    Depth, Reaction,
    menus::fader::{self, Direction, Fade, Request, Veil},
    movie::screen::{Fit, Screen, files},
};
use f4_world::{MessageKind, Payload};

use super::{
    boxes::NOTE,
    engine::Engine,
    pair::{FRAME, Original, Pair, Theirs, begin_movie, read_all},
    player::Running,
    stage::{
        Address, Replacement, SCREEN, begin_anew, call, global, heard, name_at, nothing, read, say, the, with_menus,
        write, zeros,
    },
};

const FADER: Original = Original {
    make: 0x1_4126_d330,
    destroy: 0x1_4126_d4e0,
    receive: Some(0x1_4126_d580),
    advance: Some(0x1_4126_d730),
    functions: Some(0x1_4126_d9b0),
    call: 0x1_4126_d9d0,
};

/// `bCloseMenu:Interface`
const CLOSES: usize = 0x1_4380_6248;
/// Whether the player can do nothing, in `PlayerControls`.
const IS_BLOCKED: usize = 0x251;

thread_local! {
    /// What belongs to the last message.
    static SENT: RefCell<Address> = const { RefCell::new(0) };
    /// Whether the last that was shown is a veil.
    static IS_COVERED: Cell<bool> = const { Cell::new(false) };
}

/// `BSTValueEventSource<FaderMenuDisplayState>::BroadcastEvent`
extern "win64" fn show(source: Address) {
    let is_there = read::<bool>(source, 0x18);
    // The destructor says once more that there is none.
    if !is_there && !IS_COVERED.replace(is_there) {
        return;
    }
    IS_COVERED.set(is_there);
    if !is_there {
        return say("no veil");
    }
    let [red, green, blue, share] = read::<[f32; 4]>(source, 8);
    let veil = match [red, green, blue] {
        [0.0, 0.0, 0.0] => Veil::Black,
        [1.0, 1.0, 1.0] => Veil::White,
        other => panic!("the color {other:?}"),
    };
    say(format!("veil {veil:?} {share}"));
}

/// `UIMessageQueue::AddMessage` with a `FaderData`, which it takes from who sends it.
pub extern "win64" fn send(_: Address, menu: Address, kind: u32, data: Address) {
    say(format!("{} {kind}", name_at(menu)));
    SENT.replace(read(data, 0));
    write(data, 0, 0_usize);
}

const FADING: [Replacement; 4] = [
    NOTE,
    // `BSTEventSource::UnregisterSink`, as nobody listens
    (0x1_4126_efc0, nothing as *const c_void),
    (0x1_4126_e680, show as *const c_void),
    (0x1_412b_aa10, send as *const c_void),
];

/// An `IFadeDoneCallback`.
fn listener(number: u32) -> Address {
    extern "win64" fn done(listener: Address) {
        say(format!("done {}", read::<u32>(listener, 0x10)));
    }
    extern "win64" fn destroy(_: Address, _: u32) {}
    let table = zeros(0x10);
    write(table, 0, destroy as extern "win64" fn(Address, u32));
    write(table, 8, done as extern "win64" fn(Address));
    let listener = zeros(0x18);
    write(listener, 0, table);
    write(listener, 8, 1_u32);
    write(listener, 0x10, number);
    listener
}

/// Lets the game and ours ask for the same, and gives back what belongs to both messages.
fn ask(random: &mut Random, number: u32, engine: &mut Engine) -> (Address, Payload) {
    let covers = random.below(3) > 0;
    let direction = if covers { Direction::Cover } else { Direction::Reveal };
    let seconds = [0.0, 0.1, 0.25, 1.0][random.below(4) as usize];
    let least_seconds = [0.0, 0.0, 0.2][random.below(3) as usize];
    let (theirs, ours) = if random.below(3) > 0 { (listener(number), Some(number)) } else { (0, None) };
    match random.below(5) {
        0 => {
            call!(0x1_412b_95b0, fn(),);
            Request::White.send(engine);
        }
        1 | 2 => {
            call!(0x1_412b_96c0, fn(bool, f32, Address, f32), covers, seconds, theirs, least_seconds);
            Fade::of_loading_screen(direction, seconds, least_seconds, ours).send(engine);
        }
        _ => {
            let (is_black, stays, blocks_player, has_icon) =
                (random.below(2) == 0, random.below(2) == 0, random.below(3) > 0, random.below(2) == 0);
            call!(
                0x1_412b_9410,
                fn(bool, bool, f32, bool, f32, Address, bool, u32),
                covers,
                is_black,
                seconds,
                stays,
                least_seconds,
                theirs,
                blocks_player,
                has_icon.into()
            );
            Fade {
                veil: if is_black { Veil::Black } else { Veil::White },
                least_seconds,
                stays,
                blocks_player,
                has_icon,
                listener: ours,
                ..Fade::new(direction, seconds)
            }
            .send(engine);
        }
    }
    assert_eq!(heard(), ["FaderMenu 1"; 2]);
    (SENT.take(), engine.messages.pop().unwrap().payload)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_picture_goes_and_comes_the_same() {
    let veils = RefCell::new(std::collections::HashSet::new());
    let counts = RefCell::new([0_u32; 4]);
    with_menus(&FADING, || {
        // Whoever closes all menus says so with the message.
        let closing_all = zeros(0x38);
        write(closing_all, 0x20, read::<Address>(call!(0x1_4204_aa70, fn() -> Address,), 0));
        let all = || Payload::Text("ClosingAllMenus".into());
        let blocked = || read::<bool>(the(global::PLAYER_CONTROLS), IS_BLOCKED);

        for round in 0..150 {
            begin_anew();
            write(the(global::PLAYER_CONTROLS), IS_BLOCKED, false);
            let random = &mut Random::new(round + 1);
            let mut engine = Engine::default();
            engine.fader.closes = round % 10 != 9;
            write(CLOSES, 0, engine.fader.closes);
            let (data, payload) = ask(random, 0, &mut engine);
            let kind = fader::kind([1280, 720]);
            let mut pair = Pair::new(("FaderMenu", Fit::Stretch), FADER, kind, engine, data);
            assert_eq!(pair.open(data, payload), Reaction::Handled);
            for number in 1..60 {
                match random.below(12) {
                    0 => {
                        let (data, payload) = ask(random, number, &mut pair.engine);
                        pair.tell(MessageKind::Show, data, payload);
                        counts.borrow_mut()[0] += 1;
                    }
                    1 => {
                        let (data, payload) = ask(random, number, &mut pair.engine);
                        pair.tell(MessageKind::ShowAgain, data, payload);
                        counts.borrow_mut()[1] += 1;
                    }
                    2 => assert_eq!(pair.tell(MessageKind::Hide, closing_all, all()), Reaction::Refused),
                    3 if random.below(3) == 0 => {
                        let reaction = pair.tell(MessageKind::Hide, 0, Payload::None);
                        assert_eq!(reaction == Reaction::Refused, !pair.engine.fader.closes);
                        counts.borrow_mut()[2] += 1;
                    }
                    4 => {
                        pair.tell(MessageKind::Show, 0, Payload::None);
                        pair.tell(MessageKind::ShowAgain, 0, Payload::None);
                    }
                    _ => pair.advance([FRAME, 0.1, 0.3][random.below(3) as usize]),
                }
                assert_eq!(pair.engine.is_player_blocked, blocked(), "{round} {number}");
                veils.borrow_mut().insert(pair.value("FadeValue").number().to_bits());
            }
            write(CLOSES, 0, true);
            pair.engine.fader.closes = true;
            if random.below(2) == 0 {
                pair.close(0, Payload::None);
                continue;
            }
            let (ours, mut theirs) = pair.close_by(MessageKind::ForceHide, 0, Payload::None);
            if theirs[..].first().is_some_and(|what| what.starts_with("done")) {
                theirs.reverse();
            }
            assert_eq!(ours, theirs, "{round}");
            counts.borrow_mut()[3] += theirs.len() as u32;
        }
    });
    let (veils, counts) = (veils.take().len(), counts.take());
    println!("{veils} {counts:?}");
    assert!(veils > 20 && counts.iter().all(|count| *count >= 20));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn screens_of_16_to_10_have_a_movie_of_their_own() {
    with_menus(&FADING, || {
        let mut looks = Vec::new();
        for size in [[1280, 720], [1280, 800], [1920, 1200], [1024, 768], [1920, 1201], [16000, 10001], [1366, 854]] {
            write(global::SIZE, 0, size);
            let theirs = read_all(&mut Theirs::new(FADER, "FaderMenu", 0).movie);
            let kind = fader::kind::<Engine>(size);
            assert_eq!(kind.behavior.depth, Depth::Standard);
            let mut ours = Running::open(&files(&kind.movie)[0]);
            begin_movie(&mut ours, &kind.root, Fit::Stretch, Screen { size, ..SCREEN });
            let ours = read_all(&mut ours);
            let different: Vec<_> = ours
                .iter()
                .zip(&theirs)
                .filter(|(ours, theirs)| ours != theirs)
                // The constructor of the game's menu colors the icon, and ours does when it opens.
                .filter(|((name, _), _)| !name.ends_with("Multiplier"))
                .collect();
            assert!(different.is_empty(), "{size:?}: {different:?}");
            looks.push(ours);
        }
        assert!(looks[0] != looks[1], "the movies differ");
    });
}
