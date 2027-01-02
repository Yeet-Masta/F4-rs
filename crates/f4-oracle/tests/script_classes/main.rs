//! Functions of the small classes that scripts call: each gives the same answer as the game's own, and leaves the same
//! behind.
//!
//! The forms are those of `Fallout4.esm`, which the game reads itself. What lies outside of these functions, such as
//! whether somebody is dead, answers both sides alike, and what they do there is written down and compared.

use std::collections::{BTreeMap, BTreeSet};

use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, Forms, Link};
use f4_gameplay::scripts;
use f4_script::{
    Call, Handle, Natives, Reading, Request, Scripted, StackId, Value, ValueType,
    native::{Complaint, Outcome, Severity},
};
use proptest::prelude::*;

mod original;
mod records;
mod side;
mod world;

use self::{
    original::{Answer, Original, STACK, Word, bits},
    records::{CONSTANT, JUNK, PACKAGES, RADIO, RADIO_BENCH, RECORDS, SPELL_LISTS},
    side::{Side, with_theirs},
    world::{CONDITIONS, MADE, MADE_FORM, SETTINGS, World, things},
};

/// The functions of the game: the class, the name, and where it is.
const FUNCTIONS: [(&str, &str, usize); 74] = [
    ("Activator", "IsRadio", 0x1_413f_77c0),
    ("EncounterZone", "CountActors", 0x1_413a_6900),
    ("EncounterZone", "GetActors", 0x1_413a_66d0),
    ("EncounterZone", "Reset", 0x1_413a_66a0),
    ("Form", "GetFormID", 0x1_413e_e8c0),
    ("Form", "GetGoldValue", 0x1_413e_df20),
    ("Form", "HasKeyword", 0x1_413e_df80),
    ("Form", "HasKeywordInFormList", 0x1_413e_e0d0),
    ("Form", "PlayerKnows", 0x1_413e_e8d0),
    ("FormList", "AddForm", 0x1_413d_3a20),
    ("FormList", "Find", 0x1_413d_35e0),
    ("FormList", "GetAt", 0x1_413d_3a40),
    ("FormList", "GetSize", 0x1_413d_3630),
    ("FormList", "HasForm", 0x1_413d_3a60),
    ("FormList", "RemoveAddedForm", 0x1_413d_3a80),
    ("FormList", "Revert", 0x1_413d_3aa0),
    ("Furniture", "GetAssociatedForm", 0x1_413f_0390),
    ("GlobalVariable", "GetValue", 0x1_413f_0cf0),
    ("GlobalVariable", "SetValue", 0x1_413f_0a40),
    ("InstanceNamingRules", "MergeWith", 0x1_412c_7880),
    ("Keyword", "SendStoryEvent", 0x1_413a_8300),
    ("Keyword", "SendStoryEventAndWait", 0x1_413a_83f0),
    ("LeveledActor", "AddForm", 0x1_413f_2230),
    ("LeveledActor", "Revert", 0x1_413f_24c0),
    ("LeveledItem", "AddForm", 0x1_413f_2c10),
    ("LeveledItem", "Revert", 0x1_413f_2ea0),
    ("LeveledSpell", "AddForm", 0x1_413f_3660),
    ("LeveledSpell", "Revert", 0x1_413f_38f0),
    ("Message", "ClearHelpMessages", 0x1_413a_f9b0),
    ("Message", "ResetHelpMessage", 0x1_413a_f9d0),
    ("Message", "Show", 0x1_413a_f080),
    ("Message", "ShowAsHelpMessage", 0x1_413a_f5c0),
    ("Message", "UnshowAsHelpMessage", 0x1_413a_f620),
    ("MiscObject", "GetObjectComponentCount", 0x1_413f_abb0),
    ("Package", "GetOwningQuest", 0x1_4144_7f40),
    ("Package", "GetTemplate", 0x1_4144_7d20),
    ("Terminal", "ShowOnPipboy", 0x1_413b_8530),
    ("Topic", "Add", 0x1_4144_e9b0),
    ("TopicInfo", "GetOwningQuest", 0x1_4144_eda0),
    ("TopicInfo", "HasBeenSaid", 0x1_4144_eff0),
    ("Utility", "CallGlobalFunction", 0x1_4145_1930),
    ("Utility", "CallGlobalFunctionNoWait", 0x1_4145_1a80),
    ("Utility", "CaptureFrameRate", 0x1_4145_24f0),
    ("Utility", "EndFrameRateCapture", 0x1_4145_25f0),
    ("Utility", "EnterTestData", 0x1_4145_27f0),
    ("Utility", "GameTimeToString", 0x1_4145_1d10),
    ("Utility", "GetAverageFrameRate", 0x1_4145_2670),
    ("Utility", "GetBudgetCount", 0x1_4145_2980),
    ("Utility", "GetBudgetLimit", 0x1_4145_2a90),
    ("Utility", "GetBudgetName", 0x1_4145_2ba0),
    ("Utility", "GetCurrentBudget", 0x1_4145_2a00),
    ("Utility", "GetCurrentGameTime", 0x1_4145_40d0),
    ("Utility", "GetCurrentMemory", 0x1_4145_28f0),
    ("Utility", "GetCurrentRealTime", 0x1_4145_1e80),
    ("Utility", "GetCurrentStackID", 0x1_4145_1eb0),
    ("Utility", "GetMaxFrameRate", 0x1_4145_2770),
    ("Utility", "GetMinFrameRate", 0x1_4145_26f0),
    ("Utility", "IsInMenuMode", 0x1_4145_40f0),
    ("Utility", "OverBudget", 0x1_4145_2b20),
    ("Utility", "PostStartUpTimes", 0x1_4145_2870),
    ("Utility", "RandomFloat", 0x1_4145_4130),
    ("Utility", "RandomInt", 0x1_4145_4110),
    ("Utility", "SetINIBool", 0x1_4145_1f60),
    ("Utility", "SetINIFloat", 0x1_4145_20a0),
    ("Utility", "SetINIInt", 0x1_4145_21e0),
    ("Utility", "SetINIString", 0x1_4145_2320),
    ("Utility", "StartFrameRateCapture", 0x1_4145_2570),
    ("Utility", "Wait", 0x1_4145_2460),
    ("Utility", "WaitGameTime", 0x1_4145_2490),
    ("Utility", "WaitMenuMode", 0x1_4145_24c0),
    ("Weapon", "Fire", 0x1_4144_6900),
    ("Weapon", "GetAmmo", 0x1_4144_6a70),
    // Measuring scripts cannot be turned on in the port, and is not in the test process.
    ("Form", "StartObjectProfiling", 0x1_413e_e250),
    ("Form", "StopObjectProfiling", 0x1_413e_e320),
];

