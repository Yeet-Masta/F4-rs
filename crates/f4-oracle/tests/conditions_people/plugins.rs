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
use f4_gameplay::conditions::people::function;
use f4_oracle::data;

use super::{facts, world::World};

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
        for field in Fields::new(&data).map(Result::unwrap).filter(|field| field.tag.0 == *b"CTDA") {
            // A color has nothing but a list of conditions that is like all others.
            let size = u16::try_from(field.data.len()).unwrap().to_le_bytes();
            let alone = [&field.tag.0[..], &size, field.data].concat();
            let color = Record::new(ColorForm::TAG, 0x800, record.version, &alone);
            let (form, _) = Form::<ColorForm>::read(&color, Origin { plugin, texts: None }, None).unwrap();
            let Conditions(read) = form.data.conditions;
            self.conditions.extend(read);
        }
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
    let first: &[&[u8; 4]] = match function {
        "GetValue"
        | "GetValuePercent"
        | "GetPermanentValue"
        | "GetBaseValue"
        | "DialogueGetAv"
        | "LastCrippledCondition" => &[b"AVIF"],
        "HasPerk" | "DialogueHasPerk" => &[b"PERK"],
        "GetInFaction" | "GetFactionRank" | "GetCrimeGold" | "GetCrimeGoldViolent" | "GetCrimeGoldNonviolent" => {
            &[b"FACT"]
        }
        "GetIsRace" => &[b"RACE"],
        "GetDeadCount" => &[b"NPC_"],
        "GetQuestRunning" => &[b"QUST"],
        "GetIsCurrentPackage" => &[b"PACK"],
        "GetCombatTargetHasKeyword"
        | "HasMagicEffectKeyword"
        | "CurrentFurnitureHasKeyword"
        | "EPMagic_SpellHasKeyword" => &[b"KYWD"],
        "HasMagicEffect" => &[b"MGEF"],
        "HasSpell" => &[b"SPEL"],
        "IsPlayerInRegion" => &[b"REGN"],
        "IsWeaponInList" => &[b"FLST"],
        "IsCurrentFurnitureObj" => &[b"FURN", b"TERM", b"FLST"],
        _ => ANY,
    };
    [first, if function == "SpellHasKeyword" { &[b"KYWD"] } else { ANY }]
}

/// Whether a function knows what a number in its parameter means.
fn is_known(function: &str, place: usize, number: u32) -> bool {
    let [high, low] = [number >> 16, number & 0xffff];
    match (function, place) {
        ("GetIsSex", _) => number < 2,
        ("IsInCombat", _) => number < 2,
        ("GetPathingTargetAngleOffset", _) => (b'X'.into()..=b'Z'.into()).contains(&number),
        ("MovementIdleMatches", 0) => high < 3 && low < 4,
        ("MovementIdleMatches", 1) => high < 3 && low < 7,
        ("HasEquippedSpell" | "GetCurrentCastingType" | "SpellHasKeyword", 0) => number < 4,
        ("IsFurnitureEntryType" | "IsFurnitureExitType", _) => number.is_power_of_two(),
        _ => true,
    }
}

#[test]
#[ignore = "needs the game's files"]
fn conditions_of_plugins_find_their_function() {
    let found = Contents::read();
    let built_in = Forms::default();
    let type_of = |id| found.types.get(&id).copied().or_else(|| built_in.type_of(id));
    let mut world = World::new();
    let mut count = BTreeMap::<&str, usize>::new();
    let mut truths = [0_usize; 2];
    let mut strange = Vec::new();
    for (index, condition) in found.conditions.iter().enumerate() {
        let Some(asked) = function::<World>(condition.function) else { continue };
        *count.entry(asked.name).or_default() += 1;
        if condition.parameters_are == ParametersAre::Themselves {
            let expected = expected(asked.name);
            for (place, parameter) in condition.parameters.iter().enumerate() {
                let fits = match asked.signature.parameters[place] {
                    Some(ParameterKind::Number) => is_known(asked.name, place, parameter.number),
                    // Older versions have another number for an actor value, and a few conditions name nothing.
                    Some(ParameterKind::Form)
                        if !condition.has_old_actor_values && parameter.form != FormId::default() =>
                    {
                        let tag = type_of(parameter.form);
                        expected[place].is_empty() || tag.is_some_and(|tag| expected[place].contains(&&tag.0))
                    }
                    _ => true,
                };
                if !fits {
                    strange.push(format!("{} {place} {parameter:?}", asked.name));
                }
            }
        }

        facts::set_world(index as u32 % 50);
        let subject = world.key(1 + index as u32 % 10);
        let scope = Scope { subject, target: world.key(1 + index as u32 % 7), ..Scope::default() };
        truths[usize::from(scope.holds(condition, &mut world))] += 1;
    }
    println!("{} conditions ask {} of the functions: {truths:?}", count.values().sum::<usize>(), count.len());
    strange.sort();
    strange.dedup();
    assert!(strange.is_empty(), "{} do not fit:\n{}", strange.len(), strange.join("\n"));
    assert!(count.values().sum::<usize>() > 29_000 && count.len() > 140);
    assert!(truths.iter().all(|&count| count > 3_000));
}
