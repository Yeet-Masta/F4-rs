//! Effects that end before their time.

use f4_forms::{
    FormId, Link,
    keyword::{Keyword, KeywordKind},
    magic::{Archetype, Casting, MagicEffect, SpellKind},
};
use f4_world::ActorKey;

use super::{ActiveEffect, ActiveEffects, Affected, EffectKey, Marks, Rules, World};
use crate::{conditions::people::magic::Hand, magic::Effect};

/// Which effects of some magic are to end. What is not given does not matter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chosen {
    /// The magic.
    pub magic: FormId,
    /// Who cast it.
    pub caster: Option<ActorKey>,
    /// The object whose enchantment it is.
    pub object: Option<FormId>,
    /// One of the effects of the magic, and others that do exactly the same.
    pub place: Option<usize>,
    /// From where it was cast.
    pub hand: Option<Hand>,
}

impl Chosen {
    /// All effects of some magic.
    pub fn magic(magic: FormId) -> Self {
        Self { magic, caster: None, object: None, place: None, hand: None }
    }

    fn fits(&self, active: &ActiveEffect, rules: &Rules<'_>) -> bool {
        let does_the_same = |place: usize| {
            let wanted = rules.item(self.magic).and_then(|item| item.effects.get(place));
            wanted.zip(rules.parts(active)).is_some_and(|(wanted, (_, effect))| wanted.is_same_as(effect))
        };
        !active.marks.contains(Marks::DISPELLED)
            && active.magic == self.magic
            && (self.caster.is_none() || active.caster == self.caster)
            && (self.object.is_none() || active.object == self.object)
            && self.place.is_none_or(does_the_same)
            && (self.hand.is_none() || active.hand == self.hand)
    }
}

/// Only the first effect ends that is from this object and does the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FirstOf {
    /// The object, or none for what comes from none.
    pub object: Option<FormId>,
    /// Which effect of the magic.
    pub place: usize,
}

/// Something that ends when all effects had their time.
#[derive(Clone, Copy, Debug)]
pub(super) struct Waiting {
    pub(super) chosen: Chosen,
    pub(super) like: Option<FirstOf>,
}

impl ActiveEffects {
    fn keys_of(&self, mut is_meant: impl FnMut(&ActiveEffect) -> bool) -> Vec<EffectKey> {
        self.iter().filter(|(_, active)| is_meant(active)).map(|(key, _)| key).collect()
    }
}