const MATH: [(&str, usize); 13] = [
    ("Abs", 0x1_413d_5dc0),
    ("ACos", 0x1_413d_4de0),
    ("ASin", 0x1_413d_4e90),
    ("ATan", 0x1_413d_4f40),
    ("Ceiling", 0x1_413d_4f60),
    ("Cos", 0x1_413d_4fa0),
    ("DegreesToRadians", 0x1_413d_5050),
    ("Floor", 0x1_413d_5070),
    ("Pow", 0x1_413d_50b0),
    ("RadiansToDegrees", 0x1_413d_5120),
    ("Sin", 0x1_413d_5140),
    ("Sqrt", 0x1_413d_5de0),
    ("Tan", 0x1_413d_51f0),
];

/// Forms of the plugin that are changed, by the class that changes them.
struct Cast {
    by_class: BTreeMap<&'static str, Vec<FormId>>,
    /// What a script could give for a form.
    any: Vec<FormId>,
}

impl Cast {
    fn new() -> Self {
        let some = |tag: &[u8; 4], count: usize| RECORDS.of(tag).iter().copied().take(count).collect::<Vec<_>>();
        let forms = &RECORDS.forms;
        // Lists with something in them, but not too much, as the game only counts up to 255.
        let lists = RECORDS.of(b"FLST").iter().copied();
        let mut lists: Vec<_> =
            lists.filter(|&id| (2..20).contains(&forms.lists.get(id).unwrap().data.forms.len())).take(4).collect();
        let of_keywords = |id: &&FormId| {
            let forms_in = &forms.lists.get(**id).unwrap().data.forms;
            forms_in.iter().flatten().filter(|form| forms.keywords.get(form.id).is_some()).count() > 2
        };
        lists.extend(RECORDS.of(b"FLST").iter().filter(of_keywords).take(2));
        let items = RECORDS.of(b"LVLI").iter().copied();
        let items = items.filter(|&id| (3..9).contains(&forms.leveled_items.get(id).unwrap().data.list.entries.len()));
        let messages = RECORDS.of(b"MESG").iter().copied();
        let with_buttons = messages.clone().filter(|&id| forms.messages.get(id).unwrap().data.buttons.len() > 1);
        let mut messages: Vec<_> = messages.take(4).collect();
        messages.extend(with_buttons.take(4));
        // Those with which no conversation begins yet.
        let is_later = |topic: FormId| {
            let branch = forms.topics.get(topic).unwrap().data.branch;
            branch.and_then(|branch| forms.get(branch)).is_some_and(|branch| branch.data.flags & 1 == 0)
        };
        let in_branches = RECORDS.of(b"DIAL").iter().copied();
        let in_branches = in_branches.filter(|&id| is_later(id));
        let furniture = RECORDS.of(b"FURN").iter().copied();
        let furniture = furniture.filter(|&id| forms.furniture.get(id).unwrap().data.associated.is_some());
        let mut globals = some(b"GLOB", 6);
        globals.push(CONSTANT);
        let mut activators = some(b"ACTI", 3);
        activators.extend([RADIO, RADIO_BENCH]);
        let mut junk = some(b"MISC", 8);
        junk.push(JUNK);
        let weapons = some(b"WEAP", 6);
        let keywords = some(b"KYWD", 4);
        let by_class = BTreeMap::from([
            ("activator", activators),
            ("ammo", some(b"AMMO", 3)),
            ("component", vec![RECORDS.forms.misc_items.get(JUNK).unwrap().data.components[0].0.id]),
            ("encounterzone", some(b"ECZN", 2)),
            ("formlist", lists),
            ("furniture", furniture.take(3).chain(some(b"FURN", 2)).collect()),
            ("globalvariable", globals),
            ("instancenamingrules", some(b"INNR", 5)),
            ("keyword", keywords.clone()),
            ("leveledactor", some(b"LVLN", 2)),
            ("leveleditem", items.take(3).collect()),
            ("leveledspell", SPELL_LISTS.to_vec()),
            ("location", some(b"LCTN", 3)),
            ("message", messages),
            ("miscobject", junk.clone()),
            ("package", some(b"PACK", 4).into_iter().chain(PACKAGES).collect()),
            ("terminal", some(b"TERM", 2)),
            ("topic", in_branches.take(3).collect()),
            ("topicinfo", some(b"INFO", 5)),
            ("weapon", weapons.clone()),
        ]);
        let mut any = [weapons, junk, keywords].concat();
        let kinds: [(&[u8; 4], usize); 11] = [
            (b"ARMO", 3),
            (b"ALCH", 3),
            (b"SPEL", 3),
            (b"ENCH", 2),
            (b"NPC_", 3),
            (b"LVLN", 2),
            (b"LVLI", 2),
            (b"COBJ", 3),
            (b"CMPO", 2),
            (b"RACE", 2),
            (b"STAT", 2),
        ];
        any.extend(kinds.into_iter().flat_map(|(tag, count)| some(tag, count)));
        Self { by_class, any }
    }
}

