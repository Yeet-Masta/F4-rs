//! What things of the owner's plugins weigh and cost, how many have a label, and what merchants trade.

use std::{
    collections::{BTreeMap, HashMap},
    ffi::c_void,
    fs,
    sync::{
        LazyLock, OnceLock,
        atomic::{AtomicI32, Ordering},
    },
};

use f4_core::{
    formulas::{items::Condition, trade::EnchantedValue},
    random::Random,
};
use f4_formats::plugin::{self, GroupKind, Item, Items, Tag};
use f4_forms::{
    FormId, FormType, Forms, Link,
    component::Component,
    draw::{Draw, DrawSettings, Levels},
    equipment::{Ammo, Armor, Weapon},
    faction::{Faction, Vendor},
    furnishing::Container,
    instance::{Assembler, PartSettings},
    item::{Book, Holotape, Key, MiscItem},
    keyword::Keyword,
    light::Light,
    list::FormList,
    load_order::{Found, LoadOrder},
    magic::{Enchantment, Ingestible, Ingredient},
};
use f4_gameplay::inventory::{
    Inventory, Particulars, Stack,
    filling::{HourFactors, Refilling, Source},
    moving::{Dice, Exchange, Holder, HolderKind},
    trade::{self, Wish},
    worth::{self, Carried, Perceived, PriceRules, WeightRules},
};
use f4_oracle::{
    data,
    game::{Game, game},
    numbers::many_cases,
};
use proptest::prelude::*;

use super::{
    Object, few_cases, field, find_form, known, load, make_list, make_particulars, read, things::make_reference, write,
};

/// The types of what can be carried.
const CARRIED: [Tag; 10] = [
    Ammo::TAG,
    Armor::TAG,
    Book::TAG,
    Holotape::TAG,
    Ingestible::TAG,
    Ingredient::TAG,
    Key::TAG,
    Light::TAG,
    MiscItem::TAG,
    Weapon::TAG,
];

/// The first number of the forms of this file, which are not those of the others.
const FIRST: u32 = 0xc0_0000;
/// Magic that works as long as something is worn, and some that is used up.
const MAGIC: [FormId; 2] = [FormId(0xa00), FormId(0xa01)];
/// A weapon and armor that have magic by their form.
const ENCHANTED: [FormId; 2] = [FormId(0xa02), FormId(0xa03)];
const CHEST: FormId = FormId(0xa04);

/// The last record of everything that the owner can carry, without what links to other forms.
fn records() -> &'static [(Tag, FormId, u32, u16, Vec<u8>)] {
    fn visit(items: Items<'_>, all: &mut Vec<(Tag, FormId, u32, u16, Vec<u8>)>) {
        for item in items {
            match item.unwrap() {
                Item::Group(group) if matches!(group.kind, GroupKind::Type(tag) if !CARRIED.contains(&tag)) => {}
                Item::Group(group) => visit(group.items, all),
                Item::Record(record) if CARRIED.contains(&record.tag) => {
                    const PARTIAL: u32 = 0x4000;
                    if record.flags & PARTIAL != 0 {
                        continue;
                    }
                    let data = record.data().unwrap();
                    let fields = plugin::Fields::new(&data).map(Result::unwrap);
                    // Scripts need a machine, and the game follows links to magic.
                    let fields = fields.filter(|field| ![*b"VMAD", *b"EITM"].contains(&field.tag.0));
                    let data = fields
                        .flat_map(|found| match &found.tag.0 {
                            b"KWDA" => {
                                // All labels count as those of one plugin.
                                let ids = found.data.as_chunks::<4>().0.iter();
                                field(b"KWDA", &ids.flat_map(|&[a, b, c, _]| [a, b, c, 0]).collect::<Vec<_>>())
                            }
                            tag => field(tag, found.data),
                        })
                        .collect();
                    all.push((record.tag, FormId(FIRST + all.len() as u32), 0, record.version, data));
                }
                Item::Record(_) => {}
            }
        }
    }
    static RECORDS: LazyLock<Vec<(Tag, FormId, u32, u16, Vec<u8>)>> = LazyLock::new(|| {
        // What it costs, flags, how it is cast, how much there is, whom it reaches, its kind, seconds, and links.
        let magic = |casting: u32| field(b"ENIT", &[7, 0, casting, 0, 0, 6, 0, 0, 0].map(u32::to_le_bytes).concat());
        let by_form = [field(b"EITM", &MAGIC[1].0.to_le_bytes()), field(b"EAMT", &30_u16.to_le_bytes())].concat();
        let made_up = [
            (Enchantment::TAG, MAGIC[0], magic(0)),
            (Enchantment::TAG, MAGIC[1], magic(1)),
            (Weapon::TAG, ENCHANTED[0], by_form.clone()),
            (
                Armor::TAG,
                ENCHANTED[1],
                [by_form, field(b"DATA", &[90_u32, 0, 0].map(u32::to_le_bytes).concat())].concat(),
            ),
            (Container::TAG, CHEST, Vec::new()),
        ];
        let mut all: Vec<_> = Vec::new();
        for path in data::files("esm") {
            visit(plugin::read(&fs::read(path).unwrap()).unwrap().1, &mut all);
        }
        all.extend(made_up.map(|(tag, id, data)| (tag, id, 0, 131, data)));
        all
    });
    &RECORDS
}

