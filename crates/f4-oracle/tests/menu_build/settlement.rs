//! What stands in a settlement, and what is true while the player builds: the same for both menus.
//!
//! Each side has its own copy of the [`Scene`], and [`Scene::perform`] changes it in the same way when a menu does
//! something. So a menu that does something else than the other one also sees something else afterwards.

use std::{
    collections::BTreeSet,
    ffi::{CString, c_void},
    sync::{Arc, OnceLock},
};

use f4_core::random::Random;
use f4_forms::{FormId, Link, component::Component, part::Recipe};
use f4_oracle::game::Game;
use f4_ui::menus::workshop::{Connection, Deed, Gives, Job, Life, Moment, Ratings, Situation, Thing, Traits};
use f4_world::{Reference, References};

use crate::{
    border::{Address, call, get, memory, object_with, set},
    original,
    stand_ins::is_dead,
};

/// Variables of the game that say what the player does.
mod global {
    /// What the player holds, the first end of a wire, and the thing at which it can end.
    pub const HELD: usize = 0x1_458d_f96c;
    pub const WIRE_END: usize = 0x1_458d_fdac;
    pub const CONNECTION: usize = 0x1_458d_fdb4;
    /// Whether the player does not build the chosen thing, and whether they have something in their hands.
    pub const IS_NOT_BUILDING: usize = 0x1_436d_ba81;
    pub const IS_MOVING: usize = 0x1_458d_f5f0;
    /// The kind of the end of a wire.
    pub const KIND: usize = 0x1_458d_f5fc;
    /// The object that knows all open menus, and where it has the number of those that stop time.
    pub const MENUS: usize = 0x1_458d_0898;
    pub const PAUSES: usize = 0x1e0;
}

/// The effect that blurs what moves, and where it says whether it does.
fn blur() -> Address {
    static BLUR: OnceLock<Address> = OnceLock::new();
    extern "win64" fn was_on() -> bool {
        true
    }
    *BLUR.get_or_init(|| object_with(&[(0x40, was_on as *const c_void)]))
}
const IS_BLURRED: usize = 8;

/// What the game's variable for effects of the picture has to lead to, so that it finds that effect.
pub fn effects() -> Address {
    let [effects, list] = [memory(0x100), memory(0x100)];
    set(effects, 0x18, list);
    set(list, 0x50, blur());
    effects
}

/// Where a reference has the type of its form, and whether its model is there yet.
const TYPE: usize = 0x1a;
const MODEL: usize = 0x10a;
const ACTOR: u8 = 0x41;
/// The place of `IsDead` in the table of functions.
const IS_DEAD: usize = 0x600 / 8;

/// Something that stands there, on both sides.
pub struct Piece {
    pub thing: Thing,
    pub address: Address,
    pub handle: u32,
    pub name: CString,
    /// For a wire, the places of what it connects, the first one where power comes from, and whether the game says them
    /// the other way around.
    pub ends: Option<([usize; 2], bool)>,
    /// For a gate, the wires at it, and whether power comes from there.
    pub wires: Vec<(usize, bool)>,
    /// Whether it lets no power through.
    pub is_off: bool,
}

/// The places of what the player builds, and of the next wire. Others stand there already.
pub const MODEL_THING: usize = 0;
pub const NEXT_WIRE: usize = 1;
const COUNT: usize = 16;
/// The places of wires, and of a gate.
const WIRES: [usize; 4] = [NEXT_WIRE, 2, 3, 4];
const GATE: usize = 5;

/// A number that depends on two others and nothing else.
pub fn mix(one: u32, other: u32) -> u32 {
    let mixed = (one ^ other.rotate_left(13)).wrapping_mul(0x9e37_79b1);
    (mixed ^ mixed >> 15).wrapping_mul(0x85eb_ca77) >> 8
}

/// A form that is not there yet, as one that stands there: what it gives depends on its number.
pub fn preview(form: FormId) -> Thing {
    let bits = mix(form.0, 77);
    let mut traits = Traits::empty();
    for (bit, other) in [Traits::IS_WORKPLACE, Traits::USES_POWER].into_iter().enumerate() {
        traits.set(other, bits >> bit & 3 == 0);
    }
    Thing { traits, gives: gives(&mut Random::new(bits)), ..Thing::default() }
}