/// The same forms here and in the game.
struct Both {
    original: Original,
    ours: World,
    natives: Natives<World>,
    cast: Cast,
    /// What was called so far.
    called: BTreeSet<(String, String)>,
}

/// The year, month, day, hour, days that have passed, and how fast time goes.
const START: [f32; 6] = [287.0, 10.0, 23.0, 9.5, 1.4, 20.0];

/// What can go away for good.
const PASSING: FormId = MADE[2];

const BASES: [&[u8; 4]; 6] = [b"NPC_", b"NPC_", b"WEAP", b"NPC_", b"NPC_", b"ALCH"];

impl Both {
    fn new(seed: u32) -> Self {
        let original = Original::new(seed);
        let random = original.game.random(seed);
        let bases: BTreeMap<_, _> = things().zip(BASES).map(|(thing, tag)| (thing, RECORDS.of(tag)[1])).collect();
        original.place_all(|thing| bases[&thing]);
        original.make_form();
        original.set_calendar(START);
        let mut ours = World::new(&RECORDS.forms, seed, random, bases);
        ours.set_calendar(START);
        let mut natives = Natives::default();
        scripts::add_small_classes(&mut natives);
        Self { original, ours, natives, cast: Cast::new(), called: BTreeSet::new() }
    }

    /// Something that happens between calls.
    fn change(&mut self, random: &mut Random) {
        let pick = |random: &mut Random, count: usize| random.below(count as u32) as usize;
        match random.below(7) {
            0 => {
                let days = random.between(-50.0, 900.0);
                let values = [287.0, 1.0 + random.below(12) as f32, 1.0 + random.below(28) as f32, 9.5, days, 20.0];
                self.original.set_calendar(values);
                self.ours.set_calendar(values);
            }
            1 => {
                let milliseconds = u64::from(random.number()) << random.below(31);
                let [is_in_menu, has_begun] = [random.below(2) == 0, random.below(4) > 0];
                self.original.set_moment(milliseconds, is_in_menu, has_begun);
                let ours = &mut self.ours;
                (ours.milliseconds, ours.is_in_menu, ours.has_begun) = (milliseconds, is_in_menu, has_begun);
            }
            2 => {
                let text: String = (0..random.below(6)).map(|_| PIECES[pick(random, PIECES.len())]).collect();
                with_theirs(|side| side.text.clone_from(&text));
                self.ours.side.text = text;
            }
            3 => {
                let answers = &self.cast.by_class["topicinfo"];
                let answer = answers[pick(random, answers.len())];
                self.original.set_said(answer);
                self.ours.said.insert(answer);
            }
            4 => {
                // Something in the world goes away for now or for good, or is there again.
                let all: Vec<_> = things().filter(|thing| *thing != PASSING).collect();
                let thing = all[pick(random, all.len())];
                let flags = [0, 1 << 11, 1 << 5][pick(random, 3)];
                self.original.set_flags(thing, flags);
                let key = self.ours.references.key(thing).unwrap();
                self.ours.references.get_mut(key).unwrap().flags = flags;
            }
            5 => {
                // Lists may still have what is gone.
                let thing = PASSING;
                if self.ours.gone.remove(&thing) {
                    self.original.place(thing, self.ours.bases[&thing]);
                } else {
                    self.original.take_away(thing);
                    self.ours.gone.insert(thing);
                }
            }
            _ => {
                let zone = self.cast.by_class["encounterzone"][pick(random, 2)];
                let (left_at, level) = (random.below(1000), random.below(50) as u16);
                self.original.set_zone(zone, left_at, level);
                let state = self.ours.zones.get_or_add(Link::new(zone));
                (state.left_at, state.level) = (left_at, level);
            }
        }
    }

