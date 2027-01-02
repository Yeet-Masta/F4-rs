//! Values that are told: `Fact` and `Watch` against `BSTValueEventSource` and `BSTValueEventSink`, and the message about
//! saving.

use std::fmt::Debug;

use f4_oracle::game::game;
use f4_ui::{
    buttons::SaveMessage,
    hud::values::{
        Fact, Watch,
        saving::{Display, Event, SaveNews, Texts},
        survival::{Delay, LoweredDifficulty},
    },
};
use proptest::{prelude::*, test_runner::TestRunner};

use super::{
    cases,
    player::Replaced,
    world::{Address, Given, World, call, get, lock, memory, set, stand_ins, text},
};

/// Where the functions for a type of event are, and where its objects have what.
struct Original {
    make_source: usize,
    drop_source: usize,
    /// `SetValue`, if there is one for this type.
    tell: Option<usize>,
    update: usize,
    clear: usize,
    /// `ClearValueIfHasValue`, the same.
    forget: Option<usize>,
    make_sink: usize,
    drop_sink: usize,
    copy: usize,
}

const AMMUNITION: Original = Original {
    make_source: 0x1_40a5_6c20,
    drop_source: 0x1_40a5_96d0,
    tell: Some(0x1_40a1_b430),
    update: 0x1_40a1_b500,
    clear: 0x1_40a1_ad50,
    forget: None,
    make_sink: 0x1_40a1_2410,
    drop_sink: 0x1_40a1_3b20,
    copy: 0x1_40a1_5e60,
};
const EXPERIENCE: Original = Original {
    make_source: 0x1_40a6_b440,
    drop_source: 0x1_40a6_d480,
    tell: None,
    update: 0x1_40a7_5140,
    clear: 0x1_40a7_0300,
    forget: Some(0x1_40a7_05d0),
    make_sink: 0x1_40a2_f210,
    drop_sink: 0x1_40a2_f6f0,
    copy: 0x1_40a2_fc40,
};

/// What `CopyEventData` answers.
#[derive(Clone, Copy)]
#[repr(C)]
struct Copied<T> {
    value: T,
    is_known: bool,
    is_news: bool,
}

/// What somebody does with a value, or somebody who shows it.
#[derive(Clone, Debug)]
enum Step<T> {
    Tell(T),
    Update(T),
    Clear,
    Forget,
    /// Somebody new wants to show it.
    Come,
    /// One of those who show it looks.
    Look(prop::sample::Index),
}

fn any_step<T: Clone + Debug + 'static>(value: impl Strategy<Value = T> + Clone) -> impl Strategy<Value = Step<T>> {
    prop_oneof![
        value.clone().prop_map(Step::Tell),
        value.prop_map(Step::Update),
        Just(Step::Clear),
        Just(Step::Forget),
        Just(Step::Come),
        any::<prop::sample::Index>().prop_map(Step::Look),
        any::<prop::sample::Index>().prop_map(Step::Look),
    ]
}

