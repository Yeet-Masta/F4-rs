//! What a settlement has and what its people need: food, water, safety, beds and everything else that is a
//! [`Resource`](f4_forms::actor_value::ActorValueKind::Resource).
//!
//! The game keeps the sums as actor values of the workbench. Scripts read them there once a day, and change the
//! happiness and the number of people.

use std::collections::BTreeMap;

use f4_core::settings::settings;
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, FormType, Link,
    actor_value::ActorValue,
    effect::Spline,
    furnishing::{Door, Static},
    light::Light,
};

use super::power::{Network, Thing, Things};

/// How much there is of one resource.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Amount {
    /// What everything gives together, also what cannot at the moment: the base value of the workbench.
    pub all: f32,
    /// What is lost as things are broken, have no power, or nobody works there. The original keeps it as damage to the
    /// actor value.
    pub lost: f32,
}

impl Amount {
    /// What there is now.
    pub fn now(&self) -> f32 {
        self.all - self.lost
    }
}

/// Something that belongs to a settlement, or somebody who lives there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    /// The type of its base.
    pub base: Tag,
    /// Whether one can sleep on it.
    pub is_bed: bool,
    /// Whether it is an actor that cannot move and no mannequin.
    pub is_turret: bool,
    /// Whether it is an actor who is alive.
    pub is_alive: bool,
    /// Whether the base of its actor value `WorkshopResourceObject` is not 0.
    pub is_resource_object: bool,
}

impl Member {
    /// Whether it counts when the resources are added up. Walls, doors, lamps and wires never do.
    pub fn has_resources(&self) -> bool {
        let is_furnishing = [Door::TAG, Light::TAG, Static::TAG, Spline::TAG].contains(&self.base);
        !is_furnishing && (self.is_bed || self.is_turret || self.is_alive || self.is_resource_object)
    }
}

/// What a thing or somebody gives to their settlement.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    /// The base values of all resources that it has.
    pub resources: &'a [(Link<ActorValue>, f32)],
    /// Whether it can give them now, as [`Producer::can_produce`] says.
    pub can_produce: bool,
    /// Whether it is somebody, and neither a turret nor any other machine that cannot move. Mannequins count as
    /// somebody.
    pub is_person: bool,
}

/// Adds up what everything in a settlement gives.
///
/// `population` is the actor value that says for how many people somebody counts. Nobody counts for more than one.
pub fn add_up<'a>(
    sources: impl IntoIterator<Item = Source<'a>>,
    population: Option<Link<ActorValue>>,
) -> BTreeMap<FormId, Amount> {
    let mut amounts: BTreeMap<FormId, Amount> = BTreeMap::new();
    for source in sources {
        for &(resource, value) in source.resources {
            let is_head = source.is_person && Some(resource) == population;
            let value = if is_head && value > 1.0 { 1.0 } else { value };
            if value == 0.0 {
                continue;
            }
            let amount = amounts.entry(resource.id).or_default();
            amount.all += value;
            if !source.can_produce {
                amount.lost += value;
            }
        }
    }
    amounts
}

/// How much of a resource is lost to damage, for the script function `GetWorkshopResourceDamage`. `damages` is the
/// damage to the actor value of each thing in the settlement, whatever its sign. If the settlement has nothing of the
/// resource now, the answer is 0.
pub fn resource_damage(now: f32, damages: impl IntoIterator<Item = f32>) -> f32 {
    if now == 0.0 { 0.0 } else { damages.into_iter().fold(0.0, |sum, damage| sum + damage.abs()) }
}

/// What decides whether a thing gives its resources.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Producer {
    /// What it has to do with power.
    pub power: Thing,
    /// Whether it has power.
    pub is_powered: bool,
    /// Whether it is connected to anything.
    pub is_connected: bool,
    /// Whether somebody has to work there: it has the keyword `WorkshopWorkObject`.
    pub needs_worker: bool,
    /// Whether it belongs to somebody who is alive.
    pub has_worker: bool,
    /// Whether it is a bed that gives less than it should: the actor value `Bed` is lower than its base.
    pub is_worse_bed: bool,
}

impl Producer {
    /// What a thing in a settlement with this power can do. The workers and beds are up to the caller.
    pub fn new(id: FormId, network: &Network, things: &impl Things) -> Option<Self> {
        let is_powered = network.is_powered(id, things);
        Some(Self { power: things.thing(id)?, is_powered, is_connected: network.grid(id).is_some(), ..Self::default() })
    }