    /// Something that a script could give for a parameter of this type: here, and for the game.
    fn argument(&self, kind: &ValueType, reading: Reading, random: &mut Random) -> (Value, Word) {
        match kind {
            ValueType::Integer => {
                let numbers = [0, 1, 2, 3, 5, 21, 40, 255, 256, 65_536, 65_537, -1, -70_000, i32::MAX, i32::MIN];
                let number = numbers[random.below(numbers.len() as u32) as usize];
                let theirs = if reading == Reading::Unsigned { number.max(0) } else { number };
                (Value::Integer(number), Word::Whole(theirs.cast_unsigned().into()))
            }
            ValueType::Number => {
                let numbers = [0.0, -0.0, 1.0, -1.0, 0.25, 12.5, 100.0, 365.75, -3.3, 1e-5, -7e8, 1e30, f32::INFINITY];
                let number = match random.below(3) {
                    0 => random.between(-500.0, 500.0),
                    _ => numbers[random.below(numbers.len() as u32) as usize],
                };
                (Value::Number(number), Word::Number(number))
            }
            ValueType::Bool => {
                let truth = random.below(2) == 0;
                (Value::Bool(truth), Word::Whole(truth.into()))
            }
            ValueType::Text => {
                let texts = ["", "Name", "fThree", "NoSetting:Test"];
                let all: Vec<_> = texts.into_iter().chain(SETTINGS).collect();
                let text = all[random.below(all.len() as u32) as usize];
                (Value::Text(text.into()), Word::Whole(self.original.text(text)))
            }
            ValueType::Object(class) => {
                let forms = self.forms_of(class);
                let form = forms.get(random.below(forms.len() as u32 + 1) as usize).copied();
                let form = form.filter(|form| !self.ours.gone.contains(form));
                let value =
                    form.map_or(Value::None, |form| Value::Object { handle: Handle::Form(form), class: *class });
                (value, Word::Whole(form.map_or(0, |form| self.original.form(form)) as u64))
            }
            // Only whether there is one is compared, as it goes straight to the machine.
            ValueType::List(_) => (Value::None, Word::Whole(original::room(0x10) as u64)),
            ValueType::None | ValueType::Any | ValueType::Struct(_) => panic!("no function here takes {kind:?}"),
        }
    }

    fn forms_of(&self, class: &str) -> Vec<FormId> {
        match class.to_ascii_lowercase().as_str() {
            "form" => self.cast.any.iter().copied().chain(things()).chain([MADE_FORM]).collect(),
            "objectreference" => things().collect(),
            class => self.cast.by_class[class].clone(),
        }
    }

    /// Calls a function on both sides with random arguments, and compares what came of it.
    fn call_any(&mut self, place: usize, random: &mut Random) {
        let (class, function, address) = FUNCTIONS[place];
        let native = self.natives.get(Name::new(class), Name::new(function)).unwrap();
        let receiver = native.is_method().then(|| {
            let mut forms = self.forms_of(class);
            if function == "PlayerKnows" {
                // Each type of form knows this in its own way.
                forms = things().chain([MADE_FORM]).collect();
            }
            forms.retain(|form| !self.ours.gone.contains(form));
            forms[random.below(forms.len() as u32) as usize]
        });
        let mut arguments: Vec<_> = native
            .parameters()
            .iter()
            .zip(native.readings())
            .map(|(kind, &reading)| self.argument(kind, reading, random))
            .collect();
        if class == "FormList" && !arguments.is_empty() && function != "GetAt" && random.below(3) > 0 {
            // Mostly one of a few, so that it is there already or comes again.
            let list = original_list(receiver.unwrap());
            let mut few = [list, self.cast.any[..3].to_vec(), MADE.to_vec(), vec![MADE_FORM]].concat();
            few.retain(|form| !self.ours.gone.contains(form));
            let form = few[random.below(few.len() as u32) as usize];
            let value = Value::Object { handle: Handle::Form(form), class: Name::new("Form") };
            arguments = vec![(value, Word::Whole(self.original.form(form) as u64))];
        }
        if self.is_left_out(class, function, receiver, &arguments) {
            return;
        }
        self.call((class, function, address), receiver, arguments);
    }

