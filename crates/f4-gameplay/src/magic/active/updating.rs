//! Time goes by for effects.

use f4_ai::values::Known;
use f4_forms::{
    FormId,
    magic::{Archetype, Casting, Delivery, SpellKind},
};
use f4_world::{ActorKey, events::Event};

use super::{ActiveEffect, Affected, Between, Condition, Conduct, Death, EffectKey, Marks, Notice, Work, World};
use crate::magic::{Effect, EffectFlags, MagicItem, Traits};

impl<'a, W: World> Affected<'a, W> {
    /// Lets time go by for all effects. Those that ended are taken out of the list.
    ///
    /// People need this in each frame while they are near enough to [have effects](World::can_have_effects). Objects
    /// get it only when [something hits them](Affected::hit).
    pub fn update(&mut self, seconds: f32) {
        self.effects.waiting = Some(Vec::new());
        self.effects.leaving = Some(Vec::new());
        let mut over = Vec::new();
        for key in self.effects.keys() {
            self.update_one(key, seconds);
            let gone = Marks::REMOVED;
            if self.effects.get(key).is_some_and(|active| active.marks & (gone | Marks::MOVES) == gone) {
                over.push(key);
            }
        }
        // Those that other effects ended go first.
        for key in self.effects.leaving.take().unwrap_or_default().into_iter().chain(over) {
            self.remove(key);
        }
        for waiting in self.effects.waiting.take().unwrap_or_default().into_iter().rev() {
            self.dispel(&waiting.chosen, waiting.like);
        }
    }

    fn update_one(&mut self, key: EffectKey, seconds: f32) {
        let Some(active) = self.effects.get(key) else { return };
        let was_removed = active.marks.contains(Marks::REMOVED);
        if self.needs_update(active) {
            self.step(key, seconds);
        }
        let Some(active) = self.effects.get_mut(key) else { return };
        if was_removed || !active.marks.contains(Marks::DISPELLED) {
            return;
        }
        active.marks |= Marks::REMOVED;
        let (magic, target) = (active.magic, active.target);
        let Some(item) = self.rules.item(magic) else { return };
        let is_players = self.world.actor(target).is_some_and(|actor| self.world.player() == Some(actor));
        if is_players
            && item.kind() == Some(SpellKind::Potion)
            && item.addiction().is_some()
            && self.is_last_of_magic(key)
            && !self.is_addicted_to(magic)
        {
            self.notice(key, Notice::ComesDown);
        }
    }

    /// Whether time changes anything about an effect. It does not for what is always there, once it has started and if
    /// no conditions can turn it off.
    pub(super) fn needs_update(&self, active: &ActiveEffect) -> bool {
        if active.marks.contains(Marks::REMOVED) {
            return false;
        }
        let Some((item, effect)) = self.rules.parts(active) else { return true };
        let is_settled = item.is_permanent()
            && effect.flags().contains(EffectFlags::RECOVERS)
            && active.marks.contains(Marks::STARTED);
        let can_change = Marks::HAS_CONDITIONS | Marks::DISPELLED | Marks::LOOKS_WAIT | Marks::SOUND_WAITS;
        !is_settled || active.marks.intersects(can_change) || active.displaced_by.is_some()
    }

    /// Lets time go by for one effect: it starts, works and ends. Without any time, only what has to happen at once
    /// does.
    pub(super) fn step(&mut self, key: EffectKey, seconds: f32) {
        let Some(active) = self.effects.get(key) else { return };
        let rules = self.rules;
        let Some((item, effect)) = rules.parts(active) else { return };
        if active.marks.contains(Marks::HELD)
            && let Some(caster) = active.caster
            && !(self.world.is_casting(caster, active.magic) && self.is_in_range(active, effect, caster))
        {
            self.mark(key, Marks::DISPELLED);
        }
        if !self.has(key, Marks::REMOVED) {
            self.ask_conditions(key, seconds, seconds == 0.0);
            self.turn_by_conditions(key);
        }
        if !self.has(key, Marks::DISPELLED) {
            self.start(key, item, effect);
            self.go_on(key, effect, seconds);
        }
        let marks = self.effects.get(key).map_or(Marks::empty(), |active| active.marks);
        let ends = marks.intersects(Marks::DISPELLED | Marks::INACTIVE);
        if marks.contains(Marks::STARTED) && ends && !marks.contains(Marks::FINISHED) {
            self.finish(key, item, effect);
        }
    }

