//! What records say about people: ranks, parts of bodies, and templates.

use std::ffi::{CStr, CString, c_char};

use f4_core::random::Random;
use f4_forms::{
    FormId, FormType, Forms, Link,
    body::{BodyPart, BodyParts},
    faction::{Faction, Rank},
    person::Person,
};
use f4_gameplay::factions::extra::{Liking, liking_between};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};

use crate::{addresses, field, get, list, load, numbers, read, record, set};

/// Where a faction has its ranks.
const RANKS: usize = 0xe0;

fn text(text: &str) -> Vec<u8> {
    [text.as_bytes(), &[0]].concat()
}

/// The fields of a faction with ranks that have some titles and no others.
fn ranks(random: &mut Random) -> Vec<u8> {
    let mut fields = Vec::new();
    for rank in 0..random.below(5) {
        fields.extend(field(b"RNAM", &numbers(&[rank])));
        for (tag, name) in [(b"MNAM", "Man"), (b"FNAM", "Woman"), (b"INAM", "Sign")] {
            if random.below(3) != 0 {
                let name = if random.below(4) == 0 { String::new() } else { format!("{name}{}", random.below(100)) };
                fields.extend(field(tag, &text(&name)));
            }
        }
    }
    fields
}

fn ranks_of_game(game: &Game, faction: &GameForm) -> Vec<[String; 3]> {
    let rank = |rank: usize| {
        [0, 8, 0x18].map(|offset| {
            // SAFETY: a `RANK_DATA` has texts there. The last one is that of its texture.
            unsafe { game.text(rank + offset) }
        })
    };
    list(faction.address + RANKS).into_iter().map(rank).collect()
}

fn ranks_of_ours(faction: &Faction) -> Vec<[String; 3]> {
    let all = |rank: &Rank| [rank.titles[0].clone(), rank.titles[1].clone(), rank.insignia.clone()];
    faction.ranks.iter().map(|rank| all(rank).map(Option::unwrap_or_default)).collect()
}