    /// What is known to differ, or what the game cannot do.
    fn is_left_out(&self, class: &str, function: &str, receiver: Option<FormId>, given: &[(Value, Word)]) -> bool {
        let form = |place: usize| match given[place].0 {
            Value::Object { handle: Handle::Form(form), .. } => Some(form),
            _ => None,
        };
        match (class, function) {
            // The port does not know yet what forms are that the game made.
            ("Form", "GetGoldValue") => receiver == Some(MADE_FORM),
            ("LeveledActor" | "LeveledItem" | "LeveledSpell", "AddForm") => {
                // The game only counts to 255.
                form(0) == Some(MADE_FORM) || self.original.entry_count(receiver.unwrap()) > 200
            }
            ("FormList", "RemoveAddedForm") => {
                form(0).is_some_and(|form| self.is_removed_wrongly(receiver.unwrap(), form))
            }
            // The game adds to what it goes through.
            ("InstanceNamingRules", "MergeWith") => {
                form(0) == receiver || self.ours.rules.sources(Link::new(receiver.unwrap())).len() > 3
            }
            _ => false,
        }
    }

    /// Whether the game takes the wrong thing out of a list, or nothing. It looks for what scripts added as if nothing of
    /// that were in the world or made by the game. See `lists_keep_what_their_record_says`.
    fn is_removed_wrongly(&self, list: FormId, form: FormId) -> bool {
        let list = Link::new(list);
        let is_passing = |form: &FormId| *form == MADE_FORM || things().any(|thing| thing == *form);
        let (passing, lasting): (Vec<_>, Vec<_>) = self.ours.lists.of(list).partition(is_passing);
        let all: Vec<_> = scripts::form_list::forms_in(&self.ours, list).collect();
        let recorded = &all[passing.len()..all.len() - lasting.len()];
        if passing.contains(&form) {
            return false;
        }
        match recorded.len().checked_sub(passing.len()) {
            Some(first) => recorded[first..].contains(&form),
            None => lasting.contains(&form),
        }
    }

    fn call(
        &mut self,
        (class, function, address): (&str, &str, usize),
        receiver: Option<FormId>,
        arguments: Vec<(Value, Word)>,
    ) -> Answer {
        self.called.insert((class.to_owned(), function.to_owned()));
        let name = Name::new(class);
        let native = self.natives.get(name, Name::new(function)).unwrap_or_else(|| panic!("{function} is missing"));
        let (ours, theirs): (Vec<_>, Vec<_>) = arguments.into_iter().unzip();
        let text = self.ours.side.text.clone();
        let tag = receiver.and_then(|form| RECORDS.forms.type_of(form));
        let context = format!("{class}.{function} on {receiver:?} {tag:?} with {ours:?} and {text:?}");
        let thing = receiver.map_or(0, |form| self.original.form(form));
        let theirs = self.original.call(address, thing, &theirs, native.result(), native.is_latent());

        CONDITIONS.set(self.ours.side.clone());
        let mut complaints = Vec::new();
        let script = receiver.map(|form| Scripted { handle: Some(Handle::Form(form)), class: name });
        let outcome = native.call(&mut Call::new(StackId(STACK), &mut complaints), &mut self.ours, script, ours);
        let ours = match outcome {
            Ok(Outcome::Done(answer)) => answer_of(answer, native.result()),
            Ok(Outcome::Waiting) => Answer::Nothing,
            Err(error) => panic!("{context}: {error}"),
        };
        assert_eq!(ours, theirs, "{context}");

        for request in std::mem::take(&mut self.ours.requests) {
            self.ours.side.does(match request {
                Request::Return { stack, value: Value::Integer(number) } => format!("{stack} gets {number}"),
                Request::Return { stack, value: Value::Bool(truth) } => format!("{stack} gets {truth}"),
                Request::Run(run) if run.target.is_none() && run.ticket.is_none() => {
                    format!("calls {}.{}", run.class, run.function)
                }
                _ => panic!("no function here asks for {request:?}"),
            });
        }
        self.ours.side.complaints.extend(complaints.into_iter().map(|Complaint { severity, text, .. }| {
            let severity = match severity {
                Severity::Info => 0,
                Severity::Warning => 1,
                Severity::Error => 2,
            };
            (severity, text)
        }));
        assert_eq!(self.ours.side.take(), with_theirs(Side::take), "{context}");
        ours
    }

