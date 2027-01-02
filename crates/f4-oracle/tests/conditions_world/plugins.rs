//! The conditions of the owner's plugins that ask one of the functions.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
};

use f4_ai::conditions::{ParameterKind, Scope};
use f4_formats::plugin::{self, Fields, Item, Items, Record, Tag};
use f4_forms::{
    Form, FormId, FormType, Forms,
    color::ColorForm,
    condition::{Condition, Conditions, ParametersAre},
    load_order::{Found, LoadOrder, Plugin},
    record::Origin,
};
use f4_gameplay::conditions::world::{function, signature};
use f4_oracle::data;

use super::{kinds, place::Place, stage::made_up_game};
use crate::conditions_people::facts::{self, form};

/// Records with much in them, but without conditions.
const WITHOUT: [&[u8; 4]; 9] = [b"LAND", b"NAVM", b"NAVI", b"REFR", b"ACHR", b"CELL", b"WRLD", b"NPC_", b"PGRE"];

/// What the plugins have: the type of each form, and all conditions.
#[derive(Default)]
struct Contents {
    types: HashMap<FormId, Tag>,
    conditions: Vec<Condition>,
}

impl Contents {
    fn visit(&mut self, items: Items<'_>, plugin: &Plugin) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) => {
                    self.types.insert(plugin.form_id(record.id), record.tag);
                    if !WITHOUT.contains(&&record.tag.0) {
                        self.add_conditions(&record, plugin);
                    }
                }
                Item::Group(group) => self.visit(group.items, plugin),
            }
        }
    }

    fn add_conditions(&mut self, record: &Record<'_>, plugin: &Plugin) {
        let data = record.data().unwrap();
        // A condition and the texts of its parameters follow each other.
        let mut alone: Vec<u8> = Vec::new();
        for field in
            Fields::new(&data).map(Result::unwrap).filter(|field| matches!(&field.tag.0, b"CTDA" | b"CIS1" | b"CIS2"))
        {
            let size = u16::try_from(field.data.len()).unwrap().to_le_bytes();
            alone.extend([&field.tag.0[..], &size, field.data].concat());
        }
        // A color has nothing but a list of conditions that is like all others.
        let color = Record::new(ColorForm::TAG, 0x800, record.version, &alone);
        let (form, _) = Form::<ColorForm>::read(&color, Origin { plugin, texts: None }, None).unwrap();
        let Conditions(read) = form.data.conditions;
        self.conditions.extend(read);
    }

    fn read() -> Self {
        let mut contents = BTreeMap::new();
        let found = data::files("esm").into_iter().map(|path| {
            let data = fs::read(&path).unwrap();
            let (header, _) = plugin::read(&data).unwrap();
            let written = path.metadata().unwrap().modified().unwrap();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            contents.insert(name.clone(), data);
            Found { name, written, header }
        });
        let order = LoadOrder::new(found.collect(), &[], "").unwrap();
        let mut all = Self::default();
        for plugin in order.plugins() {
            all.visit(plugin::read(&contents[&plugin.name]).unwrap().1, plugin);
        }
        all
    }
}

/// The types of forms that a function expects in its first and second parameter, if it has any there.
fn expected(function: &str) -> [&'static [&'static [u8; 4]]; 2] {
    const ANY: &[&[u8; 4]] = &[];
    const KEYWORD: &[&[u8; 4]] = &[b"KYWD"];
    const LOCATION: &[&[u8; 4]] = &[b"LCTN"];
    const ROLE: &[&[u8; 4]] = &[b"LCRT"];
    match function {
        "GetStage" | "GetStageDone" | "GetQuestCompleted" | "GetVMQuestVariable" => [&[b"QUST"], ANY],
        "GetGlobalValue" => [&[b"GLOB"], ANY],
        "GetIsVoiceType" => [&[b"VTYP", b"FLST"], ANY],
        "GetInCell" => [&[b"CELL"], ANY],
        "GetInWorldspace" => [&[b"WRLD", b"FLST"], ANY],
        "GetInZone" => [&[b"ECZN"], ANY],
        "GetIsCurrentWeather" => [&[b"WTHR", b"FLST"], ANY],
        "IsInList" | "GetInCurrentLocationFormList" => [&[b"FLST"], ANY],
        "IsScenePlaying" | "IsSceneActionComplete" | "GetSceneActionPercent" => [&[b"SCEN"], ANY],
        "HasAssociationType" => [ANY, &[b"ASTP"]],
        "EPIsDamageType" => [&[b"DMGT"], ANY],
        "WornHasKeyword" => [&[b"KYWD", b"FLST"], ANY],
        "HasKeyword"
        | "LocationHasKeyword"
        | "HasLinkedRef"
        | "ModdedItemHasKeyword"
        | "GetKeywordItemCount"
        | "WornApparelHasKeywordCount"
        | "GetKeywordDataForCurrentLocation" => [KEYWORD, ANY],
        "IsLinkedTo"
        | "HasSameEditorLocationAsRefAlias"
        | "IsInSameCurrentLocationAsRef"
        | "LocationAliasHasKeyword"
        | "GetKeywordDataForAlias" => [ANY, KEYWORD],
        "GetInCurrentLocation" | "GetIsEditorLocation" | "GetLocationCleared" | "IsLocationLoaded" => [LOCATION, ANY],
        "LocationAliasIsLocation" => [ANY, LOCATION],
        "HasRefType" | "LocationHasRefType" => [ROLE, ANY],
        "GetRefTypeAliveCount" => [LOCATION, ROLE],
        "GetLocationAliasRefTypeAliveCount" => [ANY, ROLE],
        _ => [ANY; 2],
    }
}