fn gives(random: &mut Random) -> Gives {
    let mut number = || [0.0, 0.0, 0.0, 1.0, 2.5, 7.0][random.below(6) as usize];
    let [needed_power, power, food, water, safety, happiness] = std::array::from_fn(|_| number());
    let safety = if random.below(5) == 0 { -3.0 } else { safety };
    Gives { needed_power, power, food, water, safety, happiness }
}

/// Gives a reference of the game the values and keywords of a thing.
pub fn write_values(address: Address, thing: &Thing, gate: [f32; 2]) {
    use original::value;
    let Gives { needed_power, power, food, water, safety, happiness } = thing.gives;
    let values = [
        (value::REQUIRED, needed_power),
        (value::GENERATED, power),
        (value::FOOD, food),
        (value::WATER, water),
        (value::SAFETY, safety),
        (value::GATE, gate[0]),
        (value::GATE_OUTPUT, gate[1]),
    ];
    let values: Vec<_> = values
        .into_iter()
        .map(|(place, number)| (get::<Address>(call!(0x1_4006_b1f0, () -> Address,), place), number))
        .collect();
    let mut world = original::world();
    let happy = (get::<Address>(known::HAPPINESS, 0), happiness);
    for (value, base) in values.into_iter().chain([happy]) {
        world.values.insert((address, value), original::Value { base, ..Default::default() });
    }
    world.keywords.retain(|(owner, _)| *owner != address);
    for (place, trait_) in [
        (known::WORKPLACE, Traits::IS_WORKPLACE),
        (known::COMMAND, Traits::CAN_BE_TOLD),
        (known::MOVE, Traits::CAN_MOVE),
        (known::CARAVAN, Traits::CAN_LEAD_CARAVAN),
        (known::NO_REPAIR, Traits::CANNOT_BE_REPAIRED),
        (known::NO_SCRAP, Traits::CANNOT_BE_SCRAPPED),
    ] {
        if thing.traits.contains(trait_) {
            world.keywords.insert((address, get(place, 0)));
        }
    }
}

/// Where the game has the forms that it knows by name.
pub mod known {
    pub const WORKPLACE: usize = 0x1_459d_72a8;
    pub const COMMAND: usize = 0x1_459d_72e0;
    pub const CARAVAN: usize = 0x1_459d_7318;
    pub const MOVE: usize = 0x1_459d_7350;
    pub const NO_REPAIR: usize = 0x1_458d_faf0;
    pub const NO_SCRAP: usize = 0x1_458d_fb28;
    pub const RAIDERS: usize = 0x1_459d_d7f0;
    pub const ASSIGN_CARAVAN: usize = 0x1_459d_7388;
    pub const ASSIGN_HOME: usize = 0x1_459d_73c0;
    pub const LEADER: usize = 0x1_459d_73f8;
    pub const HAPPINESS: usize = 0x1_459d_c718;
}

