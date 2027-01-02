//! Lines, grids, and what has power.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    panic::{self, AssertUnwindSafe},
    sync::atomic::{AtomicU32, Ordering},
};

use f4_core::random::Random;
use f4_forms::{FormId, Link, placed::PowerLink};
use f4_gameplay::settlement::power::{Change, Gate, GateLimits, Grid, Network, Thing, Things};
use f4_oracle::{game::Game, numbers::many_cases};
use glam::Vec3;
use proptest::prelude::*;

use crate::original::{
    Object, POSITION, Tape, Value, World, actor_value, alone, array, call, empty_save, extra, id_of, known, known_form,
    loaded_save, make_thing, make_things, prepare_thing, read, room, saved_numbers, tape, value, wire_base,
    with_broken_things, world, write,
};

/// The things of a settlement, here and in the game.
pub struct Settlement<'g> {
    game: &'g Game,
    limits: GateLimits,
    pub ours: Network,
    things: Vec<Thing>,
    links: HashMap<FormId, Vec<PowerLink>>,
    /// The references of the game.
    pub theirs: Vec<Object>,
    wires: usize,
    /// What the game keeps about the settlement.
    pub extra: Object,
    wire_base: Object,
    plain_base: Object,
}

const FIRST: u32 = 0x0100_0800;
const FIRST_WIRE: u32 = 0x0100_8000;
pub const WORKSHOP: FormId = FormId(0x0100_0100);

impl Things for Settlement<'_> {
    fn thing(&self, id: FormId) -> Option<Thing> {
        if (FIRST_WIRE..FIRST_WIRE + self.wires as u32).contains(&id.0) {
            return Some(Thing { is_wire: true, ..Thing::default() });
        }
        self.things.get(id.0.checked_sub(FIRST)? as usize).copied()
    }

    fn power_links(&self, id: FormId) -> &[PowerLink] {
        self.links.get(&id).map_or(&[], Vec::as_slice)
    }
}

/// A line of a grid, from one thing to another, with the wire or 0.
type GameLine = (u32, u32, u32);

/// A grid of the game.
struct GameGrid(Object);

impl GameGrid {
    /// The entries of a hash table of the game that are in use, by their size.
    fn entries(table: Object, size: usize) -> Vec<Object> {
        let (count, items) = (read::<u32>(table, 0xc - 8) as usize, read::<Object>(table, 0x28 - 8));
        let places = (0..count).map(|place| items + place * size);
        if items == 0 { Vec::new() } else { places.filter(|entry| read::<Object>(*entry, size - 8) != 0).collect() }
    }

    fn lines(&self) -> Vec<GameLine> {
        let nodes = Self::entries(self.0 + 8, 0x18).into_iter();
        let lines = nodes.flat_map(|node| {
            let set = read::<Object>(node, 8);
            let lines = Self::entries(set + 8, 0x10).into_iter();
            lines.map(move |line| (read(node, 0), read(line, 0), read(line, 4)))
        });
        lines.collect()
    }

    fn powered(&self) -> BTreeSet<FormId> {
        array::<u32>(self.0, 0x50).into_iter().map(FormId).collect()
    }

    fn sums(&self) -> [u32; 2] {
        read(self.0, 0x68)
    }
}

fn lines_of(grid: &Grid) -> Vec<GameLine> {
    let things = grid.things();
    things
        .flat_map(|id| grid.lines(id).map(move |line| (id.0, line.to.0, line.wire.map_or(0, |wire| wire.0))))
        .collect()
}

impl<'g> Settlement<'g> {
    pub fn new(game: &'g Game, seed: u32) -> Self {
        const MAKE_EXTRA: usize = 0x1_400a_9190;
        const ADD_EXTRA: usize = 0x1_4004_2fa0;
        let plain_base = game.create_form(f4_formats::plugin::Tag(*b"STAT")).unwrap().address;
        let workshop = make_thing(game, WORKSHOP, plain_base);
        world().keywords.insert((workshop, known_form(known::WORKSHOP)));
        let data = room(0x58);
        call!(game, MAKE_EXTRA, fn(Object) -> Object, data);
        call!(game, ADD_EXTRA, fn(Object, Object), extra(workshop), data);
        let current: Object = 0x1_458d_fdbc;
        call!(game, 0x1_4041_1410, fn(Object, Object) -> Object, workshop, current);
        Self {
            game,
            limits: game.settings(seed),
            ours: Network::default(),
            things: Vec::new(),
            links: HashMap::new(),
            theirs: Vec::new(),
            wires: 0,
            extra: data,
            wire_base: wire_base(game),
            plain_base,
        }
    }

