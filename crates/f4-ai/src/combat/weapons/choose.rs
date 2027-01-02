//! Choosing among everything that somebody could use: which items they want, and which ones suit the distance now.

use f4_forms::{Link, actor_value::ActorValue};

use super::{
    Body, Category, Item, Kind, Object, Purse, Ranges, Rules, Situation, Use, Weapons, Wielder, hands,
    slots::{Hands, Slots},
};
use crate::combat::{controller::KeptKey, formulas::Range};

/// Items that can be used together.
#[derive(Clone, Debug, PartialEq)]
pub struct Equipment {
    /// The items, the most important one first.
    pub items: Vec<KeptKey>,
    /// How good those are together that hurt others.
    pub score: f32,
    /// How far all of those reach.
    pub max_range: f32,
    /// At which distance all of those work well.
    pub optimal_range: f32,
    /// Weapons have to reach at least as far to be one of several.
    pub least_range: f32,
    /// The places that are taken.
    pub slots: Slots,
}

/// The order in which somebody fills their hands, and whether they take as many things of a category as they can hold.
const ORDER: [(Category, bool); 9] = [
    (Category::Restore, false),
    (Category::Buff, false),
    (Category::Tactical, false),
    (Category::Offensive, false),
    (Category::Defensive, false),
    (Category::Support, false),
    (Category::Offensive, true),
    (Category::Misc, true),
    (Category::Defensive, true),
];

impl Equipment {
    /// Nothing yet.
    pub(super) fn new(rules: &Rules) -> Self {
        let most = rules.ranges.most;
        Self {
            items: Vec::new(),
            score: 0.0,
            max_range: most,
            optimal_range: most,
            least_range: 0.0,
            slots: Slots::empty(),
        }
    }

    /// Adds an item, if its places are free.
    fn add(&mut self, key: KeptKey, item: &Item, rules: &Rules) {
        if self.slots.intersects(item.place.used) {
            return;
        }
        self.slots |= item.place.used;
        self.items.push(key);
        let range = item.max_range();
        let is_weak = item.score <= self.score * rules.choosing.least_part;
        if item.category != Category::Offensive || is_weak || range < self.least_range {
            return;
        }
        self.score += item.score;
        if range > 0.0 {
            self.max_range = self.max_range.min(range);
            self.optimal_range = self.optimal_range.min(item.optimal_range(&rules.optimal));
        }
    }

    /// Whether an item goes with the others, although it may not reach as far.
    fn suits(&self, item: &Item, rules: &Rules) -> bool {
        let range = item.max_range();
        if range <= 0.0 || self.score <= 0.0 || range >= self.optimal_range {
            return true;
        }
        range >= self.least_range
            && item.category == Category::Offensive
            && self.score * rules.choosing.least_part <= item.score
    }
}

/// What somebody can spend on magic, while they choose.
struct Budget {
    accounts: Vec<Account>,
    /// How many times a price has to be there.
    reserve: f32,
}

struct Account {
    /// Nothing for the charge of something that they do not hold yet.
    value: Option<Link<ActorValue>>,
    full: f32,
    left: f32,
    recovery: f32,
}

/// How carefully somebody spends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Spending {
    /// Only if enough is left after that, or comes back soon.
    Careful,
    /// Whatever it costs, but only once.
    Once,
}

impl Budget {
    fn new(reserve: f32) -> Self {
        Self { accounts: Vec::new(), reserve }
    }

    /// Takes the price of an item, if it is there. Most items cost nothing.
    fn pay(
        &mut self,
        key: KeptKey,
        spending: Spending,
        weapons: &Weapons,
        wielder: &impl Wielder,
        rules: &Rules,
    ) -> bool {
        let item = &weapons.items[key];
        let Use::Magic(magic) = &item.usage else { return true };
        let Some(price) = wielder.price(item).filter(|_| magic.cost > 0.0) else { return true };
        let reserve = self.reserve;
        let account = self.account(price.from, key, weapons, wielder);
        let can_pay = match spending {
            Spending::Once => account.left == account.full,
            Spending::Careful => {
                price.amount * reserve < account.left || price.amount < rules.choosing.recovery_time * account.recovery
            }
        };
        if can_pay {
            account.left -= price.amount;
        }
        can_pay
    }