fn forms() -> &'static Forms {
    static FORMS: OnceLock<Forms> = OnceLock::new();
    FORMS.get_or_init(|| load(records()))
}

/// What magic costs in these tests, as how strong it is is not part of them.
fn magic_cost(id: FormId) -> f32 {
    (id.0 % 97) as f32 * 0.75
}

extern "win64" fn cost_there(magic: Object, _caster: Object) -> f32 {
    magic_cost(FormId(read(magic, 0x14)))
}

/// How hard the game is. 6 is survival.
static DIFFICULTY: AtomicI32 = AtomicI32::new(0);
const SURVIVAL: i32 = 6;

extern "win64" fn difficulty(_: Object) -> i32 {
    DIFFICULTY.load(Ordering::Relaxed)
}

/// The food, drinks and drugs that count as the stimpak and the kit for robots.
fn light_aid() -> [Option<FormId>; 2] {
    let mut ids = forms().ingestibles.iter().map(|form| form.id);
    [ids.next(), ids.next()]
}

extern "win64" fn is_first_aid(form: Object) -> bool {
    light_aid()[0] == Some(FormId(read(form, 0x14)))
}

extern "win64" fn is_second_aid(form: Object) -> bool {
    light_aid()[1] == Some(FormId(read(form, 0x14)))
}

/// Does something while the game has these forms, and asks the stand-ins above.
fn with_forms(action: impl FnOnce(&Game)) {
    static IS_READY: OnceLock<()> = OnceLock::new();
    /// Where the game looks for the player, whom only the stand-in above gets.
    const PLAYER: usize = 0x1_45aa_4388;

    let mut game = game();
    // SAFETY: the signatures are those of the originals. All tests here want the same.
    unsafe {
        game.replace(0x1_4015_2c90, find_form as *const c_void);
        game.replace(0x1_4007_8da0, cost_there as *const c_void);
        game.replace(0x1_40eb_06b0, difficulty as *const c_void);
        game.replace(0x1_4066_6520, is_first_aid as *const c_void);
        game.replace(0x1_4066_6540, is_second_aid as *const c_void);
        assert_eq!(*game.global::<usize>(PLAYER), 0);
    }
    IS_READY.get_or_init(|| {
        // The game forgets labels that it does not know.
        for (_, _, _, _, data) in records() {
            let labels = plugin::Fields::new(data).map(Result::unwrap).filter(|field| field.tag == Tag(*b"KWDA"));
            for id in labels.flat_map(|labels| labels.data.as_chunks::<4>().0).map(|id| u32::from_le_bytes(*id)) {
                known().entry(id).or_insert_with(|| {
                    let label = game.create_form(Keyword::TAG).unwrap().address;
                    write(label, 0x14, id);
                    label
                });
            }
        }
        for (tag, id, flags, version, data) in records() {
            let form = game.load_form_with(*tag, *flags, *version, data).address;
            write(form, 0x14, id.0);
            known().insert(id.0, form);
        }
        for id in ENCHANTED {
            // The number of the magic becomes a link.
            let form = find_form(id.0);
            let mut places = (0x68..0x200).step_by(8);
            let place = places.find(|&place| read::<u64>(form, place) == u64::from(MAGIC[1].0)).unwrap();
            write(form, place, find_form(MAGIC[1].0));
        }
    });
    action(&game);
}