    pub fn id(place: usize) -> FormId {
        FormId(FIRST + place as u32)
    }

    fn place_of(id: u32) -> usize {
        (id - FIRST) as usize
    }

    fn set_value(&self, place: usize, kind: usize, base: f32, current: f32) {
        let key = (self.theirs[place], actor_value(self.game, kind));
        world().values.insert(key, Value { base, rest: current - base, damage: 0.0 });
    }

    pub fn add(&mut self, thing: Thing, random: &mut Random) {
        let theirs = make_things(self.game, 1)[0];
        self.add_as(theirs, thing, random);
    }

    /// Adds a thing for which the game has a reference already.
    fn add_as(&mut self, theirs: Object, thing: Thing, random: &mut Random) {
        let place = self.theirs.len();
        let base = if thing.is_switch { world().switch } else { self.plain_base };
        prepare_thing(theirs, Self::id(place), base);
        self.theirs.push(theirs);
        self.things.push(thing);
        // The game must take the base value of these, so the current one is another.
        self.set_value(place, value::GENERATED, thing.generated, 77.0);
        self.set_value(place, value::REQUIRED, thing.required, 78.0);
        self.set_value(place, value::RADIUS, thing.radius, 79.0);
        // The current value of these.
        let number = |is: bool| f32::from(u8::from(is)) * 2.0;
        self.set_value(place, value::SHARES_WHEN_SNAPPED, 0.0, number(thing.shares_when_snapped));
        let gate = match thing.gate {
            None => 0.0,
            Some(Gate::And) => 1.0,
            Some(Gate::Or) => 2.0,
            Some(Gate::Xor) => 3.0,
            Some(Gate::Nand) => 4.0,
            Some(Gate::Nor) => 5.0,
            Some(Gate::Xnor) => 6.0,
            Some(Gate::Unknown) => 7.0,
        };
        self.set_value(place, value::GATE, 0.0, gate);
        // A keyword says the same as these two.
        let by_keyword = random.below(2) == 0;
        self.set_value(place, value::TAKES_WIRES, 0.0, number(thing.takes_wires && !by_keyword));
        let uses_power = number(thing.uses_power && !by_keyword);
        let uses_power = Value { rest: uses_power, ..Value::default() };
        let mut known_world = world();
        known_world.values.insert((theirs, known_form(known::USES_POWER_VALUE)), uses_power);
        for (has, keyword) in [(thing.takes_wires, known::TAKES_WIRES), (thing.uses_power, known::USES_POWER)] {
            if has && by_keyword {
                known_world.keywords.insert((theirs, known_form(keyword)));
            }
        }
        known_world.sizes.insert(theirs, thing.size);
        drop(known_world);
        write(theirs, POSITION, thing.position.to_array());
        self.set_state(place, thing.is_open, thing.needs_repair);
        let workshop = world().forms[&WORKSHOP.0];
        call!(self.game, 0x1_4048_1020, fn(Object, Object, Object), theirs, workshop, known_form(known::ITEM));
    }

    fn set_state(&mut self, place: usize, is_open: bool, needs_repair: bool) {
        let (thing, theirs) = (&mut self.things[place], self.theirs[place]);
        (thing.is_open, thing.needs_repair) = (is_open, needs_repair);
        let mut known_world = world();
        let World { open, broken, .. } = &mut *known_world;
        for (set, is_in) in [(open, is_open), (broken, needs_repair)] {
            if is_in {
                set.insert(theirs);
            } else {
                set.remove(&theirs);
            }
        }
    }

