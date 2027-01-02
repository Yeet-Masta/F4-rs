//! The station for power armor: the same pieces and parts, and the same is done with them.

use std::collections::{BTreeMap, BTreeSet};

use f4_core::random::Random;
use f4_forms::{FormId, instance::Buildable};
use f4_oracle::game::Game;
use f4_ui::{
    Movie,
    menus::{
        power_armor::{self, PowerArmorMenu},
        workbench::Kind,
    },
};

use super::{
    Address, THEIRS,
    border::{pick, set_colors, some_colors},
    call,
    engine::Engine,
    first_round,
    functions::functions_of,
    loaded::Loaded,
    locked,
    movies::open_pairs,
    pair::{FILE, Make, Pair, chosen_line, set_world},
    room::{Stocks, with_room},
    rounds, write,
};

fn make() -> Make<PowerArmorMenu> {
    /// What `PowerArmorModMenu` adds to a menu for parts, as its factory does it.
    fn create(game: &Game, menu: Address) {
        const TABLE: usize = 0x1_42d2_41f8;
        const TABLE_FOR_INPUT: usize = 0x1_42d2_4430;
        const REPAIR: usize = 0x810;
        /// The effect with which parts are lit up.
        const LIGHT: u32 = 2;
        call!(game, 0x1_40b1_78e0, fn(Address, u32) -> Address, menu, LIGHT);
        write(menu, 0, TABLE);
        write(menu, 0x10, TABLE_FOR_INPUT);
        call!(game, 0x1_40be_ba10, fn(Address, Address, Address, u8) -> Address, menu + REPAIR, 0, 0, 0);
    }
    Make {
        name: "PowerArmorModMenu",
        kind: power_armor::kind::<Engine>(),
        create,
        stick: PowerArmorMenu::stick,
        size: 0x850,
        is_in_world: true,
    }
}

/// What the recipes for the pieces and for parts of them take.
fn needs_of(stocks: &Stocks, loaded: &Loaded) -> Vec<FormId> {
    let forms = &loaded.forms;
    let held = [&stocks.player, &stocks.bench].map(|both| both.ours.held().iter().map(|held| held.object()));
    let objects: BTreeSet<_> = held.into_iter().flatten().collect();
    let tags: BTreeSet<_> = objects.iter().filter_map(|object| Some(Buildable::find(forms, *object)?.tag.0)).collect();
    let is_for_it = |product: FormId| {
        let part = forms.parts.get(product).and_then(|part| part.data.target);
        objects.contains(&product) || part.is_some_and(|tag| tags.contains(&tag.0))
    };
    let recipes = forms.recipes.iter().filter(|recipe| recipe.data.product.is_some_and(|made| is_for_it(made.id)));
    let needs: BTreeSet<_> =
        recipes.flat_map(|recipe| recipe.data.ingredients.iter().map(|(need, _)| need.id)).collect();
    needs.into_iter().collect()
}

/// Whether the player or the frame has several pieces of one kind that differ.
///
/// When one of them goes on the frame, the original looks for its new line in the list as it was before. So it can choose
/// another one, which the port does not do.
fn has_twins(pair: &Pair<'_, '_, PowerArmorMenu>) -> bool {
    let forms = &pair.ours.engine.loaded.forms;
    let held = pair.ours.engine.stocks.player.ours.held();
    held.iter().any(|held| held.stacks().len() > 1 && forms.armor.get(held.object()).is_some())
}

/// Does something with both, and says what.
fn one_step(pair: &mut Pair<'_, '_, PowerArmorMenu>, random: &mut Random) -> &'static str {
    const KEYS: [&str; 6] = ["XButton", "YButton", "YButton", "Cancel", "Left", "RShoulder"];
    const LIST: &str = "InventoryBase_mc.InventoryList_mc";
    match random.below(12) {
        0..=3 => {
            let function = pick(&["moveSelectionDown", "moveSelectionDown", "moveSelectionUp"], random);
            for _ in 0..1 + random.below(3) {
                pair.invoke(LIST, function, &[]);
            }
            function
        }
        // As below, the original mistakes the parts if it shows the piece without the one that is chosen.
        4..=6
            if pair.ours.engine.trying.is_none()
                && chosen_line(&mut pair.our_movie)
                    .is_some_and(|line| pair.our_movie.member(&line, "hasLooseMod").is_true()) =>
        {
            "untried"
        }
        4..=6 => {
            pair.invoke("", "ProcessUserEvent", &["Right".into(), false.into()]);
            "choose"
        }
        7..=9 => {
            let key = pick(&KEYS, random);
            if key == "XButton" && has_twins(pair) {
                return "twins";
            }
            pair.invoke("", "ProcessUserEvent", &[key.into(), false.into()]);
            key
        }
        10 => {
            // Without a model, the original finds no places for parts, as it looks for them there.
            set_world(true, random.below(3) > 0);
            "world"
        }
        _ => {
            const CALLS: [&str; 5] =
                ["ScrapItem", "ToggleItemEquipped", "CanRepairSelectedItem", "HasNullMod", "RepairSelectedItem"];
            let function = pick(&CALLS, random);
            if function == "ToggleItemEquipped" && has_twins(pair) {
                return "twins";
            }
            pair.call(function, &[true.into()]);
            function
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_is_done_with_power_armor() {
    /// Scaleform has no room for many more movies at a time.
    const AT_ONCE: u32 = 4;
    const STEPS: u32 = 24;

    let functions = functions_of(&mut f4_oracle::game::game(), 0x1_40b1_9360);
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    for together in rounds(40, AT_ONCE) {
        let mut movies = open_pairs(FILE, AT_ONCE);
        with_room(|room| {
            set_colors(room.game, &some_colors());
            for round in together {
                let random = &mut Random::new(round + 1);
                locked(&THEIRS).clear();
                let mut stocks = room.stocks(&[], random);
                room.pieces(&mut stocks, random);
                let needs = needs_of(&stocks, room.loaded);
                room.fill(&mut stocks, &needs, random);
                let tags = needs.iter().copied().filter(|_| random.below(3) == 0).collect();
                room.set_up(round, Kind::PowerArmor, &[], &stocks, &tags);
                set_world(true, true);
                let engine = Engine::new(room.loaded, Kind::PowerArmor, &[], stocks, tags);
                let mut pair = Pair::open(make(), room, &functions, engine, movies.pop().unwrap());
                pair.compare(&format!("{round}"));
                pair.advance(2);
                pair.compare(&format!("{round}, open"));
                for step in 0..STEPS {
                    let what = one_step(&mut pair, random);
                    let context = format!("{round}, {step}: {what}");
                    pair.advance(1 + random.below(8));
                    pair.compare(&context);
                    // The original can also make a part while the piece is shown without it, such as right after it went on
                    // the frame. Then it gives no loose part back, and marks another one as the one that is there.
                    let is_yes = random.below(4) > 0 && !pair.ours.engine.asks_for_other;
                    if pair.answer(is_yes) {
                        *seen.entry(format!("answer {is_yes}")).or_default() += 1;
                        pair.advance(1);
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
    if first_round() > 0 {
        return;
    }
    for kind in [
        "answer true",
        "answer false",
        "gone",
        "made",
        "modded",
        "moved",
        "learn",
        "tell",
        "ScrapItem",
        "RepairSelectedItem",
    ] {
        assert!(seen.contains_key(kind), "no {kind}");
    }
}