    /// Lets an effect start, if it has not and nothing keeps it from it.
    fn start(&mut self, key: EffectKey, item: &MagicItem<'_>, effect: &Effect<'_>) {
        let Some(active) = self.effects.get(key) else { return };
        let target = active.target;
        let actor = self.world.actor(target);
        if active.marks.intersects(Marks::STARTED | Marks::FINISHED | Marks::INACTIVE) {
            return;
        }
        let waits = !self.world.has_model(target);
        if waits {
            self.mark(key, Marks::SOUND_WAITS);
        } else {
            self.notice(key, Notice::Sounds);
        }
        self.start_work(key);
        if !self.has(key, Marks::DISPELLED) && !self.has(key, Marks::FINISHED) {
            let is_seen = !self.has(key, Marks::NOT_SEEN)
                && !Conduct::of(&effect.base.data).contains(Conduct::NOT_SEEN)
                && !item.is_food();
            if is_seen && waits {
                self.mark(key, Marks::LOOKS_WAIT);
            } else if is_seen && !self.has(key, Marks::LOOKS_WAIT) {
                self.notice(key, Notice::Shows);
            }
            self.mark(key, Marks::STARTED);
            if let (Some(actor), Some(perk)) = (actor, effect.base.data.perk) {
                self.world.lend_perk(actor, perk);
            }
        }
        if let Some(actor) = actor
            && !effect.base.scripts.attached.is_empty()
        {
            let number = self.effects.free_number();
            if let Some(active) = self.effects.get_mut(key) {
                active.number = number;
            }
            if number != 0 {
                self.tell_of_change(key, actor, true);
            }
        }
    }

    /// Lets an effect work that has begun, and ends it when its time is over.
    fn go_on(&mut self, key: EffectKey, effect: &Effect<'_>, mut seconds: f32) {
        let Some(active) = self.effects.get_mut(key) else { return };
        if active.marks.contains(Marks::DISPELLED) {
            return;
        }
        let marks = active.marks;
        let has_end = active.duration > 0.0 && !marks.intersects(Marks::ENDLESS | Marks::WORN);
        if has_end && active.elapsed + seconds > active.duration {
            let left = active.duration - active.elapsed;
            seconds = if left < 0.0 { 0.0 } else { left };
            active.elapsed = active.duration;
        } else {
            active.elapsed += seconds;
        }
        if !marks.contains(Marks::INACTIVE) {
            let target = active.target;
            if marks.intersects(Marks::LOOKS_WAIT | Marks::SOUND_WAITS) && self.world.has_model(target) {
                for (waits, notice) in [(Marks::LOOKS_WAIT, Notice::Shows), (Marks::SOUND_WAITS, Notice::Sounds)] {
                    if marks.contains(waits) {
                        self.notice(key, notice);
                        self.unmark(key, waits);
                    }
                }
            }
            self.work(key, seconds);
        }
        let Some(active) = self.effects.get(key) else { return };
        if active.marks.contains(Marks::DISPELLED) {
            return;
        }
        let outlives = Conduct::of(&effect.base.data).contains(Conduct::OUTLIVES_TARGET) || self.outlives_death(key);
        let is_over = self.has_expired(active, effect)
            || !outlives
                && self.world.actor(active.target).is_some_and(|target| self.world.is_dead(target, Death::Real));
        if is_over {
            self.mark(key, Marks::DISPELLED);
        }
    }

    /// Ends an effect that has started, unless it still waits for the model of its target.
    fn finish(&mut self, key: EffectKey, item: &MagicItem<'_>, effect: &Effect<'_>) {
        let Some(active) = self.effects.get(key) else { return };
        let waits = active.marks.intersects(Marks::LOOKS_WAIT | Marks::SOUND_WAITS) && active.is_active();
        if waits && !item.is_permanent() {
            self.unmark(key, Marks::DISPELLED);
            return;
        }
        let target = self.world.actor(active.target);
        if let (Some(target), Some(perk)) = (target, effect.base.data.perk) {
            self.world.take_perk(target, perk);
        }
        self.finish_work(key);
        self.mark(key, Marks::FINISHED);
        self.notice(key, Notice::Vanishes);
        self.notice(key, Notice::FallsSilent);
        let Some(active) = self.effects.get(key) else { return };
        let ran_out = active.duration > 0.0 && self.has_expired(active, effect);
        let number = active.number;
        if ran_out && target.is_some() && self.world.player() == target {
            self.notice(key, Notice::RanOut);
        }
        if let (true, Some(target)) = (number != 0, target) {
            self.tell_of_change(key, target, false);
        }
    }