/// Things with health and magic of their own.
fn any_particulars(random: &mut Random) -> Particulars {
    let mut particulars = Particulars::default();
    if random.below(2) == 0 {
        particulars.item.set_health(random.below(40) as f32 * 0.05);
    }
    if random.below(3) == 0 {
        particulars.item.enchantment = Some((Link::new(MAGIC[random.below(2) as usize]), random.below(200) as u16));
    }
    particulars
}

#[test]
#[ignore = "needs the game's executable and files"]
fn things_weigh_and_cost_the_same() {
    with_forms(|game| {
        let random = &mut Random::new(1);
        let mut kinds = BTreeMap::new();
        for (place, (tag, id, ..)) in records().iter().enumerate() {
            let Some(object) = Carried::find(forms(), *id) else { continue };
            let theirs = find_form(id.0);
            // Other settings now and then.
            let seed = place as u32 / 500;
            let (condition, enchanted): (Condition, EnchantedValue) = (game.settings(seed), game.settings(seed));
            for is_survival in [false, true] {
                DIFFICULTY.store(if is_survival { SURVIVAL } else { 2 }, Ordering::Relaxed);
                let rules = WeightRules { is_survival, light_aid: light_aid() };
                let weight = call!(game, 0x1_4016_a290, fn(Object, Object) -> f32, theirs, 0);
                assert_eq!(object.weight(None, &rules, forms()).to_bits(), weight.to_bits(), "{object:?}");
            }
            let price = call!(game, 0x1_4016_9b10, fn(Object, Object) -> i32, theirs, 0);
            assert_eq!(object.price(None, magic_cost, forms()), price, "{object:?}");
            let health = call!(game, 0x1_4015_acb0, fn(Object, Object) -> u32, theirs, 0);
            assert_eq!(object.full_health(), health, "{object:?}");
            let rules = PriceRules {
                condition: &condition,
                enchanted: &enchanted,
                magic_cost: &magic_cost,
                deal: &|price| price,
            };
            for _ in 0..4 {
                let particulars = any_particulars(random);
                let list = make_particulars(game, &particulars);
                let price = call!(game, 0x1_401a_8830, fn(Object, Object) -> i32, theirs, list);
                assert_eq!(worth::price(object, &particulars, &rules, forms()), price, "{object:?} {particulars:?}");
            }
            *kinds.entry(tag.to_string()).or_insert(0) += 1;
        }
        game.settings::<Condition>(0);
        game.settings::<EnchantedValue>(0);
        println!("{kinds:?}");
        assert_eq!(kinds.len(), CARRIED.len() - usize::from(!kinds.contains_key("INGR")));
    });
}

