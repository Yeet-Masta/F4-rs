//! Settlements with what they have: [`Group::Workshops`] of the tree, and the page that shows it.

use f4_core::name::Name;
use f4_forms::FormId;

use super::{
    data::{Entry, Group, New, Source, Tree, Value},
    menu::{Host, Part},
    rows,
};
use crate::{
    menu::Reach,
    movie::{self, Movie, Object},
};

/// Something that the page lists for each settlement. It is an actor value of its workbench.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stock {
    /// `WorkshopPopulation_DO`: how many people live there.
    Population,
    /// `WorkshopRatingFood`.
    Food,
    /// `WorkshopRatingWater`.
    Water,
    /// `PowerGenerated`.
    Power,
    /// `WorkshopRatingSafety`.
    Safety,
    /// `WorkshopRatingBeds`.
    Beds,
    /// `WorkshopHappiness_DO`: how happy people are, in percent.
    Happiness,
}

impl Stock {
    /// All of them, in the order of the page.
    pub const ALL: [Self; 7] =
        [Self::Population, Self::Food, Self::Water, Self::Power, Self::Safety, Self::Beds, Self::Happiness];
}

/// What people of a settlement need beyond what the page lists.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Needs {
    /// How much food is missing. Like the next two, it is an actor value of the workbench.
    pub food: f32,
    /// How much water is missing.
    pub water: f32,
    /// How much safety is missing.
    pub safety: f32,
    /// How much power is left over. It is negative if some is missing.
    pub power: i32,
    /// Whether everybody who needs a bed has one.
    pub has_enough_beds: bool,
    /// How happy people will be after some time, in percent.
    pub future_happiness: f32,
}

/// All settlements, as far as the Pip-Boy shows them. Each goes by the reference of its workbench.
pub trait Settlements {
    /// The workbenches of all settlements, also of those that are not the player's.
    fn workbenches(&self) -> Vec<FormId>;

    /// What the page calls something that it lists: the name of the actor value. A game without that value has none, and
    /// the page no line for it.
    fn stock_name(&self, stock: Stock) -> Option<&str>;

    /// How much a settlement has of something: for [`Stock::Population`] and [`Stock::Beds`], the base of the actor value,
    /// and for all others what it is now.
    fn stock(&self, workbench: FormId, stock: Stock) -> f32;

    /// What people need.
    fn needs(&self, workbench: FormId) -> Needs;

    /// The actor value that says whether the settlement is the player's: `WorkshopPlayerOwnership`. It is if that is not 0.
    fn ownership(&self, workbench: FormId) -> f32;

    /// Whether raiders have the settlement: its workbench has the keyword `MapMarkerRaider_DO`.
    fn has_raiders(&self, workbench: FormId) -> bool;

    /// The name of the place.
    fn settlement_name(&self, workbench: FormId) -> Option<&str>;

    /// The marker of the settlement on the map.
    fn map_marker(&self, workbench: FormId) -> Option<FormId>;

    /// What happened since the last frame, in its order.
    fn settlement_news(&self) -> &[News];
}

/// Something that happened to a settlement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// It has more or less of something.
    Stock(FormId, Stock),
    /// It has another owner.
    Ownership(FormId),
    /// The player has built there, and stopped now.
    Built(FormId),
}

/// Names of values in the tree. The movie calls them the same.
mod names {
    /// The name of a settlement, or of something in its list.
    pub const TEXT: &str = "text";
    /// This one only decides whether the movie gets the settlement.
    pub const IS_OWNED: &str = "owned";
    /// What the settlement has.
    pub const LIST: &str = "workshopData";
    pub const VALUE: &str = "value";
    /// Below 0 if there is too little of something. For happiness, it is the difference that is still to come.
    pub const RATING: &str = "rating";
    pub const HAS_RAIDERS: &str = "raider";
    pub const MAP_MARKER: &str = "mapMarkerID";
}

/// Fills [`Group::Workshops`].
#[derive(Clone, Debug, Default)]
pub struct Workshops {
    listed: Vec<Listed>,
}

/// What the tree has for a settlement.
#[derive(Clone, Debug)]
struct Listed {
    workbench: FormId,
    entry: Entry,
    stocks: Vec<(Stock, Entry)>,
}

/// A number of a settlement as the page shows it.
fn whole(number: f32) -> u32 {
    movie::Value::from(number).integer().cast_unsigned()
}

/// How well a settlement does with something, if that can be said. `happiness` is what it is now.
fn rating(stock: Stock, needs: &Needs, happiness: f32) -> Option<i32> {
    const TOO_LITTLE: i32 = -1;
    let if_bad = |is_bad: bool| if is_bad { TOO_LITTLE } else { 0 };
    Some(match stock {
        Stock::Population => return None,
        Stock::Food => if_bad(needs.food > 0.0),
        Stock::Water => if_bad(needs.water > 0.0),
        Stock::Safety => if_bad(needs.safety > 0.0),
        Stock::Beds => if_bad(!needs.has_enough_beds),
        Stock::Power => needs.power,
        Stock::Happiness => {
            let [future, now] = [needs.future_happiness, happiness].map(|share| movie::Value::from(share).integer());
            future.wrapping_sub(now)
        }
    })
}

