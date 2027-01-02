//! Whose things are, what vendors trade, and who comes too close.

use std::{
    ffi::c_void,
    sync::{Mutex, OnceLock},
};

use f4_core::random::Random;
use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    Any, FormId, FormType, Forms, Link,
    activator::{Activator, Furniture, Terminal},
    cell::Cell,
    component::Component,
    faction::{Faction, Vendor},
    furnishing::{Container, Door},
    item::{Key, MiscItem},
    keyword::Keyword,
    list::FormList,
    load_order::{Plugin, Slot},
    person::{Behavior, Person},
    placed::PlacedObject,
};
use f4_gameplay::{
    crime::ownership::{Thing, Ties, Trifles, User},
    factions::{
        Attitude, Radius, attacks_for_nothing,
        friends::OwnerFriends,
        is_too_close,
        relationships::{Favors, Level},
        vendors::{Trade, Ware, is_open, trades},
    },
};
use f4_oracle::game::Game;
use f4_world::ownership::{Owner, Ownership, Who};
use proptest::prelude::*;

use super::{
    few_cases, number_of,
    player::player,
    town::{self, Object, PLAYER_BASE, Town, any_faction, call, owners, read, town, write, zeroed},
};

/// Kinds of things, of which some can be taken and others only used.
const KINDS: [Tag; 6] = [MiscItem::TAG, Container::TAG, Furniture::TAG, Terminal::TAG, Activator::TAG, Door::TAG];

/// One form of each of [`KINDS`]. They are used again for each case.
fn kinds(game: &Game) -> [Object; KINDS.len()] {
    static KINDS_THERE: OnceLock<[Object; KINDS.len()]> = OnceLock::new();
    *KINDS_THERE.get_or_init(|| KINDS.map(|tag| game.create_form(tag).unwrap().address))
}

/// Who owns something: nobody, the faction or the base of somebody, or somebody alone.
fn any_owner(town: &Town, random: &mut Random) -> Option<(Who, Object)> {
    let who = random.below(town.people.len() as u32) as usize;
    let somebody = &town.people[who];
    match random.below(5) {
        0 => None,
        1 => Some((Who::Actor(FormId(read(somebody.address, 0x14))), somebody.address)),
        2 => Some((Who::Base(Link::new(somebody.person.id)), read(somebody.address, 0xe0))),
        _ => {
            let faction = town.any_faction_of(who, random);
            Some((Who::Base(Link::new(faction.id)), town.game_faction(faction)))
        }
    }
}

/// Lets a thing or a cell belong to somebody, and gives the same here.
fn give(game: &Game, place: Object, list: usize, owner: Option<(Who, Object)>, rank: Option<i32>) -> Ownership {
    let list: Object = read(place, list);
    if let Some((_, owner)) = owner {
        call!(game, 0x1_4008_6740, fn(Object, Object, bool), list, owner, false);
    }
    if let Some(rank) = rank {
        call!(game, 0x1_4008_6ab0, fn(Object, i32), list, rank);
    }
    let owner = owner.map(|(who, _)| Owner { who, is_no_crime: false });
    Ownership { owner, rank, global: None }
}

/// The keyword that the game has for all things of a kind.
static KEYWORD_OF_KIND: Mutex<Object> = Mutex::new(0);

extern "win64" fn keyword_of_kind(_: Object) -> Object {
    *KEYWORD_OF_KIND.lock().unwrap()
}

static ATTITUDE: Mutex<Attitude> = Mutex::new(Attitude::Neutral);
/// The aggression of somebody, and another value, for which the player is spared.
static VALUES: Mutex<[f32; 2]> = Mutex::new([0.0; 2]);
/// Where the game's list of actor values has these two.
const PLACES: [usize; 2] = [0x10, 0x418];
static INFOS: Mutex<[usize; 2]> = Mutex::new([0; 2]);

extern "win64" fn attitude(_: Object, _: Object, _: bool) -> i32 {
    number_of(*ATTITUDE.lock().unwrap())
}