/// Whether a function knows what a number in its parameter means.
fn is_known(function: &str, place: usize, number: u32) -> bool {
    match (function, place) {
        ("GetPos" | "GetVelocity", 0) | ("GetRelativeAngle", 1) => (b'X'.into()..=b'Z'.into()).contains(&number),
        ("GetVATSValue", 0) => number <= 21,
        ("GetEventData", 0) => number & 0xffff < 4,
        ("GetActionDataByte" | "GetCurrentDeliveryType", 0) => number < 4,
        ("GetActionDataFlag", 0) => number < 31,
        ("WornCoversBipedSlot", 0) => (30..62).contains(&number),
        _ => true,
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn conditions_of_plugins_find_their_function() {
    let _game = made_up_game();
    let found = Contents::read();
    let built_in = Forms::default();
    let type_of = |id| found.types.get(&id).copied().or_else(|| built_in.type_of(id));
    let mut count = BTreeMap::<&str, usize>::new();
    let mut nameless = 0;
    let mut strange = BTreeMap::<String, usize>::new();
    for condition in &found.conditions {
        let Some(asked) = function::<Place>(condition.function) else { continue };
        *count.entry(asked.name).or_default() += 1;
        if condition.parameters_are != ParametersAre::Themselves {
            continue;
        }
        let (expected, parameters) = (expected(asked.name), signature::<Place>(condition).unwrap().parameters);
        for (place, parameter) in condition.parameters.iter().enumerate() {
            let fits = match parameters[place] {
                Some(ParameterKind::Number) => is_known(asked.name, place, parameter.number),
                // A few conditions name nothing.
                Some(ParameterKind::Form) if parameter.form != FormId::default() => {
                    let tag = type_of(parameter.form);
                    tag.is_some_and(|tag| expected[place].is_empty() || expected[place].contains(&&tag.0))
                }
                Some(ParameterKind::Text) => {
                    let has_text = parameter.text.as_deref().is_some_and(|text| !text.is_empty());
                    nameless += usize::from(!has_text);
                    true
                }
                _ => true,
            };
            if !fits {
                *strange.entry(format!("{} {place} {parameter:?}", asked.name)).or_default() += 1;
            }
        }
    }
    println!("{} conditions ask {} of the functions", count.values().sum::<usize>(), count.len());
    // Two name no variable, and get 0.
    assert_eq!(nameless, 2);
    assert!(strange.is_empty(), "{} do not fit:\n{strange:#?}", strange.len());
    assert!(count.values().sum::<usize>() > 101_000 && count.len() > 144, "{count:?}");
}

/// Of the conditions that name no text, each can be asked in many made-up worlds, and is true in some.
#[test]
#[ignore = "needs the game's files"]
fn conditions_of_plugins_can_be_asked() {
    let found = Contents::read();
    let mut truths = [0_usize; 2];
    let asked = found.conditions.iter().filter(|condition| {
        let Some(signature) = signature::<Place>(condition) else { return false };
        !signature.parameters.contains(&Some(ParameterKind::Text))
    });
    let mut world = Place::new();
    for (index, condition) in asked.enumerate() {
        // Another world from time to time, as making one takes longer than asking.
        if index % 500 == 0 {
            facts::set_world(index as u32 / 500);
            world = Place::new();
        }
        let scope = Scope {
            subject: world.people.key(1 + index as u32 % 10),
            target: world.people.key(1 + index as u32 % 7),
            quest: FormId(form(0, index as u32 % 9, 0, kinds::QUEST)).link(),
            ..Scope::default()
        };
        truths[usize::from(scope.holds(condition, &mut world))] += 1;
    }
    println!("{truths:?}");
    assert!(truths.iter().all(|&count| count > 15_000), "{truths:?}");
}