proptest! {
    #![proptest_config(few_cases())]

    #[test]
    #[ignore = "needs the game's executable and files"]
    fn inventories_add_up_to_the_same(seed: u32) {
        with_forms(|game| {
            let forms = forms();
            let random = &mut Random::new(seed);
            let holder = make_reference(game, FormId(0x0200_0001), find_form(CHEST.0), false);
            let theirs = make_list(game);
            write(holder, 0xf8, theirs);
            let mut ours = Inventory::default();
            let ammo: Vec<_> = forms.ammo.iter().map(|ammo| ammo.id).collect();
            for _ in 0..random.below(12) {
                let id = if random.below(3) == 0 {
                    ammo[random.below(ammo.len() as u32) as usize]
                } else {
                    records()[random.below(records().len() as u32) as usize].1
                };
                if Carried::find(forms, id).is_none() {
                    continue;
                }
                let (count, particulars) = (1 + random.below(50), any_particulars(random));
                let marks = random.below(2) as u16;
                let list = make_particulars(game, &particulars);
                call!(game, 0x1_401a_b460, fn(Object, Object, u32, Object, u16), theirs, find_form(id.0), count, list, marks);
                let marks = f4_gameplay::inventory::Marks::from_bits_retain(marks);
                ours.add(id, Stack { count, marks, particulars }, forms);
            }
            let is_survival = random.below(2) == 0;
            DIFFICULTY.store(if is_survival { SURVIVAL } else { 0 }, Ordering::Relaxed);
            let rules = WeightRules { is_survival, light_aid: light_aid() };
            let weight = ours.weight(&rules, |_, _, weight| Perceived::One(weight), forms);
            assert_eq!(weight.to_bits(), call!(game, 0x1_4040_0470, fn(Object) -> f32, holder).to_bits());

            let (condition, enchanted) = (Condition::default(), EnchantedValue::default());
            let rules = PriceRules { condition: &condition, enchanted: &enchanted, magic_cost: &magic_cost, deal: &|price| price };
            assert_eq!(ours.price(&rules, forms), call!(game, 0x1_403f_e140, fn(Object) -> i32, holder));

            for held in ours.held() {
                let object = find_form(held.object().0);
                if forms.ammo.get(held.object()).is_some() {
                    let shots = call!(game, 0x1_4030_d110, fn(Object, Object) -> u32, holder, object);
                    assert_eq!(held.shots(1.0, forms), shots, "{held:?}");
                }
                let labels = Carried::find(forms, held.object()).unwrap().labels(None, forms);
                for label in labels.iter().take(2) {
                    for only_worn in [false, true] {
                        let count = call!(game, 0x1_403f_fea0, fn(Object, Object, u32, bool, Object) -> u32,
                            holder, find_form(label.id.0), 0, only_worn, 0);
                        assert_eq!(ours.count_with_label(*label, |_, stack| !only_worn || stack.is_worn(), forms), count, "{held:?} {label:?} {:?}", forms.type_of(held.object()));
                    }
                }
            }
        });
    }
}

const LABELS: [FormId; 3] = [FormId(0xa10), FormId(0xa11), FormId(0xa12)];
const COMPONENTS: [FormId; 2] = [FormId(0xa13), FormId(0xa14)];
const LISTS: u32 = 0xa20;
const GOODS: u32 = 0xa60;
const MERCHANTS: FormId = FormId(0xa15);

/// All lists with some of the labels and components, and goods of several types with some of them.
fn goods() -> Vec<(Tag, FormId, u32, u16, Vec<u8>)> {
    let ids = LABELS.into_iter().chain(COMPONENTS);
    let some = |bits: u32| {
        let ids = ids.clone().enumerate();
        ids.filter(move |(place, _)| bits >> place & 1 != 0).map(|(_, id)| id.0).collect::<Vec<_>>()
    };
    let numbers = |numbers: &[u32]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<u8>>();
    let mut records: Vec<_> = LABELS.map(|id| (Keyword::TAG, id, 0, 131, Vec::new())).into();
    records.extend(COMPONENTS.map(|id| (Component::TAG, id, 0, 131, Vec::new())));
    records.push((Faction::TAG, MERCHANTS, 0, 131, Vec::new()));
    for bits in 0..32 {
        let links = some(bits).into_iter().flat_map(|id| field(b"LNAM", &id.to_le_bytes())).collect();
        records.push((FormList::TAG, FormId(LISTS + bits), 0, 131, links));
        for (place, tag) in [MiscItem::TAG, Weapon::TAG, Key::TAG, Holotape::TAG].into_iter().enumerate() {
            let (labels, components): (Vec<_>, Vec<_>) =
                some(bits).into_iter().partition(|id| LABELS.contains(&FormId(*id)));
            let mut data = Vec::new();
            if !labels.is_empty() && tag != Holotape::TAG {
                data.extend(field(b"KSIZ", &numbers(&[labels.len() as u32])));
                data.extend(field(b"KWDA", &numbers(&labels)));
            }
            if !components.is_empty() && tag == MiscItem::TAG {
                let components: Vec<_> = components.into_iter().flat_map(|id| [id, 1]).collect();
                data.extend(field(b"CVPA", &numbers(&components)));
            }
            records.push((tag, FormId(GOODS + bits * 4 + place as u32), 0, 131, data));
        }
    }
    records
}