extern "win64" fn value(_: Object, info: Object) -> f32 {
    let place = INFOS.lock().unwrap().iter().position(|&other| other == info).unwrap();
    VALUES.lock().unwrap()[place]
}

proptest! {
    #![proptest_config(few_cases())]

    #[test]
    #[ignore = "needs the game's files"]
    fn the_same_people_may_use_things(seed: u32) {
        let random = &mut Random::new(seed);
        let mut town = town();
        let address = player(&mut town);
        write(address, 0xcec, 0_u32);
        // Another test may have left friends there.
        town::clear_table(address + 0x6c8);
        let person = owners().people.get(PLAYER_BASE).unwrap();
        town.people.push(town::Somebody { person, actor: Default::default(), address });
        for _ in 0..3 {
            let who = town.anybody(random);
            write(town.people[who].address, 0x14, 0x1000 + who as u32);
            let level = Level::ALL[random.below(9) as usize];
            town.relate([0, who], level);
        }
        let identity = (random.below(2) == 0).then(|| 1 + random.below(3) as usize);
        if let Some(who) = identity {
            let mut handle = 0_u32;
            let somebody = town.people[who].address;
            call!(town.game, 0x1_4002_29c0, fn(&mut u32, Object) -> Object, &mut handle, somebody);
            write(address, 0xcec, handle);
        }
        let trifles: Trifles = town.game.settings(seed % 3);
        let favors: Favors = town.game.settings(seed % 5);
        let place = random.below(KINDS.len() as u32) as usize;
        let value = if random.below(3) == 0 { random.below(6) } else { random.below(500) } as i32;
        let base = if KINDS[place] == MiscItem::TAG {
            let data = [&b"DATA\x08\0"[..], &value.to_le_bytes(), &[0; 4]].concat();
            town.game.load_form(MiscItem::TAG, 131, &data).address
        } else {
            kinds(&town.game)[place]
        };
        let worth = call!(town.game, 0x1_4016_9b10, fn(Object, usize) -> i32, base, 0);
        let there = town.game.create_form(PlacedObject::TAG).unwrap().address;
        write(there, 0xe0, base);
        let cell = town.game.create_form(Cell::TAG).unwrap().address;
        write(there, 0xb8, cell);
        let rank = (random.below(2) == 0).then(|| random.integer_between(0, 4));
        let owner = any_owner(&town, random);
        let own = give(&town.game, there, 0x100, owner, rank);
        let owner = any_owner(&town, random);
        let of_cell = give(&town.game, cell, 0x48, owner, None);
        let thing = Thing {
            tag: KINDS[place],
            value: worth,
            own: Some(&own),
            cell: Some(&of_cell),
            is_power_armor: false,
            opens_with_key: false,
        };
        let ties = Ties {
            player: town.member(identity.unwrap_or(0)),
            base: PLAYER_BASE,
            friends: &OwnerFriends::default(),
            relationships: &town.relationships,
            favors: &favors,
            forms: owners(),
        };
        for (who, somebody) in town.people.iter().enumerate() {
            let is_teammate = who != 0 && random.below(3) == 0;
            write(somebody.address, 0x2d0, u32::from(is_teammate) << 26);
            let user = User {
                id: FormId(read(somebody.address, 0x14)),
                member: town.member(who),
                identity: identity.filter(|_| who == 0).map(|who| town.member(who)),
                is_player: who == 0,
                acts_for_player: is_teammate,
                works_for_player: false,
            };
            for (by_faction, needs_owner) in [(true, false), (true, true), (false, false), (false, true)] {
                let ours = trifles.may_use(&thing, &user, &ties, by_faction, needs_owner);
                let theirs = call!(
                    town.game, 0x1_4047_f770, fn(Object, Object, bool, bool) -> bool,
                    there, somebody.address, by_faction, needs_owner
                );
                prop_assert_eq!(ours, theirs, "{} {} {} {:?} {:?}", who, by_faction, needs_owner, thing, user);
            }
        }
    }

    #[test]
    #[ignore = "needs the game's files"]
    fn friends_allow_the_same(seed: u32) {
        let random = &mut Random::new(seed);
        let mut town = town();
        let address = player(&mut town);
        let favors: Favors = town.game.settings(seed % 7);
        let mut ours = OwnerFriends::default();
        // The game still has the friends of an earlier case.
        town::clear_table(address + 0x6c8);
        let can_own = |faction: &&f4_forms::Form<Faction>| faction.data.flags & 1 << 15 != 0;
        let owning: Vec<_> = owners().factions.iter().filter(can_own).map(|faction| Link::new(faction.id)).collect();
        let factions = [any_faction(random), owning[random.below(owning.len() as u32) as usize]];
        for _ in 0..12 {
            let faction = factions[random.below(4).min(1) as usize];
            let theirs = town.game_faction(faction);
            let level = random.below(4);
            let is_new = random.below(5) > 1;
            ours.change(faction, Level::ALL[level as usize], is_new, owners());
            if is_new {
                call!(town.game, 0x1_40eb_72d0, fn(Object, Object, u32), address, theirs, level);
            } else {
                call!(town.game, 0x1_40eb_7400, fn(Object, Object, u32), address, theirs, level);
            }
            let favor = call!(town.game, 0x1_40eb_7540, fn(Object, Object) -> i32, address, theirs);
            prop_assert_eq!(ours.favor(faction, &favors, owners()), favor);
            let member = owners().people.get(PLAYER_BASE).unwrap();
            let ties = Ties {
                player: town.factions.member(member, None),
                base: PLAYER_BASE,
                friends: &ours,
                relationships: &town.relationships,
                favors: &favors,
                forms: owners(),
            };
            let value = random.below(500) as i32;
            write(address, 0xcec, 0_u32);
            let allows = call!(town.game, 0x1_40eb_7620, fn(Object, Object, i32) -> bool, address, theirs, value);
            prop_assert_eq!(ties.allow(Link::new(faction.id), value), allows);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn vendors_trade_the_same(seed: u32, hour in prop_oneof![0.0_f32..24.0, (0_u8..24).prop_map(f32::from)], hours in [0_u16..25, 0_u16..25], is_vendor: bool) {
        const VENDOR: Object = 0xa8;
        let random = &mut Random::new(seed);
        let mut town = town();
        // SAFETY: the signature is that of the original.
        unsafe { town.game.replace(0x1_4034_4d30, keyword_of_kind as *const c_void) };
        let game = &town.game;
        static LABELS: OnceLock<[Object; 6]> = OnceLock::new();
        static VENDORS: OnceLock<[Object; 4]> = OnceLock::new();
        // Three keywords and three components, whose numbers are their places.
        let labels = *LABELS.get_or_init(|| {
            [Keyword::TAG, Keyword::TAG, Keyword::TAG, Component::TAG, Component::TAG, Component::TAG]
                .map(|tag| game.create_form(tag).unwrap().address)
        });
        let [somebody, faction, misc, key] = *VENDORS.get_or_init(|| {
            [Tag(*b"ACHR"), Faction::TAG, MiscItem::TAG, Key::TAG].map(|tag| game.create_form(tag).unwrap().address)
        });
        let link = |place: usize| Link::<Any>::new(FormId(0x800 + place as u32));
        let mut pick = |from: usize, to: usize| -> Vec<usize> { (from..to).filter(|_| random.below(3) == 0).collect() };
        let (listed, keywords, components) = (pick(0, 6), pick(0, 3), pick(3, 6));

        let of_kind = (random.below(2) == 0).then(|| random.below(3) as usize);
        *KEYWORD_OF_KIND.lock().unwrap() = of_kind.map_or(0, |place| labels[place]);

        const LIST: FormId = FormId(0x900);
        let mut contents = [&b"TES4"[..], &[0; 20], b"FLST"].concat();
        let fields: Vec<u8> = listed.iter().flat_map(|&place| {
            [&b"LNAM\x04\0"[..], &link(place).id.0.to_le_bytes()].concat()
        }).collect();
        let head = [fields.len() as u32, 0, LIST.0, 0, 131];
        contents.extend(head.iter().flat_map(|number| number.to_le_bytes()));
        contents.extend(fields);
        let plugin = Plugin {
            name: "made up.esm".to_owned(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new(),
        };
        let mut forms = Forms::default();
        forms.load(&plugin, &contents, None).unwrap();

        // The game's list has an array of its forms.
        const ITEMS: usize = 0x20;
        let addresses = |places: &[usize]| places.iter().map(|&place| labels[place]).collect::<Vec<_>>();
        let (list, in_list) = (game.create_form(FormList::TAG).unwrap().address, addresses(&listed));
        write(list, ITEMS, (in_list.as_ptr(), in_list.len() as u32, 0_u32, in_list.len() as u32));
        let vendor = Vendor {
            hours,
            list: (random.below(4) > 0).then(|| Link::new(LIST)),
            list_is_exceptions: random.below(2) == 0,
            buys_stolen: random.below(2) == 0,
            buys_owned: random.below(2) == 0,
            ..Vendor::default()
        };
        write(faction, 0xc8, if vendor.list.is_some() { list } else { 0 });
        write(faction, VENDOR, hours);
        write(faction, 0xb0, [vendor.buys_stolen, vendor.list_is_exceptions, vendor.buys_owned]);
        write(faction, 0x58, u32::from(is_vendor) << 14);
        write(somebody, 0x330, faction);
        // The vendor looked for a faction just now, so the game does not look again.
        const SECONDS: usize = 0x1_45ac_7a08;
        const HOUR: usize = 0x1_45ac_73e4;
        // SAFETY: numbers of the game.
        unsafe { (*game.global(SECONDS), *game.global(HOUR)) = (100.0_f32, hour) };
        write(somebody, 0x3a4, 100.0_f32);

        let ours = Faction { flags: if is_vendor { Faction::VENDOR } else { 0 }, vendor, ..Faction::default() };
        let is_open_there = call!(game, 0x1_40dc_d290, fn(Object, Object) -> bool, somebody, faction);
        prop_assert_eq!(is_open(&ours, hour), is_open_there);

        let labels_of_thing = addresses(&keywords);
        let parts: Vec<_> = addresses(&components).into_iter().map(|part| (part, 1_u64)).collect();
        let parts_there = zeroed(0x20);
        write(parts_there, 0, (parts.as_ptr(), parts.len() as u32, 0_u32, parts.len() as u32));
        for (thing, tag) in [(misc, MiscItem::TAG), (key, Key::TAG)] {
            let keyword_form = call!(game, 0x1_4014_14d0, fn(Object) -> Object, thing);
            write(keyword_form, 0x10, (labels_of_thing.as_ptr(), labels_of_thing.len() as u32));
            write(thing, 0x158, parts_there);
            let [keywords, components] = [&keywords, &components].map(|places| {
                places.iter().map(|&place| link(place)).collect::<Vec<_>>()
            });
            let keyword_of_kind = of_kind.map(link);
            let ware = Ware {
                tag, keywords: Some(keywords.as_slice().into()), keyword_of_kind, components: components.as_slice().into(),
            };
            for (trade, buys, is_stolen, asks_all) in [
                (Trade::Any, false, false, false),
                (Trade::Any, true, true, true),
                (Trade::BuysOwned, true, false, false),
                (Trade::BuysStolen, true, true, false),
            ] {
                for takes_all in [false, true] {
                    let theirs = call!(
                        game, 0x1_40d7_ee00, fn(Object, Object, bool, bool, bool, bool) -> bool,
                        somebody, thing, buys, is_stolen, asks_all, takes_all
                    );
                    let ours = trades(&ours.vendor, &ware, trade, takes_all, &forms);
                    prop_assert_eq!(ours, theirs, "{:?} {:?} {}", ware, trade, takes_all);
                }
            }
            // So that nothing of this case is left.
            write(keyword_form, 0x10, (0_usize, 0_u32));
            write(thing, 0x158, 0_usize);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_people_are_too_close(
        has_radii: bool,
        radii in prop::array::uniform3(prop_oneof![Just(0_u16), 0_u16..3000, any::<u16>()]),
        positions in prop::array::uniform6(-3000.0_f32..3000.0),
    ) {
        static PEOPLE: OnceLock<[Object; 3]> = OnceLock::new();
        const POSITION: usize = 0xd0;
        const BEHAVIOR: usize = 0xf8 + 8;
        let town = town();
        let [who, whom, base] = *PEOPLE.get_or_init(|| {
            [Tag(*b"ACHR"), Tag(*b"ACHR"), Person::TAG].map(|tag| town.game.create_form(tag).unwrap().address)
        });
        write(who, 0xe0, base);
        write(base, BEHAVIOR, u32::from(has_radii) << 20);
        write(base, BEHAVIOR + 4, radii);
        let [x, y, z, other_x, other_y, other_z] = positions;
        write(who, POSITION, [x, y, z]);
        write(whom, POSITION, [other_x, other_y, other_z]);
        let [x, y, z] = [x - other_x, y - other_y, z - other_z];
        let distance_squared = x * x + y * y + z * z;
        let behavior = Behavior { has_radii, radii, ..Behavior::default() };
        let radii = [Some(Radius::Warn), Some(Radius::WarnAndAttack), Some(Radius::Attack), None];
        for (number, radius) in radii.into_iter().enumerate() {
            let theirs =
                call!(town.game, 0x1_40da_c410, fn(Object, Object, u32) -> bool, who, whom, number as u32);
            // The game adds the parts in another order, so the last bit can differ right at the limit.
            let limits = [distance_squared * 0.999_999, distance_squared, distance_squared * 1.000_001];
            let ours = limits.map(|distance| is_too_close(&behavior, radius, distance));
            prop_assert!(ours[1] == theirs || ours[0] != ours[2], "{:?} {} {}", radius, distance_squared, theirs);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_people_attack_for_nothing(
        aggression in -2.0_f32..6.0,
        spares in prop_oneof![Just(0.0_f32), Just(1.0)],
        which in 0..4,
        is_hostile: bool,
        is_teammate: bool,
    ) {
        static PEOPLE: OnceLock<[Object; 2]> = OnceLock::new();
        static FUNCTIONS: [extern "win64" fn(Object, Object) -> f32; 2] = [value; 2];
        let mut town = town();
        let [who, whom] = *PEOPLE.get_or_init(|| {
            [(); 2].map(|()| town.game.create_form(Tag(*b"ACHR")).unwrap().address)
        });
        write(who, 0x58, FUNCTIONS.as_ptr().expose_provenance());
        write(whom, 0x2d0, u32::from(is_teammate) << 26);
        write(whom, 0x43c, u32::from(is_hostile) << 15);
        let infos = call!(town.game, 0x1_4006_b1f0, fn() -> Object);
        *INFOS.lock().unwrap() = PLACES.map(|place| read(infos, place));
        *VALUES.lock().unwrap() = [aggression, spares];
        let feels = Attitude::from_number(which);
        *ATTITUDE.lock().unwrap() = feels;
        let ask = |game: &Game| call!(game, 0x1_40d9_0bd0, fn(Object, Object) -> bool, who, whom);
        // SAFETY: the signature is that of the original.
        let theirs = unsafe { town.game.with_replaced(0x1_40da_3190, attitude as *const c_void, ask) };
        let leaves_alone = is_teammate && spares != 0.0;
        prop_assert_eq!(attacks_for_nothing(aggression as i32, feels, is_hostile, leaves_alone), theirs);
    }
}
