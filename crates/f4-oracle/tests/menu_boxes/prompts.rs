//! The line at the edge of the screen that says what a key does.

use f4_core::{name::Name, random::Random};
use f4_ui::names::Named as _;
use f4_ui::{
    Reaction, Value,
    menu::Action,
    menus::prompt::{self, Prompt},
    movie::screen::Fit,
    names::GameMenu,
};
use f4_world::{MessageKind, Payload};

use super::{
    boxes::NOTE,
    engine::Engine,
    pair::{FRAME, Keys, Original, Pair},
    stage::{Address, any_menu, begin_anew, call, change, heard, read, say, text, with_menus, write, zeros},
};

const PROMPT: Original = Original {
    make: 0x1_40ba_8b40,
    destroy: 0x1_40ba_8de0,
    receive: Some(0x1_40ba_8f30),
    advance: Some(0x1_40ba_90c0),
    functions: Some(0x1_40ba_91d0),
    call: 0x1_40ba_91f0,
};
const KEYS: Keys = Keys::Event { wants: 0x1_40ba_9300, handle: 0x1_40ba_9360, tells: true };

const ACTIONS: [&str; 3] = ["Activate", "Pipboy", "Jump"];

/// An `IPromptMenuRequest`, in the message that brings it.
fn request(prompt: &Prompt<u32>) -> Address {
    extern "win64" fn nothing(_: Address) {}
    extern "win64" fn accept(request: Address) {
        say(format!("accept {}", read::<u32>(request, 0x28)));
    }
    extern "win64" fn is_offered(request: Address) -> bool {
        IS_OFFERED.get() && request != 0
    }
    let table = zeros(0x18);
    write(table, 0, nothing as extern "win64" fn(Address));
    write(table, 8, accept as extern "win64" fn(Address));
    write(table, 0x10, is_offered as extern "win64" fn(Address) -> bool);
    let request = zeros(0x30);
    // `IPromptMenuRequest::IPromptMenuRequest`, which gives the usual duration.
    call!(0x1_40ba_8aa0, fn(Address) -> Address, request);
    assert_eq!(read::<f32>(request, 0x20), prompt::Settings::default().seconds);
    write(request, 0, table);
    write(request, 8, 2_u32);
    call!(0x1_41b4_1d40, fn(Address, Address) -> Address, request + 0x10, text(&prompt.action));
    call!(0x1_41b4_2740, fn(Address, Address) -> Address, request + 0x18, text(&prompt.text));
    write(request, 0x20, prompt.seconds);
    write(request, 0x24, prompt.is_held);
    write(request, 0x28, prompt.offer);
    let data = zeros(0x20);
    write(data, 0x18, request);
    data
}

thread_local! {
    static IS_OFFERED: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

fn any_prompt(random: &mut Random, offer: u32) -> Prompt<u32> {
    let texts = ["Level up", "$LEVEL UP", "Press <font>this</font>", ""];
    Prompt {
        action: Name::new(ACTIONS[random.below(3) as usize]),
        text: texts[random.below(4) as usize].into(),
        seconds: [0.0, 0.0625, 1.2345, 20.0][random.below(4) as usize],
        is_held: random.below(2) == 0,
        offer,
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn prompts_come_and_go_the_same() {
    let mut counts = std::collections::BTreeMap::<&str, u32>::new();
    with_menus(&[NOTE], || {
        for round in 0..60 {
            begin_anew();
            IS_OFFERED.set(true);
            let random = &mut Random::new(round + 1);
            let first = any_prompt(random, 1);
            let data = request(&first);
            let mut pair = Pair::new(("PromptMenu", Fit::Stretch), PROMPT, prompt::kind(), Engine::default(), data);
            let message = pair.engine.prompts.wrap(GameMenu::Prompt.name(), MessageKind::Show, first);
            assert_eq!(pair.open(data, message.payload), Reaction::Handled);
            for number in 2..50 {
                let step = random.below(8);
                let name = match step {
                    0 => {
                        let next = any_prompt(random, number);
                        let data = request(&next);
                        let message = pair.engine.prompts.wrap(GameMenu::Prompt.name(), MessageKind::ShowAgain, next);
                        pair.tell(MessageKind::ShowAgain, data, message.payload);
                        "another"
                    }
                    1 => {
                        let menu = any_menu(random);
                        change(|facts| {
                            if random.below(2) == 0 { facts.open.clear() } else { facts.open.push(menu.to_owned()) }
                        });
                        let other = super::stage::name(menu);
                        pair.theirs.run(|there| call!(0x1_40ba_9500, fn(Address, Address) -> u32, there + 0xe0, other));
                        "menus"
                    }
                    2 if random.below(3) == 0 => {
                        let is_shown = random.below(2) == 0;
                        pair.engine.is_saving_shown = is_shown;
                        write(pair.theirs.menu, 0x130, is_shown);
                        write(pair.theirs.menu, 0x138, true);
                        "saving"
                    }
                    6 if random.below(4) == 0 => {
                        // Without a new one, the prompt that is there begins anew.
                        pair.tell(MessageKind::ShowAgain, 0, Payload::None);
                        "again"
                    }
                    3 if random.below(4) == 0 => {
                        IS_OFFERED.set(false);
                        pair.engine.is_offered = false;
                        "over"
                    }
                    4 | 5 => {
                        pair.advance(FRAME);
                        let action = Action {
                            name: Name::new(ACTIONS[random.below(3) as usize]),
                            value: random.below(2) as f32,
                            held: [0.0, 0.1, 0.3, 0.5][random.below(4) as usize],
                            is_forbidden: false,
                        };
                        if pair.press(KEYS, &action) { "taken" } else { "pressed" }
                    }
                    _ => "time",
                };
                *counts.entry(name).or_default() += 1;
                pair.advance([FRAME, 0.25][random.below(2) as usize]);
            }
            pair.call("getButtonFromUserEvent", &["Jump".into()]);
            pair.call("getButtonFromUserEvent", &[Value::Integer(3)]);
            pair.close(0, Payload::None);
            heard();
        }
    });
    println!("{counts:?}");
    assert!(counts.len() == 8 && counts.values().all(|count| *count >= 20));
}
