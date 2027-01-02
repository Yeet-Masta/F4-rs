//! Which weapons somebody uses in a fight, and when they take another one.
//!
//! [`Weapons`] knows everything that a fighter could use: each [`Item`] has a score, a range and a place where it is
//! held. Once in a second the fighter compares all of them, twice. What they **want** is best whatever the distance, and
//! what they use **now** is best for where the target is. From both follows at which distance from the target they want to
//! be: [`Weapons::ranges`].
//!
//! Nothing is put into anybody's hands here. Who does that asks [`Weapons::current`] what should be there and
//! [`Weapons::can_equip`] whether it is time for it, and tells [`Weapons::equip`].
//!
//! What has to be known of the fighter comes through [`Wielder`].

mod choose;
mod item;
pub mod magic;
pub mod rating;
mod save;
pub mod slots;
mod stock;
#[cfg(test)]
mod tests;
mod wielder;

use f4_core::{
    formulas::{archery::Bow, combat::Reach},
    settings::settings,
};
use f4_forms::{Any, Link, combat::EquipSlot, equipment::Ammo};
use f4_world::{
    ActorKey,
    time::{Clock, TimeStamp, Timer},
};
use slotmap::SecondaryMap;

pub(in crate::combat) use self::save::{load_object, save_object};
pub use self::{
    choose::Equipment,
    item::{Category, EquipRanges, EquipTimes, Gun, Hand, Item, Kind, OptimalRanges, Shot, Use},
    save::{Holdings, LoadedWeapons},
    wielder::{Appraisal, Body, Price, Purse, Situation, Stack, Wielder},
};
use self::{
    magic::Durations,
    rating::{AttackRates, Rating, UseRanges},
    slots::{Hands, Slots},
};
use super::{controller::KeptKey, formulas::Range, magic::Arms};

/// Something that somebody has, which can differ from others of its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Object {
    /// The form.
    pub form: Link<Any>,
    /// The number of the parts that it has. Things with the same number have the same parts, and nothing else has it as
    /// long as they are there. Nothing stands for no parts of its own.
    pub parts: Option<u64>,
}

impl Object {
    /// Something without parts of its own.
    pub fn plain<T>(form: Link<T>) -> Self {
        Self { form: Link::new(form.id), parts: None }
    }

    /// What decides between two things that are equally good.
    fn rank(self) -> (u32, u64) {
        (self.form.id.0, self.parts.unwrap_or(0))
    }
}

settings! {
    /// How somebody chooses among their weapons.
    pub struct Choosing {
        /// How much better something is that is in their hands already.
        equipped_bonus: f32 = Game("fCombatInventoryEquippedScoreBonus", 0.1),
        /// How much farther away the target may be for that.
        equipped_reach: f32 = Game("fCombatInventoryMaxRangeEquippedBonus", 384.0),
        /// What is left of the score if the target is too far away.
        too_far: f32 = Game("fCombatInventoryMaxRangeScoreMult", 0.1),
        /// How much farther away the target has to be for weapons that are not in their hands yet.
        unequipped_gap: f32 = Game("fCombatInventoryMinRangeUnequippedBonus", 256.0),
        /// What is left of the score if the target is too near.
        too_near: f32 = Game("fCombatInventoryMinRangeScoreMult", 0.1),
        /// Another weapon only counts as one of several if it has at least this part of the score of the others.
        least_part: f32 = Game("fCombatInventoryEquipmentMinScoreMult", 0.1),
        /// The best distance is not less than this, if the weapon allows it.
        least_optimal: f32 = Game("fCombatInventoryOptimalRangeMultMin", 128.0),
        /// The greatest distance that anybody wants.
        most_optimal: f32 = Game("fCombatMaximumOptimalRange", 4096.0),
        /// How far beyond both bodies the best distance is at least.
        body_gap: f32 = Game("fCombatInventoryOptimalRangeCollisionOffset", 1.0),
        /// How far somebody keeps out of the reach of the target.
        target_gap: f32 = Game("fmodifiedTargetAttackRange", 512.0),
        /// How many times its price somebody has to have for the magic that they want.
        wanted_reserve: f32 = Game("fCombatInventoryResourceDesiredRequiredMult", 2.0),
        /// The same for the magic that they use now.
        current_reserve: f32 = Game("fCombatInventoryResourceCurrentRequiredMult", 1.0),
        /// Or else, in so many seconds the price has to come back.
        recovery_time: f32 = Game("fCombatInventoryResourceRegenTime", 3.0),
    }
}