/// Makes up what stands in the settlement.
pub fn furnish(random: &mut Random, recipes: &[Link<Recipe>], game: &Game) -> Vec<Piece> {
    const NAMES: [&str; 7] = ["Generator", "Lamp", "Ünïcode", "", "Turret", "Jun Long", "Wood Wall"];
    const FIRST: u32 = 0xff00_1000;
    let mut references = References::default();
    let mut pieces: Vec<Piece> = (0..COUNT)
        .map(|place| {
            let id = FormId(FIRST + place as u32);
            let address = original::make_thing(game, id, 0);
            let mut handle = 0_u32;
            call!(0x1_4041_1410, (Address, *mut u32) -> Address, address, &mut handle);
            let name = NAMES[random.below(NAMES.len() as u32) as usize];
            let thing = make_up(place, name.into(), random, recipes);
            let thing = Thing { key: Some(references.add(Reference::object(id)).unwrap()), ..thing };
            if thing.life != Life::Thing {
                set(address, TYPE, ACTOR);
                original::change_functions(address, 0, &[(IS_DEAD, is_dead as *const c_void)]);
            }
            let (name, is_off) = (CString::new(name).unwrap(), random.below(3) == 0);
            Piece { thing, address, handle, name, ends: None, wires: Vec::new(), is_off }
        })
        .collect();
    for wire in WIRES {
        // One end of a wire can be loose.
        if random.below(4) != 0 {
            let other = || WIRES.len() + 1;
            let mut ends = [GATE, other() + random.below((COUNT - other()) as u32) as usize];
            if random.below(2) == 0 {
                ends.reverse();
            }
            pieces[wire].thing.ends = Some(ends.map(|end| Arc::clone(&pieces[end].thing.name)));
            pieces[wire].ends = Some((ends, random.below(2) == 0));
        }
    }
    let wires: Vec<_> = WIRES.into_iter().filter(|_| random.below(4) != 0).collect();
    let wires: Vec<_> = wires.into_iter().map(|wire| (wire, random.below(2) == 0)).collect();
    let connections = wires.iter().filter_map(|(wire, is_input)| {
        let (ends, _) = pieces[*wire].ends?;
        let other = &pieces[if ends[0] == GATE { ends[1] } else { ends[0] }];
        let gives_power = other.thing.traits.contains(Traits::HAS_POWER) && !other.is_off;
        Some(Connection { name: Arc::clone(&other.thing.name), is_input: *is_input, gives_power })
    });
    pieces[GATE].thing.connections = connections.collect();
    pieces[GATE].wires = wires;
    for (place, piece) in pieces.iter().enumerate() {
        let gate = [f32::from(u8::from(place == GATE)), f32::from(u8::from(piece.thing.passes_power))];
        write_values(piece.address, &piece.thing, gate);
    }
    pieces
}

/// Something that could stand there.
fn make_up(place: usize, name: Arc<str>, random: &mut Random, recipes: &[Link<Recipe>]) -> Thing {
    let is_wire = WIRES.contains(&place);
    let life = match place {
        ..=GATE => Life::Thing,
        _ => [Life::Thing, Life::Alive, Life::Alive, Life::Down, Life::Dead][random.below(5) as usize],
    };
    let mut traits = Traits::empty();
    let mut give = |random: &mut Random, trait_, one_in| traits.set(trait_, random.below(one_in) == 0);
    for (trait_, one_in) in [
        (Traits::IS_ITEM, 3),
        (Traits::TAKES_WIRES, 2),
        (Traits::NEEDS_REPAIR, 4),
        (Traits::CANNOT_BE_REPAIRED, 3),
        (Traits::CANNOT_BE_SCRAPPED, 3),
        (Traits::IS_BODY, 5),
        (Traits::IS_ASH_PILE, 6),
        (Traits::IS_WORKPLACE, 2),
        (Traits::HAS_WORKER, 2),
        (Traits::USES_POWER, 2),
        (Traits::HAS_POWER, 2),
    ] {
        give(random, trait_, one_in);
    }
    for trait_ in [Traits::CAN_SELECT, Traits::CAN_SCRAP, Traits::IS_OF_SETTLEMENT] {
        traits.set(trait_, random.below(4) != 0);
    }
    if life != Life::Thing {
        traits.set(Traits::IS_TURRET, random.below(3) == 0);
        traits.set(Traits::IS_MANNEQUIN, random.below(5) == 0);
        for trait_ in [Traits::CAN_BE_TOLD, Traits::CAN_MOVE, Traits::CAN_LEAD_CARAVAN] {
            traits.set(trait_, random.below(2) == 0);
        }
    }
    traits.set(Traits::IS_WIRE, is_wire);
    traits.set(Traits::IS_GATE, place == GATE);
    let recipe = (random.below(4) != 0).then(|| recipes[random.below(recipes.len() as u32) as usize]);
    traits.set(Traits::HAS_RECIPE, recipe.is_some());
    Thing {
        traits,
        life,
        name,
        recipe,
        job: JOBS[random.below(JOBS.len() as u32) as usize],
        gives: gives(random),
        passes_power: random.below(2) == 0,
        ..Thing::default()
    }
}

/// All jobs, in the order of the game.
pub const JOBS: [Job; 12] = [
    Job::None,
    Job::Food,
    Job::Safety,
    Job::Provisioner,
    Job::Scavenger,
    Job::VendorGeneral,
    Job::VendorClinic,
    Job::VendorClothing,
    Job::VendorArmor,
    Job::VendorWeapons,
    Job::VendorBar,
    Job::Miscellaneous,
];

