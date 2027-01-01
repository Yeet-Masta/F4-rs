//! Functions of a made-up game, which both machines call. What they do is written down, so that the order can be
//! compared.
//!
//! All of them take a text and a number, and give a number.

use std::{cell::RefCell, sync::Arc, thread::LocalKey, time::Duration};

use f4_script::{Call, Class, Natives, Object, Waiting};

use super::compiled::{self, Function};

/// A function of the game.
pub struct Deed {
    pub name: &'static str,
    /// Whether it is called on an object of the class [`Pawn`]. All others are global, in the class [`Game`].
    pub is_method: bool,
    pub is_latent: bool,
    pub is_immediate: bool,
}

const fn deed(name: &'static str, is_method: bool, is_latent: bool, is_immediate: bool) -> Deed {
    Deed { name, is_method, is_latent, is_immediate }
}

pub const DEEDS: [Deed; 9] = [
    deed("Tell", false, false, true),
    deed("Ask", false, false, false),
    deed("Wait", false, true, false),
    deed("WaitNow", false, true, true),
    deed("Refuse", false, true, false),
    deed("Spend", false, false, true),
    deed("SpendLate", false, false, false),
    deed("Touch", true, false, false),
    deed("Stay", true, true, false),
];

/// What the game of one of the machines did.
#[derive(Debug, Default)]
pub struct Diary {
    /// What was called, by which stack.
    pub events: Vec<String>,
    /// The stacks that wait, in the order in which they began.
    pub waiting: Vec<u32>,
    /// The time in milliseconds.
    now: u64,
    /// How much later it is each time that somebody looks at the clock.
    pub tick: u64,
}

impl Diary {
    /// Does what a function says. Returns nothing if it takes time and could not begin.
    pub fn act(&mut self, name: &str, stack: u32, who: &str, number: i32) -> Option<i32> {
        self.events.push(format!("{stack}: {name} {} {number}", who.to_lowercase()));
        match name {
            "Wait" | "WaitNow" | "Stay" => self.waiting.push(stack),
            "Spend" | "SpendLate" => self.now += number.unsigned_abs() as u64,
            "Touch" => self.now += 1,
            "Refuse" => return None,
            _ => {}
        }
        Some(number.wrapping_mul(2))
    }

    /// Looks at the clock.
    pub fn look_at_clock(&mut self) -> u64 {
        let now = self.now;
        self.now += self.tick;
        now
    }
}

thread_local! {
    pub static OURS: RefCell<Diary> = RefCell::default();
    pub static THEIRS: RefCell<Diary> = RefCell::default();
}

/// The clock of a diary.
pub fn clock(diary: &'static LocalKey<RefCell<Diary>>) -> impl FnMut() -> Duration {
    || Duration::from_millis(diary.with_borrow_mut(Diary::look_at_clock))
}

/// The class with the global functions.
pub enum Game {}

impl Class for Game {
    const NAME: &'static str = "Game";
}

/// The class of the game that things have.
pub enum Pawn {}

impl Class for Pawn {
    const NAME: &'static str = "Pawn";
}

/// The functions for the port.
pub fn natives<E: 'static>() -> Natives<E> {
    fn act(name: &str, call: &Call<'_>, who: &str, number: i32) -> Option<i32> {
        OURS.with_borrow_mut(|diary| diary.act(name, call.stack().0, who, number))
    }

    let mut natives = Natives::default();
    for &Deed { name, is_method, is_latent, is_immediate } in &DEEDS {
        let now = move |call: &mut Call<'_>, _: &mut E, who: Arc<str>, number: i32| {
            act(name, call, &who, number).unwrap_or_default()
        };
        let later = move |call: &mut Call<'_>, _: &mut E, who: Arc<str>, number: i32| -> Option<Waiting<i32>> {
            act(name, call, &who, number).map(|_| call.waiting())
        };
        let on_pawn =
            move |call: &mut Call<'_>, engine: &mut E, _: Object<Pawn>, who, number| now(call, engine, who, number);
        let on_pawn_later =
            move |call: &mut Call<'_>, engine: &mut E, _: Object<Pawn>, who, number| later(call, engine, who, number);
        match (is_method, is_latent) {
            (false, false) => _ = natives.class::<Game>().function(name, now),
            (false, true) => _ = natives.class::<Game>().function(name, later),
            (true, false) => _ = natives.class::<Pawn>().method(name, on_pawn),
            (true, true) => _ = natives.class::<Pawn>().method(name, on_pawn_later),
        }
        if is_immediate {
            natives.class::<Game>().immediate(&[name]);
        }
    }
    natives
}

/// The scripts that declare the functions.
pub fn classes() -> [compiled::Class; 2] {
    let functions = |wanted: bool| {
        let deeds = DEEDS.iter().filter(move |deed| deed.is_method == wanted);
        let declared = deeds.map(|deed| {
            let signature = format!("int {}(string who, int number)", deed.name);
            Function { is_native: true, is_global: !wanted, ..Function::new(&signature, "", "") }
        });
        // The game does not have this one.
        let missing = Function { is_native: true, ..Function::global("int Missing(string who, int number)", "", "") };
        vec![("", declared.chain([missing]).collect())]
    };
    [
        compiled::Class { name: Game::NAME, states: functions(false), ..compiled::Class::default() },
        compiled::Class { name: Pawn::NAME, states: functions(true), ..compiled::Class::default() },
    ]
}
