//! The game's own half of what the HUD tells: the models that decide which message, which news and which Vault Boy are
//! shown, with what they ask the rest of the game made up. The same happens to them and to ours.

use std::{
    ffi::{CString, c_char, c_void},
    sync::{Arc, Mutex},
};

use f4_core::{formulas::experience::Levels, name::Name};
use f4_forms::FormId;
use f4_oracle::game::Game;
use f4_ui::hud::{
    messages::Note,
    modes::{Mode, Part},
    notifications::{
        Animation, Around, Counted, Effect, Gain, Help, Notice, Objective, Picture, Progress, Quest, Texts, Told,
    },
    panel::Moment,
};
use proptest::prelude::*;

use super::{
    player::Replaced,
    world::{Address, call, get, lock, memory, name, set, text},
};

/// Files of the movie that show a Vault Boy. None is there for the last one.
const PICTURES: [&str; 3] = [
    r"Components\Quest Vault Boys\Act 1 Quest\MQ102_Out of Time.swf",
    r"Components\Quest Vault Boys\Act 1 Quest\MQ106_Reunions.swf",
    "",
];
const PERK_PICTURES: [&str; 2] =
    [r"Components\Magazine perks\MP_Live_Love.swf", r"Components\Magazine perks\MP_Picket Fences.swf"];
/// What marks a place, by the number of its kind: a cave, a city, and nothing that the game knows.
const PLACES: [u16; 3] = [0, 1, 200];

/// What the made-up game answers, and what it was asked to do.
#[derive(Debug, Default)]
struct Asked {
    help: Option<&'static str>,
    has_battle_music: bool,
    reminders: u32,
    /// How often somebody asked for help.
    help_asked: u32,
}

static ASKED: Mutex<Asked> = Mutex::new(Asked { help: None, has_battle_music: false, reminders: 0, help_asked: 0 });

/// `HelpMessageManager::UpdateHelpMessages`
unsafe extern "win64" fn next_help(_: Address, result: Address) {
    let mut asked = lock(&ASKED);
    asked.help_asked += 1;
    if let Some(help) = asked.help {
        set(result, 0, name(help));
        set(result, 8, true);
    }
}

/// `nsLevelUpMenu::TickLevelUpReminder`
extern "win64" fn remind() {
    lock(&ASKED).reminders += 1;
}

/// The music of a fight, of which only the address counts. What plays is 32 bytes behind it, or is something else.
const BATTLE: usize = 0x1000;

/// `BGSAudio::QBattleMusic`
extern "win64" fn battle_music() -> usize {
    BATTLE
}

/// `BSMusicManager::QCurrentMusic`
extern "win64" fn current_music() -> usize {
    if lock(&ASKED).has_battle_music { BATTLE + 0x20 } else { 1 }
}

extern "win64" fn nothing() {}

/// Lets the models ask the made-up game, until this is dropped.
pub fn stand_ins(game: &mut Game) -> Replaced {
    // SAFETY: the signatures of the functions, but for arguments that nobody looks at. The third is
    // `BSInputEventQueue::StartInputProcessing`.
    unsafe {
        Replaced::new(
            game,
            [
                (0x1_4127_6bf0, next_help as *const c_void),
                (0x1_40b3_a570, remind as *const _),
                (0x1_41b2_d300, nothing as *const _),
                (0x1_4082_fd60, battle_music as *const _),
                (0x1_4248_71e0, current_music as *const _),
            ],
        )
    }
}