    /// Whether everything that can change is the same.
    fn same_state(&self) {
        let Self { original, ours, cast, .. } = self;
        for &variable in &cast.by_class["globalvariable"] {
            let value = ours.globals.get(Link::new(variable), &ours.calendar, &RECORDS.forms).unwrap();
            assert_eq!(bits(value), original.variable(variable), "{variable}");
        }
        for class in ["leveledactor", "leveleditem", "leveledspell"] {
            for &list in &cast.by_class[class] {
                let added = ours.entries.of(list).iter();
                let added: Vec<_> = added.map(|entry| (entry.form.unwrap().id, entry.level, entry.count)).collect();
                assert_eq!(added, original.entries(list), "{class} {list}");
            }
        }
        for &list in &cast.by_class["formlist"] {
            let all: Vec<_> = scripts::form_list::forms_in(ours, Link::new(list)).collect();
            assert_eq!(all, original.listed(list), "{list}");
        }
        for &rules in &cast.by_class["instancenamingrules"] {
            let (theirs, sources) = original.rules(rules);
            let of_sources: Vec<_> = ours.rules.sources(Link::new(rules)).iter().map(|source| source.id).collect();
            assert_eq!(of_sources, sources, "{rules}");
            let set = |rules: &Vec<f4_forms::part::NamingRule>| -> Vec<(u16, u8)> {
                let property = |rule: &f4_forms::part::NamingRule| rule.property.map_or(0xff, |rule| rule.property);
                rules.iter().map(|rule| (rule.order, property(rule))).collect()
            };
            let mut ours: Vec<_> =
                ours.rules.rules(Link::new(rules), &RECORDS.forms).unwrap().sets.iter().map(set).collect();
            ours.resize(theirs.len(), Vec::new());
            assert_eq!(ours, theirs, "{rules}");
        }
        for &zone in &cast.by_class["encounterzone"] {
            let state = ours.zones.get(Link::new(zone));
            assert_eq!((state.left_at, state.level), original.zone(zone), "{zone}");
        }
        for &topic in &cast.by_class["topic"] {
            let branch = RECORDS.forms.topics.get(topic).unwrap().data.branch.unwrap();
            let of_record = RECORDS.forms.get(branch).unwrap().data.flags & 1 != 0;
            let is_beginning = of_record || ours.beginnings.contains(&branch.id);
            assert_eq!(is_beginning, original.is_beginning(branch.id), "{topic}");
        }
    }
}

/// The first forms in the record of a list.
fn original_list(list: FormId) -> Vec<FormId> {
    let forms = RECORDS.forms.lists.get(list).unwrap().data.forms.iter().flatten().map(|form| form.id);
    forms.filter(|&form| RECORDS.forms.type_of(form).is_some()).take(4).collect()
}

/// Pieces of texts for messages.
const PIECES: [&str; 26] = [
    "%-05.0f|",
    "%-+7.1f|",
    "You have ",
    "%.0f",
    "%f",
    " caps",
    "%%",
    "%5.1f",
    "%-6.2f|",
    "%+.0f",
    "%05.0f",
    "% .3f",
    "%#.0f",
    "%d",
    "%.f",
    "%",
    "%s",
    "%.2f",
    "%.0f",
    "% %",
    "%.0f ",
    "%.1f ",
    "%08.3f",
    "%.0f",
    "%+f",
    "%.0f",
];

fn answer_of(value: Value, kind: &ValueType) -> Answer {
    let form = |value: Value| match value {
        Value::None => None,
        Value::Object { handle: Handle::Form(form), .. } => Some(form),
        _ => panic!("{value:?} is no form"),
    };
    match (kind, value) {
        (ValueType::None, Value::None) => Answer::Nothing,
        (_, Value::Integer(number)) => Answer::Whole(number),
        (_, Value::Number(number)) => Answer::Number(bits(number)),
        (_, Value::Bool(truth)) => Answer::Bool(truth),
        (_, Value::Text(text)) => Answer::Text(text.to_string()),
        (ValueType::List(_), Value::List(values)) => Answer::List(values.into_iter().filter_map(form).collect()),
        // An empty one.
        (ValueType::List(_), Value::None) => Answer::List(Vec::new()),
        (_, value) => Answer::Form(form(value)),
    }
}

/// Settings of a test whose cases let the game read forms, which it never frees.
fn few_cases() -> ProptestConfig {
    let config = ProptestConfig::default();
    if std::env::var_os("PROPTEST_CASES").is_some() { config } else { ProptestConfig { cases: 40, ..config } }
}

