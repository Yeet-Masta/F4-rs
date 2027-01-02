//! Programs that somebody opens by the name of their file.

use std::ffi::c_void;

use f4_core::random::Random;
use f4_ui::{
    Reaction, Value,
    menu::Menus,
    menus::generic::{Program, console_spoke},
    movie::screen::Fit,
    names::{GameMenu, Named as _},
};
use f4_world::{MessageKind, Payload, ReferenceKey};
use slotmap::SlotMap;

use super::{
    boxes::NOTE,
    engine::Engine,
    pair::{FRAME, Original, Pair},
    stage::{
        Address, Replacement, begin_anew, call, global, heard, name, name_at, nothing, read, say, text, text_at, the,
        with_menus, write, zeros,
    },
};

const GENERIC: Original = Original {
    make: 0x1_40b3_3280,
    destroy: 0x1_40b3_3420,
    receive: Some(0x1_40b3_34c0),
    advance: None,
    functions: Some(0x1_40b3_35f0),
    call: 0x1_40b3_3640,
};
/// `ConsoleLog`
const CONSOLE: usize = 0x1_458e_0ae0;
/// The thing that commands work on.
const TARGET: usize = 0x1_45a6_7250;

mod instead {
    use super::*;

    /// `PipboyManager::PlayPipboyGenericOpenAnim`
    pub extern "win64" fn raise(_: Address, menu: Address, animation: Address, stays_closed: bool) {
        say(format!("raise {} {} {stays_closed}", name_at(menu), name_at(animation)));
    }
    /// `PipboyManager::PlayPipboyCloseAnim`
    pub extern "win64" fn lower(_: Address, plays_sound: bool) {
        assert!(plays_sound);
        say("lower");
    }
    /// `Script::SetText` and `Script::CompileAndRun`
    pub extern "win64" fn set_text(script: Address, command: Address) {
        write(script, 0x38, command);
    }
    pub extern "win64" fn run(script: Address, _: Address, system_window: u32, target: Address) -> bool {
        assert_eq!(system_window, 1);
        say(format!("run {} {}", text_at(read(script, 0x38)), target != 0));
        true
    }
    /// What answers the player's body, with the name of an event.
    pub extern "win64" fn animate(_: Address, event: Address) -> bool {
        let event = name_at(event);
        // The game also sends one without a name, which no body knows.
        if !event.is_empty() {
            say(format!("animate {event}"));
        }
        true
    }
}

const PROGRAMS: [Replacement; 10] = [
    NOTE,
    (0x1_40c1_f290, instead::raise as *const c_void),
    (0x1_40c1_fa60, instead::lower as *const c_void),
    // `PipboyManager::AddMenuToPipboy`
    (0x1_40c1_f7b0, nothing as *const c_void),
    // `Script::Script`, `SetText`, `TESForm::SetTemporary`, `CompileAndRun` and `~Script`
    (0x1_404e_1670, nothing as *const c_void),
    (0x1_404e_2250, instead::set_text as *const c_void),
    (0x1_4015_3f00, nothing as *const c_void),
    (0x1_404e_29b0, instead::run as *const c_void),
    (0x1_404e_16f0, nothing as *const c_void),
    // `atexit`
    (0x1_4293_6bcc, nothing as *const c_void),
];

/// Lets ours open a program, and gives back both the program and how it is registered.
fn open(program: Program, engine: &mut Engine) -> Program {
    let mut menus = Menus::default();
    program.clone().open(&mut menus, engine);
    let kind = menus.get(program.menu.name()).expect("the program is registered");
    assert_eq!(*kind.movie, *program.file);
    program
}

