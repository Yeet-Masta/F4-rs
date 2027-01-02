//! What the player did, in numbers.

use std::collections::HashMap;

use f4_core::{name::Name, random::Random};
use f4_oracle::game::text;
use f4_ui::pipboy::{
    data::Group,
    log::{Category, Deeds, Log, LogPage, Statistic},
};

use super::{
    Address, call, leaked_text,
    movies::{Movies, member},
    nothing, series,
    trees::{Both, Filling, set_global},
    values::Tree,
    with_game,
};

const LOG: Filling = Filling { group: Group::Log, fill: 0x1_40c1_dbb0, empty: 0x1_40c1_dd90 };

/// A number as the game has it.
#[repr(C)]
struct Entry {
    name: Address,
    title: Address,
    value: i32,
    category: u32,
    is_shown_at_zero: bool,
}

struct Number {
    name: String,
    title: &'static str,
    /// The number of the category that the game has for it. Only the first five are shown.
    category: u32,
    value: i32,
    is_shown_at_zero: bool,
}

struct World {
    numbers: Vec<Number>,
    changes: Vec<(Name, i32)>,
}

impl Deeds for World {
    fn statistics(&self) -> Vec<Statistic<'_>> {
        let shown = self.numbers.iter().filter_map(|number| {
            Some(Statistic {
                name: Name::new(&number.name),
                title: number.title,
                category: *Category::ALL.get(number.category as usize)?,
                value: number.value,
                is_shown_at_zero: number.is_shown_at_zero,
            })
        });
        shown.collect()
    }

    fn changes(&self) -> &[(Name, i32)] {
        &self.changes
    }
}

const VALUES: [i32; 6] = [0, 0, 1, -3, i32::MAX, i32::MIN];

fn pick<T: Copy>(random: &mut Random, all: &[T]) -> T {
    all[random.below(all.len() as u32) as usize]
}

impl World {
    fn new(random: &mut Random) -> Self {
        let numbers = (0..random.below(40)).map(|number| Number {
            name: format!("Number {number}"),
            title: pick(random, &["Locks Picked", "", "Zweihänder", "$Title"]),
            category: random.below(8),
            value: pick(random, &VALUES),
            is_shown_at_zero: random.below(2) == 0,
        });
        Self { numbers: numbers.collect(), changes: Vec::new() }
    }
}

#[test]
#[ignore = "needs the game"]
fn the_same_numbers_are_listed() {
    // Listening to what is counted.
    with_game(&[(0x1_4043_7910, nothing as *const _)], |game| {
        let name = |text: &str| {
            let mut made = 0;
            call!(game, 0x1_41b4_1d40, fn(*mut Address, Address) -> Address, &mut made, leaked_text(text));
            made
        };
        let random = &mut Random::new(1);
        let mut shown: HashMap<bool, usize> = HashMap::new();
        for number in 0..series(150) {
            let mut world = World::new(random);
            let entry = |number: &Number| Entry {
                name: name(&number.name),
                title: name(number.title),
                value: number.value,
                category: number.category,
                is_shown_at_zero: number.is_shown_at_zero,
            };
            let entries: &[Entry] = world.numbers.iter().map(entry).collect::<Vec<_>>().leak();
            set_global(game, 0x1_458d_e838, entries.as_ptr());
            set_global(game, 0x1_458d_e848, entries.len() as u32);

            let mut both = Both::new(game, LOG, Log::default());
            let mut movies = Movies::new("GeneralStatsList");
            both.fill(&world);
            both.compare(&format!("at the start of series {number}"));
            for step in 0..20 {
                if random.below(3) == 0 {
                    both.take_changes();
                }
                // Some that nobody knows, and some with other capital letters.
                let (counted, value) = (random.below(45), pick(random, &VALUES));
                let counted = format!("{} {counted}", pick(random, &["Number", "NUMBER"]));
                world.changes = vec![(Name::new(&counted), value)];
                both.update(&world);
                both.tell(0x98, 0x1_40c1_de50, &(name(&counted), value));
                let when = format!("after {counted} is {value} in step {step} of series {number}");
                both.compare(&when);
                LogPage::write(&both.tree, &movies.info, &mut movies.ours);
                movies.show(game, 0x1_40b8_4d60);
                for category in movies.compare(&when) {
                    let Tree::List(lines) = member(&category, "statArray") else { panic!("no list") };
                    for line in lines {
                        *shown.entry(*member(line, "value") == Tree::Signed(0)).or_default() += 1;
                    }
                }
            }
        }
        assert!(shown[&true] > 1_000 && shown[&false] > 1_000, "too few lines: {shown:?}");
    });
}

#[test]
#[ignore = "needs the game"]
fn categories_have_the_same_titles() {
    with_game(&[], |game| {
        // SAFETY: the table of `PipboyLogData` with its categories, and that with titles for all of them.
        let (order, titles) =
            unsafe { (*game.global::<[u32; 5]>(0x1_42d2_a9d0), *game.global::<[Address; 7]>(0x1_436d_b000)) };
        let theirs = order.map(|category| {
            let chars = call!(game, 0x1_41b4_2900, fn(Address) -> *const u8, titles[category as usize]);
            // SAFETY: texts end with a zero.
            unsafe { text(chars) }
        });
        assert_eq!(Category::ALL.map(|category| category.title().to_owned()), theirs);
    });
}