/// All settings about weapons.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rules {
    /// How somebody chooses.
    pub choosing: Choosing,
    /// How good things are.
    pub rating: Rating,
    /// How fast weapons attack.
    pub rates: AttackRates,
    /// How far they can be used.
    pub ranges: UseRanges,
    /// At which distance they work best.
    pub optimal: OptimalRanges,
    /// From which distance on somebody takes them into their hands.
    pub equip_ranges: EquipRanges,
    /// How long they keep them there.
    pub equip_times: EquipTimes,
    /// From which duration on magic is for planning.
    pub durations: Durations,
    /// How fast arrows are.
    pub bow: Bow,
    /// How far arms reach.
    pub arms: Reach,
}

/// At which distances from the target somebody wants to be, and what these follow from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ranges {
    /// The greatest distance from which they can hurt the target, from the middle of one body to that of the other.
    pub max: f32,
    /// The distances at which their weapons work well, in the same way.
    pub optimal: Range,
    /// How far both bodies reach.
    pub extent: f32,
    /// How near both can get.
    pub collision_extent: f32,
    /// The distances that the target will have soon.
    pub target: Range,
    /// How far the weapon reaches that reaches farthest.
    pub farthest: f32,
    /// At which distance that one works best.
    pub farthest_optimal: f32,
    /// How far weapons have to reach.
    pub needed: f32,
    /// The factor for the best distances.
    pub factor: f32,
    /// How far they see.
    pub sight: f32,
}

impl Ranges {
    /// How far the weapons reach, without the bodies.
    pub fn reach(&self) -> f32 {
        self.max - self.extent
    }
}

/// Something in the hands of somebody, and since when.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Equipped {
    /// The item.
    pub item: KeptKey,
    /// When it came there.
    pub since: TimeStamp,
}

/// Everything that a fighter could use, what of it they want, and what they have in their hands.
#[derive(Clone, Debug)]
pub struct Weapons {
    /// All items that are in one of the lists below.
    items: SecondaryMap<KeptKey, Item>,
    /// The items of each [`Category`], the best ones first.
    by_category: [Vec<KeptKey>; 7],
    /// Weapons that need bullets. There is an item for each only if the bullets are there too.
    guns: Vec<Object>,
    /// Bullets.
    ammo: Vec<Link<Any>>,
    /// How many there are of each thing.
    counts: Vec<(Object, u32)>,
    /// What nobody may take out of their hands.
    fixed: Vec<Object>,
    /// The best items for any distance.
    wanted: Equipment,
    /// The best items for where the target is.
    current: Equipment,
    /// What is in their hands.
    equipped: Vec<Equipped>,
    /// Runs until they choose again.
    timer: Timer,
    /// At which distance they want to be.
    ranges: Ranges,
    /// The kinds of things that they cannot use now, a bit for each.
    forbidden: u32,
    /// The places that are healthy.
    healthy: Slots,
    /// The places of what nobody may take out of their hands.
    fixed_slots: Slots,
    /// Whether something changed in what they have.
    is_outdated: bool,
    /// Whether they can walk.
    can_move: bool,
}

/// Seconds between two choices.
const INTERVAL: f32 = 1.0;
/// The length of a timer that is over at once.
const AT_ONCE: f32 = -1.0;

impl Weapons {
    /// Somebody who has not looked yet at what they have.
    pub fn new(rules: &Rules, clock: Clock) -> Self {
        Self {
            items: SecondaryMap::new(),
            by_category: Default::default(),
            guns: Vec::new(),
            ammo: Vec::new(),
            counts: Vec::new(),
            fixed: Vec::new(),
            wanted: Equipment::new(rules),
            current: Equipment::new(rules),
            equipped: Vec::new(),
            timer: Timer::start(INTERVAL, clock),
            ranges: Ranges::default(),
            forbidden: 0,
            healthy: Slots::empty(),
            fixed_slots: Slots::empty(),
            is_outdated: false,
            can_move: false,
        }
    }

    /// Looks at everything that somebody has, and chooses. This is for the beginning of a fight.
    ///
    /// The caller then works out anew how much damage they do in a second.
    pub fn prepare(&mut self, wielder: &mut impl Wielder, rules: &Rules) {
        self.wanted = Equipment::new(rules);
        self.current = Equipment::new(rules);
        self.equipped.clear();
        self.by_category.iter_mut().for_each(Vec::clear);
        self.add_all(wielder, rules);
        self.choose(wielder, rules);
        self.tidy(wielder);
    }

    /// Chooses anew, if it is time for it.
    pub fn update(&mut self, wielder: &mut impl Wielder, rules: &Rules, clock: Clock) {
        if std::mem::take(&mut self.is_outdated) {
            self.take_stock(wielder, rules);
            self.choose_soon(clock);
        }
        if self.timer.is_over(clock) {
            self.rate_all(wielder, rules);
            self.check_hands(wielder);
            self.choose(wielder, rules);
            self.timer = Timer::start(INTERVAL, clock);
        }
        self.tidy(wielder);
    }