/// Compares series of steps with the game's own objects for a type of event.
fn compare<T: Copy + Debug + PartialEq + 'static>(
    original: &Original,
    value: impl Strategy<Value = T> + Clone + 'static,
) {
    let mut game = game();
    let _stand_ins = stand_ins(&mut game);
    let steps = prop::collection::vec(any_step(value), 1..40);
    let result = TestRunner::new(cases(500)).run(&steps, |steps| {
        let _world = World::new(Given::default());
        let source = memory(0x40);
        call!(original.make_source, (Address) -> Address, source);
        let mut fact = Fact::default();
        let mut watchers: Vec<(Address, Watch<T>)> = Vec::new();
        for step in &steps {
            match step {
                Step::Tell(value) => {
                    let Some(tell) = original.tell else { continue };
                    call!(tell, (Address, *const T), source, value);
                    fact.tell(*value);
                }
                Step::Update(value) => {
                    let is_new = call!(original.update, (Address, *const T) -> bool, source, value);
                    prop_assert_eq!(fact.update(*value), is_new);
                }
                Step::Clear => {
                    call!(original.clear, (Address), source);
                    fact.clear();
                }
                Step::Forget => {
                    let Some(forget) = original.forget else { continue };
                    call!(forget, (Address), source);
                    fact.forget();
                }
                Step::Come => {
                    let sink = memory(0x40);
                    call!(original.make_sink, (Address) -> Address, sink);
                    watchers.push((sink, Watch::default()));
                }
                Step::Look(index) => {
                    if watchers.is_empty() {
                        continue;
                    }
                    let index = index.index(watchers.len());
                    let (sink, watch) = &mut watchers[index];
                    let theirs = memory(size_of::<Copied<T>>());
                    /// Take back that there is news, but not the value.
                    const SEEN: u32 = 1;
                    call!(original.copy, (Address, Address, u32) -> Address, *sink, theirs, SEEN);
                    // The bool for news is behind that for the value, at the next place for a whole number.
                    let after = size_of::<T>();
                    let (is_known, is_news): (bool, bool) = (get(theirs, after), get(theirs, after + 4));
                    let known = is_known.then(|| get::<T>(theirs, 0));
                    let known = format!("{known:?}");
                    prop_assert_eq!(&format!("{:?}", fact.get()), &known);
                    prop_assert_eq!(watch.news(&fact).map(|news| format!("{news:?}")), is_news.then_some(known));
                }
            }
        }
        for (sink, _) in &watchers {
            call!(original.drop_sink, (Address), *sink);
        }
        call!(original.drop_source, (Address), source);
        Ok(())
    });
    result.unwrap_or_else(|failure| panic!("{failure}"));
}

/// `ExperienceMeterDisplayData`
#[derive(Clone, Copy, Debug)]
#[repr(C)]
struct Experience {
    amount: u32,
    percent: f32,
    is_new_level: bool,
    is_with_sound: bool,
    unused: [u8; 2],
}