    /// Puts a wire between two things. Gates have it at their input or output.
    fn add_wire(&mut self, ends: [(usize, u32); 2]) -> FormId {
        let wire = FormId(FIRST_WIRE + self.wires as u32);
        self.wires += 1;
        let theirs = make_thing(self.game, wire, self.wire_base);
        for (place, kind) in ends {
            let id = Self::id(place);
            self.links.entry(id).or_default().push(PowerLink { object: Some(Link::new(wire)), kind });
            self.links.entry(wire).or_default().push(PowerLink { object: Some(Link::new(id)), kind });
            const ADD_LINK: usize = 0x1_4008_e4e0;
            call!(self.game, ADD_LINK, fn(Object, Object, u32), extra(self.theirs[place]), theirs, kind);
            call!(self.game, ADD_LINK, fn(Object, Object, u32), extra(theirs), self.theirs[place], kind);
        }
        wire
    }

    /// Whether a gate has no other input than this wire.
    fn is_last_input(&self, wire: FormId) -> bool {
        self.power_links(wire).iter().any(|end| {
            let inputs = self.power_links(end.object.unwrap().id).iter().filter(|link| link.kind == 1);
            end.kind == 1 && inputs.count() == 1
        })
    }

    /// Takes a wire away from both of its ends.
    fn remove_wire(&mut self, wire: FormId) {
        const REMOVE_LINK: usize = 0x1_4008_e630;
        let theirs = world().forms[&wire.0];
        for end in self.links.remove(&wire).unwrap() {
            let id = end.object.unwrap().id;
            self.links.get_mut(&id).unwrap().retain(|link| link.object != Some(Link::new(wire)));
            let thing = self.theirs[Self::place_of(id.0)];
            call!(self.game, REMOVE_LINK, fn(Object, Object), extra(thing), theirs);
            call!(self.game, REMOVE_LINK, fn(Object, Object), extra(theirs), thing);
        }
    }

    fn wires_of(&self, place: usize) -> Vec<FormId> {
        self.power_links(Self::id(place)).iter().map(|link| link.object.unwrap().id).collect()
    }

    pub fn connect(&mut self, a: usize, b: usize, wire: Option<FormId>) -> Change {
        let theirs = wire.map_or(0, |wire| world().forms[&wire.0]);
        let (from, to) = (self.theirs[a], self.theirs[b]);
        call!(self.game, 0x1_401f_6e20, fn(Object, Object, Object, Object), self.extra, from, to, theirs);
        self.change(|network, things, limits| network.connect(Self::id(a), Self::id(b), wire, things, limits))
    }

    fn change<R>(&mut self, action: impl FnOnce(&mut Network, &Self, &GateLimits) -> R) -> R {
        let mut network = std::mem::take(&mut self.ours);
        let limits = self.limits;
        let result = action(&mut network, self, &limits);
        self.ours = network;
        result
    }

    /// Whether it is a gate without an input. The game reads memory that it never wrote when power comes to one, if
    /// another gate has an input.
    fn has_no_input(&self, place: usize) -> bool {
        self.things[place].gate.is_some() && !self.power_links(Self::id(place)).iter().any(|link| link.kind == 1)
    }

    fn wire_kind(&self, place: usize, random: &mut Random) -> u32 {
        match self.things[place].gate {
            None => 0,
            Some(_) if self.has_no_input(place) => 1,
            Some(_) => 1 + random.below(2),
        }
    }

    pub fn has_line(&self, a: usize, b: usize) -> bool {
        let to = Self::id(b);
        self.ours.grid(Self::id(a)).is_some_and(|grid| grid.lines(Self::id(a)).any(|line| line.to == to))
    }

    fn their_grids(&self) -> Vec<GameGrid> {
        array::<Object>(self.extra, 0x20).into_iter().map(GameGrid).collect()
    }

