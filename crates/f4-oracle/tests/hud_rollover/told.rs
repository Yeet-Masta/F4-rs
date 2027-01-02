//! What is told to both parts, made up by chance, and as the game's events have it.

use std::sync::atomic::{AtomicU32, Ordering};

use f4_core::random::Random;
use f4_ui::{
    hud::{
        quick_container::{Contents, Kind},
        rollover::Prompt,
    },
    items::shown::{Pages, Shown, Wearing},
};
use f4_world::ReferenceKey;

use super::world::{Address, exact_name, get, memory, name, set, text};

/// True once in so many times.
pub fn once_in(times: u32, random: &mut Random) -> bool {
    random.below(times) == 0
}

/// One of these.
pub fn one_of<T: Copy>(choices: &[T], random: &mut Random) -> T {
    choices[random.below(choices.len() as u32) as usize]
}

/// What the key and the button of a gamepad for an action are called.
pub fn button_names(action: &str, keys: u32) -> [String; 2] {
    let place = ["Activate", "ReadyWeapon", "Jump"].iter().position(|known| *known == action).expect("a known action");
    let place = (place + keys as usize) % 3;
    let (key, button) = (["E", "R", "T"][place], ["Xenon_A", "Xenon_X", "Xenon_Y"][place]);
    [key.to_owned(), button.to_owned()]
}

/// How the player has changed the buttons of the game.
pub static KEYS: AtomicU32 = AtomicU32::new(0);

/// `UIUtils::GetAllButtonsForUserEvent`
pub extern "win64" fn find_buttons(action: Address, key: Address, gamepad: Address) {
    let keys = KEYS.load(Ordering::Relaxed);
    for (into, name) in [key, gamepad].into_iter().zip(button_names(&text(get(action, 0)), keys)) {
        set(into, 0, exact_name(&name));
    }
}

const TEXTS: [&str; 7] = [
    "Take",
    "",
    "Unlock\n[Requires Key]",
    "$TAKE",
    "Cap\u{e9}",
    "A very long name of something",
    "<b>Bold</b> &amp; old",
];

/// A `ShowRolloverParameters`, or none.
pub fn prompt_event(prompt: Option<&Prompt>) -> Address {
    let event = memory(0x40);
    if let Some(prompt) = prompt {
        set(event, 0, [&prompt.name, &prompt.button, &prompt.second_button].map(|text| name(text)));
        let Prompt { is_enabled, is_second_enabled, is_holotape, is_legendary, is_tagged, .. } = *prompt;
        set(event, 0x18, [is_enabled, is_second_enabled, is_holotape, is_legendary, is_tagged]);
        set(event, 0x28, true);
    }
    event
}

/// A prompt whose words the game does not know in another spelling.
pub fn some_prompt(random: &mut Random) -> Prompt {
    let mut text = || one_of(&TEXTS, random).to_owned();
    let [name, button, second_button] = [text(), text(), text()];
    Prompt {
        name,
        button,
        second_button,
        is_enabled: once_in(2, random),
        is_second_enabled: once_in(2, random),
        is_holotape: once_in(2, random),
        is_legendary: once_in(2, random),
        is_tagged: once_in(2, random),
    }
}

pub fn some_contents(key: ReferenceKey, random: &mut Random) -> Contents {
    let count = random.below(6) as usize;
    let kind = one_of(&Kind::ALL, random);
    let wearing = [Wearing::No, Wearing::Worn, Wearing::RightHand];
    let lines: Vec<_> = (0..count)
        .map(|_| Shown {
            name: one_of(&TEXTS, random).to_owned(),
            count: random.below(4),
            wearing: one_of(&wearing, random),
            pages: one_of(&[Pages::WEAPONS, Pages::JUNK | Pages::FAVORITES], random),
            is_favorite: once_in(2, random),
            is_legendary: once_in(2, random),
            is_tagged: once_in(2, random),
            is_better: once_in(2, random),
        })
        .collect();
    Contents {
        container: key,
        inventory: key,
        name: one_of(&TEXTS, random).into(),
        button: kind.button(),
        perk_button: one_of(&["", "Hotwire"], random).into(),
        chosen: (count > 0 && !once_in(5, random)).then(|| random.below(count as u32) as usize),
        kind,
        lines,
        is_perk_enabled: once_in(2, random),
        is_enabled: once_in(2, random),
        is_menu_enabled: once_in(2, random),
        is_new: once_in(3, random),
        fits_anew: once_in(3, random),
        is_locked: false,
        has_dropped: false,
        is_used: false,
    }
}

/// A `QuickContainerStateData`, or none.
pub fn contents_event(contents: Option<&Contents>) -> Address {
    const INLINE: u32 = 1 << 31;
    let event = memory(0xd0);
    set(event, 0, INLINE);
    let Some(contents) = contents else { return event };
    for (place, shown) in contents.lines.iter().enumerate() {
        let item = event.wrapping_byte_add(8 + place * 0x18);
        set(item, 0, exact_name(&shown.name));
        set(item, 8, [shown.count, shown.wearing as u32, shown.pages.bits()]);
        set(item, 0x14, [shown.is_legendary, shown.is_favorite, shown.is_tagged, shown.is_better]);
    }
    set(event, 0x80, contents.lines.len() as u32);
    set(event, 0x90, exact_name(contents.button));
    set(event, 0x98, name(&contents.name));
    set(event, 0xa0, exact_name(&contents.perk_button));
    set(event, 0xa8, contents.chosen.map_or(-1, |line| line as i32));
    set(event, 0xac, Kind::ALL.iter().position(|kind| *kind == contents.kind).unwrap() as u32);
    let Contents { is_perk_enabled, is_new, is_enabled, is_menu_enabled, fits_anew, .. } = *contents;
    set(event, 0xb0, [is_perk_enabled, is_new, false, false, is_enabled, is_menu_enabled, fits_anew, false]);
    set(event, 0xb8, true);
    event
}