/// Something that happens.
#[derive(Clone, Debug)]
pub enum Event {
    Note {
        text: &'static str,
        sound: Option<&'static str>,
        comes_once: bool,
        is_warning: bool,
    },
    Radio(&'static str),
    Clear,
    QuestStarted(usize),
    QuestFailed(usize),
    /// A quest with the number of its group, with experience that is counted for it, if that comes.
    QuestCompleted(usize, u8, Gain, Comes),
    Objective(usize, &'static str, Progress),
    /// A place, as a quest.
    Place(u16, Gain, Comes),
    Gain(Gain),
    Perk(usize, bool),
    CriticalHit,
    CriticalReady,
    Persuasion,
    /// A menu shows something about critical hits, or that somebody was persuaded.
    ShowsCritical(bool),
    ShowsPersuasion(bool),
    /// A workbench shows a special thing.
    Featured(bool),
    Help(Option<&'static str>),
    Battle(bool),
}

/// When the experience for news comes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comes {
    Before,
    After,
    Never,
}

pub fn any_gain() -> impl Strategy<Value = Gain> {
    // With the usual settings, level 1 takes 1000 points, and level 2 takes 1100.
    (1..3_u32, 0..1900_u32, prop::sample::select(vec![1.0, 7.5, 40.0, 130.0])).prop_map(|(level, before, points)| {
        let before = if level == 1 { before % 1000 } else { 1000 + before % 1100 };
        Gain { level, before: before as f32, points, comes_with_news: false }
    })
}

pub fn any_event() -> impl Strategy<Value = Event> {
    let texts = vec!["Stimpak Added", "Fuse Added", "You cannot do that now.", "Saved", "Too heavy", ""];
    let sound = prop::option::of(prop::sample::select(vec!["UISneakAttack", "UILockpickingUnlock"]));
    let note = (prop::sample::select(texts), sound, prop::bool::weighted(0.6), any::<bool>());
    let note =
        note.prop_map(|(text, sound, comes_once, is_warning)| Event::Note { text, sound, comes_once, is_warning });
    let comes = || prop::sample::select(vec![Comes::Before, Comes::Before, Comes::After, Comes::Never]);
    let with_news = || any_gain().prop_map(|gain| Gain { comes_with_news: true, ..gain });
    let progress = prop::sample::select(vec![
        Progress::Added { is_alternative: false },
        Progress::Added { is_alternative: true },
        Progress::Completed,
        Progress::Failed,
    ]);
    let objective = prop::sample::select(vec!["Find Nick", "Talk to Preston", "Take the key", ""]);
    prop_oneof![
        8 => note,
        1 => Just(Event::Radio("Diamond City Radio")),
        1 => Just(Event::Clear),
        2 => (0..3_usize).prop_map(Event::QuestStarted),
        1 => (0..3_usize).prop_map(Event::QuestFailed),
        2 => (0..3_usize, 0..7_u8, with_news(), comes())
            .prop_map(|(quest, group, gain, comes)| Event::QuestCompleted(quest, group, gain, comes)),
        5 => (0..3_usize, objective, progress).prop_map(|(quest, text, progress)| Event::Objective(quest, text, progress)),
        2 => (prop::sample::select(PLACES.to_vec()), with_news(), comes())
            .prop_map(|(kind, gain, comes)| Event::Place(kind, gain, comes)),
        3 => any_gain().prop_map(Event::Gain),
        2 => (0..2_usize, any::<bool>()).prop_map(|(file, has_sound)| Event::Perk(file, has_sound)),
        1 => prop::sample::select(vec![Event::CriticalHit, Event::CriticalReady, Event::Persuasion]),
        1 => any::<bool>().prop_map(Event::ShowsCritical),
        1 => any::<bool>().prop_map(Event::ShowsPersuasion),
        1 => prop::bool::weighted(0.3).prop_map(Event::Featured),
        2 => prop::option::of(prop::sample::select(vec!["Press E.", "Hold R."])).prop_map(Event::Help),
        1 => any::<bool>().prop_map(Event::Battle),
    ]
}

pub fn texts() -> Texts {
    let [started, completed, failed, discovered, or] =
        ["Started", "Completed", "Failed", "Discovered", "OR"].map(Arc::from);
    Texts { started, completed, failed, discovered, or }
}

/// What the models decided.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    note: Option<(String, String, [bool; 3])>,
    headline: Option<[String; 2]>,
    picture: Option<String>,
    objective: Option<(String, [bool; 2])>,
    help: Option<String>,
    experience: Option<Counted>,
    boy: Option<(String, u64, [bool; 3])>,
    reminders: u32,
    help_asked: u32,
}

/// Ours, with what it was asked to do.
#[derive(Debug, Default)]
pub struct Ours {
    asked: Asked,
}

impl Ours {
    /// Tells ours what happens.
    pub fn tell(&mut self, event: &Event, told: &mut Told, now: &Moment) {
        let texts = texts();
        let levels = Levels::default();
        let quest = |number: usize| Quest {
            form: FormId(number as u32 + 1),
            name: quest_name(number).into(),
            picture: PICTURES[number].into(),
        };
        let pauses = told.settings.pauses;
        let mut notify = |notice: Option<Notice>, gain: Option<(Gain, Comes)>| {
            let gain = |when| gain.filter(|(_, comes)| *comes == when).map(|(gain, _)| gain);
            if let Some(gain) = gain(Comes::Before) {
                told.notifications.gain(gain, &levels);
            }
            if let Some(notice) = notice {
                told.notifications.add(notice, now, &pauses);
            }
            if let Some(gain) = gain(Comes::After) {
                told.notifications.gain(gain, &levels);
            }
        };
        match *event {
            Event::Note { text, sound, comes_once, is_warning } => {
                let note = Note { sound: sound.map(Name::new), comes_once, is_warning, ..Note::new(text) };
                told.corner.add(note, &told.settings.messages);
            }
            Event::Radio(text) => told.corner.add(Note::radio(text), &told.settings.messages),
            Event::Clear => told.corner.clear(),
            Event::QuestStarted(number) => notify(Notice::quest_started(&quest(number), &texts), None),
            Event::QuestFailed(number) => notify(Notice::quest_failed(&quest(number), &texts), None),
            Event::QuestCompleted(number, group, gain, comes) => {
                notify(Notice::quest_completed(&quest(number), group, gain, &texts), Some((gain, comes)));
            }
            Event::Objective(number, text, progress) => {
                notify(Notice::objective(quest(number).form, &text.into(), progress, &texts), None);
            }
            Event::Place(kind, gain, comes) => {
                let kind = f4_ui::hud::markers::Kind::from_number(kind);
                notify(Notice::place_found(kind, "Concord".into(), gain, &texts), Some((gain, comes)));
            }
            Event::Gain(gain) => told.notifications.gain(gain, &levels),
            Event::Perk(file, has_sound) => {
                let sound = has_sound.then_some(FormId(file as u32 + 1));
                told.perks.add(Animation::Movie { file: PERK_PICTURES[file].into(), sound });
            }
            Event::CriticalHit => told.perks.add(Animation::CriticalHit),
            Event::CriticalReady => told.perks.add(Animation::CriticalReady),
            Event::Persuasion => told.perks.add(Animation::Persuasion),
            Event::ShowsCritical(is_shown) => told.perks.is_critical_shown = is_shown,
            Event::ShowsPersuasion(is_shown) => told.perks.is_persuasion_shown = is_shown,
            Event::Featured(is_featured) => told.is_item_featured = is_featured,
            Event::Help(help) => self.asked.help = help,
            Event::Battle(is_on) => self.asked.has_battle_music = is_on,
        }
    }