impl<W: World> Affected<'_, W> {
    /// Ends one effect. What it did is undone with the next update, or at once if `now` or if a menu stops the time.
    pub fn end(&mut self, key: EffectKey, now: bool) {
        if self.effects.get(key).is_none() || self.has(key, Marks::DISPELLED) {
            return;
        }
        self.mark(key, Marks::DISPELLED);
        let waits_in_vain = self.effects.get(key).is_some_and(|active| !self.needs_update(active));
        if now || self.world.is_paused() || waits_in_vain {
            self.step(key, 0.0);
        }
    }

    /// Ends the chosen effects, or only the first like `like`. Gives whether there were any.
    ///
    /// While [`update`](Self::update) runs, they wait until it is done.
    pub fn dispel(&mut self, chosen: &Chosen, like: Option<FirstOf>) -> bool {
        let rules = self.rules;
        let chosen_here: Vec<_> = match like {
            Some(like) => {
                // Only an object that is the same counts here, and no object is different from any.
                let first = Chosen { place: Some(like.place), ..*chosen };
                let fits = |active: &ActiveEffect| active.object == like.object && first.fits(active, rules);
                self.effects.find(fits).into_iter().collect()
            }
            None => self.effects.keys_of(|active| chosen.fits(active, rules)),
        };
        if let Some(waiting) = &mut self.effects.waiting {
            let wait = |key: &EffectKey| {
                let active = self.effects.effects.get(*key)?;
                let like = Some(FirstOf { object: active.object, place: active.place });
                Some(Waiting { chosen: Chosen { caster: chosen.caster, ..Chosen::magic(chosen.magic) }, like })
            };
            waiting.extend(chosen_here.iter().filter_map(wait));
        } else {
            for &key in &chosen_here {
                self.end(key, true);
            }
        }
        !chosen_here.is_empty()
    }

    /// Ends the effects of an object, as when it is taken off.
    pub fn dispel_object(&mut self, object: FormId, now: bool) {
        for key in self.effects.keys_of(|active| active.object == Some(object)) {
            self.end(key, now);
        }
    }

    /// Ends all magic of a kind. Poison is that of spells as well as what one drinks.
    pub fn dispel_kind(&mut self, kind: SpellKind) {
        let rules = self.rules;
        let is_meant = |active: &ActiveEffect| {
            rules.item(active.magic).is_some_and(|item| {
                let is_drunk_poison = item.kind() == Some(SpellKind::Potion) && item.is_poison();
                item.kind() == Some(kind) || is_drunk_poison && kind == SpellKind::Poison
            })
        };
        for key in self.effects.keys_of(is_meant) {
            self.end(key, true);
        }
    }

    /// Ends one effect of some magic, or only the first time that it works on them.
    pub fn dispel_place(&mut self, magic: FormId, place: usize, caster: Option<ActorKey>, only_first: bool) {
        let is_meant = |active: &ActiveEffect| {
            active.magic == magic
                && active.place == place
                && !active.marks.contains(Marks::DISPELLED)
                && (caster.is_none() || active.caster == caster)
        };
        let most = if only_first { 1 } else { usize::MAX };
        for key in self.effects.keys_of(is_meant).into_iter().take(most) {
            self.end(key, true);
        }
    }

    /// Ends an effect, whatever magic it is from, and takes it out of the list at once.
    pub fn dispel_effect(&mut self, effect: Link<MagicEffect>, caster: Option<ActorKey>) {
        self.dispel_and_remove(caster, |other| other.base.id == effect.id);
    }

    /// Ends all effects of an archetype, and takes them out of the list at once.
    pub fn dispel_archetype(&mut self, archetype: Archetype, caster: Option<ActorKey>) {
        self.dispel_and_remove(caster, |effect| effect.base.data.archetype == Some(archetype));
    }

    fn dispel_and_remove(&mut self, caster: Option<ActorKey>, is_meant: impl Fn(&Effect<'_>) -> bool) {
        let rules = self.rules;
        let is_meant = |active: &ActiveEffect| {
            !active.marks.contains(Marks::DISPELLED)
                && (caster.is_none() || active.caster == caster)
                && rules.parts(active).is_some_and(|(_, effect)| is_meant(effect))
        };
        let ended = self.effects.keys_of(is_meant);
        for &key in &ended {
            self.end(key, true);
        }
        // While time goes by for all of them, they leave the list when that is done.
        match &mut self.effects.leaving {
            Some(leaving) => leaving.extend(ended),
            None => ended.into_iter().for_each(|key| self.remove(key)),
        }
    }

    /// Makes somebody seen again who is not, as when they attack or cast something. What they do with magic that hides
    /// them, [`except`](Archetype), stays.
    pub fn dispel_hiding(&mut self, is_hidden: bool, is_ghost: bool, except: Option<Archetype>) {
        for (archetype, counts) in [(Archetype::Invisibility, is_hidden), (Archetype::Etherealize, is_ghost)] {
            if counts && except != Some(archetype) {
                self.dispel_archetype(archetype, None);
            }
        }
    }

    /// Ends everything, as when somebody is too far away or is taken out of the world.
    pub fn end_all(&mut self, is_gone: bool) {
        for key in self.effects.keys() {
            if is_gone {
                self.mark(key, Marks::REMOVED);
            }
            self.end(key, true);
        }
    }

    /// Ends all that can be dispelled: everything but what is always with them or worn.
    pub fn dispel_spells(&mut self, now: bool) {
        let rules = self.rules;
        let can_be_dispelled = |active: &ActiveEffect| {
            rules.item(active.magic).is_some_and(|item| {
                let is_worn =
                    item.kind() == Some(SpellKind::Enchantment) && item.casting() == Some(Casting::AsLongAsWorn);
                !item.is_permanent() && !is_worn
            })
        };
        for key in self.effects.keys_of(can_be_dispelled) {
            self.end(key, now);
        }
    }

    /// Ends effects of other magic that have one of the labels by which this effect ends others.
    pub(super) fn dispel_by_keywords(&mut self, magic: FormId, effect: &Effect<'_>) {
        let rules = self.rules;
        for &keyword in &effect.base.data.keywords.0 {
            let ends_others = |keyword: &Keyword| keyword.kind == KeywordKind::DispelEffect;
            if !rules.forms.get(keyword).is_some_and(|keyword| ends_others(&keyword.data)) {
                continue;
            }
            let has_it = |active: &ActiveEffect| {
                active.magic != magic
                    && rules.parts(active).is_some_and(|(_, other)| other.base.data.keywords.0.contains(&keyword))
            };
            for key in self.effects.keys_of(has_it) {
                self.end(key, true);
            }
        }
    }
}