    fn account(&mut self, purse: Purse, key: KeptKey, weapons: &Weapons, wielder: &impl Wielder) -> &mut Account {
        let value = match purse {
            Purse::Charge(value) if !weapons.is_equipped(key) => {
                // What they do not hold has its full charge, unless it is the only one and in the other hand.
                let object = weapons.items[key].object;
                let is_only_one =
                    object.is_some_and(|object| weapons.count(object) == Some(1) && weapons.holds(object));
                let full = if is_only_one { wielder.charge_in_other_hand(value) } else { f32::MAX };
                return self.open(Account { value: None, full, left: full, recovery: 0.0 });
            }
            Purse::Charge(value) | Purse::Value(value) => value,
        };
        match self.accounts.iter().position(|account| account.value == Some(value)) {
            Some(place) => &mut self.accounts[place],
            None => {
                let (full, recovery) = (wielder.value(value), wielder.recovery(value));
                self.open(Account { value: Some(value), full, left: full, recovery })
            }
        }
    }

    fn open(&mut self, account: Account) -> &mut Account {
        self.accounts.push_mut(account)
    }
}

/// Which of both sets is filled.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Goal {
    /// The best for any distance.
    Wanted,
    /// The best for now.
    Current,
}

/// Where something with a `range` belongs in a list that is sorted by it.
///
/// Which one counts of several with the same range depends on it, so the place is looked for as in the original.
fn place_by_range(sorted: &[(f32, KeptKey)], range: f32) -> usize {
    let (mut start, mut end) = (0, sorted.len());
    while start < end {
        let middle = start + (end - 1 - start) / 2;
        let (other, _) = sorted[middle];
        if range > other {
            start = middle + 1;
        } else if other > range {
            end = middle;
        } else {
            return middle;
        }
    }
    start
}

impl Weapons {
    /// Chooses what they want and what they use now, and works out at which distance they want to be.
    pub(super) fn choose(&mut self, wielder: &mut impl Wielder, rules: &Rules) {
        let situation = wielder.situation();
        self.forbidden = self.forbidden_kinds(situation.body);
        self.healthy = situation.lost.complement();
        self.fixed_slots = self
            .fixed
            .iter()
            .filter_map(|&object| self.find(object))
            .fold(Slots::empty(), |slots, key| slots | self.items[key].place.used);
        self.can_move = situation.can_move;
        self.ranges = Ranges {
            extent: situation.extent,
            collision_extent: situation.collision_extent,
            target: situation.distance,
            needed: situation.needed_range.max(situation.collision_extent),
            factor: situation.range_factor,
            sight: situation.sight.max(situation.collision_extent),
            ..self.ranges
        };
        let farthest = self.farthest(wielder, rules);
        self.ranges.farthest = farthest.map_or(0.0, |key| self.items[key].max_range());
        self.ranges.farthest_optimal = farthest.map_or(0.0, |key| self.optimal_for_body(&self.items[key], rules));

        let target_range = situation.target_range + rules.choosing.target_gap;
        // Somebody whom the target can hurt already may as well use what does not reach far.
        let is_close = target_range > situation.distance.min;
        self.wanted = Equipment::new(rules);
        self.current = Equipment::new(rules);
        self.current.least_range = if is_close { 0.0 } else { target_range };
        self.keep_fixed(wielder, rules);
        self.fill(Goal::Wanted, wielder, rules);
        self.fill(Goal::Current, wielder, rules);
        self.find_ranges(is_close, &situation, rules);
    }

    /// What somebody cannot use, a bit for each [`Kind`].
    fn forbidden_kinds(&self, body: Body) -> u32 {
        let bits = |kinds: &[Kind]| kinds.iter().fold(0, |bits, kind| bits | 1 << *kind as u32);
        match body {
            Body::Able => 0,
            Body::Dead => u32::MAX,
            Body::KnockedDown => bits(&[Kind::Melee, Kind::Block]),
            // Whoever can strike does not give themselves away with anything louder.
            Body::Invisible => {
                let best = self.of_category(Category::Offensive).first().map(|&key| self.items[key].kind());
                if best == Some(Kind::Melee) {
                    bits(&[Kind::Ranged, Kind::Spell, Kind::Staff, Kind::Potion, Kind::Scroll])
                } else {
                    0
                }
            }
        }
    }

    /// Whether somebody can use such a thing now.
    pub(super) fn is_allowed(&self, item: &Item) -> bool {
        self.forbidden & 1 << item.kind() as u32 == 0
    }

    /// Whether an item is good for anything now: it has a score, and its place is healthy and not taken for good by
    /// something else.
    pub(super) fn is_usable(&self, item: &Item, hands: &Hands<'_>) -> bool {
        item.score > 0.0
            && item.fits(hands, self.healthy)
            && (!item.place.used.intersects(self.fixed_slots)
                || item.object.is_some_and(|object| self.fixed.contains(&object)))
    }