    /// Whether both have the same grids with the same power.
    fn assert_same(&self) {
        let (ours, theirs) = (self.ours.grids(), self.their_grids());
        let their_lines: Vec<_> = theirs.iter().map(GameGrid::lines).collect();
        assert_eq!(ours.iter().map(lines_of).collect::<Vec<_>>(), their_lines);
        for (ours, theirs) in ours.iter().zip(&theirs) {
            assert_eq!([ours.capacity(), ours.load()].map(f32::to_bits), theirs.sums(), "{:?}", self.things);
            assert_eq!(*ours.powered(), theirs.powered(), "{:?} {:?}", self.things, lines_of(ours));
        }
        let output = actor_value(self.game, value::GATE_OUTPUT);
        for (place, thing) in self.things.iter().enumerate() {
            let (id, theirs) = (Self::id(place), self.theirs[place]);
            let is_powered = call!(self.game, 0x1_401f_7840, fn(Object, Object) -> bool, self.extra, theirs);
            assert_eq!(self.ours.is_powered(id, self), is_powered, "{place}");
            if thing.gate.is_some() && self.ours.grid(id).is_some() {
                let theirs = world().values.get(&(theirs, output)).copied().unwrap_or_default().now();
                let ours = thing.gate_output.map_or(-1.0, |is_on| f32::from(u8::from(is_on)));
                assert_eq!(ours, theirs, "gate {place} of {:?}", self.things);
            }
        }
        for a in 0..self.theirs.len() {
            for b in 0..a {
                let (from, to) = (self.theirs[a], self.theirs[b]);
                let theirs = call!(self.game, 0x1_401f_77d0, fn(Object, Object, Object) -> bool, self.extra, from, to);
                assert_eq!(self.ours.is_wired(Self::id(a), Self::id(b), self), theirs);
            }
        }
    }

    /// Whether the game told the same things that they have power or none.
    fn assert_told(&self, changes: &[Change]) {
        let told = std::mem::take(&mut world().told);
        let mut theirs: Vec<_> = told.into_iter().map(|(thing, is_on)| (id_of(thing), is_on)).collect();
        let on = |change: &Change| change.on.iter().map(|&id| (id, true)).collect::<Vec<_>>();
        let off = |change: &Change| change.off.iter().map(|&id| (id, false)).collect::<Vec<_>>();
        let mut ours: Vec<_> = changes.iter().flat_map(|change| [on(change), off(change)].concat()).collect();
        theirs.sort();
        ours.sort();
        assert_eq!(ours, theirs, "{:?}", self.things);
    }

    /// Whether gates do the same, as their lights show it.
    fn assert_lights(&self, changes: &[Change]) {
        let events = std::mem::take(&mut world().events);
        let mut theirs: BTreeMap<FormId, [Option<bool>; 2]> = BTreeMap::new();
        for (thing, event) in events {
            let (place, is_on) = match &*event {
                "InputIsTrue" => (0, true),
                "InputIsFalse" => (0, false),
                "OutputIsTrue" => (1, true),
                "OutputIsFalse" => (1, false),
                _ => panic!("the game sent {event}"),
            };
            theirs.entry(id_of(thing)).or_default()[place] = Some(is_on);
        }
        let gates = changes.iter().flat_map(|change| &change.gates);
        let lights = gates.filter_map(|&(id, gate)| gate.map(|gate| (id, [gate.has_input, gate.is_on].map(Some))));
        assert_eq!(lights.collect::<BTreeMap<_, _>>(), theirs);
    }
}

impl Settlement<'_> {
    /// Whether the game saves the same lines, and whether both have the same grids after loading them.
    fn assert_same_saves(&self, random: &mut Random) {
        const MAKE_GRID: usize = 0x1_4023_6490;
        for (ours, theirs) in self.ours.grids().iter().zip(self.their_grids()) {
            let save = empty_save();
            call!(self.game, 0x1_4024_b620, fn(Object, Object), theirs.0, save);
            let mut saved = saved_numbers(save);
            let numbers = ours.saved_lines();
            let lines: Vec<_> = numbers
                .iter()
                .flat_map(|saved| [saved.from.0, saved.line.to.0, saved.line.wire.map_or(0, |wire| wire.0)])
                .collect();
            let count = lines.len() + 1;
            assert_eq!(saved[0] as usize, numbers.len());
            assert_eq!(lines, saved[1..count]);
            assert_eq!([ours.capacity(), ours.load()].map(f32::to_bits), saved[count..count + 2]);
            assert_eq!(saved[count + 2] as usize, ours.powered().len());

            // Old saves have no sums.
            if random.below(3) == 0 {
                saved[count] = (-1.0_f32).to_bits();
            }
            let sums = [saved[count], saved[count + 1]].map(f32::from_bits);
            let powered: Vec<_> = saved[count + 3..].iter().copied().map(FormId).collect();
            *tape() = Tape { numbers: saved, place: 0 };
            let theirs = room(0x70);
            call!(self.game, MAKE_GRID, fn(Object) -> Object, theirs);
            call!(self.game, 0x1_4024_4dc0, fn(Object, Object), theirs, loaded_save());
            call!(self.game, 0x1_4024_43d0, fn(Object), theirs);
            let (ours, theirs) = (Grid::restore(numbers, sums, powered, self), GameGrid(theirs));
            assert_eq!(lines_of(&ours), theirs.lines());
            assert_eq!([ours.capacity(), ours.load()].map(f32::to_bits), theirs.sums());
            assert_eq!(*ours.powered(), theirs.powered());
        }
    }
}

