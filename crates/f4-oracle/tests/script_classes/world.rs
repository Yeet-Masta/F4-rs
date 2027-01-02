//! The port's side: a world that has what the functions need.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use f4_core::{name::Name, random::Random, settings::Source};
use f4_formats::script::Script;
use f4_forms::{
    FormId, Forms, Link, activator, added::AddedEntries, answer::Answer, condition::Conditions,
    dialogue::DialogueBranch, equipment, instance::Assembly, keyword, message, zone,
};
use f4_gameplay::{
    saved::Globals,
    scripts::{
        Basics,
        encounter_zone::ZonePeople,
        form::FormFacts,
        form_list::{AddedForms, ChangingLists},
        global_variable::Variables,
        instance_naming_rules::{ChangingRules, MergedRules},
        keyword::{ScriptEvent, StoryTeller},
        leveled_list::ChangingLeveledLists,
        message::{Help, Screen},
        terminal::Pipboy,
        topic::Talk,
        utility::{Pause, Setting, TimeAndChance},
        weapon::{HandPlace, Shooting, Shot},
    },
};
use f4_platform::settings::{
    Color,
    current::{self, CurrentSettings},
};
use f4_script::{Handle, NoScript, Request, Run, Surroundings, Value, Waiting};
use f4_world::{ActorKey, Reference, References, calendar::Calendar, places::zones::Zones};

use super::side::Side;

/// What is in the world: what the game made, and what is always there. The first two of each are actors.
pub const MADE: [FormId; 3] = [FormId(0xff00_0800), FormId(0xff00_0801), FormId(0xff00_0802)];
pub const PLACED: [FormId; 3] = [FormId(0x00ff_f010), FormId(0x00ff_f011), FormId(0x00ff_f012)];
/// Junk that the game made.
pub const MADE_FORM: FormId = FormId(0xff00_0900);

/// Everything in the world with its base.
pub fn things() -> impl Iterator<Item = FormId> {
    MADE.into_iter().chain(PLACED)
}

/// Whether something in the world is an actor.
pub fn is_actor(thing: FormId) -> bool {
    MADE[..2].contains(&thing) || PLACED[..2].contains(&thing)
}

/// Settings of the player's files: each type, and one of a type that scripts cannot change.
pub const SETTINGS: [&str; 7] =
    ["bOne:Test", "iTwo:Test", "fThree:Test", "sFour:Test", "SFive:Test", "uSix:Test", "rSeven:Test"];

pub struct World {
    pub forms: &'static Forms,
    pub requests: Vec<Request>,
    pub side: Side,
    pub globals: Globals,
    pub calendar: Calendar,
    pub lists: AddedForms,
    pub entries: AddedEntries,
    pub rules: MergedRules,
    pub references: References,
    pub zones: Zones,
    pub said: HashSet<FormId>,
    pub beginnings: BTreeSet<FormId>,
    pub random: Random,
    pub milliseconds: u64,
    pub is_in_menu: bool,
    pub has_begun: bool,
    /// What one sees in the world, with its base.
    pub bases: BTreeMap<FormId, FormId>,
    settings: CurrentSettings,
    /// What went away.
    pub gone: HashSet<FormId>,
}

impl World {
    pub fn new(forms: &'static Forms, seed: u32, random: Random, bases: BTreeMap<FormId, FormId>) -> Self {
        let mut references = References::default();
        for thing in things() {
            let new = if is_actor(thing) { Reference::actor(thing) } else { Reference::object(thing) };
            references.add(new).unwrap();
        }
        Self {
            forms,
            requests: Vec::new(),
            side: Side::new(seed),
            globals: Globals::default(),
            calendar: Calendar::default(),
            lists: AddedForms::default(),
            entries: AddedEntries::default(),
            rules: MergedRules::default(),
            references,
            zones: Zones::default(),
            said: HashSet::new(),
            beginnings: BTreeSet::new(),
            random,
            milliseconds: 0,
            is_in_menu: false,
            has_begun: true,
            bases,
            settings: settings(),
            gone: HashSet::new(),
        }
    }

    /// Sets the year, month, day, hour, days that have passed, and how fast time goes.
    pub fn set_calendar(&mut self, values: [f32; 6]) {
        let time = &mut self.calendar;
        [time.year, time.month, time.day, time.hour, time.days_passed, time.time_scale] = values;
    }

    fn id(&self, who: ActorKey) -> FormId {
        self.references.get(who.into()).unwrap().id()
    }
}

/// How one writes down a form that may be none.
pub fn or_0(form: Option<FormId>) -> FormId {
    form.unwrap_or(FormId(0))
}

/// The area that somebody is in, among some.
pub fn zone_of(side: &Side, who: FormId, zones: &[FormId]) -> FormId {
    zones[side.ask(format!("zone {who}")) as usize % 2]
}

