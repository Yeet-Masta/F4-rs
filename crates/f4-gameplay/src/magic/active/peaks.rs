//! Effects of which only the strongest counts, such as those of the same drug taken twice.
//!
//! Those that change the same value and have the same label form a row. The strongest stands first and works. The
//! others wait behind it, from the stronger to the weaker, and the next one takes over when it ends.

use std::iter;

use f4_forms::{FormId, Link, keyword::Keyword, magic::Archetype};

use super::{ActiveEffect, ActiveEffects, Affected, Condition, EffectKey, Marks, Rules, ValueKind, Work, World};

impl ActiveEffects {
    /// Whether both are effects of which only the strongest counts, and the stronger one of the two does.
    pub(super) fn compete(&self, one: EffectKey, other: EffectKey, rules: &Rules<'_>) -> bool {
        let what_counts = |key| {
            let active = self.effects.get(key)?;
            let data = &rules.parts(active)?.1.base.data;
            let (Work::Values(work), Some(Archetype::PeakValueModifier)) = (&active.work, data.archetype) else {
                return None;
            };
            Some((label(data.associated?.id, rules)?, work.value))
        };
        what_counts(one).is_some_and(|counts| what_counts(other) == Some(counts))
    }

    /// The one behind an effect in its row.
    fn next_in_row(&self, key: EffectKey) -> Option<EffectKey> {
        match &self.effects.get(key)?.work {
            Work::Values(work) => work.next_in_row(),
            Work::Other => None,
        }
    }

    /// All that stand behind an effect in its row.
    ///
    /// If its strength is worked out again while it is in the row, a row can come to lead back to where it began. So
    /// this stops once every effect had its turn. The original goes round for good.
    pub(super) fn behind(&self, key: EffectKey) -> Vec<EffectKey> {
        iter::successors(self.next_in_row(key), |&other| self.next_in_row(other)).take(self.len()).collect()
    }

    fn set_next_in_row(&mut self, key: EffectKey, next: Option<EffectKey>) {
        if let Some(ActiveEffect { work: Work::Values(work), .. }) = self.effects.get_mut(key)
            && let ValueKind::Strongest { next: old } = &mut work.kind
        {
            *old = next;
        }
    }

    fn has_mark(&self, key: EffectKey, mark: Marks) -> bool {
        self.effects.get(key).is_some_and(|effect| effect.marks.contains(mark))
    }

    fn set_mark(&mut self, key: EffectKey, mark: Marks, is_set: bool) {
        if let Some(effect) = self.effects.get_mut(key) {
            effect.marks.set(mark, is_set);
        }
    }
}

/// The label, if it is one.
fn label(id: FormId, rules: &Rules<'_>) -> Option<FormId> {
    rules.forms.get(Link::<Keyword>::new(id)).map(|label| label.id)
}

impl<W: World> Affected<'_, W> {
    /// Finds the place of an effect in its row. If it is the strongest, the one that was so far stops working.
    pub(super) fn join_row(&mut self, key: EffectKey) {
        let size = |effects: &ActiveEffects, key| {
            let active = effects.get(key)?;
            Some(active.strength(self.rules.parts(active)?.1).abs())
        };
        let Some(own) = size(self.effects, key) else { return };
        // The weakest of those that are stronger, and the strongest of all.
        let mut before: Option<(EffectKey, f32)> = None;
        let mut first = None;
        for other in self.effects.keys() {
            if !self.effects.compete(other, key, self.rules) {
                continue;
            }
            if let Some(size) = size(self.effects, other)
                && size > own
                && before.is_none_or(|(_, weakest)| size < weakest)
            {
                before = Some((other, size));
            }
            if self.effects.has_mark(other, Marks::STRONGEST) {
                first = Some(other);
            }
        }
        if let Some((before, _)) = before {
            let next = self.effects.next_in_row(before);
            self.effects.set_next_in_row(before, Some(key));
            self.effects.set_next_in_row(key, next);
            return;
        }
        self.effects.set_mark(key, Marks::STRONGEST, true);
        if let Some(first) = first {
            self.effects.set_mark(first, Marks::STRONGEST, false);
            self.step(first, 0.0);
            self.effects.set_next_in_row(key, Some(first));
        }
    }

    /// Takes an effect out of its row. If it was the strongest, the next one takes over.
    pub(super) fn leave_row(&mut self, key: EffectKey) {
        let next = self.effects.next_in_row(key);
        if self.effects.has_mark(key, Marks::STRONGEST) {
            self.effects.set_mark(key, Marks::STRONGEST, false);
            if let Some(next) = next {
                self.effects.set_mark(next, Marks::STRONGEST, true);
                self.step(next, 0.0);
            }
        } else {
            let keys = self.effects.keys();
            let is_before = |other: &EffectKey| {
                let other = *other;
                self.effects.next_in_row(other) == Some(key)
                    || self.effects.has_mark(other, Marks::STRONGEST) && self.effects.compete(key, other, self.rules)
            };
            let Some(first) = keys.into_iter().find(is_before) else { return };
            let row = iter::once(first).chain(self.effects.behind(first));
            let before = row.into_iter().find(|&other| self.effects.next_in_row(other) == Some(key));
            let Some(before) = before else { return };
            self.effects.set_next_in_row(before, next);
        }
        self.effects.set_next_in_row(key, None);
    }

    /// Turns an effect of a row on or off: only the first works, or the next one while conditions keep the first from
    /// it.
    pub(super) fn turn_in_row(&mut self, key: EffectKey) {
        let Some(active) = self.effects.get(key) else { return };
        let was_active = active.is_active();
        let counts = active.marks.intersects(Marks::STRONGEST | Marks::TAKES_OVER);
        let holds = active.condition != Condition::Fails;
        let next = self.effects.next_in_row(key);
        if counts && !holds {
            if let Some(next) = next {
                self.effects.set_mark(next, Marks::TAKES_OVER, true);
            }
        } else if counts && !was_active {
            for other in self.effects.behind(key) {
                self.effects.set_mark(other, Marks::TAKES_OVER, false);
            }
        }
        self.turn(key, counts && holds);
    }
}