impl Listed {
    fn new(workbench: FormId, tree: &mut Tree, settlements: &impl Settlements) -> Self {
        /// What is not further from 0 counts as 0 here.
        const ALMOST_NOTHING: f32 = 1e-4;

        let entry = tree.push(tree.group(Group::Workshops), New::Object);
        let is_owned = settlements.ownership(workbench).abs() > ALMOST_NOTHING;
        let has_raiders = settlements.has_raiders(workbench);
        tree.insert(entry, Name::new(names::IS_OWNED), is_owned);
        let name = settlements.settlement_name(workbench).unwrap_or_default();
        tree.insert(entry, Name::new(names::TEXT), name);
        let list = tree.insert(entry, Name::new(names::LIST), New::List);
        let mut stocks = Vec::new();
        for stock in Stock::ALL {
            let Some(name) = settlements.stock_name(stock) else { continue };
            let line = tree.push(list, New::Object);
            tree.insert(line, Name::new(names::TEXT), name);
            tree.insert(line, Name::new(names::VALUE), whole(settlements.stock(workbench, stock)));
            tree.insert(line, Name::new(names::RATING), 0);
            tree.insert(line, Name::new(names::HAS_RAIDERS), has_raiders);
            stocks.push((stock, line));
        }
        tree.insert(entry, Name::new(names::HAS_RAIDERS), has_raiders);
        tree.insert(entry, Name::new(names::RATING), 0);
        let listed = Self { workbench, entry, stocks };
        listed.rate(tree, settlements);
        let marker = settlements.map_marker(workbench).map_or(0, |marker| marker.0);
        tree.insert(entry, Name::new(names::MAP_MARKER), marker);
        listed
    }

    /// Takes over how much there is of something, and says whether the page has a line for that.
    fn count(&self, stock: Stock, tree: &mut Tree, settlements: &impl Settlements) -> bool {
        let line = self.stocks.iter().find(|(listed, _)| *listed == stock);
        if let Some((_, line)) = line {
            rows::set(tree, *line, names::VALUE, whole(settlements.stock(self.workbench, stock)));
        }
        line.is_some()
    }

    /// Takes over how well the settlement does.
    fn rate(&self, tree: &mut Tree, settlements: &impl Settlements) {
        let needs = settlements.needs(self.workbench);
        let happiness = settlements.stock(self.workbench, Stock::Happiness);
        let mut is_well = true;
        for (stock, line) in &self.stocks {
            if let Some(rating) = rating(*stock, &needs, happiness) {
                rows::set(tree, *line, names::RATING, rating);
                is_well &= rating >= 0;
            }
        }
        rows::set(tree, self.entry, names::HAS_RAIDERS, settlements.has_raiders(self.workbench));
        rows::set(tree, self.entry, names::RATING, if is_well { 0 } else { -1 });
    }
}

impl<E: Settlements> Source<E> for Workshops {
    fn group(&self) -> Group {
        Group::Workshops
    }

    fn fill(&mut self, tree: &mut Tree, settlements: &E, _: bool) {
        let workbenches = settlements.workbenches();
        self.listed = workbenches.into_iter().map(|workbench| Listed::new(workbench, tree, settlements)).collect();
    }

    fn update(&mut self, tree: &mut Tree, settlements: &E) {
        for news in settlements.settlement_news() {
            let (News::Stock(workbench, _) | News::Ownership(workbench) | News::Built(workbench)) = *news;
            let Some(listed) = self.listed.iter().find(|listed| listed.workbench == workbench) else { continue };
            match *news {
                News::Ownership(_) => {
                    // Less than a whole does not count here.
                    let is_owned = whole(settlements.ownership(workbench)) != 0;
                    rows::set(tree, listed.entry, names::IS_OWNED, is_owned);
                }
                News::Stock(_, stock) => {
                    if listed.count(stock, tree, settlements) {
                        listed.rate(tree, settlements);
                    }
                }
                News::Built(_) => {
                    for stock in Stock::ALL {
                        listed.count(stock, tree, settlements);
                    }
                    listed.rate(tree, settlements);
                }
            }
        }
    }

    fn clear(&mut self) {
        self.listed.clear();
    }
}

/// Shows [`Group::Workshops`].
#[derive(Clone, Copy, Debug, Default)]
pub struct WorkshopsPage;

impl WorkshopsPage {
    /// Fills the list `WorkshopsList` of `info` with the settlements of the player.
    pub fn write(tree: &Tree, info: &Object, movie: &mut dyn Movie) {
        let movie::Value::Object(list) = movie.member(info, "WorkshopsList") else { return };
        let mut shown = Vec::new();
        for &settlement in tree.items(tree.group(Group::Workshops)) {
            if rows::value(tree, settlement, names::IS_OWNED) != Some(&Value::Bool(true)) {
                continue;
            }
            let mut lines = Vec::new();
            for &line in rows::items(tree, settlement, names::LIST) {
                let members = [names::VALUE, names::TEXT, names::RATING];
                lines.push(rows::create(movie, members.map(|name| (name, rows::shown(tree, line, name)))));
            }
            let members = [names::TEXT, names::MAP_MARKER, names::RATING, names::HAS_RAIDERS];
            let members = members.map(|name| (name, rows::shown(tree, settlement, name)));
            let lines = movie.create_array(&lines);
            shown.push(rows::create(movie, members.into_iter().chain([(names::LIST, lines)])));
        }
        rows::replace(movie, &list, shown);
    }
}

impl<E: Host> Part<E> for WorkshopsPage {
    fn group(&self) -> Group {
        Group::Workshops
    }

    fn show(&mut self, info: &Object, reach: &mut Reach<'_, E>) {
        Self::write(&reach.engine.pipboy().tree, info, reach.movie);
    }
}
