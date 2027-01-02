//! Which parts an object gets by chance.

use f4_core::{random::Random, settings::settings};

use super::{Assembly, Attached, Buildable, is_collection, labels, point_of, points};
use crate::{
    Form, Link,
    draw::{Conditions, Draw},
    keyword::{Keyword, KeywordKind},
    part::Part,
    template::{Attachment, Template},
};

settings! {
    /// Numbers for the parts that objects get by chance.
    pub struct PartSettings {
        /// How likely a part is if nothing says anything about its keywords, in percent.
        default_chance: i32 = Game("iDefaultObjectModKeywordChance", 50),
        /// How many levels there are until parts are better again.
        levels_per_tier: i32 = Game("iLootJoyLevelsPerTier", 5),
        /// How many more levels there are for each time that parts are better.
        more_levels_per_tier: i32 = Game("iLootJoyLvlsPerTierScaledOffset", 0),
        /// How good parts are at most.
        max_rank: i32 = Game("iLootJoyMaxRankDefault", 4),
        /// Among how many of the best ranks the dice choose.
        ranks: i32 = Game("iLootJoyStandardTiersAllowedBelow", 10),
        /// Among how many of the best ranks the dice choose for special loot.
        special_ranks: i32 = Game("iLootJoyEpicTiersAllowedBelow", 0),
        /// By how many levels parts of special loot may be below the best ones.
        special_level_range: i32 = Game("iLootJoyEpicCollectionLevelsAllowedBelow", 5),
    }
}

/// Which templates an object can be made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// Only those that are the default.
    Default,
    /// Those that fit to the conditions, or the default ones if none does.
    Fitting,
}

/// Puts objects together from parts that the dice choose.
#[derive(Clone, Copy, Debug)]
pub struct Assembler<'a> {
    /// What the results of leveled lists depend on, and those of parts as well.
    pub draw: &'a Draw<'a>,
    /// The settings.
    pub settings: PartSettings,
}