#[test]
#[ignore = "needs the game's executable"]
fn ranks_change_the_same() {
    let game = game();
    let mut random = Random::new(1);
    for _ in 0..3000 {
        let fields = ranks(&mut random);
        let theirs = game.load_form(Faction::TAG, 131, &fields);
        let mut ours = read::<Faction>(&fields).data;
        for _ in 0..4 {
            assert_eq!(ranks_of_ours(&ours), ranks_of_game(&game, &theirs));
            for (rank, address) in ours.ranks.iter().zip(list(theirs.address + RANKS)) {
                for is_female in [false, true] {
                    let title = call!(
                        game,
                        0x1_405a_5370,
                        fn(usize, i32, usize) -> *const c_char,
                        theirs.address,
                        is_female.into(),
                        address
                    );
                    // SAFETY: the original always gives a text.
                    let title = unsafe { CStr::from_ptr(title) }.to_str().unwrap();
                    assert_eq!(rank.title(is_female).unwrap_or("DUMMY"), title);
                }
            }
            let place = random.below(6);
            let index = place as usize;
            match random.below(3) {
                0 => {
                    let sign = format!("Other{place}");
                    ours.set_insignia(index, &sign);
                    let sign = CString::new(sign).unwrap();
                    call!(game, 0x1_405a_5470, fn(usize, u32, *const c_char), theirs.address, place, sign.as_ptr());
                }
                1 => {
                    let rank = list(theirs.address + RANKS).get(index).copied().unwrap_or(1);
                    ours.remove_rank(index);
                    call!(game, 0x1_405a_6300, fn(usize, usize), theirs.address, rank);
                }
                _ => {
                    let fields = [field(b"RNAM", &numbers(&[0])), field(b"MNAM", &text("New"))].concat();
                    let other = game.load_form(Faction::TAG, 131, &fields);
                    let new = list(other.address + RANKS)[0];
                    ours.insert_rank(index, read::<Faction>(&fields).data.ranks.remove(0));
                    call!(game, 0x1_405a_6430, fn(usize, u32, usize), theirs.address, place, new);
                }
            }
        }
        assert_eq!(ranks_of_ours(&ours), ranks_of_game(&game, &theirs));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn bodies_get_parts_the_same() {
    /// Where a body has its parts by kind, and where a part has its kind and its bone.
    const PARTS: usize = 0x58;
    const KINDS: usize = 26;
    const KIND: usize = 0x80 + 0x95;
    let game = game();
    let mut random = Random::new(1);
    let part = |kind: u8, bone: u32| {
        let mut data = vec![0; 0x65];
        data[KIND_IN_RECORD] = kind;
        let bone = text(&format!("Bone{bone}"));
        // The game stops at a part without its target, its model or its limb, even if they are empty.
        let fields: [(&[u8; 4], &[u8]); 5] =
            [(b"BPNN", &bone), (b"BPNT", &bone), (b"BPND", &data), (b"NAM1", &[]), (b"NAM4", &[])];
        fields.iter().flat_map(|(tag, data)| field(tag, data)).collect::<Vec<_>>()
    };
    for _ in 0..1000 {
        let fields: Vec<u8> = (0..1 + random.below(4)).flat_map(|bone| part(random.below(26) as u8, bone)).collect();
        let theirs = game.load_form(BodyParts::TAG, 131, &fields);
        let mut ours = read::<BodyParts>(&fields).data;
        for bone in 10..14 {
            let fields = part(random.below(26) as u8, bone);
            let other = game.load_form(BodyParts::TAG, 131, &fields);
            let new = addresses(other.address + PARTS, KINDS).into_iter().find(|&part| part != 0).unwrap();
            // The part belongs to the other body from now on, and can have a kind that there is not.
            let mut own = read::<BodyParts>(&fields).data.parts.remove(0);
            if random.below(8) == 0 {
                own.numbers.kind = 26;
                set(&GameForm { address: new }, KIND, 26_u8);
            }
            ours.set_part(own);
            call!(game, 0x1_4055_f6d0, fn(usize, usize), theirs.address, new);
            for (kind, part) in (0..).zip(addresses(theirs.address + PARTS, KINDS)) {
                // SAFETY: a part begins with the name of its bone.
                let bone = (part != 0).then(|| unsafe { game.text(part) });
                let ours = ours.part(kind).map(|part: &BodyPart| part.bone.clone().unwrap());
                assert_eq!(ours, bone);
            }
        }
    }
}

/// Where a body part's record has the kind: behind a factor, two ways to break, where wounds are, two effects, the size
/// of debris and the flags.
const KIND_IN_RECORD: usize = 4 + 2 * 12 + 24 + 8 + 4 + 1;

/// Where a person has their templates.
const BASE_TEMPLATE: usize = 0x98;
const TEMPLATES: usize = 0xa0;

/// People with the templates that they have, here and in the game. Nobody else is there.
fn people(game: &Game, templates: &[(u32, Vec<u32>)]) -> (Forms, Vec<usize>) {
    const FIRST: u32 = 0x800;
    let fields = |(base, parts): &(u32, Vec<u32>)| {
        let number = |place: &u32| if *place == 0 { 0 } else { FIRST + place - 1 };
        let parts: Vec<u32> = parts.iter().map(number).collect();
        let all = if parts.is_empty() { Vec::new() } else { field(b"TPTA", &numbers(&parts)) };
        let base = if *base == 0 { Vec::new() } else { field(b"TPLT", &numbers(&[number(base)])) };
        [base, all].concat()
    };
    let records: Vec<_> = (FIRST..).zip(templates).map(|(id, all)| record(Person::TAG, id, &fields(all))).collect();
    let theirs: Vec<_> = templates.iter().map(|_| game.create_form(Person::TAG).unwrap()).collect();
    for (person, (base, parts)) in theirs.iter().zip(templates) {
        let address = |place: &u32| if *place == 0 { 0 } else { theirs[*place as usize - 1].address };
        set(person, BASE_TEMPLATE, address(base));
        let parts: Vec<_> = parts.iter().map(address).collect();
        set(person, TEMPLATES, if parts.is_empty() { 0 } else { parts.leak().as_ptr() as usize });
    }
    (load(&records), theirs.iter().map(|person| person.address).collect())
}

#[test]
#[ignore = "needs the game's executable"]
fn templates_lead_to_the_same() {
    const COUNT: u32 = 6;
    let game = game();
    let mut random = Random::new(1);
    let mut counts = [[0; 2]; 2];
    for _ in 0..3000 {
        let has_parts = random.below(2) == 0;
        // Somebody takes only from later ones now and then, so that there are no circles.
        let is_ordered = random.below(2) == 0;
        let mut any = |own: u32| match random.below(3) {
            0 => 0,
            _ if is_ordered && own == COUNT => 0,
            _ if is_ordered => own + 1 + random.below(COUNT - own),
            _ => 1 + random.below(COUNT),
        };
        let templates: Vec<_> = (1..=COUNT)
            .map(|own| (any(own), if has_parts { (0..13).map(|_| any(own)).collect() } else { Vec::new() }))
            .collect();
        let (forms, theirs) = people(&game, &templates);
        let ours = |place: u32| forms.get(Link::<Person>::new(FormId(0x800 + place))).unwrap();
        let circles: Vec<_> = (0..COUNT).map(|place| ours(place).has_circular_templates(&forms)).collect();
        for (place, &address) in (0..).zip(&theirs) {
            // The part of the record that people have in common begins here.
            let base = call!(game, 0x1_4014_8880, fn(usize) -> usize, address + BASE_TEMPLATE - 0x30);
            let base =
                (0..).zip(&theirs).find(|&(_, &form)| form == base).map(|(place, _): (u32, _)| FormId(0x800 + place));
            assert_eq!(ours(place).data.templates.base.map(|base| base.id), base);
            let circle = ours(place).has_circular_templates(&forms);
            counts[0][usize::from(circle)] += 1;
            // With templates for parts, the last one that the original looks at counts alone, and one that is there
            // twice counts as a circle.
            if !has_parts {
                assert_eq!(circle, call!(game, 0x1_4014_9410, fn(usize) -> bool, address));
            }
            // The original never ends in a circle.
            if circles.iter().any(|&circle| circle) {
                continue;
            }
            for (other, &template) in (0..).zip(&theirs) {
                let is_copy = ours(place).is_copied_from(FormId(0x800 + other), &forms);
                counts[1][usize::from(is_copy)] += 1;
                assert_eq!(is_copy, call!(game, 0x1_4014_95d0, fn(usize, usize) -> bool, template, address));
            }
        }
    }
    println!("{counts:?} circles and copies");
    assert!(counts.iter().flatten().all(|&count| count > 1000));
}

#[test]
#[ignore = "needs the game's executable"]
fn the_original_takes_shared_templates_for_circles() {
    let game = game();
    // The first one has the second and the third, and the second has the third too.
    let (forms, theirs) = people(&game, &[(2, vec![3; 13]), (0, vec![3; 13]), (0, Vec::new())]);
    let ours = forms.get(Link::<Person>::new(FormId(0x800))).unwrap();
    assert!(!ours.has_circular_templates(&forms));
    assert!(!call!(game, 0x1_4014_9410, fn(usize) -> bool, theirs[2]));
    // And the other way round: a circle at the beginning is forgotten for who comes last.
    let mut parts = vec![0; 13];
    (parts[0], parts[12]) = (1, 2);
    let (forms, theirs) = people(&game, &[(0, parts), (0, Vec::new())]);
    assert!(forms.get(Link::<Person>::new(FormId(0x800))).unwrap().has_circular_templates(&forms));
    assert!(!call!(game, 0x1_4014_9410, fn(usize) -> bool, theirs[0]));
}

#[test]
#[ignore = "needs the game's executable"]
fn factions_like_each_other_the_same() {
    /// Where a faction has what it thinks of others, and where a person has their factions.
    const REACTIONS: usize = 0x38;
    const BASE: usize = 0x68;
    const FACTIONS: usize = 0xb8;
    /// Where the game keeps the player, and where a reference has its base.
    const PLAYER: usize = 0x1_45aa_4388;
    const BASE_OF_REFERENCE: usize = 0xe0;
    const COUNT: u32 = 5;
    let game = game();
    let mut random = Random::new(1);
    let mut counts = [0; 2];
    for _ in 0..1000 {
        let fields: Vec<_> = (0..COUNT)
            .map(|_| {
                let mut fields = field(b"DATA", &numbers(&[random.below(8)]));
                for _ in 0..random.below(5) {
                    let liking = [-100, -20, 0, 20, 100, 9999, 10000][random.below(7) as usize];
                    let reaction = [0x800 + random.below(COUNT), i32::cast_unsigned(liking), 0];
                    fields.extend(field(b"XNAM", &numbers(&reaction)));
                }
                fields
            })
            .collect();
        let records: Vec<_> = (0x800..).zip(&fields).map(|(id, fields)| record(Faction::TAG, id, fields)).collect();
        let forms = load(&records);
        let theirs: Vec<_> = fields.iter().map(|fields| game.load_form(Faction::TAG, 131, fields)).collect();
        for reaction in theirs.iter().flat_map(|faction| list(faction.address + REACTIONS)) {
            let other = get::<u64>(reaction, 0) as usize - 0x800;
            set(&GameForm { address: reaction }, 0, theirs[other].address);
        }
        let player = game.create_form(Person::TAG).unwrap();
        let mut actor = vec![0_usize; 0x200];
        actor[BASE_OF_REFERENCE / 8] = player.address;
        // SAFETY: the game has the address of the player there, and nothing else needs one here.
        unsafe { *game.global::<usize>(PLAYER) = actor.as_ptr() as usize };
        for _ in 0..10 {
            let is_player = random.below(2) == 0;
            let other =
                if is_player { GameForm { address: player.address } } else { game.create_form(Person::TAG).unwrap() };
            let own = game.create_form(Person::TAG).unwrap();
            let [ranks, others] = [&own, &other].map(|person| {
                let count = random.below(4) as usize;
                let ranks: Vec<_> = (0..count).map(|_| (random.below(COUNT), random.below(4) as i8 - 1)).collect();
                let listed: Vec<_> = ranks
                    .iter()
                    .map(|&(faction, rank)| (theirs[faction as usize].address, i64::from(rank) & 0xff))
                    .collect();
                set(person, FACTIONS, listed.leak().as_ptr() as usize);
                set(person, FACTIONS + 0x10, count as u32);
                ranks.into_iter().map(|(id, rank)| (Link::<Faction>::new(FormId(0x800 + id)), rank)).collect::<Vec<_>>()
            });
            let mut rank = 77;
            let liking = call!(
                game,
                0x1_4014_9910,
                fn(usize, usize, *mut i32) -> i32,
                own.address + BASE,
                other.address,
                &raw mut rank
            );
            let ours = liking_between(&ranks, &others, is_player, &forms);
            counts[usize::from(ours.is_some())] += 1;
            assert_eq!(ours.map_or((0, 77), |Liking { amount, rank }| (amount, rank.into())), (liking, rank));
        }
        // SAFETY: as above.
        unsafe { *game.global::<usize>(PLAYER) = 0 };
    }
    println!("{counts:?} who think nothing and something of others");
    assert!(counts.iter().all(|&count| count > 1000));
}