    /// Lets them choose in the next [`update`](Self::update).
    pub fn choose_soon(&mut self, clock: Clock) {
        let [start, _] = self.timer.saved(clock);
        self.timer = Timer::from_saved([start, AT_ONCE], clock);
    }

    /// Lets them look again at what they have in the next [`update`](Self::update), as something in it changed or as
    /// they fight in another way.
    pub fn take_stock_soon(&mut self) {
        self.is_outdated = true;
    }

    /// Lets them forget what is in their hands, and choose in the next [`update`](Self::update).
    pub fn start_over(&mut self, rules: &Rules, clock: Clock) {
        self.current = Equipment::new(rules);
        self.equipped.clear();
        self.choose_soon(clock);
    }

    /// An item.
    pub fn item(&self, key: KeptKey) -> Option<&Item> {
        self.items.get(key)
    }

    /// The items of a category, the best ones first.
    pub fn of_category(&self, category: Category) -> &[KeptKey] {
        &self.by_category[category as usize]
    }

    /// The best items for any distance.
    pub fn wanted(&self) -> &Equipment {
        &self.wanted
    }

    /// The best items for where the target is.
    pub fn current(&self) -> &Equipment {
        &self.current
    }

    /// What is in their hands.
    pub fn equipped(&self) -> &[Equipped] {
        &self.equipped
    }

    /// At which distance they want to be.
    pub fn ranges(&self) -> &Ranges {
        &self.ranges
    }

    /// What the use of magic looks at.
    pub fn arms(&self, wielder: &impl Wielder) -> Arms {
        let best = self.of_category(Category::Offensive).first();
        Arms {
            nearest: self.ranges.target.min,
            farthest: self.ranges.farthest,
            best: best.map(|&key| self.items[key].kind()),
            best_score: self.best_score(Category::Offensive, wielder),
        }
    }

    /// The item of a set that takes one of some places.
    pub fn in_slots(&self, equipment: &Equipment, slots: Slots) -> Option<KeptKey> {
        if !equipment.slots.intersects(slots) {
            return None;
        }
        let takes = |key| self.items.get(key).is_some_and(|item| item.place.used.intersects(slots));
        equipment.items.iter().copied().find(|&key| takes(key))
    }

    /// Whether an item is in their hands.
    pub fn is_equipped(&self, item: KeptKey) -> bool {
        self.equipped.iter().any(|equipped| equipped.item == item)
    }

    /// Whether something is in their hands, as whatever item.
    pub fn holds(&self, object: Object) -> bool {
        self.equipped.iter().any(|equipped| self.items[equipped.item].object == Some(object))
    }

    /// Whether they have something for a fight, also if it is a gun without bullets, or bullets without a gun.
    pub fn has(&self, object: Object) -> bool {
        self.find(object).is_some()
            || self.guns.contains(&object)
            || object.parts.is_none() && self.ammo.contains(&object.form)
    }

    /// Whether they may put an item into a place now, or take out what is there. Without an item, `place` says where.
    pub fn can_equip(
        &self,
        item: Option<KeptKey>,
        place: usize,
        wielder: &impl Wielder,
        rules: &Rules,
        clock: Clock,
    ) -> bool {
        if !wielder.can_change_weapons() {
            return false;
        }
        let slots = self.places_for(item, place);
        let others = self.equipped.iter().take_while(|equipped| Some(equipped.item) != item);
        !wielder.has_drawn()
            || !others.filter(|equipped| self.items[equipped.item].place.used.intersects(slots)).any(|equipped| {
                let other = &self.items[equipped.item];
                let is_new = equipped.since.elapsed(clock) < rules.equip_times.of(other.kind());
                (is_new || other.is_busy(wielder)) && self.is_allowed(other) && self.reaches(other, rules)
            })
    }

    /// Notes that an item is in their hands now, or nothing in one place. What was there is laid down.
    pub fn equip(&mut self, item: Option<KeptKey>, place: usize, wielder: &mut impl Wielder, clock: Clock) {
        if item.is_some_and(|item| self.is_equipped(item)) {
            return;
        }
        let slots = self.places_for(item, place);
        let Self { items, equipped, .. } = self;
        equipped.retain(|equipped| {
            let other = &items[equipped.item];
            let stays = !other.place.used.intersects(slots);
            if !stays {
                wielder.lay_down(other);
            }
            stays
        });
        if let Some(item) = item.filter(|item| self.items.contains_key(*item)) {
            self.equipped.push(Equipped { item, since: TimeStamp::now(clock) });
        }
    }