    /// Whether the time of an effect is over.
    pub(in crate::magic) fn has_expired(&self, active: &ActiveEffect, effect: &Effect<'_>) -> bool {
        let is_held_magic = effect.base.data.casting == Some(Casting::WhileHeld);
        let has_no_duration = active.duration == 0.0 || active.duration.is_nan();
        if is_held_magic && !active.marks.contains(Marks::HELD) && has_no_duration {
            // Held magic hits again and again. It ends if it does not for a while.
            return active.elapsed >= self.rules.tuning.limits.seconds_after_hold;
        }
        // With a duration that is undefined, it is over as well.
        let has_time_left = active.duration > active.elapsed;
        !active.marks.intersects(Marks::ENDLESS | Marks::WORN)
            && (effect.flags().contains(EffectFlags::NO_DURATION) || !has_time_left)
    }

    /// Whether the target is close enough to the caster for an effect that is held. Without an area, this is only for
    /// the caster.
    fn is_in_range(&self, active: &ActiveEffect, effect: &Effect<'_>, caster: ActorKey) -> bool {
        let area = effect.area();
        let Some(target) = self.world.actor(active.target) else { return false };
        if area <= 0 && target != caster {
            return false;
        }
        let reach = area as f32 * self.rules.tuning.limits.units_per_foot;
        self.world.distance_squared(caster.into(), target.into()) <= reach * reach
    }

    /// Asks the conditions of an effect, either now or if it is time for that again.
    pub(in crate::magic) fn ask_conditions(&mut self, key: EffectKey, seconds: f32, now: bool) {
        if self.is_kept_from_working(key) {
            if let Some(active) = self.effects.get_mut(key) {
                active.condition = Condition::Fails;
            }
            return;
        }
        let Some(active) = self.effects.get(key) else { return };
        if active.condition == Condition::None && !now {
            return;
        }
        let Some((_, effect)) = self.rules.parts(active) else { return };
        let condition = if active.marks.contains(Marks::HAS_CONDITIONS) || active.displaced_by.is_some() {
            let interval = self.rules.tuning.limits.condition_interval;
            let per_second = if interval == 0.0 { 1.0 } else { 1.0 / interval };
            let time = |elapsed: f32| (elapsed * per_second).floor();
            if !now && time(active.elapsed) == time(active.elapsed + seconds) {
                return;
            }
            let between = Between { target: active.target, caster: active.caster, with_both_hands: false };
            if self.world.holds(&effect.applied.conditions, between) && !self.is_displaced(active) {
                Condition::Holds
            } else {
                Condition::Fails
            }
        } else {
            Condition::None
        };
        if let Some(active) = self.effects.get_mut(key) {
            active.condition = condition;
        }
    }

    /// Whether the magic that displaces an effect works on them as well. For an addiction, this is any drug that one
    /// gets the same addiction from. An effect in this list that works on its caster instead is never displaced.
    fn is_displaced(&self, active: &ActiveEffect) -> bool {
        active.target == self.whose
            && self.effects.iter().filter(|(_, other)| other.is_active()).any(|(_, other)| {
                Some(other.magic) == active.displaced_by
                    || self.rules.item(other.magic).is_some_and(|item| {
                        item.kind() == Some(SpellKind::Potion)
                            && item.addiction().is_some_and(|addiction| addiction.id == active.magic)
                    })
            })
    }

    /// Turns an effect on or off, after its conditions were asked.
    pub(in crate::magic) fn turn_by_conditions(&mut self, key: EffectKey) {
        let Some(active) = self.effects.get(key) else { return };
        if let Work::Values(work) = &active.work
            && work.is_in_row()
        {
            self.turn_in_row(key);
        } else {
            let was_active = active.is_active();
            let holds = active.condition != Condition::Fails;
            self.turn(key, holds);
            if was_active && !holds {
                self.notice(key, Notice::Vanishes);
            } else if !was_active && holds {
                self.unmark(key, Marks::QUIET);
            }
            self.hide_disguise(key, was_active);
        }
    }

    /// Turns an effect on or off. One that had finished because it was off starts again.
    pub(super) fn turn(&mut self, key: EffectKey, is_on: bool) {
        let Some(active) = self.effects.get_mut(key) else { return };
        let was_on = active.is_active();
        if is_on && !was_on && active.marks.contains(Marks::FINISHED) && !active.marks.contains(Marks::DISPELLED) {
            active.marks -= Marks::STARTED | Marks::FINISHED;
        }
        active.marks.set(Marks::INACTIVE, !is_on);
        if was_on != is_on {
            self.notice(key, Notice::Turned);
        }
    }

