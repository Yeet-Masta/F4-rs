//! Made-up forms for the tests of workbenches.

use f4_formats::plugin::Header;
use f4_forms::{
    Any, Form, FormId, Forms, Link,
    draw::{Conditions, Taken},
    instance::Assembly,
    item::Ownership,
    load_order::{Plugin, Slot},
    part::Part,
};

use super::{BenchForms, Catalog};
use crate::inventory::{Inventory, Particulars, Stack, moving::Supply};

/// Components, and the scrap of each.
pub const STEEL: FormId = FormId(0x800);
pub const WOOD: FormId = FormId(0x801);
pub const STEEL_SCRAP: FormId = FormId(0x802);
pub const WOOD_SCRAP: FormId = FormId(0x803);
/// Junk with two steel and one wood in it, which costs 5.
pub const HAMMER: FormId = FormId(0x804);
/// Junk with three steel in it, which costs 20.
pub const POT: FormId = FormId(0x805);

/// The label of a place for parts.
pub const GRIP: FormId = FormId(0x810);
/// The label of a workbench.
pub const STOVE: FormId = FormId(0x811);
/// A category of recipes.
pub const SOUPS: FormId = FormId(0x812);
const SCRAP_LABEL: FormId = FormId(0x813);
const NO_PART: FormId = FormId(0x814);
const KEPT: FormId = FormId(0x815);

/// A weapon with a place for a grip.
pub const AXE: FormId = FormId(0x820);
/// A weapon that cannot be taken apart.
pub const SWORD: FormId = FormId(0x821);
const AXES: FormId = FormId(0x822);
/// Parts, and their loose items.
pub const SHORT_GRIP: FormId = FormId(0x830);
pub const LONG_GRIP: FormId = FormId(0x831);
pub const NO_GRIP: FormId = FormId(0x832);
pub const LOOSE_SHORT_GRIP: FormId = FormId(0x833);
pub const LOOSE_LONG_GRIP: FormId = FormId(0x834);

/// Ranks of a perk, which need the levels 1, 10 and 20. Each names the next one, and the last one the first.
pub const RANKS: [FormId; 3] = [FormId(0x840), FormId(0x841), FormId(0x842)];
/// Two ranks that need the same level.
pub const EQUAL_RANKS: [FormId; 2] = [FormId(0x843), FormId(0x844)];

pub const SOUP: FormId = FormId(0x850);
pub const STEW: FormId = FormId(0x851);
/// What [`Always`] takes something from.
pub const LIST: FormId = FormId(0x852);
/// A function for conditions that is not about perks.
pub const OTHER_FUNCTION: u32 = 5;
const HAS_PERK: u32 = 448;

fn numbers(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
}

fn text(text: &str) -> Vec<u8> {
    [text.as_bytes(), &[0]].concat()
}

/// The condition that a function gives 1 for something.
pub fn condition(function: u32, parameter: FormId) -> Vec<u8> {
    numbers(&[0, 1.0_f32.to_bits(), function, parameter.0, 0, 0, 0, u32::MAX])
}