impl Surroundings for World {
    fn script(&mut self, _: Name) -> Result<Script, NoScript> {
        Err(NoScript::Missing)
    }

    fn describe(&self, handle: Option<Handle>) -> String {
        match handle {
            Some(Handle::Form(form)) => form.to_string(),
            _ => panic!("no function here is about {handle:?}"),
        }
    }

    fn is_kind(&self, handle: Handle, class: Name) -> Option<bool> {
        let Handle::Form(form) = handle else { return Some(false) };
        Some(class != Name::new("ObjectReference") || things().any(|thing| thing == form))
    }

    fn is_there(&self, handle: Handle) -> bool {
        let Handle::Form(form) = handle else { return false };
        let is_known =
            || self.forms.type_of(form).is_some() || form == MADE_FORM || things().any(|thing| thing == form);
        !self.gone.contains(&form) && is_known()
    }
}

impl Basics for World {
    fn forms(&self) -> &Forms {
        self.forms
    }

    fn requests(&mut self) -> &mut Vec<Request> {
        &mut self.requests
    }
}

impl ChangingLists for World {
    fn added_forms(&self) -> &AddedForms {
        &self.lists
    }

    fn added_forms_mut(&mut self) -> &mut AddedForms {
        &mut self.lists
    }
}

impl ChangingLeveledLists for World {
    fn added_entries(&mut self) -> (&mut AddedEntries, &Forms) {
        (&mut self.entries, self.forms)
    }
}

impl ChangingRules for World {
    fn merged_rules(&mut self) -> (&mut MergedRules, &Forms) {
        (&mut self.rules, self.forms)
    }
}

impl FormFacts for World {
    fn thing(&self, thing: FormId) -> Option<(FormId, Option<&Assembly>)> {
        self.bases.get(&thing).map(|&base| (base, None))
    }

    fn thing_has_keyword(&self, thing: FormId, keyword: Link<keyword::Keyword>) -> bool {
        self.side.ask(format!("has {thing} {keyword}", keyword = keyword.id)).is_multiple_of(2)
    }

    fn player_knows(&self, form: FormId) -> bool {
        self.side.ask(format!("knows {form}")).is_multiple_of(2)
    }

    fn magic_cost(&self, magic: FormId) -> f32 {
        cost(&self.side, magic)
    }
}

/// What magic costs, which can be more than fits into a whole number.
pub fn cost(side: &Side, magic: FormId) -> f32 {
    let cost = side.ask(format!("cost {magic}"));
    if cost.is_multiple_of(7) { 3e9 } else { cost as f32 / 1000.0 }
}

impl Variables for World {
    fn variables(&self) -> (&Globals, &Calendar) {
        (&self.globals, &self.calendar)
    }

    fn variables_mut(&mut self) -> (&mut Globals, &mut Calendar) {
        (&mut self.globals, &mut self.calendar)
    }
}

impl StoryTeller for World {
    fn has_begun(&self) -> bool {
        self.has_begun
    }

    fn tell(&mut self, event: ScriptEvent, waiting: Option<Waiting<bool>>) {
        let ScriptEvent { keyword, place, references: [first, second], values: [a, b] } = event;
        let (place, first, second) = (or_0(place.map(|place| place.id)), or_0(first), or_0(second));
        self.side.does(format!("story {} {place} {first} {second} {a} {b}", keyword.id));
        if let Some(waiting) = waiting {
            self.side.does(format!("{} waits for the story", waiting.stack()));
        }
    }
}

impl Screen for World {
    fn text_of(&self, _: Link<message::Message>) -> String {
        self.side.text.clone()
    }

    fn holds_for_player(&self, _: &Conditions) -> bool {
        // The text is asked for once before all buttons.
        CONDITIONS.with_borrow_mut(Side::next_condition)
    }

    fn show_notice(&mut self, text: &str) {
        self.side.does(format!("notice {text}"));
    }

    fn show_box(&mut self, text: String, buttons: Vec<String>, waiting: Waiting<i32>) {
        self.side.does(format!("box {text} with {buttons:?} for {}", waiting.stack()));
    }

    fn show_help(&mut self, help: Help) {
        let Help { message, event, seconds, pause, times, context, priority } = help;
        let (message, seconds, pause) = (message.id, Side::number(seconds), Side::number(pause));
        self.side.does(format!("help {message} {event} {seconds} {pause} {times} {context} {priority}"));
    }

    fn end_help(&mut self, message: Link<message::Message>) {
        self.side.does(format!("end help {}", message.id));
    }

    fn end_all_help(&mut self) {
        self.side.does("end all help");
    }

    fn reset_help(&mut self, event: &str) {
        self.side.does(format!("reset help {event}"));
    }
}

