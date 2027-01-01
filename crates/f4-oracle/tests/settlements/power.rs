//! Lines, grids, and what has power.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use f4_core::random::Random;
use f4_forms::{FormId, Link, placed::PowerLink};
use f4_gameplay::settlement::power::{Change, Gate, GateLimits, Grid, Network, Thing, Things};
use f4_oracle::{game::Game, numbers::many_cases};
use glam::Vec3;
use proptest::prelude::*;

use crate::original::{
    Object, POSITION, Value, World, actor_value, alone, array, call, extra, id_of, known, known_form, make_thing, read,
    room, value, wire_base, with_broken_things, world, write,
};

/// The things of a settlement, here and in the game.
struct Settlement<'g> {
    game: &'g Game,
    limits: GateLimits,
    ours: Network,
    things: Vec<Thing>,
    links: HashMap<FormId, Vec<PowerLink>>,
    /// The references of the game.
    theirs: Vec<Object>,
    wires: usize,
    /// What the game keeps about the settlement.
    extra: Object,
    wire_base: Object,
    plain_base: Object,
}

const FIRST: u32 = 0x0100_0800;
const FIRST_WIRE: u32 = 0x0100_8000;
const WORKSHOP: FormId = FormId(0x0100_0100);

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
    fn new(game: &'g Game, seed: u32) -> Self {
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

    fn id(place: usize) -> FormId {
        FormId(FIRST + place as u32)
    }

    fn place_of(id: u32) -> usize {
        (id - FIRST) as usize
    }

    fn set_value(&self, place: usize, kind: usize, base: f32, current: f32) {
        let key = (self.theirs[place], actor_value(self.game, kind));
        world().values.insert(key, Value { base, current });
    }

    fn add(&mut self, thing: Thing, random: &mut Random) {
        let place = self.theirs.len();
        let base = if thing.is_switch { world().switch } else { self.plain_base };
        let theirs = make_thing(self.game, Self::id(place), base);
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
        let uses_power = Value { base: 0.0, current: number(thing.uses_power && !by_keyword) };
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

    fn connect(&mut self, a: usize, b: usize, wire: Option<FormId>) -> Change {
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

    fn has_line(&self, a: usize, b: usize) -> bool {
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
                let theirs = world().values.get(&(theirs, output)).copied().unwrap_or_default().current;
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
}

/// Settings of a test whose cases are whole settlements.
fn settlements() -> ProptestConfig {
    let config = many_cases();
    let cases = if config.cases == 10_000 { 400 } else { config.cases };
    ProptestConfig { cases, failure_persistence: None, ..config }
}

proptest! {
    #![proptest_config(settlements())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn grids_have_the_same_lines_and_power(seed: u32, count in 2_usize..14) {
        let mut game = alone();
        with_broken_things(&mut game, |game| compare(game, seed, count, 40, any_thing));
    }
}