/// Stands in for what looks for the merchants that somebody belongs to now.
extern "win64" fn keep_faction(_: Object) {}

#[test]
#[ignore = "needs the game's executable"]
fn merchants_trade_the_same() {
    /// Where an actor has the faction that they trade for, and where that has what it trades.
    const FACTION_OF_ACTOR: usize = 0x330;
    const BUYS_STOLEN: usize = 0xb0;

    let goods = goods();
    let forms = load(&goods);
    let mut game = game();
    // SAFETY: the signatures are those of the originals. All tests here want the same.
    unsafe {
        game.replace(0x1_4015_2c90, find_form as *const c_void);
        game.replace(0x1_40d7_ef90, keep_faction as *const c_void);
    }
    for (tag, id, _, version, data) in &goods {
        let form = game.load_form_with(*tag, 0, *version, data).address;
        write(form, 0x14, id.0);
        known().insert(id.0, form);
    }
    for (tag, id, ..) in &goods {
        link_numbers(*tag, find_form(id.0));
    }
    let faction = find_form(MERCHANTS.0);
    let actor = Box::leak(vec![0_u64; 0x1000 / 8].into_boxed_slice()).as_mut_ptr().expose_provenance();
    write(actor, FACTION_OF_ACTOR, faction);
    let mut traded = 0;
    for list in (0..32).map(Some).chain([None]) {
        let id = list.map(|list| FormId(LISTS + list));
        for bits in 0..8_u8 {
            let [buys_stolen, list_is_exceptions, buys_owned] = [0, 1, 2].map(|bit| bits >> bit & 1 != 0);
            let vendor =
                Vendor { buys_stolen, list_is_exceptions, buys_owned, list: id.map(Link::new), ..Vendor::default() };
            write(faction, BUYS_STOLEN, [buys_stolen, list_is_exceptions, buys_owned]);
            write(faction, 0xc8, id.map_or(0, |id| find_form(id.0)));
            for object in (0..32 * 4).map(|place| FormId(GOODS + place)) {
                for wish in [Wish::Buy, Wish::Sell { is_stolen: false }, Wish::Sell { is_stolen: true }] {
                    let (is_buying, is_stolen) = match wish {
                        Wish::Buy => (false, false),
                        Wish::Sell { is_stolen } => (true, is_stolen),
                    };
                    let theirs = call!(
                        game,
                        0x1_40d7_ee00,
                        fn(Object, Object, bool, bool, bool, bool) -> bool,
                        actor,
                        find_form(object.0),
                        is_buying,
                        is_stolen,
                        false,
                        false
                    );
                    let ours = trade::will_trade(&vendor, object, wish, &forms);
                    assert_eq!(ours, theirs, "{vendor:?} {object} {wish:?} {:?}", Carried::find(&forms, object));
                    traded += u32::from(ours);
                }
            }
        }
    }
    assert!(traded > 0);
}