thread_local! {
    /// Counts the conditions of a message, as the port only lends out its world to ask about them.
    pub static CONDITIONS: std::cell::RefCell<Side> = std::cell::RefCell::default();
}

impl Pipboy for World {
    fn show_terminal(&mut self, terminal: Link<activator::Terminal>) {
        self.side.does(format!("terminal {}", terminal.id));
    }
}

impl Talk for World {
    fn begin_with(&mut self, branch: Link<DialogueBranch>) {
        self.beginnings.insert(branch.id);
    }

    fn has_been_said(&self, answer: Link<Answer>) -> bool {
        self.said.contains(&answer.id)
    }
}

impl TimeAndChance for World {
    fn calendar(&self) -> &Calendar {
        &self.calendar
    }

    fn milliseconds(&self) -> u64 {
        self.milliseconds
    }

    fn is_in_menu_mode(&self) -> bool {
        self.is_in_menu
    }

    fn random(&mut self) -> &mut Random {
        &mut self.random
    }

    fn wait(&mut self, waiting: Waiting<()>, time: Pause) {
        let (kind, time) = match time {
            Pause::Seconds(time) => ("played", time),
            Pause::SecondsWithMenus(time) => ("with menus", time),
            Pause::Hours(time) => ("in world", time),
        };
        self.side.does(format!("{} waits {} {kind}", waiting.stack(), Side::number(time)));
    }

    fn run_for(&mut self, run: Run, waiting: Waiting<Value>) {
        assert_eq!((run.target, run.ticket), (None, None));
        self.side.does(format!("{} calls {}.{}", waiting.stack(), run.class, run.function));
    }

    fn change_setting(&mut self, name: &str, value: Setting) -> Result<(), String> {
        let (written, value) = match value {
            Setting::Bool(value) => (u32::from(value).to_string(), current::Value::Bool(value)),
            Setting::Integer(value) => (value.cast_unsigned().to_string(), current::Value::Integer(value)),
            Setting::Number(value) => (value.to_bits().to_string(), current::Value::Float(value)),
            Setting::Text(value) => (value.to_string(), current::Value::Text(value.to_string())),
        };
        self.settings.set(name, value).map_err(|problem| problem.to_string())?;
        self.side.does(format!("{name} is {written}"));
        Ok(())
    }
}

/// The settings with their types.
fn settings() -> CurrentSettings {
    let mut settings = CurrentSettings::default();
    for name in SETTINGS {
        let value = match name.as_bytes()[0] {
            b'b' => current::Value::Bool(false),
            b'i' => current::Value::Integer(0),
            b'f' => current::Value::Float(0.0),
            b'u' => current::Value::Unsigned(0),
            b'r' => current::Value::Color(Color::default()),
            _ => current::Value::Text(String::new()),
        };
        settings.declare(Source::Ini, name, value);
    }
    settings
}

impl Shooting for World {
    fn is_in_loaded_cell(&self, thing: FormId) -> bool {
        !self.side.ask(format!("loaded {thing}")).is_multiple_of(3)
    }

    fn place_in_hand(&self, who: FormId, weapon: Link<equipment::Weapon>) -> Option<HandPlace> {
        is_actor(who).then(|| HandPlace(self.side.ask(format!("hand {who} {}", weapon.id)) % 4))
    }

    fn fire(&mut self, shot: Shot) {
        let Shot { weapon, source, place, ammo } = shot;
        let ammo = or_0(ammo.map(|ammo| ammo.id));
        self.side.does(format!("fire {} from {source} at {} with {ammo}", weapon.id, place.0));
    }
}

impl ZonePeople for World {
    fn references(&self) -> &References {
        &self.references
    }

    fn zones_mut(&mut self) -> &mut Zones {
        &mut self.zones
    }

    fn busy_actors(&self) -> Vec<ActorKey> {
        let actors = BUSY.iter().flat_map(|level| level.iter().copied());
        actors.map(|who| self.references.actor(self.references.key(who).unwrap()).unwrap()).collect()
    }

    fn zone_of(&self, who: ActorKey) -> Option<Link<zone::EncounterZone>> {
        Some(Link::new(zone_of(&self.side, self.id(who), super::records::RECORDS.of(b"ECZN"))))
    }

    fn is_dead(&self, who: ActorKey) -> bool {
        self.side.ask(format!("dead {}", self.id(who))).is_multiple_of(4)
    }

    fn has_link(&self, who: ActorKey, keyword: Link<keyword::Keyword>) -> bool {
        self.side.ask(format!("link {} {}", self.id(who), keyword.id)).is_multiple_of(2)
    }
}

/// Who does something, by how much care the game takes of them.
pub const BUSY: [&[FormId]; 4] = [&[PLACED[1]], &[], &[MADE[0], PLACED[0]], &[MADE[1]]];
