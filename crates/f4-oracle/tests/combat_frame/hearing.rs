//! Who is told what, while others begin and stop to listen.

use std::sync::{Mutex, PoisonError};

use f4_ai::combat::events::{EventKind, Listeners, tell};
use f4_core::random::Random;
use f4_oracle::game::game;
use proptest::prelude::*;

use super::{saves::cases, stage::Object};

/// Something that a listener does when it is told of something, or that happens in between.
#[derive(Clone, Copy, Debug)]
enum Deed {
    Nothing,
    Listen(usize),
    Leave(usize),
}

impl Deed {
    fn new(random: &mut Random) -> Self {
        let who = random.below(4) as usize;
        match random.below(3) {
            0 => Self::Nothing,
            1 => Self::Listen(who),
            _ => Self::Leave(who),
        }
    }
}

/// What the listeners of the game do, and who they were.
#[derive(Default)]
struct Script {
    source: usize,
    deeds: Vec<Deed>,
    told: Vec<usize>,
    /// Who listens, as the game should know it.
    listeners: Vec<usize>,
}

static SCRIPT: Mutex<Option<Script>> = Mutex::new(None);

fn script<R>(action: impl FnOnce(&mut Script) -> R) -> R {
    action(SCRIPT.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

/// `CombatDelegateBase`: an object that is a number here, and the function for it.
#[repr(C)]
struct Listener {
    who: usize,
    offset: u32,
    hear: unsafe extern "win64" fn(*const Listener, usize),
}

const NO_OFFSET: u32 = u32::MAX;
/// The number of the event that somebody was hit.
const HIT: usize = 0x1_45a5_94e4;

unsafe extern "win64" fn hear(listener: *const Listener, _event: usize) {
    // SAFETY: the game gives the listener back.
    let who = unsafe { (*listener).who };
    let deed = script(|script| {
        // Of those who have left, the game forgets some only for the next time. Then they may not exist any more.
        if !script.listeners.contains(&who) {
            return Deed::Nothing;
        }
        script.told.push(who);
        script.deeds.get(script.told.len() - 1).copied().unwrap_or(Deed::Nothing)
    });
    do_it(deed);
}

fn do_it(deed: Deed) {
    type Listen = unsafe extern "win64" fn(usize, u32, *const Listener);

    let source = script(|script| script.source);
    let listener = |who| Listener { who, offset: NO_OFFSET, hear };
    // SAFETY: `CombatEventSource::Register` and `Unregister`, which takes only the object of the listener. A test has
    // the game, and the number of the event is in its image.
    unsafe {
        let kind = *(HIT as *const u32);
        match deed {
            Deed::Nothing => {}
            Deed::Listen(who) => {
                script(|script| script.listeners.push(who));
                std::mem::transmute::<usize, Listen>(0x1_4087_a350)(source, kind, &listener(who));
            }
            Deed::Leave(who) => {
                script(|script| script.listeners.retain(|&other| other != who));
                std::mem::transmute::<usize, Listen>(0x1_4087_ecd0)(source, kind, &listener(who));
            }
        }
    }
}

proptest! {
    #![proptest_config(cases(3_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn everybody_is_told_in_the_same_order(seed: u32, count in 1_usize..8) {
        #[derive(Default)]
        struct Ours {
            listeners: Listeners<usize>,
            deeds: Vec<Deed>,
            told: Vec<usize>,
        }
        impl Ours {
            fn do_it(&mut self, deed: Deed) {
                match deed {
                    Deed::Nothing => {}
                    Deed::Listen(who) => self.listeners.listen(EventKind::Hit, who),
                    Deed::Leave(who) => self.listeners.leave(EventKind::Hit, who),
                }
            }
        }

        let game = game();
        let mut random = Random::new(seed);
        let source = Object::new(0x40);
        // SAFETY: the constructor of `CombatEventSource`.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_408a_7270)(source.address()) };
        script(|script| *script = Script { source: source.address(), ..Script::default() });
        let mut ours = Ours::default();
        // Somebody hears of something else.
        ours.listeners.listen(EventKind::Killed, 0);
        for _ in 0..count {
            for deed in [(); 3].map(|()| Deed::new(&mut random)) {
                do_it(deed);
                ours.do_it(deed);
            }
            let deeds: Vec<_> = (0..8).map(|_| Deed::new(&mut random)).collect();
            script(|script| (script.deeds, script.told) = (deeds.clone(), Vec::new()));
            (ours.deeds, ours.told) = (deeds, Vec::new());
            // SAFETY: `CombatEventSource::NotifyInternal` for somebody who was hit. Nobody looks at the event.
            let was_told = unsafe {
                game.function::<unsafe extern "win64" fn(usize, &u64) -> bool>(0x1_408a_5b50)(source.address(), &0)
            };
            let was_told_here = tell(&mut ours, EventKind::Hit, |ours| &ours.listeners, |ours, who| {
                ours.told.push(who);
                let deed = ours.deeds.get(ours.told.len() - 1).copied().unwrap_or(Deed::Nothing);
                ours.do_it(deed);
            });
            let told = script(|script| std::mem::take(&mut script.told));
            prop_assert_eq!(&ours.told, &told);
            prop_assert_eq!(was_told_here, was_told);
            prop_assert_eq!(ours.listeners.of(EventKind::Hit), script(|script| script.listeners.clone()));
            prop_assert_eq!(ours.listeners.is_heard(EventKind::Hit), source.get::<u32>(0x38) != 0);
        }
    }
}