fn run(
    (program, original): (Program, Original),
    random: &mut Random,
    mut engine: Engine,
    commands: &std::cell::Cell<u32>,
) {
    let (menu, fit) = (program.menu, program.fit);
    assert_eq!(heard(), [""; 0]);
    engine.console = None;
    let mut pair = Pair::new((menu.text(), fit), original, program.into_kind(), engine, 0);
    if menu == GameMenu::PipboyOpeningSequence {
        // What the factory of `PipboyOpeningSequenceMenu` changes.
        write(pair.theirs.menu, 0, 0x1_42d1_d1d8_usize);
        write(pair.theirs.menu, 0x10, 0x1_42d1_d288_usize);
    }
    assert_eq!(pair.open(0, Payload::None), Reaction::Handled);
    for _ in 0..25 {
        match random.below(6) {
            0 => pair.call("HideMenu", &[]),
            1 => {
                let command = ["unlock", "Player.AddItem f 10"][random.below(2) as usize];
                pair.call("ExecuteCommand", &[command.into()]);
                commands.set(commands.get() + 1);
            }
            2 => pair.call("PlaySound", &[["UIMenuOK".into(), Value::Integer(3)][random.below(2) as usize].clone()]),
            3 => {
                let said = ["", "Unlocked.", "> help\n\"unlock\" opens it"][random.below(3) as usize];
                call!(
                    0x1_4004_4040,
                    fn(Address, Address, usize) -> bool,
                    read::<Address>(CONSOLE, 0) + 8,
                    text(said),
                    0
                );
                pair.engine.console = (!said.is_empty()).then(|| said.into());
                let message = console_spoke();
                assert_eq!((message.menu, message.kind), (GameMenu::Generic.name(), MessageKind::Update));
                pair.tell(message.kind, 0, message.payload);
                assert!(pair.engine.console.is_none());
            }
            _ => pair.advance(FRAME),
        }
    }
    pair.close(0, Payload::None);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn programs_run_the_same() {
    let commands = std::cell::Cell::new(0);
    with_menus(&PROGRAMS, || {
        let before: Address = read(CONSOLE, 0);
        write(CONSOLE, 0, zeros(0x40));
        // `PlayerCharacter` has what moves its body here.
        let table = zeros(0x10);
        write(table, 8, instead::animate as extern "win64" fn(Address, Address) -> bool);
        write(the(global::PLAYER), 0x48, table);
        let target = SlotMap::<ReferenceKey, ()>::with_key().insert(());

        for round in 0..16 {
            begin_anew();
            let random = &mut Random::new(round + 1);
            let mut engine = Engine::default();
            write(TARGET, 0, 0_usize);
            // `ShowPipboyPlugin` and `ShowPipboyBootSequence`
            call!(0x1_40b3_3ad0, fn(),);
            let theirs = heard();
            let program = open(Program::remote_access(), &mut engine);
            assert_eq!(heard(), theirs);
            run((program, GENERIC), random, engine, &commands);

            call!(0x1_40b3_3b20, fn(Address), name("PipboyBoot"));
            let theirs = heard();
            let mut engine = Engine::default();
            let program = open(Program::boot_sequence("PipboyBoot"), &mut engine);
            assert_eq!(heard(), theirs);
            write(global::IS_LOADING, 0, round % 2 == 0);
            super::stage::change(|facts| {
                facts.open = if round % 2 == 0 { vec!["LoadingMenu".to_owned()] } else { Vec::new() };
            });
            // `PipboyOpeningSequenceMenu` is a `GenericMenu` with another destructor, and another way to hide itself.
            run((program, Original { destroy: 0x1_40b3_3c20, ..GENERIC }), random, engine, &commands);
            write(global::IS_LOADING, 0, false);

            // `ShowGenericMenu` with everything.
            let (raises_pipboy, skips_opening, skips_closing) =
                (random.below(3) > 0, random.below(2) == 0, random.below(2) == 0);
            let fit = random.below(4);
            let [opening, closing] = [0, 1].map(|_| ["", "TurnDials"][random.below(2) as usize]);
            let has_target = random.below(2) == 0;
            let their_target = if has_target { zeros(0x200) } else { 0 };
            if has_target {
                write(their_target, 0x28, 5_u32);
            }
            // Without a thing, commands of the original would work on the one of the program before.
            write(TARGET, 0, 0_usize);
            call!(
                0x1_40b3_3810,
                fn(Address, Address, Address, u32, u32, Address, Address, bool, bool),
                text("remoteaccess"),
                text(opening),
                text(closing),
                raises_pipboy.into(),
                fit,
                their_target,
                0,
                skips_opening,
                skips_closing
            );
            let theirs = heard();
            let mut engine = Engine::default();
            let program = Program {
                opening: opening.into(),
                closing: closing.into(),
                raises_pipboy,
                fit: [Fit::AsMade, Fit::ShowAll, Fit::Stretch, Fit::Fill][fit as usize],
                target: has_target.then_some(target),
                skips_opening,
                skips_closing,
                ..Program::new("remoteaccess")
            };
            let program = open(program, &mut engine);
            assert_eq!(heard(), theirs);
            run((program, GENERIC), random, engine, &commands);
        }
        write(CONSOLE, 0, before);
        // Nothing is open any more, and the name of the last program is the game's.
        call!(
            0x1_40b3_3810,
            fn(Address, Address, Address, u32, u32, Address, Address, bool, bool),
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            false,
            false
        );
    });
    assert!(commands.get() > 80);
}