    /// Lets ours decide, and gives the sounds.
    pub fn update(&mut self, told: &mut Told, now: &Moment, modes: &[Mode], is_console_open: bool) -> Vec<Name> {
        let Asked { help, has_battle_music, reminders, help_asked } = &mut self.asked;
        let around = Around { now: *now, modes, is_console_open, has_battle_music: *has_battle_music };
        let next_help = || {
            *help_asked += 1;
            help.map(Arc::from)
        };
        let mut sounds = Vec::new();
        for effect in told.update(&around, next_help) {
            match effect {
                Effect::Play(sound) => sounds.push(sound),
                Effect::RemindOfLevel => *reminders += 1,
            }
        }
        sounds
    }

    pub fn shown(&self, told: &Told) -> Shown {
        let news = &told.notifications;
        Shown {
            note: told.corner.next().get().map(|note| {
                let sound = note.sound.map_or(String::new(), |sound| sound.to_string());
                (note.text.to_string(), sound, [note.comes_once, note.is_warning, note.is_radio])
            }),
            headline: news.headline().get().map(|headline| [headline.heading.to_string(), headline.name.to_string()]),
            picture: news.picture().get().map(|Picture(file)| file.to_string()),
            objective: news
                .objective()
                .get()
                .map(|Objective { text, is_over, is_alternative }| (text.to_string(), [*is_over, *is_alternative])),
            help: news.help().get().map(|Help(text)| text.to_string()),
            experience: news.experience().shown().get().copied(),
            boy: told.perks.shown().get().map(|animation| match animation {
                Animation::Movie { file, sound } => {
                    (file.to_string(), sound.map_or(0, |sound| u64::from(sound.0)), [false; 3])
                }
                Animation::CriticalHit => (String::new(), 0, [true, false, false]),
                Animation::CriticalReady => (String::new(), 0, [false, true, false]),
                Animation::Persuasion => (String::new(), 0, [false, false, true]),
            }),
            reminders: self.asked.reminders,
            help_asked: self.asked.help_asked,
        }
    }
}

fn quest_name(number: usize) -> &'static str {
    ["Out of Time", "Reunions", "When Freedom Calls"][number]
}