proptest! {
    #![proptest_config(few_cases())]

    #[test]
    #[ignore = "needs the game's executable and plugin"]
    fn scripts_change_the_same(seed: u32) {
        let random = &mut Random::new(seed);
        let mut both = Both::new(seed);
        for step in 0..1500 {
            if step % 300 == 0 {
                both.same_state();
            }
            if random.below(4) == 0 {
                both.change(random);
            }
            both.call_any(random.below(FUNCTIONS.len() as u32) as usize, random);
        }
        both.same_state();
        assert_eq!(both.called.len(), FUNCTIONS.len());
    }

    #[test]
    #[ignore = "needs the game's executable and plugin"]
    fn mathematics_is_the_same(seed: u32) {
        let random = &mut Random::new(seed);
        let mut both = Both::new(seed);
        let specials = [
            0.0, -0.0, 1.0, -1.0, 0.5, -0.5, 1.000_001, 1e-5, -1e-5, 1e-4, 90.0, 180.0, 15068.0, 15069.0, -15069.0, 2.5,
            -2.5, 8_388_608.0, 2_147_483_500.0, 2_147_483_648.0, -2_147_483_648.0, 3e9, 1e30, f32::INFINITY,
            f32::NEG_INFINITY, f32::NAN, f32::MIN_POSITIVE,
        ];
        let number = |random: &mut Random| match random.below(4) {
            0 => random.between(-1.0, 1.0),
            1 => random.between(-20_000.0, 20_000.0),
            2 => f32::from_bits(random.number()),
            _ => specials[random.below(specials.len() as u32) as usize],
        };
        for _ in 0..3000 {
            let (function, address) = MATH[random.below(MATH.len() as u32) as usize];
            let count = if function == "Pow" { 2 } else { 1 };
            let arguments = (0..count).map(|_| number(random)).map(|number| (Value::Number(number), Word::Number(number)));
            let arguments = arguments.collect();
            both.call(("Math", function, address), None, arguments);
        }
    }
}

/// The game counts all that scripts added to a list together, but only looks through one part of it. So it can take out what
/// the record of the list names, or not find what a script added. After the first, `Revert` uses memory of others.
#[test]
#[ignore = "needs the game's executable and plugin"]
fn lists_keep_what_their_record_says() {
    {
        let mut both = Both::new(4);
        let (list, recorded) = both.short_list();
        both.change_list(list, "AddForm", MADE[0]);
        let (ours, theirs) = both.change_list(list, "RemoveAddedForm", *recorded.last().unwrap());
        assert_eq!(ours, [&MADE[..1], &recorded].concat());
        assert_eq!(theirs, [&MADE[..1], &recorded[..recorded.len() - 1]].concat());
    }

    // The game cannot use that list any more, so this one is new.
    let mut both = Both::new(4);
    let (list, recorded) = both.short_list();
    let passing: Vec<_> = things().collect();
    assert!(passing.len() > recorded.len());
    for &thing in &passing {
        both.change_list(list, "AddForm", thing);
    }
    both.change_list(list, "AddForm", JUNK);
    let (ours, theirs) = both.change_list(list, "RemoveAddedForm", JUNK);
    assert_eq!(ours, [&passing[..], &recorded].concat());
    assert_eq!(theirs, [&passing[..], &recorded, &[JUNK]].concat());
}

impl Both {
    /// The shortest list, and what its record names.
    fn short_list(&self) -> (FormId, Vec<FormId>) {
        let lists = self.cast.by_class["formlist"].iter().map(|&list| (list, self.original.listed(list)));
        lists.min_by_key(|(_, forms)| forms.len()).unwrap()
    }

    /// Adds something to a list or removes it, and gives what is in the list then, here and in the game.
    fn change_list(&mut self, list: FormId, function: &str, form: FormId) -> (Vec<FormId>, Vec<FormId>) {
        let function = *FUNCTIONS.iter().find(|known| (known.0, known.1) == ("FormList", function)).unwrap();
        let value = Value::Object { handle: Handle::Form(form), class: Name::new("Form") };
        let theirs = Word::Whole(self.original.form(form) as u64);
        self.call(function, Some(list), vec![(value, theirs)]);
        (scripts::form_list::forms_in(&self.ours, Link::new(list)).collect(), self.original.listed(list))
    }
}

/// Numbers go into the same texts.
#[test]
#[ignore = "needs the game's executable and plugin"]
fn texts_for_numbers_are_the_same() {
    const LETTERS: &[u8] = b"%% f.0159-+#*dx";
    let random = &mut Random::new(5);
    let both = Both::new(5);
    let mut counts = [0; 2];
    for _ in 0..30_000 {
        let text: String = if random.below(2) == 0 {
            (0..random.below(14)).map(|_| PIECES[random.below(PIECES.len() as u32) as usize]).collect()
        } else {
            (0..random.below(9)).map(|_| char::from(LETTERS[random.below(LETTERS.len() as u32) as usize])).collect()
        };
        let text = if random.below(20) == 0 { "%.1f".repeat(random.below(5) as usize + 8) } else { text };
        let is_taken = scripts::message::with_numbers(&text, [0.0; 9]).is_some();
        assert_eq!(is_taken, both.original.takes_numbers(&text), "{text:?}");
        counts[usize::from(is_taken)] += 1;
    }
    assert!(counts.iter().all(|&count| count > 3000), "{counts:?}");
}