    /// Asks the conditions of all effects now.
    pub fn ask_all_conditions(&mut self) {
        for key in self.effects.keys() {
            self.ask_conditions_now(key);
        }
    }

    /// Lets the effects of some magic start at once, as when something is eaten while a menu is open. Those of the
    /// player that are over then leave the list, as no time goes by to do it.
    ///
    /// The caller makes sure that the target is near and its cell is loaded.
    pub fn start_now(&mut self, magic: FormId) {
        for key in self.effects.keys() {
            if self.effects.get(key).is_some_and(|active| active.magic == magic && !self.has(key, Marks::STARTED)) {
                self.step(key, 0.0);
            }
        }
        let is_players = self.world.actor(self.whose).is_some_and(|actor| self.world.player() == Some(actor));
        if is_players && self.world.is_paused() {
            // All of them leave before the first gives anything back.
            let mut gone = self.effects.keys();
            gone.retain(|&key| self.has(key, Marks::DISPELLED));
            let gives_back: Vec<_> = gone.iter().map(|&key| self.take_out(key)).collect();
            for (key, gives_back) in gone.into_iter().zip(gives_back) {
                self.forget(key, gives_back);
            }
        }
    }

    /// Puts an effect into the list.
    pub(super) fn insert(&mut self, key: EffectKey) {
        self.join_deed(key);
        self.join(key);
        self.effects.sort_in(key, self.rules);
        self.notice(key, Notice::Added);
    }

    /// Works out what an effect is like for its target, just before it comes into the list or when something about
    /// it changed.
    pub(super) fn join(&mut self, key: EffectKey) {
        let Some(active) = self.effects.get(key) else { return };
        let rules = self.rules;
        let Some((item, effect)) = rules.parts(active) else { return };
        let value = match &active.work {
            Work::Values(work) => work.value,
            Work::Deed(_) => None,
        };
        if matches!(&active.work, Work::Values(work) if work.is_in_row()) {
            self.join_row(key);
        }
        // What takes something from a value is below 0.
        let takes = value.and_then(|value| rules.forms.get(value)).is_some_and(|value| effect.lowers(&value.data));
        if let (true, Some(active)) = (takes, self.effects.get_mut(key)) {
            active.magnitude = -active.strength(effect);
        }
        self.ask_conditions(key, 0.0, true);
        self.turn_by_conditions(key);
        let Some(active) = self.effects.get_mut(key) else { return };
        let is_held = item.is_held_by_caster();
        let is_endless = item.is_permanent()
            || is_held && (item.delivery() != Some(Delivery::Caster) || active.duration == 0.0)
            || rules.lasts_like_a_wall(effect);
        active.marks.set(Marks::HELD, is_held);
        active.marks.set(Marks::ENDLESS, is_endless);
    }

    /// Takes an effect out of the list.
    ///
    /// If it never ended, one of which only the strongest counts gives back now what it did to its value. In the
    /// original, no other does.
    pub(super) fn remove(&mut self, key: EffectKey) {
        let gives_back = self.take_out(key);
        self.forget(key, gives_back);
    }

    /// Takes an effect out of the list, but keeps what is known of it. Says whether it has to give something back.
    fn take_out(&mut self, key: EffectKey) -> bool {
        let Some(active) = self.effects.get(key) else { return false };
        let is_done = active.marks.contains(Marks::FINISHED) || !active.marks.contains(Marks::STARTED);
        let is_in_row = matches!(&active.work, Work::Values(work) if work.is_in_row());
        let recovers =
            self.rules.parts(active).is_some_and(|(_, effect)| effect.flags().contains(EffectFlags::RECOVERS));
        let gives_back = is_in_row && recovers && !is_done;
        self.notice(key, Notice::Removed);
        if is_in_row {
            self.leave_row(key);
        }
        self.effects.order.retain(|&other| other != key);
        gives_back
    }

    /// Forgets an effect that left the list, after it gave back what it has to.
    fn forget(&mut self, key: EffectKey, gives_back: bool) {
        if gives_back {
            self.finish_work(key);
        }
        self.leave_deed(key);
        self.effects.effects.remove(key);
    }

    fn start_work(&mut self, key: EffectKey) {
        match self.effects.get_mut(key) {
            Some(ActiveEffect { work: Work::Deed(_), .. }) => self.start_deed(key),
            Some(_) => self.start_valued(key),
            None => {}
        }
    }

    fn work(&mut self, key: EffectKey, seconds: f32) {
        match self.effects.get_mut(key) {
            Some(ActiveEffect { work: Work::Deed(_), .. }) => self.go_on_with_deed(key, seconds),
            Some(_) => self.go_on_valued(key, seconds),
            None => {}
        }
    }