    /// Whether an item reaches as far as it has to. One without a range does.
    pub(super) fn reaches(&self, item: &Item, rules: &Rules) -> bool {
        let range = item.max_range();
        let range = if range > 0.0 {
            // Who wants to strike and can walk goes near enough for the weapon to work well.
            let is_near = range < rules.rating.ranged_distance && self.can_move;
            self.ranges.extent + if is_near { self.optimal_for_body(item, rules) } else { range }
        } else {
            f32::MAX
        };
        range > self.ranges.needed
    }

    /// At which distance an item works best, without the bodies, for somebody who cannot go through the target.
    fn optimal_for_body(&self, item: &Item, rules: &Rules) -> f32 {
        let optimal = self.scaled_optimal(item.optimal_range(&rules.optimal), rules);
        let gap = (self.ranges.collision_extent - self.ranges.extent) + rules.choosing.body_gap;
        if optimal > 0.0 && optimal < gap {
            let max = item.max_range();
            if gap >= max { max } else { gap }
        } else {
            optimal
        }
    }

    /// The best distance for somebody who likes it nearer or farther away.
    fn scaled_optimal(&self, optimal: f32, rules: &Rules) -> f32 {
        let least = optimal.min(rules.choosing.least_optimal);
        let scaled = optimal * self.ranges.factor;
        if scaled > least { scaled } else { least }
    }

    /// The item to hurt others with that reaches farthest, of those that they can use and pay for now.
    fn farthest(&self, wielder: &impl Wielder, rules: &Rules) -> Option<KeptKey> {
        let hands = hands(wielder);
        let mut by_range: Vec<(f32, KeptKey)> = Vec::new();
        for &key in self.of_category(Category::Offensive) {
            let item = &self.items[key];
            let range = item.max_range();
            if self.is_usable(item, &hands) && range > 0.0 {
                by_range.insert(place_by_range(&by_range, range), (range, key));
            }
        }
        let mut budget = Budget::new(rules.choosing.current_reserve);
        let mut farthest_first = by_range.into_iter().rev().map(|(_, key)| key);
        farthest_first.find(|&key| {
            self.is_called_for(key, wielder, &hands) && budget.pay(key, Spending::Careful, self, wielder, rules)
        })
    }

    fn is_called_for(&self, key: KeptKey, wielder: &impl Wielder, hands: &Hands<'_>) -> bool {
        let main = wielder.main_slot().map_or(Slots::empty(), |slot| hands.place(slot).used);
        let chosen = self.in_slots(&self.current, main).map(|key| &self.items[key]);
        self.items[key].is_called_for(chosen, || self.arms(wielder), wielder)
    }

    /// Puts into both sets what nobody may take out of their hands.
    fn keep_fixed(&mut self, wielder: &mut impl Wielder, rules: &Rules) {
        for &object in &self.fixed {
            if let Some(key) = self.find(object) {
                let item = &self.items[key];
                self.wanted.add(key, item, rules);
                self.current.add(key, item, rules);
            } else if self.guns.contains(&object) {
                // A gun without bullets is of no use, so they may take something else.
                wielder.unlock(object.form);
            }
        }
    }

    /// Fills one of both sets.
    fn fill(&mut self, goal: Goal, wielder: &impl Wielder, rules: &Rules) {
        let hands = hands(wielder);
        let reserve = match goal {
            Goal::Wanted => rules.choosing.wanted_reserve,
            Goal::Current => rules.choosing.current_reserve,
        };
        let mut budget = Budget::new(reserve);
        let mut counts = self.counts.clone();
        let mut ranked = self.by_category.each_ref().map(|items| self.rank(items, goal, &hands, rules));
        let [mut too_short, mut too_dear] = [Vec::new(), Vec::new()];
        for (category, takes_several) in ORDER {
            while let Some(key) = ranked[category as usize].pop() {
                if !self.is_free(goal, key, &counts) {
                    continue;
                }
                if !self.set(goal).suits(&self.items[key], rules) {
                    too_short.push(key);
                } else if !self.is_called_for(key, wielder, &hands) {
                    // It can be time for it again in the next second.
                } else if budget.pay(key, Spending::Careful, self, wielder, rules) {
                    self.take(goal, key, &mut counts, rules);
                    if !takes_several {
                        break;
                    }
                } else {
                    too_dear.push(key);
                }
            }
        }
        // Whatever is left may have what was not good enough before.
        for key in too_short {
            if self.is_free(goal, key, &counts) && self.is_called_for(key, wielder, &hands) {
                if budget.pay(key, Spending::Careful, self, wielder, rules) {
                    self.take(goal, key, &mut counts, rules);
                } else {
                    too_dear.push(key);
                }
            }
        }
        for key in too_dear {
            if self.is_free(goal, key, &counts) && budget.pay(key, Spending::Once, self, wielder, rules) {
                self.take(goal, key, &mut counts, rules);
            }
        }
    }

