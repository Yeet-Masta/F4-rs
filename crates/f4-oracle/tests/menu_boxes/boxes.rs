//! Message boxes, and menus that are hardly more than their movie.

use f4_core::random::Random;
use f4_ui::{
    Reaction, Value,
    menus::message::{self, Question, Topic},
    movie::screen::Fit,
};
use f4_world::{MessageKind, Payload};

use super::{
    engine::Engine,
    pair::{FRAME, Original, Pair, note_function},
    stage::{
        Address, Replacement, begin_anew, call, change, global, heard, read, say, text, the, with_menus, write, zeros,
    },
};

/// So that the game says which functions a movie gets.
pub const NOTE: Replacement = (0x1_4211_0390, note_function as *const std::ffi::c_void);

const MESSAGE: Original = Original {
    make: 0x1_412a_dcb0,
    destroy: 0x1_412a_ddd0,
    receive: Some(0x1_412a_dee0),
    advance: None,
    functions: Some(0x1_412a_de40),
    call: 0x1_412a_de80,
};

/// An `IMessageBoxCallback` that says which button was pressed.
fn asker(number: u32) -> Address {
    extern "win64" fn answer(asker: Address, button: u8) {
        say(format!("answer {} {button}", read::<u32>(asker, 0x10)));
    }
    extern "win64" fn destroy(_: Address) {}
    let table = zeros(0x10);
    write(table, 0, destroy as extern "win64" fn(Address));
    write(table, 8, answer as extern "win64" fn(Address, u8));
    let asker = zeros(0x18);
    write(asker, 0, table);
    write(asker, 8, 1_u32);
    write(asker, 0x10, number);
    asker
}

const TEXTS: [&str; 7] =
    ["Take it?", "take IT?", "Line one\r\nline two\r\n", "  ", "", "A much longer text, which needs \r more \n", "No"];
const BUTTONS: [&str; 6] = ["Yes", "$OK", " ", "Something longer to say", "", "No"];

