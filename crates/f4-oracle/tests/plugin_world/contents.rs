//! What is in containers.

use f4_core::random::Random;
use f4_forms::{
    FormId, FormType,
    furnishing::Container,
    item::{ContainedItem, Contents, Ownership},
};
use f4_oracle::game::game;

use crate::{addresses, field, get, numbers, read};

/// Where a container has what is in it, and where that has its list and the length of it.
const CONTENTS: usize = 0x68;
const LIST: usize = 8;
const COUNT: usize = 0x10;

/// `ContainerItemExtra`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Owner {
    form: u64,
    condition: u64,
    health: f32,
    _rest: u32,
}

/// `ContainerObject`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Item {
    count: i32,
    form: u64,
    owner: usize,
}

/// What both sides have: the item, how many, and whose they are.
type Seen = (u64, i32, Option<(u64, u64, u32)>);

fn of_game(contents: usize) -> Vec<Seen> {
    let items = addresses(get(contents, LIST), get::<u32>(contents, COUNT) as usize);
    let seen = |item| {
        let item: Item = get(item, 0);
        let owner = (item.owner != 0).then(|| get::<Owner>(item.owner, 0));
        (item.form, item.count, owner.map(|owner| (owner.form, owner.condition, owner.health.to_bits())))
    };
    items.into_iter().map(seen).collect()
}

fn of_ours(contents: &Contents) -> Vec<Seen> {
    let seen = |item: &ContainedItem| {
        let owner = item
            .ownership
            .map(|own| (own.owner.map_or(0, |owner| owner.id.0.into()), own.condition.into(), own.health.to_bits()));
        (item.item.map_or(0, |item| item.id.0.into()), item.count, owner)
    };
    contents.items.iter().map(seen).collect()
}

fn any_owner(random: &mut Random) -> Option<Ownership> {
    let owner = FormId([0, 0x900, 0x901][random.below(3) as usize]).link();
    let health = [1.0, 1.0, 0.5][random.below(3) as usize];
    (random.below(2) == 0).then(|| Ownership { owner, condition: random.below(2), health })
}

#[test]
#[ignore = "needs the game's executable"]
fn containers_are_filled_the_same() {
    let game = game();
    let mut random = Random::new(1);
    let mut joined = 0;
    for _ in 0..3000 {
        let mut fields = Vec::new();
        for _ in 0..random.below(5) {
            fields.extend(field(b"CNTO", &numbers(&[0x800 + random.below(4), random.below(4)])));
            if let Some(Ownership { owner, condition, health }) = any_owner(&mut random) {
                let owner = owner.map_or(0, |owner| owner.id.0);
                fields.extend(field(b"COED", &numbers(&[owner, condition, health.to_bits()])));
            }
        }
        let count = fields.windows(4).filter(|tag| tag == b"CNTO").count() as u32;
        let fields = [field(b"COCT", &numbers(&[count])), fields].concat();
        let theirs = game.load_form(Container::TAG, 131, &fields).address + CONTENTS;
        let mut ours = read::<Container>(&fields).data.contents;
        assert_eq!(of_ours(&ours), of_game(theirs));
        for _ in 0..6 {
            match random.below(4) {
                0 | 1 => {
                    let form = FormId(0x800 + random.below(4));
                    let count = [-2, 0, 1, 5, i32::MAX][random.below(5) as usize];
                    let ownership = any_owner(&mut random);
                    let owner = ownership.map(|own| Owner {
                        form: own.owner.map_or(0, |owner| owner.id.0.into()),
                        condition: own.condition.into(),
                        health: own.health,
                        _rest: 0,
                    });
                    let owner = owner.as_ref().map_or(0, |owner| std::ptr::from_ref(owner) as usize);
                    let before = ours.items.len();
                    ours.add(form.link().unwrap(), count, ownership);
                    joined += usize::from(ours.items.len() == before && count != 0);
                    let form = form.0 as usize;
                    call!(game, 0x1_4014_e9d0, fn(usize, usize, i32, usize) -> usize, theirs, form, count, owner);
                }
                2 if !ours.items.is_empty() => {
                    let place = random.below(ours.items.len() as u32) as usize;
                    let item = addresses(get(theirs, LIST), ours.items.len())[place];
                    if random.below(2) == 0 {
                        ours.add_first(ours.items[place].clone());
                        call!(game, 0x1_4014_ed70, fn(usize, usize), theirs, item);
                    } else {
                        ours.remove(place);
                        call!(game, 0x1_4014_ee70, fn(usize, usize), theirs, item);
                    }
                }
                _ => {
                    ours.remove(ours.items.len());
                    call!(game, 0x1_4014_ee70, fn(usize, usize), theirs, 0);
                }
            }
            assert_eq!(of_ours(&ours), of_game(theirs));
        }
    }
    println!("{joined} times more of something");
    assert!(joined > 1000);
}

#[test]
#[ignore = "needs the game's executable"]
fn an_empty_list_gets_everything() {
    let game = game();
    let item = |id| field(b"CNTO", &numbers(&[id, id]));
    let fields = [field(b"COCT", &numbers(&[4])), [3, 1, 3, 2].map(item).concat()].concat();
    let theirs = game.load_form(Container::TAG, 131, &fields).address + CONTENTS;
    let ours = read::<Container>(&fields).data.contents;
    // A `BSScrapArray`, which begins with its allocator. The original never ends if the list has something before.
    let mut array = [0_u64; 4];
    call!(game, 0x1_4014_f340, fn(usize, *mut u64), theirs, array.as_mut_ptr());
    let found = addresses(array[1] as usize, (array[3] & 0xffff_ffff) as usize);
    let mut list = Vec::new();
    ours.add_missing_to(&mut list);
    let list: Vec<_> = list.into_iter().map(|item| item.count).collect();
    assert_eq!(list, found.into_iter().map(|item| get::<i32>(item, 0)).collect::<Vec<_>>());
    assert_eq!(list, [3, 1, 3, 2]);
}