/// A thing of any kind.
fn any_thing(random: &mut Random) -> Thing {
    let mut thing = Thing {
        required: random.below(4) as f32 * 1.5,
        position: Vec3::from_array([(); 3].map(|()| random.between(-300.0, 300.0))),
        size: random.below(3) as f32 * 20.0,
        needs_repair: random.below(12) == 0,
        ..Thing::default()
    };
    match random.below(10) {
        0..3 => (thing.generated, thing.takes_wires) = (random.below(20) as f32 / 2.0 + 0.5, random.below(5) > 0),
        3..5 => (thing.takes_wires, thing.radius) = (true, random.below(2) as f32 * 200.0),
        5 => thing.shares_when_snapped = true,
        6 => (thing.takes_wires, thing.is_switch, thing.is_open) = (true, true, random.below(2) == 0),
        7 | 8 => thing.uses_power = true,
        _ => {
            thing.takes_wires = true;
            let gates = [Gate::And, Gate::Or, Gate::Xor, Gate::Nand, Gate::Nor, Gate::Xnor, Gate::Unknown];
            thing.gate = Some(gates[random.below(7) as usize]);
        }
    }
    thing.uses_power |= random.below(4) == 0;
    thing
}

/// Builds a settlement and changes it, and compares everything after each step.
fn compare(game: &Game, seed: u32, count: usize, steps: usize, any_thing: impl Fn(&mut Random) -> Thing) {
    let random = &mut Random::new(seed);
    let mut settlement = Settlement::new(game, 0);
    for _ in 0..count {
        let thing = any_thing(random);
        settlement.add(thing, random);
    }
    for _ in 0..steps {
        let [a, b] = [(); 2].map(|()| random.below(count as u32) as usize);
        let choice = random.below(12);
        let changes = match choice {
            // The game mixes up grids with two lines between the same things, see below.
            0..6 if a != b && !settlement.has_line(a, b) => {
                let needs_wire = [a, b].iter().any(|&place| settlement.has_no_input(place));
                let ends = [a, b].map(|place| (place, settlement.wire_kind(place, random)));
                let wire = (needs_wire || random.below(4) > 0).then(|| settlement.add_wire(ends));
                vec![settlement.connect(a, b, wire)]
            }
            6 | 7 => {
                let lines = settlement.ours.grids().iter().flat_map(lines_of).collect::<Vec<_>>();
                let Some(&(a, b, wire)) = lines.get(random.below(lines.len().max(1) as u32) as usize) else { continue };
                if wire != 0 {
                    if settlement.is_last_input(FormId(wire)) {
                        continue;
                    }
                    settlement.remove_wire(FormId(wire));
                }
                let [from, to] = [a, b].map(|id| settlement.theirs[Settlement::place_of(id)]);
                let theirs = world().forms.get(&wire).copied().unwrap_or(0);
                let extra = settlement.extra;
                let disconnect = 0x1_401f_7440;
                call!(game, disconnect, fn(Object, Object, Object, Object, bool), extra, from, to, theirs, true);
                let wire = (wire != 0).then_some(FormId(wire));
                vec![
                    settlement.change(|network, things, limits| {
                        network.disconnect(FormId(a), FormId(b), wire, things, limits)
                    }),
                ]
            }
            8 => {
                let other_wires = settlement.wires_of(a);
                let is_needed = |&wire: &FormId| {
                    let mut ends = settlement
                        .power_links(wire)
                        .iter()
                        .filter(|end| end.object != Some(Link::new(Settlement::id(a))));
                    ends.any(|end| end.kind == 1) && settlement.is_last_input(wire)
                };
                if other_wires.iter().any(is_needed) {
                    continue;
                }
                call!(game, 0x1_401f_69c0, fn(Object, Object), settlement.extra, settlement.theirs[a]);
                let id = Settlement::id(a);
                vec![settlement.change(|network, things, limits| network.remove(id, things, limits))]
            }
            9 | 10 => {
                let Thing { is_open, is_switch, needs_repair, .. } = settlement.things[a];
                let flips = random.below(3) == 0;
                settlement.set_state(a, is_open != is_switch, needs_repair != flips);
                let workshop = world().forms[&WORKSHOP.0];
                call!(game, 0x1_401f_44d0, fn(Object, Object, bool), workshop, settlement.theirs[a], true);
                let id = Settlement::id(a);
                vec![settlement.change(|network, things, limits| network.refresh(id, things, limits))]
            }
            _ => continue,
        };
        for &(id, gate) in changes.iter().flat_map(|change| &change.gates) {
            settlement.things[Settlement::place_of(id.0)].gate_output = gate.map(|gate| gate.is_on);
        }
        settlement.assert_same();
        if choice == 8 {
            settlement.wires_of(a).into_iter().for_each(|wire| settlement.remove_wire(wire));
        }
        settlement.assert_told(&changes);
        settlement.assert_lights(&changes);
    }
    settlement.assert_same_saves(random);
}

