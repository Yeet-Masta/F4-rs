//! Cooking and chemistry: the same lists, the same requirements, and the same is made.

use std::collections::{BTreeMap, BTreeSet};

use f4_core::random::Random;
use f4_forms::FormId;
use f4_oracle::game::Game;
use f4_platform::input::gamepad::{Direction, Side};
use f4_ui::menus::{
    cooking::{self, CookingMenu},
    workbench::Kind,
};

use super::{
    Address, THEIRS,
    border::{pick, set_colors, some_colors},
    call,
    engine::Engine,
    functions::functions_of,
    loaded::Loaded,
    locked,
    movies::open_pairs,
    pair::{FILE, Make, Pair, set_world},
    room::{KITCHEN_LABEL, LABORATORY_LABEL, default_object, with_room},
    rounds,
};

fn make() -> Make<CookingMenu> {
    fn create(game: &Game, menu: Address) {
        call!(game, 0x1_40b1_0c70, fn(Address) -> Address, menu);
    }
    Make {
        name: "CookingMenu",
        kind: cooking::kind::<Engine>(),
        create,
        stick: CookingMenu::stick,
        size: 0x830,
        is_in_world: false,
    }
}

/// The labels of workbenches for which there are recipes, and what each recipe takes.
fn benches(loaded: &Loaded) -> Vec<(FormId, Vec<FormId>)> {
    let forms = &loaded.forms;
    let mut benches: BTreeMap<FormId, BTreeSet<FormId>> = BTreeMap::new();
    for recipe in &forms.recipes {
        let Some(label) = recipe.data.workbench.filter(|label| forms.keywords.get(label.id).is_some()) else {
            continue;
        };
        let needs = benches.entry(label.id).or_default();
        needs.extend(recipe.data.ingredients.iter().map(|(need, _)| need.id));
    }
    benches.into_iter().map(|(label, needs)| (label, needs.into_iter().collect())).collect()
}

/// Does something with both, and says what.
fn one_step(pair: &mut Pair<'_, '_, CookingMenu>, random: &mut Random) -> &'static str {
    const KEYS: [&str; 6] = ["XButton", "Cancel", "YButton", "RShoulder", "Left", "Left"];
    const CALLS: [&str; 6] = [
        "StartRotate3DItem",
        "EndRotate3DItem",
        "CheckRequirements",
        "HasNullMod",
        "CanRepairSelectedItem",
        "OnBuildFailed",
    ];
    const LISTS: [&str; 2] = ["InventoryBase_mc.InventoryList_mc", "ModSlotBase_mc.ModSlotList_mc"];
    match random.below(12) {
        0..=3 => {
            let down = ["moveSelectionDown", "moveSelectionDown", "moveSelectionUp"];
            let function = pick(&down, random);
            for _ in 0..1 + random.below(4) {
                pair.invoke(LISTS[0], function, &[]);
            }
            function
        }
        4..=6 => {
            pair.invoke("", "ProcessUserEvent", &["Right".into(), false.into()]);
            "choose"
        }
        7..=8 => {
            let key = pick(&KEYS, random);
            pair.invoke("", "ProcessUserEvent", &[key.into(), false.into()]);
            key
        }
        9 => {
            set_world(random.below(4) > 0, random.below(3) > 0);
            "world"
        }
        10 => {
            let some = |random: &mut Random| {
                pick(&[None, None, Some(Direction::Up), Some(Direction::Down), Some(Direction::Right)], random)
            };
            let side = pick(&[Side::Left, Side::Right, Side::Right], random);
            let position = [random.below(9) as f32 / 8.0, random.below(9) as f32 / -8.0];
            let (before, now) = (some(random), some(random));
            pair.push(side, position, before, now);
            "stick"
        }
        _ => {
            let function = pick(&CALLS, random);
            pair.call(function, &[true.into()]);
            function
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_is_cooked() {
    /// Scaleform has no room for many more movies at a time.
    const AT_ONCE: u32 = 4;
    const STEPS: u32 = 24;

    let functions = functions_of(&mut f4_oracle::game::game(), 0x1_40b1_9360);
    let names: BTreeSet<_> = functions.iter().map(|(name, _)| &**name).collect();
    assert_eq!(names, make().kind.functions.iter().map(|name| &**name).collect());
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    let only: Option<u32> = std::env::var("ONLY").ok().map(|round| round.parse().unwrap());
    for start in (0..rounds(40)).step_by(AT_ONCE as usize) {
        if only.is_some_and(|round| !(start..start + AT_ONCE).contains(&round)) {
            continue;
        }
        let mut movies = open_pairs(FILE, AT_ONCE);
        with_room(|room| {
            set_colors(room.game, &some_colors());
            let benches = benches(room.loaded);
            let [kitchen, laboratory] =
                [KITCHEN_LABEL, LABORATORY_LABEL].map(|name| default_object(name, &room.loaded.forms));
            for round in start..start + AT_ONCE {
                let random = &mut Random::new(round + 1);
                locked(&THEIRS).clear();
                let (label, needs) = &benches[round as usize % benches.len()];
                let mut labels = vec![*label];
                labels.extend([None, Some(kitchen), Some(laboratory)][random.below(3) as usize]);
                let kind = if labels.contains(&kitchen) {
                    Kind::Cooking
                } else if labels.contains(&laboratory) {
                    Kind::Chemistry
                } else {
                    Kind::Other
                };
                *seen.entry(format!("{kind:?}")).or_default() += 1;
                let stocks = room.stocks(needs, random);
                let tags = needs.iter().copied().filter(|_| random.below(3) == 0).collect();
                room.set_up(round, kind, &labels, &stocks, &tags);
                let engine = Engine::new(room.loaded, kind, &labels, stocks, tags);
                let mut pair = Pair::open(make(), room, &functions, engine, movies.pop().unwrap());
                pair.compare(&format!("{round}"));
                pair.advance(2);
                pair.compare(&format!("{round}, open"));
                for step in 0..STEPS {
                    let what = one_step(&mut pair, random);
                    let context = format!("{round}, {step}: {what}");
                    pair.compare(&context);
                    pair.advance(random.below(12));
                    pair.compare(&context);
                    let is_yes = random.below(4) > 0;
                    if pair.answer(is_yes) {
                        *seen.entry(format!("answer {is_yes}")).or_default() += 1;
                        pair.compare(&format!("{context}, answer {is_yes}"));
                    }
                    *seen.entry(what.to_owned()).or_default() += 1;
                    if pair.is_gone {
                        *seen.entry("gone".to_owned()).or_default() += 1;
                        break;
                    }
                }
                for (deed, count) in std::mem::take(&mut pair.deeds) {
                    *seen.entry(deed).or_default() += count;
                }
                pair.close(&format!("{round}"));
            }
        });
    }
    println!("{seen:?}");
    for kind in [
        "Cooking",
        "Chemistry",
        "Other",
        "answer true",
        "answer false",
        "gone",
        "made",
        "learn",
        "used",
        "tell",
        "turn",
        "pan",
        "refuse",
    ] {
        assert!(seen.contains_key(kind), "no {kind}");
    }
}