impl Assembler<'_> {
    /// Chooses a template for an object and then its parts. Gives nothing if it has no templates.
    pub fn choose(
        &self,
        object: Buildable<'_>,
        conditions: &Conditions,
        wanted: Wanted,
        random: &mut Random,
    ) -> Option<Assembly> {
        let template = self.template(object, conditions, wanted, random)?;
        Some(self.assemble(object, template, conditions.clone(), random))
    }

    /// Chooses a template for an object, and gives its place among those of the form.
    fn template(
        &self,
        object: Buildable<'_>,
        conditions: &Conditions,
        wanted: Wanted,
        random: &mut Random,
    ) -> Option<u16> {
        if object.templates.is_empty() {
            return None;
        }
        let templates = (0..=u16::MAX).zip(object.templates);
        let (default, mut fitting): (Vec<_>, Vec<_>) = templates.partition(|(_, template)| template.is_default);
        fitting.retain(|(place, _)| wanted == Wanted::Fitting && self.fits(object, *place, conditions));
        let choices = if fitting.is_empty() { default } else { fitting };
        let choice = random.below(choices.len() as u32);
        Some(choices.get(choice as usize).map_or(0, |(place, _)| *place))
    }

    /// Whether the conditions allow a template.
    fn fits(&self, object: Buildable<'_>, template: u16, conditions: &Conditions) -> bool {
        let mut labels = object.lineage(template).flat_map(|template| template.keywords.iter().flatten());
        let has = |label| object.lineage(template).any(|template| template.keywords.contains(&Some(label)));
        // The original only keeps the lowest byte.
        let level = conditions.level as u8;
        let [least, highest] = levels(object, template);
        labels.all(|&label| !self.is_ruled_out(label, conditions))
            && conditions.keywords.iter().all(|&(label, chance)| chance < SURE || has(label))
            && (level == 0 || (level >= least && (highest == 0 || level <= highest)))
    }

    /// Whether a label forbids what has it, since it has to be named and is not.
    fn is_ruled_out(&self, label: Link<Keyword>, conditions: &Conditions) -> bool {
        let Draw { forms, settings, .. } = self.draw;
        forms.get(label).is_some_and(|label| label.flags & Keyword::IS_RESTRICTED != 0)
            && conditions.chance_of(label, forms, settings) == 0
    }

    /// Chooses the parts for a template. If parts come with each other without an end, there are none.
    pub fn assemble(
        &self,
        object: Buildable<'_>,
        template: u16,
        mut conditions: Conditions,
        random: &mut Random,
    ) -> Assembly {
        let range = levels(object, template);
        if conditions.level == 0 && range != [0; 2] {
            let [least, highest] = range.map(u32::from);
            // This is above the middle, and often above the highest level, but so it is in the original.
            conditions.level = least + (least + highest) / 2;
        }
        let first = |number: fn(&Template) -> u8| object.lineage(template).map(number).find(|number| *number != 0);
        let tiers = Tiers {
            start: first(|template| template.tier_start_level).unwrap_or(0),
            levels: first(|template| template.levels_per_tier),
        };
        let mut collecting = Collecting {
            assembler: self,
            conditions: &conditions,
            random,
            found: Vec::new(),
            points: Vec::new(),
            used: Vec::new(),
            depth: 0,
        };
        collecting.add_points(object.attach_points);
        let mut attachments = object.lineage(template).flat_map(|template| &template.modifications.attachments);
        if attachments.try_for_each(|attachment| collecting.collect(attachment, None, None)).is_err() {
            collecting.found.clear();
        }
        collecting.remove_loose();
        let found = collecting.found;
        Assembly { template: Some(template), parts: self.ranked(&found, &conditions, tiers, random) }
    }

    /// How good a part is that is there as a loose item, from 1. `level` is that of the place or of a leveled list.
    pub fn loose_rank(&self, part: &Form<Part>, level: u32, random: &mut Random) -> u8 {
        self.rank(part, level, Tiers::default(), false, random)
    }

    /// Gives the parts their ranks and their places.
    fn ranked(&self, found: &[Found<'_>], conditions: &Conditions, tiers: Tiers, random: &mut Random) -> Vec<Attached> {
        let Draw { forms, settings, special_keyword, .. } = self.draw;
        let is_special = special_keyword.is_some_and(|keyword| conditions.chance_of(keyword, forms, settings) != 0);
        // What was chosen from a collection is where the collection is.
        let mut of_collection = None;
        let parts = found.iter().map(|&Found { part, index, is_exclusive }| {
            let attached = Attached {
                part: Link::new(part.id),
                index: of_collection.unwrap_or(index),
                rank: self.rank(part, conditions.level, tiers, is_special, random),
                is_disabled: false,
            };
            of_collection = of_collection.or(Some(index)).filter(|_| is_exclusive && is_collection(part));
            attached
        });
        parts.collect()
    }

    /// How good a part is, from 1.
    fn rank(&self, part: &Form<Part>, level: u32, tiers: Tiers, is_special: bool, random: &mut Random) -> u8 {
        let start = u32::from(tiers.start);
        if is_collection(part) || level < start {
            return 1;
        }
        let PartSettings { levels_per_tier, more_levels_per_tier, max_rank, ranks, special_ranks, .. } = self.settings;
        let or_usual = |own: u8, usual: i32| if own == 0 { usual as u8 } else { own };
        let levels_per_tier = tiers.levels.map_or(levels_per_tier.cast_unsigned(), u32::from);
        let more_levels = or_usual(part.data.more_levels_per_tier, more_levels_per_tier);
        // The first level of a rank. As in the original, large numbers wrap around.
        let first_level = |rank: u8| {
            let steps = u32::from(rank.saturating_sub(1));
            let more = (1..steps).fold(0_u32, |sum, step| sum.wrapping_add(u32::from(more_levels) * step));
            levels_per_tier.wrapping_mul(steps).wrapping_add(more)
        };
        let mut best = or_usual(part.data.max_rank, max_rank);
        while best > 0 && first_level(best) > level - start {
            best -= 1;
        }
        let best = best.max(1);
        // The original only keeps the lowest byte.
        let choices = (if is_special { special_ranks } else { ranks } as u8).min(best);
        if choices == 0 {
            return 1;
        }
        // The dice give a place that counts from 0.
        random.integer_between((best - choices).into(), best.into()) as u8 + 1
    }
}