/// `HUDMessagesModel`, `HUDPerkVaultBoyModel` and `HUDNotificationsModel`.
pub struct Models {
    messages: Address,
    perks: Address,
    notifications: Address,
    quests: [Address; 3],
}

impl Models {
    /// What each listens to for a [featured](Event::Featured) item: the value, and whether there is one.
    const FEATURED: [usize; 2] = [0xb0, 0x198];

    /// The world has to be there already. Whoever listens to these can come and go.
    pub fn new() -> Self {
        *lock(&ASKED) = Asked::default();
        let [messages, perks, notifications] = [0x1_40a4_8780, 0x1_40a7_ac80, 0x1_40a6_4d70].map(|make| {
            let model = memory(0x400);
            call!(make, (Address) -> Address, model);
            model
        });
        let quests = [0, 1, 2].map(|number| {
            /// Where the record of a quest has the file of its picture.
            const PICTURE: usize = 0xe8;
            let quest = memory(0x400);
            set(quest, PICTURE, name(PICTURES[number]));
            quest
        });
        Self { messages, perks, notifications, quests }
    }

    /// Without a HUD, nobody tells the models what the player does.
    pub fn set_modes(&self, modes: &[Mode]) {
        let fits = |part: Part| part.shown().is_shown(modes);
        set(self.messages, 0x15c, fits(Part::Messages));
        for (offset, part) in [
            (0x34, Part::QuestUpdates),
            (0x54, Part::ExperienceMeter),
            (0x74, Part::TutorialText),
            (0x94, Part::Messages),
        ] {
            set(self.notifications, offset, fits(part));
        }
    }

    fn gain(&self, gain: &Gain) {
        call!(0x1_40a6_58d0, (Address, Address) -> u32, self.notifications, gain_data(gain));
    }

    /// Adds a `HUDNotificationEvent`. Another test compares how the game makes these.
    fn notify(&self, kind: &str, title: &str, [quest, objective, place]: [Address; 3], gain: Option<(Gain, Comes)>) {
        let event = memory(0x40);
        set(event, 0, name(kind));
        set(event, 0x8, super::world::exact_name(title));
        set(event, 0x10, [quest, objective, place]);
        if let Some((gain, _)) = &gain {
            set(event, 0x28, get::<[u32; 4]>(gain_data(gain), 0));
            set(event, 0x38, true);
        }
        let gain = |when| gain.filter(|(_, comes)| *comes == when).map(|(gain, _)| gain);
        if let Some(gain) = gain(Comes::Before) {
            self.gain(&gain);
        }
        // What listens to these events is the second part of the object.
        let listener = self.notifications.wrapping_byte_add(8);
        call!(0x1_40a6_5800, (Address, Address, usize) -> u32, listener, event, 0);
        if let Some(gain) = gain(Comes::After) {
            self.gain(&gain);
        }
    }