fn one_question(random: &mut Random, number: u32, pair: &mut Engine) {
    let pick = |random: &mut Random, from: &'static [&str]| from[random.below(from.len() as u32) as usize];
    let content = pick(random, &TEXTS);
    let topic = if random.below(4) == 0 { Topic::Warning(random.below(6) as u8) } else { Topic::Game };
    let their_topic = match topic {
        Topic::Game => 26,
        Topic::Warning(number) => number.into(),
    };
    let has_asker = random.below(4) > 0;
    let theirs_asks = if has_asker { asker(number) } else { 0 };
    let ours_asks = has_asker.then_some(number);
    let questions = the(global::QUESTIONS);
    let header = text("Title");
    let body = text(content);
    let is_once = random.below(2) == 0;
    let question = match random.below(4) {
        0 => {
            call!(
                0x1_412a_da10,
                fn(Address, Address, Address, Address, u32, bool),
                questions,
                header,
                body,
                theirs_asks,
                their_topic,
                is_once
            );
            Question::notice(content, topic, ours_asks)
        }
        1 => {
            let no_is_first = random.below(2) == 0;
            call!(
                0x1_412a_da60,
                fn(Address, Address, Address, Address, u32, bool, bool),
                questions,
                header,
                body,
                theirs_asks,
                their_topic,
                no_is_first,
                is_once
            );
            Question::yes_or_no(content, no_is_first, topic, ours_asks)
        }
        _ => {
            let buttons: Vec<_> = (0..=random.below(5)).map(|_| pick(random, &BUTTONS)).collect();
            let strings = zeros(16 * buttons.len());
            for (place, button) in buttons.iter().enumerate() {
                call!(0x1_4004_4040, fn(Address, Address, usize) -> bool, strings + 16 * place, text(button), 0);
            }
            // A `BSScrapArray`
            let list = zeros(0x20);
            write(list, 8, strings);
            write(list, 0x10, buttons.len() as u32);
            write(list, 0x18, buttons.len() as u32);
            let is_modal = random.below(2) == 0;
            call!(
                0x1_412a_d4e0,
                fn(Address, Address, Address, Address, u32, Address, bool, bool),
                questions,
                header,
                body,
                theirs_asks,
                their_topic,
                list,
                is_modal,
                is_once
            );
            let question = Question { is_modal, is_once, ..Question::new(content, buttons, topic, ours_asks) };
            pair.questions.ask(question);
            return;
        }
    };
    if is_once { pair.questions.ask_once(question) } else { pair.questions.ask(question) }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn message_boxes_ask_and_answer_the_same() {
    let steps = std::cell::RefCell::new([0_u32; 2]);
    with_menus(&[NOTE], || {
        for round in 0..60 {
            begin_anew();
            let random = &mut Random::new(round + 1);
            // `MessageMenuManager::MessageMenuManager`
            write(global::QUESTIONS, 0, zeros(0x50));
            call!(0x1_412a_d040, fn(Address) -> Address, the(global::QUESTIONS));
            let mut pair = Pair::new(("MessageBoxMenu", Fit::Fill), MESSAGE, message::kind(), Engine::default(), 0);
            if round % 10 == 0 {
                assert_eq!(pair.open(0, Payload::None), Reaction::Refused, "nobody asks");
            }
            for number in 0..=random.below(5) {
                one_question(random, number, &mut pair.engine);
            }
            // `ShowMessages`, which the game does behind each question.
            heard();
            call!(0x1_412a_dbd0, fn(Address), the(global::QUESTIONS));
            assert_eq!(heard(), ["MessageBoxMenu 1"]);
            assert!(message::opening(&pair.engine.questions, false).is_some());
            if random.below(4) == 0 {
                change(|facts| facts.open.push("PauseMenu".to_owned()));
            }
            if round % 7 == 0 {
                write(global::IS_LOADING, 0, true);
                change(|facts| facts.open.push("LoadingMenu".to_owned()));
                assert_eq!(pair.open(0, Payload::None), Reaction::Refused, "the game loads");
                call!(0x1_412a_dbd0, fn(Address), the(global::QUESTIONS));
                assert_eq!(heard(), [""; 0]);
                assert!(message::opening(&pair.engine.questions, true).is_none());
                write(global::IS_LOADING, 0, false);
                change(|facts| facts.open.retain(|menu| menu != "LoadingMenu"));
            }
            assert_eq!(pair.open(0, Payload::None), Reaction::Handled);
            let mut number = 10;
            loop {
                let step = random.below(7);
                match step {
                    0 | 1 => pair.advance(FRAME),
                    2 if number < 16 => {
                        number += 1;
                        one_question(random, number, &mut pair.engine);
                        heard();
                    }
                    3 => pair.call("PlayFocusSound", &[]),
                    4 if random.below(3) == 0 => {
                        // `DisableCurrentWarningContext`, which only tools for who makes the game call.
                        call!(0x1_412a_dbb0, fn(Address), the(global::QUESTIONS));
                        pair.engine.questions.silence();
                    }
                    5 if random.below(3) == 0 && !pair.engine.questions.is_empty() => {
                        assert_eq!(pair.tell(MessageKind::Hide, 0, Payload::None), Reaction::Refused);
                    }
                    _ => {
                        let button = random.below(3);
                        let button = if step == 6 { Value::Integer(button as i32) } else { Value::Unsigned(button) };
                        pair.call("onButtonPress", &[button]);
                        steps.borrow_mut()[0] += 1;
                        if pair.engine.questions.is_empty() && random.below(2) == 0 {
                            break;
                        }
                    }
                }
            }
            steps.borrow_mut()[1] += pair.compared;
            pair.close(0, Payload::None);
        }
    });
    assert!(steps.take().iter().zip([200, 500]).all(|(count, least)| *count >= least));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_edges_go_before_their_menu() {
    use f4_ui::menus::generic::vignette;
    const VIGNETTE: Original = Original {
        make: 0x1_40be_9cb0,
        // `GameMenuBase::~GameMenuBase`
        destroy: 0x1_40b3_25a0,
        receive: Some(0x1_40be_9d60),
        advance: None,
        functions: Some(0x1_40be_9de0),
        call: 0x1_40be_9e00,
    };
    with_menus(&[NOTE], || {
        begin_anew();
        let mut pair = Pair::new(("VignetteMenu", Fit::Stretch), VIGNETTE, vignette::kind(), Engine::default(), 0);
        assert_eq!(pair.open(0, Payload::None), Reaction::Handled);
        for _ in 0..20 {
            pair.advance(FRAME);
        }
        assert_eq!(pair.tell(MessageKind::Hide, 0, Payload::None), Reaction::Refused);
        for _ in 0..60 {
            pair.advance(FRAME);
        }
        pair.call("OnAnimateOutComplete", &[]);
        pair.close(0, Payload::None);
    });
}