    /// Whether everything in their hands was there long enough, and is still what they should hold.
    pub fn can_change(&self, rules: &Rules, clock: Clock) -> bool {
        self.equipped.iter().all(|equipped| {
            let item = &self.items[equipped.item];
            rules.equip_times.of(item.kind()) <= equipped.since.elapsed(clock)
                && self.in_slots(&self.current, item.place.used) == Some(equipped.item)
        })
    }

    /// Whether they could hold something, such as a weapon that lies around: one of its slots has to be healthy.
    pub fn could_hold(&self, object: Object, wielder: &impl Wielder) -> bool {
        let Some(slot) = wielder.slot_of(object) else { return false };
        let hands = hands(wielder);
        f4_forms::body::slots::choices(slot, wielder.forms()).into_iter().any(|slot| {
            let place = hands.place(slot);
            !place.used.is_empty() && hands.can_hold(&place, self.healthy)
        })
    }

    /// The best item of a category that they can use now.
    pub fn strongest(&self, category: Category, wielder: &impl Wielder) -> Option<&Item> {
        let hands = hands(wielder);
        let mut items = self.of_category(category).iter().map(|&key| &self.items[key]);
        items.find(|item| self.is_usable(item, &hands))
    }

    /// The score of the best item of a category, or 0.
    pub fn best_score(&self, category: Category, wielder: &impl Wielder) -> f32 {
        self.strongest(category, wielder).map_or(0.0, |item| item.score)
    }

    /// How much the best weapon or spell hurts a target in a second, or 0.
    pub fn damage_per_second(&self, target: Option<ActorKey>, wielder: &impl Wielder) -> f32 {
        let item = self.strongest(Category::Offensive, wielder);
        item.and_then(|item| Some(wielder.damage_per_second(item.object?, item.ammo(), target))).unwrap_or(0.0)
    }

    /// How good something would be that they do not have, such as a weapon that lies around.
    pub fn score_of(object: Object, ammo: Option<Link<Ammo>>, wielder: &impl Wielder, rules: &Rules) -> f32 {
        stock::score_of(object, ammo, wielder, rules)
    }

    /// How many places they have for weapons. Before they looked, one counts.
    pub fn place_count(wielder: Option<&impl Wielder>) -> usize {
        wielder.map_or(1, |wielder| wielder.slots().len())
    }

    /// The slot of a place.
    pub fn slot_at(place: usize, wielder: &impl Wielder) -> Option<Link<EquipSlot>> {
        wielder.slots().get(place).copied()
    }

    fn places_for(&self, item: Option<KeptKey>, place: usize) -> Slots {
        item.and_then(|item| self.items.get(item)).map_or(Slots::at(place), |item| item.place.used)
    }

    /// The first item that is an object.
    fn find(&self, object: Object) -> Option<KeptKey> {
        self.by_category.iter().flatten().copied().find(|&key| self.items[key].object == Some(object))
    }

    /// Takes out of their hands what is not there any more, as somebody else changed it.
    fn check_hands(&mut self, wielder: &mut impl Wielder) {
        let unarmed = wielder.unarmed();
        let Self { items, equipped, .. } = self;
        equipped.retain(|equipped| {
            let item = &items[equipped.item];
            let Some(object) = item.object.filter(|object| wielder.slot_of(*object).is_some()) else { return true };
            // Bare hands are empty.
            let expected = (object != unarmed).then_some(object.form);
            let held = item.place.slot.and_then(|slot| wielder.held_in(slot)).map(|held| held.form);
            let stays = expected == held;
            if !stays {
                wielder.lay_down(item);
            }
            stays
        });
    }

    /// Forgets the items that are in no list.
    /// Forgets everything, as the fight is over.
    pub fn end(self, wielder: &mut impl Wielder) {
        self.items.keys().for_each(|key| wielder.drop_key(key));
    }

    fn tidy(&mut self, wielder: &mut impl Wielder) {
        let Self { items, by_category, wanted, current, equipped, .. } = self;
        let equipped = equipped.iter().map(|equipped| equipped.item);
        let used: Vec<_> =
            by_category.iter().flatten().chain(&wanted.items).chain(&current.items).copied().chain(equipped).collect();
        items.retain(|key, _| {
            let is_used = used.contains(&key);
            if !is_used {
                wielder.drop_key(key);
            }
            is_used
        });
    }
}

/// The places of somebody.
fn hands(wielder: &impl Wielder) -> Hands<'_> {
    Hands { slots: wielder.slots(), optional: wielder.optional_slots(), forms: wielder.forms() }
}