/// A chance that the dice need not decide, in percent.
const SURE: u32 = 100;

/// The least and the highest level of people who have a template. 0 if there is no limit.
fn levels(object: Buildable<'_>, template: u16) -> [u8; 2] {
    [0, 1]
        .map(|end| object.lineage(template).map(|template| template.levels[end]).find(|level| *level != 0).unwrap_or(0))
}

/// At which levels parts are better.
#[derive(Clone, Copy, Debug, Default)]
struct Tiers {
    /// The level at which better parts begin.
    start: u8,
    /// How many levels there are until parts are better again, if not as usual.
    levels: Option<u8>,
}

/// A part that was chosen.
#[derive(Clone, Copy, Debug)]
struct Found<'a> {
    part: &'a Form<Part>,
    index: u8,
    is_exclusive: bool,
}

/// The state while parts are chosen.
#[derive(Debug)]
struct Collecting<'c, 'a> {
    assembler: &'c Assembler<'a>,
    conditions: &'c Conditions,
    random: &'c mut Random,
    found: Vec<Found<'a>>,
    /// The labels of all places for parts.
    points: Vec<Link<Keyword>>,
    /// The labels and indexes of the places that are taken.
    used: Vec<(Link<Keyword>, u8)>,
    /// How many parts it is in the middle of, each of which comes with the next one.
    depth: usize,
}

/// Parts come with parts without an end, where the original crashes.
#[derive(Debug)]
struct Endless;