    /// Whether it gives its resources now.
    pub fn can_produce(&self) -> bool {
        let Thing { uses_power, required, needs_repair, .. } = self.power;
        let is_manned = !self.needs_worker || self.has_worker;
        let is_ready = !needs_repair && is_manned && (!uses_power || self.is_powered);
        // Something that uses power but takes none only has to be connected. Then nobody has to work there either.
        let is_idle = uses_power && required == 0.0 && self.is_connected && !needs_repair;
        (is_ready || is_idle) && !self.power.stops_power() && !self.is_worse_bed
    }
}

/// What the people of a settlement need, and what they have.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Supply {
    /// How many live there: the actor value `WorkshopRatingPopulation`.
    pub population: f32,
    /// How many of them are robots, who need no bed, no food and no water: `WorkshopRatingPopulationRobots`.
    pub robots: f32,
    /// How much food grows.
    pub food: f32,
    /// How much water is pumped.
    pub water: f32,
    /// How safe it is.
    pub safety: f32,
    /// How many beds there are.
    pub beds: f32,
    /// How many things to eat are in the workbench, and in all that share with it.
    pub stored_food: u32,
    /// How many things to drink are there.
    pub stored_water: u32,
}

/// What is not there though people need it. The menu shows it in red.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Missing {
    /// Food, for one day.
    pub food: f32,
    /// Water, for one day.
    pub water: f32,
    /// Safety. Robots want it too.
    pub safety: f32,
}

/// `value`, but at least 0, also if it is not a number.
fn not_negative(value: f32) -> f32 {
    if value >= 0.0 { value } else { 0.0 }
}

impl Supply {
    /// How many need food, water and a bed.
    fn humans(&self) -> f32 {
        self.population - self.robots
    }

    /// What people lack.
    pub fn missing(&self) -> Missing {
        let humans = not_negative(self.humans());
        Missing {
            food: not_negative(humans - (self.stored_food as f32 + self.food)),
            water: not_negative(humans - (self.stored_water as f32 + self.water)),
            safety: not_negative(self.population - self.safety),
        }
    }

    /// Whether everybody who needs a bed has one.
    pub fn has_enough_beds(&self) -> bool {
        let humans = self.humans();
        humans <= 0.0 || self.beds >= humans
    }
}

/// Where the happiness is going: below 0 if it falls. Both count as whole numbers.
pub fn happiness_trend(happiness: f32, target: f32) -> i32 {
    (target as i32).saturating_sub(happiness as i32)
}

/// What the menu shows about power.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PowerRating {
    /// What is left over, or missing if it is negative. The fraction is cut off.
    pub balance: i32,
    /// Whether something that takes power is not connected to anything. It is only looked for if no power is missing.
    pub has_unconnected: bool,
}

impl PowerRating {
    /// How a settlement with these things does.
    pub fn new(network: &Network, settlement: &[FormId], things: &impl Things) -> Self {
        let balance = network.balance();
        let takes_power = |id| things.thing(id).is_some_and(|thing| thing.uses_power && thing.required > 0.0);
        let is_unconnected = |&id: &FormId| takes_power(id) && network.grid(id).is_none();
        Self { balance: balance as i32, has_unconnected: balance >= 0.0 && settlement.iter().any(is_unconnected) }
    }
}

settings! {
    /// When the resources of settlements are added up again.
    pub struct Delay {
        /// How long the game waits after the first change, in seconds. More can change until then.
        seconds: f32 = Ini("fRecalculateResourcesMaxTime:Workshop", 0.5),
    }
}

/// Settlements whose resources have to be added up again.
#[derive(Clone, Debug, Default)]
pub struct Waiting {
    workbenches: Vec<FormId>,
    seconds_left: f32,
}

impl Waiting {
    /// Notes that something has changed in the settlement of this workbench.
    pub fn add(&mut self, workbench: FormId, delay: &Delay) {
        if self.workbenches.is_empty() {
            self.seconds_left = delay.seconds;
        }
        if !self.workbenches.contains(&workbench) {
            self.workbenches.push(workbench);
        }
    }

    /// Whether the resources of a settlement are out of date. Scripts can wait until they are not.
    pub fn contains(&self, workbench: FormId) -> bool {
        self.workbenches.contains(&workbench)
    }

    /// Lets time pass, and gives the settlements whose turn it is.
    pub fn pass(&mut self, seconds: f32) -> Vec<FormId> {
        if self.workbenches.is_empty() {
            return Vec::new();
        }
        if self.seconds_left > 0.0 {
            self.seconds_left -= seconds;
            return Vec::new();
        }
        std::mem::take(&mut self.workbenches)
    }
}