/// What is true now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub situation: Situation,
    /// The places of what the player holds and looks at.
    pub held: Option<usize>,
    pub looked_at: Option<usize>,
    /// The recipe of what the player builds.
    pub built: Option<FormId>,
    pub size: f32,
    pub connection: u32,
    pub leader_ranks: u32,
    pub ratings: Ratings,
    /// How much there is of everything, as a number that [`mix`] takes.
    pub owned: u32,
    pub tagged: BTreeSet<FormId>,
    pub has_copper: bool,
    /// Whether what the player puts down stays there.
    pub works: bool,
    pub has_glass: bool,
    /// The forms whose models are there.
    pub models: BTreeSet<FormId>,
    /// What the player answers to a question.
    pub answer: Option<bool>,
    /// Whether the player may walk, and whether the picture of the world has its blur.
    pub can_walk: bool,
    pub is_blurred: bool,
}

impl Scene {
    /// Something happens in the world, without the menu.
    pub fn change(&mut self, random: &mut Random) {
        match random.below(8) {
            0 => self.ratings = some_ratings(random),
            1 => self.size = [0.0, 0.3, 0.89, 0.95, 1.0, 1.2, -1.0][random.below(7) as usize],
            2 => self.owned = random.below(u32::MAX),
            3 => (self.leader_ranks, self.connection) = (random.below(3), random.below(3)),
            4 => (self.has_copper, self.works) = (random.below(3) != 0, random.below(4) != 0),
            5 => self.look_around(random),
            _ => {
                self.situation.set(Situation::CAN_PLACE, random.below(3) != 0);
                for (truth, one_in) in [
                    (Situation::CAN_STORE, 3),
                    (Situation::CAN_SCRAP, 2),
                    (Situation::CAN_ONLY_SCRAP, 3),
                    (Situation::CAN_SELECT, 2),
                    (Situation::CAN_SELECT_ALL, 2),
                    (Situation::HAS_WIRE_END, 6),
                    (Situation::HAS_CONNECTION, 2),
                    (Situation::IS_COMMANDING, 5),
                    (Situation::IS_FREE, 8),
                    (Situation::IS_PAUSED, 15),
                ] {
                    self.toggle(random, truth, one_in);
                }
            }
        }
        self.settle();
    }

    fn toggle(&mut self, random: &mut Random, truth: Situation, one_in: u32) {
        self.situation.set(truth, random.below(one_in) == 0);
    }

    /// The player looks at something else.
    pub fn look_around(&mut self, random: &mut Random) {
        let mut some =
            |first: usize| (random.below(3) != 0).then(|| first + random.below((COUNT - first) as u32) as usize);
        self.looked_at = some(2);
        if !self.situation.intersects(Situation::IS_BUILDING | Situation::IS_MOVING) {
            self.held = some(2);
            // Few things show as much as a gate.
            if random.below(5) == 0 {
                self.held = Some(GATE);
            }
        }
        if random.below(6) == 0 {
            self.situation.toggle(Situation::IS_MOVING);
        }
        if random.below(6) == 0 {
            self.situation.toggle(Situation::IS_LOADING);
        }
        self.settle();
    }

    /// The player has nothing in their hands if they hold nothing, and only waits for the model of something new.
    fn settle(&mut self) {
        if self.held.is_none() {
            self.situation.remove(Situation::IS_MOVING);
        }
        if self.held.is_none() || !self.situation.contains(Situation::IS_BUILDING) {
            self.situation.remove(Situation::IS_LOADING);
        }
    }

    /// Does what a menu wants. `chosen` is the recipe that is chosen in the tree.
    pub fn perform(&mut self, deed: Deed, chosen: Option<FormId>) {
        let truths = &mut self.situation;
        match deed {
            Deed::ToggleBuilding if truths.contains(Situation::IS_BUILDING) => {
                truths.remove(Situation::IS_BUILDING | Situation::IS_MOVING);
                self.held = None;
            }
            Deed::ToggleBuilding => {
                truths.insert(Situation::IS_BUILDING | Situation::IS_MOVING);
                (self.held, self.built) = (Some(MODEL_THING), chosen);
            }
            Deed::PutBack => {
                truths.remove(Situation::IS_BUILDING | Situation::IS_MOVING);
                self.held = None;
            }
            Deed::Move { .. } => truths.toggle(Situation::IS_MOVING),
            Deed::HoldNext { is_wire } => {
                truths.insert(Situation::IS_MOVING);
                self.held = Some(if is_wire { NEXT_WIRE } else { MODEL_THING });
                self.built = chosen;
            }
            Deed::Forget => self.held = None,
            Deed::BeginCommand => truths.insert(Situation::IS_COMMANDING),
            Deed::EndCommand => truths.remove(Situation::IS_COMMANDING),
            Deed::BlurMotion(is_blurred) => self.is_blurred = is_blurred,
            _ => {}
        }
        self.settle();
    }