impl<'a> Collecting<'_, 'a> {
    fn add_points(&mut self, labels: &[Option<Link<Keyword>>]) {
        for point in points(labels, self.assembler.draw.forms) {
            if !self.points.contains(&point) {
                self.points.push(point);
            }
        }
    }

    /// Adds a part and those that come with it, unless its place is taken.
    ///
    /// `parent` is the label of the place of the part that it comes with. `index` replaces that of the attachment.
    fn collect(
        &mut self,
        attachment: &Attachment,
        parent: Option<Link<Keyword>>,
        index: Option<u8>,
    ) -> Result<(), Endless> {
        /// How deep parts can be in each other. Some come with themselves and end by chance, so this is not checked.
        const DEEPEST: usize = 200;

        let forms = self.assembler.draw.forms;
        let Some(part) = attachment.part.and_then(|part| forms.get(part)) else { return Ok(()) };
        let point = point_of(&part.data, forms);
        let index = index.unwrap_or(attachment.index);
        if let Some(point) = point {
            let is_used = self.used.contains(&(point, index));
            if is_used && parent != Some(point) {
                return Ok(());
            }
            if !is_used && !is_collection(part) {
                self.used.push((point, index));
            }
        }
        self.found.push(Found { part, index, is_exclusive: attachment.is_exclusive });
        self.add_points(&part.data.attach_points);

        let children = &part.data.modifications.attachments;
        // Without any, no die is thrown either.
        if children.is_empty() {
            return Ok(());
        }
        if self.depth == DEEPEST {
            return Err(Endless);
        }
        self.depth += 1;
        if attachment.is_exclusive || part.data.is_exclusive {
            if let Some(child) = self.pick(attachment, part, children) {
                self.collect(child, point, Some(index))?;
            }
        } else {
            for child in children {
                if self.is_allowed(child) {
                    self.collect(child, point, None)?;
                }
            }
        }
        self.depth -= 1;
        Ok(())
    }

    /// Whether the level is high enough for a part of a collection, whose least level is its index.
    fn is_allowed(&self, child: &Attachment) -> bool {
        self.conditions.level == 0 || u32::from(child.index) <= self.conditions.level
    }

    /// Lets the dice choose one of the parts of a collection.
    fn pick<'p>(
        &mut self,
        attachment: &Attachment,
        collection: &Form<Part>,
        children: &'p [Attachment],
    ) -> Option<&'p Attachment> {
        let roll = self.random.below(100);
        let allowed: Vec<_> = children.iter().filter(|child| self.is_allowed(child)).collect();
        // Parts that are sure, that the dice allow, that are possible, and of which nothing is known.
        let [mut sure, mut lucky, mut possible, mut unknown] = [const { Vec::new() }; 4];
        for &child in &allowed {
            let Some(part) = child.part.and_then(|part| self.assembler.draw.forms.get(part)) else { continue };
            let chance = self.chance(&part.data, &collection.data);
            if chance.is_none() && !attachment.is_optional {
                unknown.push(child);
                continue;
            }
            let chance = chance.unwrap_or(self.assembler.settings.default_chance.cast_unsigned());
            if chance == 0 {
                continue;
            }
            possible.push(child);
            if roll <= chance {
                lucky.push(child);
            }
            if chance >= SURE {
                sure.push(child);
            }
        }
        let pools = [sure, lucky, unknown, possible, allowed];
        // An object can be without a part that is optional, but not without others.
        let count = if attachment.is_optional { 2 } else { pools.len() };
        match pools.into_iter().take(count).find(|pool| !pool.is_empty()) {
            Some(pool) => self.pick_from(pool),
            None if attachment.is_optional => None,
            // All are for higher levels.
            None => children.get(self.random.integer_between(0, children.len() as i32) as usize),
        }
    }

    /// Chooses one of some parts. Of special loot, only the best ones count.
    fn pick_from<'p>(&mut self, mut pool: Vec<&'p Attachment>) -> Option<&'p Attachment> {
        if self.conditions.is_special {
            let highest = pool.iter().map(|child| u32::from(child.index)).max()?;
            let range = self.assembler.settings.special_level_range.cast_unsigned();
            pool.retain(|child| u32::from(child.index) >= highest.saturating_sub(range));
        }
        pool.get(self.random.integer_between(0, pool.len() as i32) as usize).copied()
    }

    /// How likely a part is, in percent. Nothing if the conditions say nothing about it.
    fn chance(&self, part: &Part, collection: &Part) -> Option<u32> {
        let forms = self.assembler.draw.forms;
        let has =
            |part: &Part, label| labels(&part.labels, KeywordKind::InstantiationFilter, forms).any(|own| own == label);
        let mut own = labels(&part.labels, KeywordKind::InstantiationFilter, forms);
        if own.any(|label| self.assembler.is_ruled_out(label, self.conditions)) {
            return Some(0);
        }
        let mut best = None;
        for &(label, chance) in &self.conditions.keywords {
            let new = if has(part, label) {
                if chance == 0 {
                    return Some(0);
                }
                chance.min(SURE)
            } else if chance != 0 && has(collection, label) {
                // Others of the collection have the label, so this one is for when it is not wanted.
                if chance >= SURE {
                    return Some(0);
                }
                SURE - chance
            } else {
                continue;
            };
            best = best.max(Some(new));
        }
        best
    }

    /// Leaves out parts for whose place there is no label, and with each the places that it has itself.
    fn remove_loose(&mut self) {
        let forms = self.assembler.draw.forms;
        while let Some(place) = self
            .found
            .iter()
            .position(|found| point_of(&found.part.data, forms).is_some_and(|point| !self.points.contains(&point)))
        {
            let loose = self.found.remove(place);
            self.points.retain(|point| !loose.part.data.attach_points.contains(&Some(*point)));
        }
    }
}