/// Settings of a test whose cases are whole settlements.
pub fn settlements() -> ProptestConfig {
    let config = many_cases();
    let cases = if config.cases == 10_000 { 400 } else { config.cases };
    ProptestConfig { cases, failure_persistence: None, ..config }
}

/// How often the game got the same settlement at other places in memory.
static TRIES_AGAIN: AtomicU32 = AtomicU32::new(0);

/// Compares a settlement, and if it is different, the same one again at other places in memory.
///
/// If gates wait for each other, the game asks them in the order of their addresses, and the first one can get another
/// answer than the second. So the game itself has several results for such a settlement. Here the order is that of the
/// grid, which gives one of them.
fn compare_at_any_place(game: &mut Game, seed: u32, count: usize, any_thing: fn(&mut Random) -> Thing) {
    const MOST_TRIES: usize = 40;
    const STEPS: usize = 40;
    let has_several_gates = {
        let random = &mut Random::new(seed);
        // `compare` makes the same things, but for one random number after each.
        let things = (0..count).map(|_| {
            let thing = any_thing(random);
            random.below(2);
            thing
        });
        things.filter(|thing| thing.gate.is_some()).count() > 1
    };
    for place in 0..MOST_TRIES {
        room(0x30 * place * (place % 7));
        let is_last = place + 1 == MOST_TRIES || !has_several_gates;
        let mut compare = || with_broken_things(game, |game| compare(game, seed, count, STEPS, any_thing));
        if is_last {
            return compare();
        }
        if panic::catch_unwind(AssertUnwindSafe(compare)).is_ok() {
            return;
        }
        TRIES_AGAIN.fetch_add(u32::from(place == 0), Ordering::Relaxed);
        let mut world = world();
        *world = World { switch: world.switch, ..World::default() };
    }
}

proptest! {
    #![proptest_config(settlements())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn grids_have_the_same_lines_and_power(seed: u32, count in 2_usize..14) {
        let mut game = alone();
        compare_at_any_place(&mut game, seed, count, any_thing);
        let most = 2 + settlements().cases / 100;
        prop_assert!(TRIES_AGAIN.load(Ordering::Relaxed) < most, "the order of gates hardly ever matters");
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn power_without_wires_reaches_the_same_things(seed: u32, count in 2_usize..10) {
        let mut game = alone();
        with_broken_things(&mut game, |game| compare_without_wires(game, seed, count));
    }
}

/// Things that give power without wires, and things that take it.
fn radiator_or_receiver(random: &mut Random) -> Thing {
    let mut thing = Thing {
        position: Vec3::new(random.between(-200.0, 200.0), random.between(-200.0, 200.0), 0.0),
        size: random.below(3) as f32 * 20.0,
        required: random.below(3) as f32,
        ..Thing::default()
    };
    if random.below(2) == 0 {
        thing.uses_power = true;
    } else {
        thing.radius = random.between(50.0, 250.0);
        thing.takes_wires = random.below(2) == 0;
        thing.generated = random.below(2) as f32 * 5.0;
    }
    thing
}