type Fields = Vec<(&'static [u8; 4], Vec<u8>)>;

fn junk(title: &str, price: u32, components: &[(FormId, u32)]) -> Fields {
    let components: Vec<_> = components.iter().flat_map(|&(component, count)| [component.0, count]).collect();
    vec![(b"FULL", text(title)), (b"DATA", numbers(&[price, 0])), (b"CVPA", numbers(&components))]
}

fn part(title: &str, label: u32, loose: u32) -> Fields {
    let data = [&numbers(&[0, 0])[..], &[0, 0], b"NONE\0\0", &numbers(&[GRIP.0, 0, 0])].concat();
    vec![(b"FULL", text(title)), (b"DATA", data), (b"FNAM", numbers(&[label])), (b"LNAM", numbers(&[loose]))]
}

fn recipe(product: FormId, ingredients: &[(FormId, u32)], more: Fields) -> Fields {
    let ingredients: Vec<_> = ingredients.iter().flat_map(|&(ingredient, count)| [ingredient.0, count]).collect();
    [vec![(b"CNAM", numbers(&[product.0])), (b"FVPA", numbers(&ingredients))], more].concat()
}

/// A plugin with all of these.
pub fn forms() -> Forms {
    let component = |title, scrap: FormId| vec![(b"FULL", text(title)), (b"MNAM", numbers(&[scrap.0]))];
    let keyword = |kind: u32| vec![(b"TNAM", numbers(&[kind]))];
    let perk = |level, next: FormId| vec![(b"DATA", vec![0, level, 1, 1, 0]), (b"NNAM", numbers(&[next.0]))];
    let food = |title| vec![(b"FULL", text(title))];
    let at_stove = |conditions: Vec<u8>| {
        vec![(b"CTDA", conditions), (b"BNAM", numbers(&[STOVE.0])), (b"FNAM", numbers(&[SOUPS.0]))]
    };
    let weapon = |label: FormId| vec![(b"APPR", numbers(&[GRIP.0])), (b"KWDA", numbers(&[label.0]))];
    let records: Vec<(&[u8; 4], FormId, Fields)> = vec![
        (b"KYWD", GRIP, keyword(2)),
        (b"KYWD", STOVE, keyword(0)),
        (b"KYWD", SOUPS, keyword(9)),
        (b"KYWD", SCRAP_LABEL, keyword(9)),
        (b"KYWD", NO_PART, keyword(4)),
        (b"KYWD", KEPT, keyword(0)),
        (b"CMPO", STEEL, component("Steel", STEEL_SCRAP)),
        (b"CMPO", WOOD, component("Wood", WOOD_SCRAP)),
        (b"MISC", STEEL_SCRAP, junk("Steel Scrap", 1, &[(STEEL, 1)])),
        (b"MISC", WOOD_SCRAP, junk("Wood Scrap", 1, &[(WOOD, 1)])),
        (b"MISC", HAMMER, junk("Hammer", 5, &[(STEEL, 2), (WOOD, 1)])),
        (b"MISC", POT, junk("Pot", 20, &[(STEEL, 3)])),
        (b"MISC", LOOSE_SHORT_GRIP, junk("Short Grip", 10, &[])),
        (b"MISC", LOOSE_LONG_GRIP, junk("Long Grip", 30, &[])),
        (b"WEAP", AXE, weapon(STOVE)),
        (b"WEAP", SWORD, weapon(KEPT)),
        (b"FLST", AXES, vec![(b"LNAM", numbers(&[AXE.0]))]),
        (b"OMOD", SHORT_GRIP, part("Short", 0, LOOSE_SHORT_GRIP.0)),
        (b"OMOD", LONG_GRIP, part("Long", 0, LOOSE_LONG_GRIP.0)),
        (b"OMOD", NO_GRIP, part("None", NO_PART.0, 0)),
        (b"PERK", RANKS[0], perk(1, RANKS[1])),
        (b"PERK", RANKS[1], perk(10, RANKS[2])),
        (b"PERK", RANKS[2], perk(20, RANKS[0])),
        (b"PERK", EQUAL_RANKS[0], perk(0, EQUAL_RANKS[1])),
        (b"PERK", EQUAL_RANKS[1], perk(0, EQUAL_RANKS[0])),
        (b"ALCH", SOUP, food("soup")),
        (b"ALCH", STEW, food("Stew")),
        (b"LVLI", LIST, Vec::new()),
        (b"COBJ", FormId(0x860), recipe(SOUP, &[(WOOD, 2)], at_stove(condition(HAS_PERK, RANKS[1])))),
        (b"COBJ", FormId(0x861), recipe(STEW, &[(LIST, 2)], at_stove(condition(OTHER_FUNCTION, STEW)))),
        (b"COBJ", FormId(0x862), recipe(LONG_GRIP, &[(STEEL, 4), (WOOD, 1)], Vec::new())),
        (b"COBJ", FormId(0x863), recipe(NO_GRIP, &[], Vec::new())),
        (b"COBJ", FormId(0x864), recipe(AXES, &[(STEEL, 6)], vec![(b"FNAM", numbers(&[SCRAP_LABEL.0]))])),
        (b"COBJ", FormId(0x865), recipe(SWORD, &[(STEEL, 3)], Vec::new())),
    ];
    let record = |tag: &[u8; 4], id: u32, fields: &Fields| {
        let field = |(tag, data): &(&[u8; 4], Vec<u8>)| [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat();
        let data: Vec<u8> = fields.iter().flat_map(field).collect();
        [&tag[..], &numbers(&[data.len() as u32, 0, id, 0, 131]), &data].concat()
    };
    let records: Vec<u8> = records.iter().flat_map(|(tag, id, fields)| record(tag, id.0, fields)).collect();
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &[record(b"TES4", 0, &Vec::new()), records].concat(), None).unwrap();
    forms
}

/// What workbenches look for in [`forms`].
pub fn catalog(forms: &Forms) -> Catalog<'_> {
    let bench_forms = BenchForms {
        no_part: Some(Link::new(NO_PART)),
        scrap_recipe: Some(Link::new(SCRAP_LABEL)),
        not_scrap: Some(Link::new(KEPT)),
        ..BenchForms::default()
    };
    Catalog::new(forms, bench_forms)
}

/// Somebody who has so many of each of these.
pub fn inventory(things: &[(FormId, u32)], forms: &Forms) -> Inventory {
    let mut inventory = Inventory::default();
    for &(object, count) in things {
        inventory.add(object, Stack::new(count, Particulars::default()), forms);
    }
    inventory
}

/// Ingredients as recipes have them.
pub fn ingredients(ingredients: &[(FormId, u32)]) -> Vec<(Link<Any>, u32)> {
    ingredients.iter().map(|&(ingredient, count)| (Link::new(ingredient), count)).collect()
}

/// Gives as many hammers from each leveled list as its level and count together.
pub struct Hammers;

impl Supply for Hammers {
    fn assemble(&mut self, _: FormId, _: Option<&Conditions>) -> Option<Assembly> {
        None
    }

    fn draw(&mut self, _: FormId, level: u16, count: u16) -> Vec<Taken<'_>> {
        vec![Taken {
            form: HAMMER,
            title: None,
            count: (level + count).into(),
            ownership: Ownership { owner: None, condition: 0, health: 1.0 },
            conditions: Conditions::default(),
        }]
    }

    fn rank(&mut self, _: &Form<Part>, _: u32) -> u8 {
        1
    }
}
