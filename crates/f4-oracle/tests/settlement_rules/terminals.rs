//! Which terminal opens which door.

use std::{collections::HashMap, ffi::CString};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{FormId, FormType, furnishing::Door, keyword::Keyword, placed::PowerLink};
use f4_gameplay::settlement::{
    power::{GateLimits, Network, Thing, Things},
    terminals::{Controlled, establish, is_link_label},
};
use f4_oracle::game::Game;

use crate::{
    original::{
        Object, Value, actor_value, call, change_functions, id_of, known, known_form, make_thing, read, value,
        wire_base, world, write,
    },
    stage::{LINK_TERMINALS, WORKSHOP, add_settlement, alone, build_at, link, pick, rarely, with_all},
};

const FIRST: u32 = 0xff00_0800;
const FIRST_WIRE: u32 = 0xff00_0900;
const THINGS: u32 = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Terminal,
    /// A door that a terminal can open.
    Door,
    /// A door of which no terminal knows, or anything else.
    Other,
}

/// What the power needs to know here: only who shares it when snapped.
struct Settlement(HashMap<FormId, Thing>);

impl Things for Settlement {
    fn thing(&self, id: FormId) -> Option<Thing> {
        self.0.get(&id).copied()
    }

    fn power_links(&self, _: FormId) -> &[PowerLink] {
        &[]
    }
}

/// The keywords of a thing that matter here, in the order in which the game has them.
extern "win64" fn labels_of(owner: Object, labels: Object, _: Object) {
    const KEYWORDS: usize = 0x50;
    const ITEMS: usize = 8;
    const ROOM: usize = 0x10;
    const COUNT: usize = 0x18;
    const ALLOCATE: usize = 0x1_41b1_3f70;
    let world = world();
    let has = |label: &&Object| world.keywords.contains(&(owner - KEYWORDS, **label));
    // One that is nothing, as the game looks for that, and those that the test chose.
    let found: Vec<Object> = [0].into_iter().chain(world.near[&0].iter().filter(has).copied()).collect();
    // SAFETY: the test that runs holds the game, which called this. The signature is that of the original.
    let allocate: unsafe extern "win64" fn(Object, usize, usize) -> Object = unsafe { std::mem::transmute(ALLOCATE) };
    // SAFETY: as above. The heap is not looked at in tests.
    let items = unsafe { allocate(0, found.len() * 8, 8) };
    for (place, label) in found.iter().enumerate() {
        write(items, place * 8, *label);
    }
    write(labels, ITEMS, items);
    write(labels, ROOM, found.len() as u32);
    write(labels, COUNT, found.len() as u32);
}

fn make_label(game: &Game, name: &str) -> Object {
    let label = game.create_form(Keyword::TAG).unwrap().address;
    /// `TESForm::SetFormEditorID`, which keywords keep.
    const SET_NAME: usize = 0x1d8 / 8;
    let name = CString::new(name).unwrap();
    let set: usize = read(read(label, 0), SET_NAME * 8);
    // SAFETY: the signature is that of the original.
    unsafe { game.function::<unsafe extern "win64" fn(Object, *const i8) -> bool>(set)(label, name.as_ptr()) };
    label
}