/// Adds and moves things that have to do with power without wires.
fn compare_without_wires(game: &Game, seed: u32, count: usize) {
    let random = &mut Random::new(seed);
    let mut settlement = Settlement::new(game, 0);
    let mut ids = Vec::new();
    // The game keeps some lists in the order of addresses, and here it is that of numbers.
    for (place, theirs) in make_things(game, count).into_iter().enumerate() {
        settlement.add_as(theirs, radiator_or_receiver(random), random);
        ids.push(Settlement::id(place));
    }
    for _ in 0..30 {
        let [place, other] = [(); 2].map(|()| random.below(count as u32) as usize);
        let (id, theirs) = (ids[place], settlement.theirs[place]);
        // The world of physics may find more or less than what is near enough by the numbers.
        let receivers = |place: &usize| settlement.things[*place].is_receiver() && *place != other;
        let mut near: Vec<_> = (0..count).filter(receivers).filter(|_| random.below(2) == 0).collect();
        if settlement.things[place].radius <= 0.0 {
            near.clear();
        }
        world().near.insert(theirs, near.iter().map(|&place| settlement.theirs[place]).collect());
        let near: Vec<_> = near.into_iter().map(Settlement::id).collect();
        let changes = match random.below(4) {
            0 => {
                call!(game, 0x1_401f_6890, fn(Object, Object), settlement.extra, theirs);
                settlement.change(|network, things, limits| {
                    let mut changes: Vec<_> = network.connect_receiver(id, &ids, things, limits).into_iter().collect();
                    changes.extend(network.connect_radiator(id, &near, things, limits));
                    changes
                })
            }
            1 if settlement.has_line(place, other) => continue,
            1 if place != other && settlement.things[place].takes_wires && settlement.things[other].takes_wires => {
                let wire = settlement.add_wire([(place, 0), (other, 0)]);
                vec![settlement.connect(place, other, Some(wire))]
            }
            _ => {
                let to = Vec3::new(random.between(-200.0, 200.0), random.between(-200.0, 200.0), 0.0);
                settlement.things[place].position = to;
                write(theirs, POSITION, to.to_array());
                call!(game, 0x1_4020_1b10, fn(Object, Object), theirs, settlement.extra);
                settlement.change(|network, things, limits| network.move_thing(id, &near, &ids, things, limits))
            }
        };
        settlement.assert_same();
        settlement.assert_told(&changes);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_game_forgets_a_second_line_at_one_end_only() {
    let mut game = alone();
    with_broken_things(&mut game, |game| {
        let mut settlement = Settlement::new(game, 0);
        let random = &mut Random::new(1);
        for _ in 0..4 {
            settlement.add(Thing { generated: 1.0, takes_wires: true, ..Thing::default() }, random);
        }
        let mut wires = Vec::new();
        for (a, b) in [(0, 1), (1, 2), (2, 3), (1, 2)] {
            let wire = settlement.add_wire([(a, 0), (b, 0)]);
            settlement.connect(a, b, Some(wire));
            wires.push(wire);
        }
        settlement.assert_same();
        let [a, b] = [settlement.theirs[1], settlement.theirs[2]];
        let wire = world().forms[&wires[1].0];
        call!(game, 0x1_401f_7440, fn(Object, Object, Object, Object, bool), settlement.extra, a, b, wire, true);
        let [a, b] = [1, 2].map(Settlement::id);
        settlement.change(|network, things, limits| network.disconnect(a, b, Some(wires[1]), things, limits));
        // The grid falls apart in both, although there still is a wire.
        let theirs = settlement.their_grids();
        assert_eq!([theirs.len(), settlement.ours.grids().len()], [2, 2]);
        let rest = (b.0, a.0, wires[3].0);
        assert!(theirs[1].lines().contains(&rest));
        assert!(!lines_of(&settlement.ours.grids()[1]).contains(&rest));
        let rest = (a.0, b.0, wires[3].0);
        assert!(!lines_of(&settlement.ours.grids()[0]).contains(&rest));
        // Taking away that line would crash the game.
    });
}
