//! Whose things can be used at a workbench.

use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

use f4_core::random::Random;
use f4_forms::FormId;
use f4_gameplay::{
    crafting::tags::Tags,
    inventory::{Particulars, Stack},
};
use f4_ui::menus::workbench::{
    Kind,
    sources::{Container, Settlement, Surroundings},
};

use super::{
    Address, call, locked, read,
    room::{BENCH, CHEST, OTHER, PLAYER, WORKSHOPS, Workshop, who, with_room},
    rounds, write, zeros,
};

/// Where the base of these menus has who keeps what is left, whose things are used, and the workbench.
const KEEPER: usize = 0xe8;
const SOURCES: usize = 0xf0;
const WORKBENCH: usize = 0x2f8;

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_containers_are_used() {
    /// The menus here are never closed, so the original counts more and more users of the references. It has no room for
    /// many more of them.
    const AT_ONCE: u32 = 200;

    let mut seen = BTreeSet::new();
    let do_some = |together: Range<u32>| {
        with_room(|room| {
            for round in together {
                let random = &mut Random::new(round + 1);
                let mut stocks = room.stocks(&[], random);
                // The original needs something to sort.
                let object = room.loaded.forms.misc_items.iter().next().unwrap().id;
                let stack = Stack::new(1, Particulars::default());
                stocks.player.add(object, stack, room.loaded, room.game);
                room.set_up(round, Kind::Other, &[], &stocks, &Tags::default());
                let mut workshops = BTreeMap::new();
                let mut holders =
                    [BENCH, CHEST].map(|reference| Container { reference: FormId(reference), settlement: None });
                for (place, holder) in holders.iter_mut().enumerate() {
                    if random.below(2) == 0 {
                        continue;
                    }
                    // Each settlement has its workshop, and then some containers. They can be the same as those of others.
                    let container = (random.below(3) > 0).then(|| OTHER + 2 + random.below(6));
                    let shared: Vec<_> = (0..random.below(4)).map(|_| OTHER + 2 + random.below(6)).collect();
                    let address = |number: u32| room.others[(number - OTHER) as usize];
                    let workshop = Workshop {
                        reference: room.others[place],
                        container: container.map_or(0, address),
                        shared: shared.iter().copied().map(address).collect(),
                    };
                    workshops.insert(holder.reference.0, workshop);
                    holder.settlement = Some(Settlement {
                        container: container.map(FormId),
                        shared: shared.into_iter().map(FormId).collect(),
                    });
                }
                *locked(&WORKSHOPS) = workshops;
                let [bench, linked] = holders;
                let linked = stocks.chest.is_some().then_some(linked);
                let ours = Surroundings { bench, linked, player: FormId(PLAYER) };

                let menu = zeros(0x400);
                write(menu, WORKBENCH, room.bench);
                call!(room.game, 0x1_40be_b430, fn(Address), menu);
                let (sources, count): (Address, u32) = (read(menu, SOURCES), read(menu, SOURCES + 0x10));
                let theirs: Vec<_> = (0..count as usize).map(|place| FormId(who(read(sources, place * 8)))).collect();
                assert_eq!(ours.sources(), theirs, "{round}: {ours:?}");
                assert_eq!(ours.keeper(), FormId(who(read(menu, KEEPER))), "{round}: {ours:?}");
                seen.insert(theirs.len());
            }
            locked(&WORKSHOPS).clear();
        })
    };
    rounds(1000, AT_ONCE).for_each(do_some);
    assert!(seen.contains(&2) && seen.contains(&7), "{seen:?}");
}
