//! The merchants of the owner's plugins: when they are at work and what they trade.

use std::{collections::BTreeMap, fs, path::PathBuf};

use f4_core::name::Name;
use f4_formats::plugin::{self, Header, Item, Items, Record};
use f4_forms::{
    FormType, Forms, Link,
    faction::Faction,
    list::{DefaultObject, FormList},
    load_order::{ADD_ONS, Found, LoadOrder, MAIN, Plugin},
    location::Place,
};
use f4_gameplay::{
    factions::vendors::{Trade, Ware, is_open, trades},
    inventory::trade::offer::surroundings,
};
use f4_oracle::data;

use super::{Address, call, world::with_world, write, zeros};

/// The factions and lists of the owner's official plugins.
fn owners() -> Forms {
    fn collect(items: Items<'_>, contents: &mut Vec<u8>) {
        const TAGS: [plugin::Tag; 3] = [Faction::TAG, FormList::TAG, DefaultObject::TAG];
        for item in items {
            match item.unwrap() {
                Item::Group(group) => collect(group.items, contents),
                Item::Record(record) if TAGS.contains(&record.tag) => {
                    let data = record.data().unwrap();
                    let Record { tag, id, version, flags, .. } = record;
                    let head = [data.len() as u32, flags & !Record::COMPRESSED, id, 0, version.into()];
                    contents.extend(tag.0);
                    contents.extend(head.map(u32::to_le_bytes).as_flattened());
                    contents.extend_from_slice(&data);
                }
                Item::Record(_) => {}
            }
        }
    }

    let is_official = |path: &PathBuf| {
        let name = path.file_name().unwrap().to_str().unwrap();
        name.eq_ignore_ascii_case(MAIN) || ADD_ONS.iter().any(|add_on| name.eq_ignore_ascii_case(add_on))
    };
    let mut contents = BTreeMap::new();
    let found = data::files("esm").into_iter().filter(is_official).map(|path| {
        let data = fs::read(&path).unwrap();
        let (header, items) = plugin::read(&data).unwrap();
        let mut kept = [&b"TES4"[..], &[0; 20]].concat();
        collect(items, &mut kept);
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        contents.insert(name.clone(), kept);
        Found { name, written: path.metadata().unwrap().modified().unwrap(), header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let mut forms = Forms::default();
    for plugin in order.plugins() {
        // The texts of these are in files of their own, which nobody needs here.
        let plugin = Plugin { header: Header::default(), ..plugin.clone() };
        forms.load(&plugin, &contents[&plugin.name], None).unwrap();
    }
    forms
}

#[test]
#[ignore = "needs the game's files"]
fn the_owners_merchants_trade_the_same() {
    const HOUR: usize = 0x1_45ac_73e4;
    const SELLS_FOR: usize = 0x330;
    const FLAGS: usize = 0x58;
    const VENDOR: usize = 0xa8;
    const LIST: usize = 0xc8;
    const ITEMS: usize = 0x20;

    let forms = owners();
    let (mut asked, mut traded, mut open) = (0, 0, 0);
    let mut places = BTreeMap::<&str, usize>::new();
    with_world(|world| {
        // Every few goods, so that all merchants get some of each kind.
        let goods = &world.loaded.forms;
        let goods: Vec<_> = (goods.weapons.iter().map(|form| form.id))
            .chain(goods.armor.iter().map(|form| form.id))
            .chain(goods.ingestibles.iter().map(|form| form.id))
            .chain(goods.ammo.iter().map(|form| form.id))
            .chain(goods.misc_items.iter().map(|form| form.id))
            .chain(goods.books.iter().map(|form| form.id))
            .chain(goods.holotapes.iter().map(|form| form.id))
            .chain(goods.keys.iter().map(|form| form.id))
            .step_by(if std::env::var_os("F4_ALL_MERCHANTS").is_some() { 1 } else { 23 })
            .collect();
        let merchant = zeros(0x1000);
        for faction in forms.factions.iter().filter(|faction| faction.data.flags & Faction::VENDOR != 0) {
            let vendor = &faction.data.vendor;
            let theirs = zeros(0x200);
            write(theirs, FLAGS, faction.data.flags);
            write(theirs, VENDOR, vendor.hours);
            write(theirs, VENDOR + 8, [vendor.buys_stolen, vendor.list_is_exceptions, vendor.buys_owned]);
            let list = vendor.list.and_then(|list| forms.get(list));
            let items = list.map(|list| {
                let known = |link: &Link<_>| world.loaded.addresses.get(&link.id.0).copied().unwrap_or(0);
                list.data.forms.iter().flatten().map(known).collect::<Vec<Address>>()
            });
            if let Some(items) = &items {
                let list = world.game.create_form(FormList::TAG).unwrap().address;
                write(list, ITEMS, (items.as_ptr(), items.len() as u32, 0_u32, items.len() as u32));
                write(theirs, LIST, list);
            }
            for hour in (0..48).map(|half| half as f32 * 0.5) {
                // SAFETY: the game has a number there.
                unsafe { *world.game.global(HOUR) = hour };
                // What belongs to a place and conditions is not in theirs.
                let there = call!(world.game, 0x1_40dc_d290, fn(Address, Address) -> bool, merchant, theirs);
                assert_eq!(is_open(&faction.data, hour), there, "{} at {hour}", faction.id);
                open += u32::from(there);
            }
            write(merchant, SELLS_FOR, theirs);
            // They asked at this moment, so that the game does not look for another faction.
            write(merchant, 0x3a4, 100.0_f32);
            // SAFETY: as above.
            unsafe { *world.game.global(0x1_45ac_7a08) = 100.0_f32 };
            for &object in &goods {
                for (trade, is_sold, is_stolen) in
                    [(Trade::Any, false, false), (Trade::BuysOwned, true, false), (Trade::BuysStolen, true, true)]
                {
                    let there = call!(
                        world.game,
                        0x1_40d7_ee00,
                        fn(Address, Address, bool, bool, bool, bool) -> bool,
                        merchant,
                        world.loaded.address(object),
                        is_sold,
                        is_stolen,
                        false,
                        false
                    );
                    let ware = Ware::find(object, &world.loaded.forms).unwrap();
                    let here = trades(vendor, &ware, trade, false, &forms);
                    assert_eq!(here, there, "{} {object} {trade:?}", faction.id);
                    asked += 1;
                    traded += u32::from(there);
                }
            }
            let place = match vendor.location.map(|location| location.place) {
                None => "nowhere in particular",
                Some(Place::Reference(_)) => "near something",
                Some(Place::Cell(_)) => "in a cell",
                Some(_) => "elsewhere",
            };
            assert_eq!(surroundings(vendor).is_some(), ["near something", "in a cell"].contains(&place));
            *places.entry(place).or_default() += 1;
            *places.entry("with a chest").or_default() += usize::from(vendor.container.is_some());
        }
    });
    println!("{places:?}, open {open} half hours, {traded} of {asked} traded");
    let keywords = forms.named(Name::new("VendorKeywordLinkedRefFormList"));
    let keywords = keywords.and_then(|object| forms.default_objects.get(object)?.data.form);
    let keywords = forms.lists.get(keywords.unwrap().id).unwrap();
    println!("containers can be linked with {} keywords", keywords.data.forms.len());
    assert!(places["with a chest"] > 30 && traded > 1000 && asked > traded + 1000);
}