/// What somebody does for their settlement.
///
/// If somebody works at something that is for several jobs, the first one of this list counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Job {
    /// Grows food.
    Farmer,
    /// Keeps others safe.
    Guard,
    /// Carries things between settlements.
    Provisioner,
    /// Looks for scrap.
    Scavenger,
    /// Sells all kinds of things.
    GeneralTrader,
    /// Heals others.
    Doctor,
    /// Sells clothes.
    ClothingTrader,
    /// Sells armor.
    ArmorTrader,
    /// Sells weapons.
    WeaponTrader,
    /// Sells drinks.
    Bartender,
    /// Anything else, such as ringing a bell.
    Other,
}

/// Something that somebody works at.
#[derive(Clone, Copy, Debug)]
pub struct Workplace<'a> {
    /// Whether one can sleep there: its actor value `Bed` is not 0. To have a bed is no job.
    pub is_bed: bool,
    /// What it is for: the base of the actor value for each job, such as `Food` for farmers.
    pub values: &'a [(Job, f32)],
}

impl Job {
    /// What somebody does who works at these things, or nothing if they do not work. `is_provisioner` is whether they
    /// have the actor value `WorkshopRatingProvisioner`, which comes before everything else.
    pub fn of<'a>(is_provisioner: bool, workplaces: impl IntoIterator<Item = Workplace<'a>>) -> Option<Self> {
        if is_provisioner {
            return Some(Self::Provisioner);
        }
        let mut job = None;
        for workplace in workplaces.into_iter().filter(|workplace| !workplace.is_bed) {
            let jobs = workplace.values.iter().filter(|(_, value)| *value > 0.0);
            match jobs.map(|&(job, _)| job).min() {
                Some(found) => return Some(found),
                None => job = Some(Self::Other),
            }
        }
        job
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Link};

    use super::{Amount, Delay, Job, Producer, Source, Supply, Waiting, Workplace, add_up};
    use crate::settlement::power::Thing;

    const WORKBENCH: FormId = FormId(0x0100_0800);

    #[test]
    fn robots_only_want_to_be_safe() {
        let supply =
            Supply { population: 5.0, robots: 2.0, food: 1.0, stored_food: 1, safety: 1.0, ..Supply::default() };
        let missing = supply.missing();
        assert_eq!([missing.food, missing.water, missing.safety], [1.0, 3.0, 4.0]);
        assert!(!supply.has_enough_beds());
        assert!(Supply { beds: 3.0, ..supply }.has_enough_beds());
    }

    #[test]
    fn what_is_broken_is_lost() {
        let [food, population] = [Link::new(FormId(1)), Link::new(FormId(2))];
        let melons = [(food, 0.5)];
        let source = Source { resources: &melons, can_produce: true, is_person: false };
        let couple = Source { resources: &[(population, 2.0)], is_person: true, ..source };
        let sums = add_up([source, Source { can_produce: false, ..source }, couple], Some(population));
        assert_eq!(sums[&food.id], Amount { all: 1.0, lost: 0.5 });
        assert_eq!(sums[&population.id].now(), 1.0);
    }

    #[test]
    fn idle_things_need_nobody() {
        let power = Thing { uses_power: true, required: 1.0, ..Thing::default() };
        let pump = Producer { power, needs_worker: true, is_connected: true, ..Producer::default() };
        assert!(!pump.can_produce());
        assert!(!Producer { is_powered: true, ..pump }.can_produce());
        assert!(Producer { is_powered: true, has_worker: true, ..pump }.can_produce());
        assert!(Producer { power: Thing { required: 0.0, ..power }, ..pump }.can_produce());
    }

    #[test]
    fn settlements_wait_together() {
        let (mut waiting, delay) = (Waiting::default(), Delay::default());
        waiting.add(WORKBENCH, &delay);
        assert!(waiting.pass(0.3).is_empty());
        waiting.add(WORKBENCH, &delay);
        assert!(waiting.pass(0.3).is_empty());
        assert!(waiting.contains(WORKBENCH));
        assert_eq!(waiting.pass(0.3), [WORKBENCH]);
        assert!(!waiting.contains(WORKBENCH) && waiting.pass(0.3).is_empty());
    }

    #[test]
    fn a_bed_is_no_job() {
        let bed = Workplace { is_bed: true, values: &[(Job::Guard, 1.0)] };
        let bell = Workplace { is_bed: false, values: &[(Job::Guard, 0.0)] };
        let stand = Workplace { is_bed: false, values: &[(Job::WeaponTrader, 1.0), (Job::Guard, 1.0)] };
        assert_eq!(Job::of(false, [bed]), None);
        assert_eq!(Job::of(false, [bed, bell]), Some(Job::Other));
        assert_eq!(Job::of(false, [bell, stand]), Some(Job::Guard));
        assert_eq!(Job::of(true, []), Some(Job::Provisioner));
    }
}