    fn finish_work(&mut self, key: EffectKey) {
        match self.effects.get_mut(key) {
            Some(ActiveEffect { work: Work::Deed(_), .. }) => self.finish_deed(key),
            Some(_) => self.finish_valued(key),
            None => {}
        }
    }

    /// The caster learns from an effect. If it changes a value, they learn as much as it really changed.
    pub(in crate::magic) fn teach(&mut self, key: EffectKey, seconds: f32) {
        let Some(active) = self.effects.get(key) else { return };
        let rules = self.rules;
        let (Some((item, effect)), Some(caster)) = (rules.parts(active), active.caster) else { return };
        let is_held = item.casting() == Some(Casting::WhileHeld);
        let teaches = effect.nature().is_some_and(|nature| nature.traits.contains(Traits::TEACHES_ITS_OWN_WAY))
            && if is_held { self.world.is_casting(caster, active.magic) } else { !self.has(key, Marks::TAUGHT) };
        let Some(lesson) = teaches.then(|| item.skill_use(&rules.tuning.costs, Some(effect))).flatten() else {
            return;
        };
        if !lesson.in_its_own_way || !self.is_of_use(active, effect.base.data.archetype) {
            return;
        }
        let time = if is_held { seconds } else { 1.0 };
        let part_done = self.part_done(key, effect, seconds);
        let magic = active.magic;
        self.world.learn(caster, lesson.skill, lesson.amount * time * part_done, Some(magic));
        self.mark(key, Marks::TAUGHT);
    }

    /// How much of what an effect wants to change it really changed. Those that change no value do all of it.
    fn part_done(&self, key: EffectKey, effect: &Effect<'_>, seconds: f32) -> f32 {
        let Some(active) = self.effects.get(key) else { return 1.0 };
        let Some(work) = active.work.values() else { return 1.0 };
        let goes_on = self.goes_on_with_values(key);
        let wanted = active.strength(effect) * if goes_on { seconds } else { 1.0 };
        // What is undefined counts as nothing, and so does one infinite number as a part of another.
        let is_nothing = |amount: f32| amount == 0.0 || amount.is_nan();
        if is_nothing(work.last_change) {
            0.0
        } else if is_nothing(wanted) {
            1.0
        } else {
            let part = (work.last_change / wanted).abs();
            if part.is_nan() { 0.0 } else { part.min(1.0) }
        }
    }

    /// Whether one learns from an effect now. What protects somebody teaches nothing outside of a fight, and the player
    /// learns nothing from finding themselves.
    fn is_of_use(&self, active: &ActiveEffect, archetype: Option<Archetype>) -> bool {
        /// The value that lets somebody breathe under water.
        const WATER_BREATHING: FormId = FormId(0x2f6);

        let target = self.world.actor(active.target);
        let Some(work) = active.work.values() else {
            return archetype != Some(Archetype::DetectLife) || target.is_none() || target != self.world.player();
        };
        let (Some(target), Some(value)) = (target, work.value) else { return true };
        if [Known::WardPower.link(), Known::DamageResistance.link()].contains(&value) {
            self.world.is_fighting(target)
        } else if value.id == WATER_BREATHING {
            self.world.is_in_water(target)
        } else {
            true
        }
    }

    /// Tells scripts that an effect began or ended.
    fn tell_of_change(&mut self, key: EffectKey, target: ActorKey, is_active: bool) {
        let Some(active) = self.effects.get(key) else { return };
        let number = active.number;
        let caster = active.caster.map(|caster| self.world.id(caster.into()));
        let target = Some(self.world.id(target.into()));
        self.world.tell(Event::EffectChanged { caster, target, number, is_active });
    }

    pub(in crate::magic) fn notice(&mut self, key: EffectKey, notice: Notice) {
        if let Some(active) = self.effects.get(key) {
            self.world.notice(self.whose, (key, active), notice);
        }
    }

    pub(in crate::magic) fn has(&self, key: EffectKey, marks: Marks) -> bool {
        self.effects.get(key).is_some_and(|active| active.marks.contains(marks))
    }

    pub(in crate::magic) fn mark(&mut self, key: EffectKey, marks: Marks) {
        if let Some(active) = self.effects.get_mut(key) {
            active.marks |= marks;
        }
    }

    fn unmark(&mut self, key: EffectKey, marks: Marks) {
        if let Some(active) = self.effects.get_mut(key) {
            active.marks -= marks;
        }
    }
}