/// Turns the numbers in the lists and the junk of these tests into links, as the game does when it has read all plugins.
fn link_numbers(tag: Tag, form: Object) {
    /// Where a list has its forms, and where junk has the address of its components. Both are a `BSTArray`.
    const LIST: usize = 0x20;
    const COMPONENTS_OF_JUNK: usize = 0x158;

    let (array, size): (Object, usize) = match tag {
        FormList::TAG => (form + LIST, 8),
        MiscItem::TAG => (read(form, COMPONENTS_OF_JUNK), 0x10),
        _ => return,
    };
    if array != 0 {
        let items: Object = read(array, 0);
        for item in (0..read::<u32>(array, 0x10) as usize).map(|place| items + place * size) {
            write(item, 0, find_form(read(item, 0)));
        }
    }
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn places_are_filled_again_at_the_same_time(
        seed: u32,
        now: u32,
        away in prop_oneof![0_u32..400, any::<u32>()],
        is_cleared: bool,
        factors in prop::option::of([0.0_f32..5.0, 0.0_f32..5.0]),
    ) {
        /// Where the game has the two globals, and where those have their value.
        const GLOBALS: [usize; 2] = [0x1_459d_6ca8, 0x1_459d_6ce0];
        const VALUE: usize = 0x30;

        let game = game();
        let refilling: Refilling = game.settings(seed);
        let globals = factors.map(|factors| factors.map(|factor| {
            let mut global = [0_u32; 0x40 / 4];
            global[VALUE / 4] = factor.to_bits();
            global
        }));
        let set = |places: [usize; 2]| for (global, place) in GLOBALS.into_iter().zip(places) {
            // SAFETY: the game has a pointer to a form there.
            unsafe { *game.global::<usize>(global) = place };
        };
        if let Some(globals) = &globals {
            set([&globals[0], &globals[1]].map(|global| global.as_ptr().expose_provenance()));
        }
        let left_at = now.wrapping_sub(away);
        let theirs = call!(game, 0x1_403b_c4e0, fn(u32, u32, bool) -> bool, now, left_at, is_cleared);
        set([0; 2]);
        game.settings::<Refilling>(0);
        // The game has two numbers for never.
        let seen = Some(left_at).filter(|&left_at| left_at != 0 && left_at != u32::MAX);
        let [usual, if_cleared] = [0, 1].map(|place| factors.map(|factors| factors[place]));
        assert_eq!(refilling.is_due(now, seen, is_cleared, HourFactors { usual, if_cleared }), theirs);
    }
}

/// Every container and everybody of the owner's plugins, filled by the dice of the port. What the record names itself is
/// there, and the rest says from which list it is.
#[test]
#[ignore = "needs the game's files"]
fn all_containers_of_the_owner_are_filled() {
    let paths = data::files("esm");
    let contents: HashMap<_, _> = paths
        .iter()
        .map(|path| (path.file_name().unwrap().to_string_lossy().into_owned(), fs::read(path).unwrap()))
        .collect();
    let found = paths.iter().map(|path| {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let header = plugin::read(&contents[&name]).unwrap().0;
        Found { name, written: path.metadata().unwrap().modified().unwrap(), header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let mut forms = Forms::default();
    for plugin in order.plugins() {
        forms.load(plugin, &contents[&plugin.name], None).unwrap();
    }
    let draw = Draw {
        forms: &forms,
        globals: &|global| forms.get(global).map(|global| global.data.value),
        settings: DrawSettings::default(),
        special_keyword: None,
        player_level: 20,
        is_limited_to_player: true,
        levels: Levels::default(),
    };
    let random = &mut Random::new(1);
    let assembler = Assembler { draw: &draw, settings: PartSettings::default() };
    let supply = &mut Dice { assembler, random };
    let sources = (forms.containers.iter().map(|chest| (chest.id, &chest.data.contents, None)))
        .chain(forms.people.iter().map(|person| (person.id, &person.data.contents, Some(&person.data))));
    let (mut count, mut from_lists, mut with_parts) = (0, 0, 0);
    for (id, contents, person) in sources {
        let kind = if person.is_some() { HolderKind::Living } else { HolderKind::Container };
        let holder = Holder { id: FormId(0xff00_0000 | count), base: id, kind, owner: None, level: 20 };
        let source = Source { contents, person, lists_of_parts: &[] };
        let exchange = &mut Exchange { forms: &forms, supply, events: &mut Vec::new() };
        let inventory = Inventory::first_look(&holder, source, exchange);
        for entry in &contents.items {
            let Some(object) = entry.item.filter(|item| forms.type_of(item.id).is_some()) else { continue };
            if forms.leveled_items.get(object.id).is_none() {
                let all = inventory.held().iter().filter(|held| held.object() == object.id);
                let there: u32 = all.map(|held| held.count()).sum();
                assert!(there >= entry.count.unsigned_abs(), "{id}: {there} of {object:?}, not {}", entry.count);
            }
        }
        for stack in inventory.held().iter().flat_map(|held| held.stacks()) {
            from_lists += u32::from(stack.particulars.item.leveled_list.is_some());
            with_parts += u32::from(stack.particulars.assembly.is_some());
        }
        count += 1;
    }
    println!("{count} filled, {from_lists} stacks from lists, {with_parts} stacks with parts");
    assert!(from_lists > 0 && with_parts > 0);
}