    fn set(&self, goal: Goal) -> &Equipment {
        match goal {
            Goal::Wanted => &self.wanted,
            Goal::Current => &self.current,
        }
    }

    /// Whether the places of an item are free, and there is one left of it.
    fn is_free(&self, goal: Goal, key: KeptKey, counts: &[(Object, u32)]) -> bool {
        let item = &self.items[key];
        let count = counts.iter().find(|(object, _)| Some(*object) == item.object);
        !self.set(goal).slots.intersects(item.place.used) && count.is_none_or(|&(_, count)| count != 0)
    }

    fn take(&mut self, goal: Goal, key: KeptKey, counts: &mut [(Object, u32)], rules: &Rules) {
        let item = &self.items[key];
        let set = match goal {
            Goal::Wanted => &mut self.wanted,
            Goal::Current => &mut self.current,
        };
        set.add(key, item, rules);
        if let Some((_, count)) = counts.iter_mut().find(|(object, _)| Some(*object) == item.object) {
            *count = count.wrapping_sub(1);
        }
    }

    /// The items that count for a goal, the best one last.
    fn rank(&self, items: &[KeptKey], goal: Goal, hands: &Hands<'_>, rules: &Rules) -> Vec<KeptKey> {
        /// Of two that are equally good, the one counts that stands first.
        const STEP: f32 = 0.0001;

        let scores = items.iter().enumerate().filter_map(|(place, &key)| {
            let score = self.score_for(goal, key, hands, rules)?;
            (score > 0.0).then_some((score - place as f32 * STEP, key))
        });
        let mut ranked: Vec<_> = scores.collect();
        ranked.reverse();
        ranked.sort_by(|(score, _), (other, _)| score.total_cmp(other));
        ranked.into_iter().map(|(_, key)| key).collect()
    }

    /// How good an item is for a goal. Nothing if they cannot use it.
    fn score_for(&self, goal: Goal, key: KeptKey, hands: &Hands<'_>, rules: &Rules) -> Option<f32> {
        let item = &self.items[key];
        if !self.is_usable(item, hands) || !self.is_allowed(item) || !self.reaches(item, rules) {
            return None;
        }
        let choosing = &rules.choosing;
        // Somebody with empty hands takes anything equally fast.
        let is_ready = self.equipped.is_empty() || self.is_equipped(key);
        let bonus = if is_ready { choosing.equipped_bonus } else { 0.0 };
        let fit = match goal {
            Goal::Wanted => 1.0,
            Goal::Current => self.fit_for_distance(item, is_ready, rules),
        };
        Some(item.score * fit + bonus)
    }

    /// What is left of the score of an item at the distance of the target.
    fn fit_for_distance(&self, item: &Item, is_ready: bool, rules: &Rules) -> f32 {
        let choosing = &rules.choosing;
        let Range { min: nearest, max: farthest } = self.ranges.target;
        let reach = item.equip_range(&rules.equip_ranges) + self.ranges.extent;
        if nearest > (if is_ready { choosing.equipped_reach } else { 0.0 }) + reach {
            return choosing.too_far * reach / nearest;
        }
        let min = item.min_range();
        let gap = if is_ready { 0.0 } else { choosing.unequipped_gap };
        if min > 0.0 && gap + self.ranges.extent + min > farthest { choosing.too_near } else { 1.0 }
    }

    /// Works out at which distance they want to be: as near as what they want asks for if that is much better, and
    /// otherwise as what they use now does.
    fn find_ranges(&mut self, is_close: bool, situation: &Situation, rules: &Rules) {
        let (wanted, current) = (&self.wanted, &self.current);
        if wanted.items.is_empty() && current.items.is_empty() {
            return;
        }
        let extent = self.ranges.extent;
        let least = self.ranges.collision_extent + rules.choosing.body_gap;
        let most = rules.choosing.most_optimal;
        let optimal = |set: &Equipment| {
            let optimal = extent + self.scaled_optimal(set.optimal_range, rules);
            if optimal > most {
                most
            } else if optimal >= least {
                optimal
            } else {
                least
            }
        };
        let [mut min, mut max] = [optimal(wanted), optimal(current)];
        let [wanted_max, current_max] = [wanted, current].map(|set| extent + set.max_range);
        let mut range = current_max;
        if current_max > wanted_max && (is_close || wanted.score > current.score * situation.range_preference) {
            range = wanted_max;
            max = min;
        }
        if max < min {
            (min, max) = (max, min);
        }
        self.ranges.max = range;
        self.ranges.optimal = Range { min, max };
    }
}