/// As the game compares it: what comes without a sound is always news.
impl PartialEq for Experience {
    fn eq(&self, other: &Self) -> bool {
        (self.amount, self.percent, self.is_new_level) == (other.amount, other.percent, other.is_new_level)
            && self.is_with_sound
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn everybody_learns_of_the_same_news() {
    compare(&AMMUNITION, prop::array::uniform2(0..3_u32));
    let experience = (0..2_u32, prop::sample::select(vec![0.0, 0.5_f32]), any::<[bool; 2]>());
    let experience = experience.prop_map(|(amount, percent, [is_new_level, is_with_sound])| Experience {
        amount,
        percent,
        is_new_level,
        is_with_sound,
        unused: [0; 2],
    });
    compare(&EXPERIENCE, experience);
}

const EVENTS: [Event; 9] = [
    Event::Autosaving,
    Event::Quicksaving,
    Event::Quickloading,
    Event::Saved,
    Event::Loaded,
    Event::NoQuicksave,
    Event::CannotSave,
    Event::QuicksaveRefused,
    Event::AutosaveRefused,
];

/// A `GameUIModel`, with what it needs.
struct Model {
    world: World,
    model: Address,
    ui: Address,
}

impl Model {
    /// Where the game has the address of its `UI`, which has the time.
    const UI: usize = 0x1_458d_0898;

    fn new() -> Self {
        let mut world = World::new(Given::default());
        let (model, ui) = (memory(0xb0), memory(0x300));
        world.set_global(Self::UI, ui as u64);
        // The source of the message.
        call!(0x1_40a5_6c90, (Address) -> Address, model.wrapping_byte_add(0x30));
        Self { world, model, ui }
    }

    fn message(&self) -> Option<(String, String)> {
        let [words, sound] = [0x38, 0x40].map(|offset| text(get(self.model, offset)));
        get::<bool>(self.model, 0x48).then_some((words, sound))
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        call!(0x1_40a5_9760, (Address), self.model.wrapping_byte_add(0x30));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_is_said_about_saves() {
    let texts = Texts {
        autosaving: "Autosaving...".into(),
        quicksaving: "Quicksaving...".into(),
        no_quicksave: "No quicksave found.".into(),
        cannot_save: "You cannot save right now.".into(),
    };
    let mut game = game();
    let _stand_ins = stand_ins(&mut game);
    let display: Display = game.settings(0);
    let steps = prop::collection::vec((prop::option::weighted(0.3, 0..EVENTS.len()), 0..900_u64), 1..60);
    let result = TestRunner::new(cases(500)).run(&steps, |steps| {
        let model = Model::new();
        let (mut ours, mut now) = (SaveNews::default(), 1000);
        for (event, elapsed) in steps {
            now += elapsed;
            set(model.ui, 0x220, now);
            if let Some(number) = event {
                ours.take(EVENTS[number], &texts, &display, now);
                // The number, and that there is one.
                let event = [number as u32, 1];
                let receiver = model.model.wrapping_byte_add(0x18);
                call!(0x1_40a5_12d0, (Address, *const [u32; 2], Address) -> u32, receiver, &event, receiver);
            }
            ours.update(now);
            call!(0x1_40a5_11b0, (Address), model.model);
            let message = ours.message().get().map(|SaveMessage { text, sound }| {
                (text.to_string(), sound.map_or_else(String::new, |sound| sound.to_string()))
            });
            prop_assert_eq!(message, model.message());
        }
        Ok(())
    });
    result.unwrap_or_else(|failure| panic!("{failure}"));
}

/// What the box said that was opened last.
static BOX: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// `MessageMenuManager::CreateOKMessage`
///
/// # Safety
///
/// Only for the game.
unsafe extern "win64" fn open_box(_: Address, title: *const i8, message: *const i8) {
    assert_eq!(super::world::text_at(title), "");
    *lock(&BOX) = Some(super::world::text_at(message));
}

extern "win64" fn nothing() {}

#[test]
#[ignore = "needs the game's executable"]
fn the_box_about_survival_opens_in_the_same_frame() {
    /// `Main`, whether the loading screen is open, and the `HUDDataModel`.
    const MAIN: usize = 0x1_45aa_4278;
    const IS_LOADING: usize = 0x1_458d_08b3;
    const DATA: usize = 0x1_45a6_0a30;

    let mut game = game();
    let delay: Delay = game.settings(0);
    let _stand_ins = stand_ins(&mut game);
    let mut model = Model::new();
    // SAFETY: the signatures, but for arguments that nobody looks at. The other function asks all models of the HUD.
    let _replaced = unsafe {
        Replaced::new(&mut game, [(0x1_412a_da10, open_box as *const _), (0x1_40a5_1b60, nothing as *const _)])
    };
    let main = memory(0x40);
    set(main, 0x28, true);
    model.world.set_global(MAIN, main as u64);
    model.world.set_global(DATA, memory(0x1400) as u64);

    let mut ours = LoweredDifficulty::default();
    for frame in 0..40 {
        if frame % 15 == 3 {
            ours.announce(&delay);
            let receiver = model.model.wrapping_byte_add(0x20);
            call!(0x1_40a5_1560, (Address) -> u32, receiver);
        }
        let is_loading = frame % 4 == 1;
        // SAFETY: a bool in the image.
        unsafe { *game.global::<bool>(IS_LOADING) = is_loading };
        call!(0x1_40a5_1200, (Address), model.model);
        let theirs = lock(&BOX).take();
        assert_eq!(ours.is_due(is_loading).then_some(LoweredDifficulty::TEXT), theirs.as_deref(), "{frame}");
    }
    // SAFETY: as above.
    unsafe { *game.global::<bool>(IS_LOADING) = false };
}