#[test]
#[ignore = "needs the game's executable"]
fn terminals_open_the_same_doors() {
    const NAMES: [&str; 4] = ["linkterminalDoor", "LinkTerminalLaser", "LinkTermina", "Door"];
    /// A door of a plugin whose base names a terminal: the field for it, with any number.
    const WITH_TERMINAL: &[u8] = b"NTRM\x04\0\x01\0\0\0";
    let mut game = alone();
    let labels = NAMES.map(|name| make_label(&game, name));
    let bases: HashMap<_, _> = [
        (Kind::Terminal as u8, game.create_form(Tag(*b"TERM")).unwrap().address),
        (Kind::Door as u8, game.load_form(Door::TAG, 131, WITH_TERMINAL).address),
        (Kind::Other as u8, game.create_form(Door::TAG).unwrap().address),
    ]
    .into();
    let (wires, limits) = (wire_base(&game), GateLimits::default());
    let (mut linked, mut unlinked) = (0, 0);
    for seed in 1..=3_000 {
        let mut random = Random::new(seed);
        world().keywords.clear();
        world().near.insert(0, labels.to_vec());
        let workbench = make_thing(&game, WORKSHOP, bases[&(Kind::Other as u8)]);
        let data = add_settlement(&game, workbench);
        build_at(&game, workbench);

        let kinds: Vec<_> =
            (0..THINGS).map(|_| pick(&mut random, &[Kind::Terminal, Kind::Door, Kind::Door, Kind::Other])).collect();
        let mut things = Settlement(HashMap::new());
        let mut theirs = Vec::new();
        let mut controlled = Vec::new();
        for (id, kind) in (FIRST..).map(FormId).zip(&kinds) {
            let thing = make_thing(&game, id, bases[&(*kind as u8)]);
            change_functions(thing, 0x50, &[(2, labels_of as _)]);
            // One of these two names is for links, or neither is.
            let names = [(); 2].map(|()| random.below(4) as usize);
            world().keywords.extend(names.map(|name| (thing, labels[name])));
            let shares = random.below(3) == 0;
            let shares_there = actor_value(&game, value::SHARES_WHEN_SNAPPED);
            let number = Value { rest: f32::from(u8::from(shares)), ..Value::default() };
            world().values.insert((thing, shares_there), number);
            things.0.insert(id, Thing { shares_when_snapped: shares, ..Thing::default() });
            let is_member = random.below(8) != 0;
            if is_member {
                link(&game, thing, workbench, known_form(known::ITEM));
            }
            theirs.push(thing);
            controlled.push(Controlled {
                id,
                is_controllable: is_member && *kind == Kind::Door,
                has_label: names.iter().any(|name| is_link_label(NAMES[*name])),
                terminal: None,
            });
        }
        let label_of = |place: usize| {
            // The first one in the order of `labels`.
            let has = |label: &&Object| world().keywords.contains(&(theirs[place], **label));
            labels.iter().filter(has).find(|label| labels[..2].contains(label)).copied()
        };

        let mut network = Network::default();
        for number in 0..random.below(8) {
            let [a, b] = [(); 2].map(|()| random.below(THINGS) as usize);
            if a == b
                || network.grid(FormId(FIRST + a as u32)).is_some_and(|grid| grid.contains(FormId(FIRST + b as u32)))
            {
                continue;
            }
            let wire = (random.below(3) != 0).then(|| FormId(FIRST_WIRE + number));
            let wire_there = wire.map_or(0, |wire| make_thing(&game, wire, wires));
            call!(game, 0x1_401f_6e20, fn(Object, Object, Object, Object), data, theirs[a], theirs[b], wire_there);
            let [a, b] = [a, b].map(|place| FormId(FIRST + place as u32));
            network.connect(a, b, wire, &things, &limits);
        }
        // Some are linked already, also to terminals that have nothing to do with them now.
        for place in 0..THINGS as usize {
            let to = random.below(THINGS) as usize;
            if let Some(label) = label_of(place).filter(|_| kinds[to] == Kind::Terminal && rarely(&mut random, 2)) {
                link(&game, theirs[place], theirs[to], label);
                controlled[place].terminal = Some(FormId(FIRST + to as u32));
            }
        }

        let before = controlled.clone();
        with_all(&mut game, &[], |game| call!(game, LINK_TERMINALS, fn(Object), workbench));
        let is_terminal = |place: &usize| kinds[*place] == Kind::Terminal;
        let is_member = |place: &usize| {
            let workbench =
                call!(game, 0x1_4048_1000, fn(Object, Object) -> Object, theirs[*place], known_form(known::ITEM));
            workbench != 0
        };
        let terminals: Vec<_> = (0..THINGS as usize)
            .filter(|place| is_terminal(place) && is_member(place))
            .map(|place| FormId(FIRST + place as u32))
            .collect();
        establish(&mut controlled, &terminals, &network, &things);
        for (place, ours) in controlled.iter().enumerate() {
            let Some(label) = label_of(place) else { continue };
            let terminal = call!(game, 0x1_4048_1000, fn(Object, Object) -> Object, theirs[place], label);
            let terminal = (terminal != 0).then(|| id_of(terminal));
            assert_eq!(ours.terminal, terminal, "{seed}: {ours:?}, {kinds:?} {before:?} {:?}", network.grids());
            linked += usize::from(before[place].terminal.is_none() && terminal.is_some());
            unlinked += usize::from(before[place].terminal.is_some() && terminal.is_none());
        }
    }
    assert!(linked > 300 && unlinked > 300, "{linked} links came, {unlinked} went");
}