    /// Tells the game's models what happens.
    pub fn tell(&self, event: &Event) {
        /// Where a place on the map has its kind.
        const KIND: usize = 0x12;
        const GROUP: usize = 0xf7;
        let nothing: Address = std::ptr::null_mut();
        let text = |text: &str| CString::new(text).unwrap();
        let quest = |number: usize| [self.quests[number], nothing, nothing];
        match *event {
            Event::Note { text: what, sound, comes_once, is_warning } => {
                let (what, sound) = (text(what), sound.map(text));
                let sound = sound.as_ref().map_or(std::ptr::null(), |sound| sound.as_ptr());
                let send = (what.as_ptr(), sound);
                call!(
                    0x1_40ae_1e90,
                    (*const c_char, *const c_char, bool, bool),
                    send.0,
                    send.1,
                    comes_once,
                    is_warning
                );
            }
            Event::Radio(what) => call!(0x1_40ae_2af0, (*const c_char), text(what).as_ptr()),
            Event::Clear => call!(0x1_40ae_26e0, (),),
            Event::QuestStarted(number) => {
                self.notify("HDT_QUEST_ADDED", quest_name(number), quest(number), None);
            }
            Event::QuestFailed(number) => self.notify("HDT_QUEST_FAILED", quest_name(number), quest(number), None),
            Event::QuestCompleted(number, group, gain, comes) => {
                // Only when the news come does the game look at the group.
                set(self.quests[number], GROUP, group);
                self.notify("HDT_QUEST_COMPLETED", quest_name(number), quest(number), Some((gain, comes)));
            }
            Event::Objective(_, "", _) => {}
            Event::Objective(number, what, progress) => {
                let objective = memory(0x40);
                let (kind, title) = match progress {
                    Progress::Added { is_alternative } => {
                        set(objective, 0x20, u32::from(is_alternative));
                        let title = if is_alternative { format!("OR {what}") } else { what.to_owned() };
                        ("HDT_OBJECTIVE_ADDED", title)
                    }
                    Progress::Completed => ("HDT_OBJECTIVE_COMPLETED", format!("Completed: {what}")),
                    Progress::Failed => ("HDT_OBJECTIVE_FAILED", format!("Failed: {what}")),
                };
                self.notify(kind, &title, [self.quests[number], objective, nothing], None);
            }
            Event::Place(kind, gain, comes) => {
                let place = memory(0x40);
                set(place, KIND, kind);
                self.notify("HDT_LOCATION_DISCOVERED", "Concord", [nothing, nothing, place], Some((gain, comes)));
            }
            Event::Gain(gain) => self.gain(&gain),
            Event::Perk(file, has_sound) => {
                let (file_name, sound) = (name(PERK_PICTURES[file]), if has_sound { file + 1 } else { 0 });
                call!(0x1_40ae_2b70, (*const usize, usize), &file_name, sound);
            }
            Event::CriticalHit => call!(0x1_40ae_2c10, (),),
            Event::CriticalReady => call!(0x1_40ae_2c80, (),),
            Event::Persuasion => {
                // `HUDPerkVaultBoyData`, for which the game has no function of its own.
                let data = memory(0x18);
                set(data, 0, name(""));
                set(data, 0x12, true);
                call!(0x1_40a7_b230, (Address, Address, usize) -> usize, self.perks, data, 0);
            }
            Event::ShowsCritical(is_shown) => set(self.perks, 0x90, [is_shown, true]),
            Event::ShowsPersuasion(is_shown) => set(self.perks, 0xa8, [is_shown, true]),
            Event::Featured(is_featured) => {
                for (model, offset) in [self.messages, self.notifications].into_iter().zip(Self::FEATURED) {
                    set(model, offset, [is_featured, true]);
                }
            }
            Event::Help(help) => lock(&ASKED).help = help,
            Event::Battle(is_on) => lock(&ASKED).has_battle_music = is_on,
        }
    }

    /// Lets the models decide, in the order of `HUDDataModel::UpdateHUDModels`.
    pub fn update(&self) {
        call!(0x1_40a4_8bf0, (Address), self.messages);
        call!(0x1_40a7_aee0, (Address), self.perks);
        call!(0x1_40a6_5430, (Address), self.notifications);
    }

    pub fn shown(&self) -> Shown {
        let Self { messages, perks, notifications, .. } = *self;
        let text_at = |model, offset| text(get(model, offset));
        let has = |model, offset| get::<bool>(model, offset);
        let asked = lock(&ASKED);
        Shown {
            note: has(messages, 0x40).then(|| (text_at(messages, 0x28), text_at(messages, 0x30), get(messages, 0x38))),
            headline: has(notifications, 0x138).then(|| [text_at(notifications, 0x128), text_at(notifications, 0x130)]),
            picture: has(notifications, 0x110).then(|| text_at(notifications, 0x108)),
            objective: has(notifications, 0xf0).then(|| (text_at(notifications, 0xe0), get(notifications, 0xe8))),
            help: has(notifications, 0xc8).then(|| text_at(notifications, 0xc0)),
            experience: has(notifications, 0x224).then(|| Counted {
                points: get(notifications, 0x218),
                progress: get(notifications, 0x21c),
                reaches_level: has(notifications, 0x220),
                comes_with_news: has(notifications, 0x221),
            }),
            boy: has(perks, 0x60).then(|| (text_at(perks, 0x48), get(perks, 0x50), get(perks, 0x58))),
            reminders: asked.reminders,
            help_asked: asked.help_asked,
        }
    }
}

impl Drop for Models {
    fn drop(&mut self) {
        for (model, destroy) in
            [(self.notifications, 0x1_40a6_4ff0), (self.perks, 0x1_40a7_ad60), (self.messages, 0x1_40a4_8970)]
        {
            call!(destroy, (Address), model);
        }
    }
}

/// An `XPChangeData`.
pub fn gain_data(gain: &Gain) -> Address {
    let data = memory(0x10);
    set(data, 0, gain.level);
    set(data, 4, [gain.before, gain.points]);
    set(data, 0xc, gain.comes_with_news);
    data
}