/// Forms of every type say the same about themselves.
#[test]
#[ignore = "needs the game's executable and plugin"]
fn forms_of_the_game_answer_the_same() {
    /// How many of each type, unless all are wanted.
    const SAMPLE: usize = 25;
    let wants_all = std::env::var_os("F4_ALL_FORMS").is_some();

    let mut both = Both::new(1);
    let address = |class: &str, function: &str| FUNCTIONS.iter().find(|known| (known.0, known.1) == (class, function));
    let (mut with_keywords, mut with_price, mut kinds) = (0, 0, 0);
    let mut tags: Vec<_> = RECORDS.kinds.keys().copied().filter(|&tag| Forms::has_type(tag)).collect();
    tags.sort_unstable_by_key(|tag| tag.0);
    for tag in tags {
        let all = &RECORDS.kinds[&tag];
        let step = if wants_all { 1 } else { all.len().div_ceil(SAMPLE) };
        kinds += 1;
        for &form in all.iter().step_by(step) {
            let object = |id: FormId, class: &str| Value::Object { handle: Handle::Form(id), class: Name::new(class) };
            let mut call = |class: &str, function: &str, arguments: Vec<(Value, Word)>| {
                both.call(*address(class, function).unwrap(), Some(form), arguments)
            };
            call("Form", "GetFormID", vec![]);
            let price = call("Form", "GetGoldValue", vec![]);
            with_price += u32::from(!matches!(price, Answer::Whole(-1 | 0)));
            match &tag.0 {
                b"ACTI" | b"FURN" | b"TERM" | b"FLOR" | b"TACT" => drop(call("Activator", "IsRadio", vec![])),
                b"WEAP" => drop(call("Weapon", "GetAmmo", vec![])),
                b"PACK" => {
                    call("Package", "GetOwningQuest", vec![]);
                    call("Package", "GetTemplate", vec![]);
                }
                b"INFO" => drop(call("TopicInfo", "GetOwningQuest", vec![])),
                _ => {}
            }
            if let b"FURN" | b"TERM" = &tag.0 {
                call("Furniture", "GetAssociatedForm", vec![]);
            }
            let own = scripts::form::keywords_of(&RECORDS.forms, form);
            assert_eq!(own.is_some(), both.original.can_have_keywords(form), "{tag}");
            let own = own.unwrap_or_default();
            let mut keywords: Vec<_> =
                own.iter().map(|keyword| keyword.id).filter(|id| RECORDS.raw.contains_key(id)).collect();
            with_keywords += u32::from(!keywords.is_empty());
            keywords.truncate(3);
            // Of keywords that a record names, the game has to say the same too, whatever the port reads from it.
            keywords.extend(RECORDS.raw[&form].keywords().take(2));
            keywords.push(RECORDS.of(b"KYWD")[7]);
            for keyword in keywords {
                let theirs = Word::Whole(both.original.form(keyword) as u64);
                let arguments = vec![(object(keyword, "Keyword"), theirs)];
                both.call(*address("Form", "HasKeyword").unwrap(), Some(form), arguments);
            }
            if let Some(thing) = RECORDS.forms.misc_items.get(form) {
                for (component, _) in
                    thing.data.components.iter().filter(|(part, _)| RECORDS.raw.contains_key(&part.id))
                {
                    assert!(both.original.is_component(component.id));
                    let theirs = Word::Whole(both.original.form(component.id) as u64);
                    let arguments = vec![(object(component.id, "Component"), theirs)];
                    both.call(*address("MiscObject", "GetObjectComponentCount").unwrap(), Some(form), arguments);
                }
            }
        }
    }
    println!("{kinds} types, {with_price} with a price, {with_keywords} with keywords");
    assert!(kinds > 90 && with_price > 150 && with_keywords > 200, "{kinds} {with_price} {with_keywords}");
}

/// Which button was pressed reaches the script as the same number.
#[test]
#[ignore = "needs the game's executable and plugin"]
fn buttons_are_counted_the_same() {
    let mut both = Both::new(3);
    let mut messages = RECORDS.of(b"MESG").iter().copied();
    let is_box = |&id: &FormId| RECORDS.forms.messages.get(id).unwrap().data.flags & 1 != 0;
    let message = messages.find(is_box).unwrap();
    let show = *FUNCTIONS.iter().find(|function| function.1 == "Show").unwrap();
    both.call(show, Some(message), vec![(Value::Number(0.0), Word::Number(0.0)); 9]);
    for button in [0, 1, 9, 127] {
        both.original.press(button);
        let waiting = f4_script::Waiting::<i32>::new(StackId(STACK));
        let Request::Return { stack, value: Value::Integer(number) } = waiting.done(button.into()) else {
            panic!("a wait ends with a number")
        };
        let (deeds, _) = with_theirs(Side::take);
        assert_eq!(deeds, [format!("{stack} gets {number}")]);
    }
}