    /// The player puts something down, which takes what it is made of.
    pub fn build(&mut self) -> bool {
        if self.works {
            self.owned = mix(self.owned, 3);
            self.size += 0.06;
            if self.held == Some(NEXT_WIRE) {
                self.situation.toggle(Situation::HAS_WIRE_END);
            }
        }
        self.works
    }

    pub fn thing(&self, place: usize, pieces: &[Piece]) -> Thing {
        let mut thing = pieces[place].thing.clone();
        if place == MODEL_THING {
            thing.recipe = self.built.map(Link::new);
            thing.traits.set(Traits::HAS_RECIPE, self.built.is_some());
        }
        thing
    }

    pub fn moment(&self, pieces: &[Piece]) -> Moment {
        let thing = |place: Option<usize>| place.map(|place| self.thing(place, pieces));
        Moment {
            situation: self.situation,
            held: thing(self.held),
            looked_at: thing(self.looked_at),
            size: self.size,
            connection: self.connection,
            leader_ranks: self.leader_ranks,
        }
    }

    /// How many of an ingredient there are.
    pub fn owned(&self, form: FormId) -> u32 {
        let number = mix(self.owned, form.0);
        match number % 10 {
            0 => number / 10 % 8,
            1..=7 => number / 10 % 300,
            8 => 9_990 + number / 10 % 30_000,
            _ => number % 3_000_000,
        }
    }

    /// Lets the variables of the game say the same.
    pub fn show(&self, pieces: &[Piece]) {
        let is = |truth| self.situation.contains(truth);
        let handle = |place: Option<usize>| place.map_or(0, |place| pieces[place].handle);
        set(global::HELD, 0, handle(self.held));
        set(global::WIRE_END, 0, handle(is(Situation::HAS_WIRE_END).then_some(GATE)));
        set(global::CONNECTION, 0, handle(is(Situation::HAS_CONNECTION).then_some(GATE)));
        set(global::IS_NOT_BUILDING, 0, !is(Situation::IS_BUILDING));
        set(global::IS_MOVING, 0, is(Situation::IS_MOVING));
        set(global::KIND, 0, self.connection);
        set(get(global::MENUS, 0), global::PAUSES, u32::from(is(Situation::IS_PAUSED)));
        set(blur(), IS_BLURRED, self.is_blurred);
        for (place, piece) in pieces.iter().enumerate() {
            set(piece.address, MODEL, u8::from(is(Situation::IS_LOADING) && Some(place) == self.held));
        }
    }

    /// The game lets go of things without telling anybody. Takes that over.
    pub fn follow(&mut self) {
        if get::<u32>(global::HELD, 0) == 0 {
            self.perform(Deed::Forget, None);
        }
        self.is_blurred = get(blur(), IS_BLURRED);
    }
}

fn some_ratings(random: &mut Random) -> Ratings {
    let mut number = || random.below(40);
    let [people, food, water, power, safety, beds, happiness] = std::array::from_fn(|_| number());
    let trend = random.below(3) as i32 - 1;
    let [lacks_food, lacks_water, lacks_power, lacks_beds] = std::array::from_fn(|_| random.below(2) == 0);
    let is_hidden = random.below(4) == 0;
    Ratings {
        people,
        food,
        water,
        power,
        safety,
        beds,
        happiness,
        trend,
        lacks_food,
        lacks_water,
        lacks_power,
        lacks_beds,
        is_hidden,
    }
}

/// Something a player has to have, as the game counts it: only components are also in other things.
pub fn is_component(form: FormId, forms: &f4_forms::Forms) -> bool {
    forms.type_of(form) == Some(<Component as f4_forms::FormType>::TAG)
}
