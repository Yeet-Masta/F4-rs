//! The dead who come back and obey, and others who obey somebody.
//!
//! An effect that brings somebody back works on its caster, and stands in the list of who obeys.

use f4_forms::magic::Archetype;
use f4_world::ActorKey;

use super::{Deed, Step};
use crate::magic::active::{Affected, Death, EffectKey, Marks, World};

/// Somebody who was brought back and obeys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Obedience {
    /// Who.
    pub who: Option<ActorKey>,
    /// Whether they still get up.
    pub is_rising: bool,
}

impl Default for Obedience {
    fn default() -> Self {
        Self { who: None, is_rising: true }
    }
}

impl<W: World> Affected<'_, W> {
    fn obedience(&mut self, key: EffectKey) -> Option<Obedience> {
        if let Some(Deed::Obedience(obedience)) = self.deed(key) { Some(*obedience) } else { None }
    }

    /// Who obeys because of an effect.
    fn obeys(&mut self, key: EffectKey) -> Option<ActorKey> {
        self.obedience(key)?.who
    }

    pub(super) fn start_reanimating(&mut self, step: &Step<'_>) {
        let Some(caster) = step.caster else {
            self.end(step.key, true);
            return;
        };
        let magic = self.effects.get(step.key).map(|active| active.magic);
        if let (Some(who), Some(magic)) = (self.obeys(step.key), magic)
            && self.world.is_dead(who, Death::OrDown)
        {
            self.world.reanimate(who, caster, magic);
            if who != caster {
                self.world.command(who, caster);
                self.world.keep(who, None);
            }
        }
    }

    pub(super) fn go_on_reanimating(&mut self, step: &Step<'_>) {
        let Some(Obedience { who: Some(who), is_rising }) = self.obedience(step.key) else { return };
        let is_rising = is_rising && !self.world.has_risen(who);
        if let Some(Deed::Obedience(obedience)) = self.deed(step.key) {
            obedience.is_rising = is_rising;
        }
        if !is_rising {
            self.go_on_obeying(step, who);
        }
    }

    fn go_on_obeying(&mut self, step: &Step<'_>, who: ActorKey) {
        match step.caster {
            Some(caster) => {
                if self.world.is_dead(who, Death::OrDown) {
                    self.end(step.key, false);
                } else if who != caster {
                    self.world.keep_commanding(who, caster);
                }
            }
            None => self.end(step.key, false),
        }
    }

    /// Whoever was brought back dies again, unless it was for good.
    pub(super) fn finish_reanimating(&mut self, step: &Step<'_>) {
        if step.archetype == Archetype::PermanentReanimate {
            return;
        }
        let Some(Obedience { who: Some(who), is_rising }) = self.obedience(step.key) else { return };
        if !self.has(step.key, Marks::REMOVED) && !self.world.is_dead(who, Death::OrDown) {
            self.world.kill_again(who);
        } else if is_rising {
            self.world.collapse(who);
        }
        self.world.end_reanimation(who);
        if Some(who) != step.caster {
            self.world.release(who);
        }
    }

    /// The effect is gone, so nobody needs to keep anybody for it.
    pub(super) fn leave_obedience(&mut self, key: EffectKey) {
        let caster = self.effects.get(key).and_then(|active| active.caster);
        let who = self.obeys(key);
        if let Some(caster) = caster {
            self.world.forget_command(caster);
        }
        if let Some(who) = who.filter(|&who| Some(who) != caster) {
            self.world.let_go(who, None);
        }
    }

    pub(super) fn finish_loading_obedience(&mut self, key: EffectKey) {
        let caster = self.effects.get(key).and_then(|active| active.caster);
        if let (Some(who), Some(caster)) = (self.obeys(key), caster)
            && who != caster
        {
            self.world.command(who, caster);
        }
    }

    /// Whether an effect outlasts the death of whom it works on: somebody who is just brought back is dead.
    pub(in crate::magic) fn outlives_death(&self, key: EffectKey) -> bool {
        use crate::magic::active::Work;

        matches!(
            self.effects.get(key).map(|active| &active.work),
            Some(Work::Deed(Deed::Obedience(Obedience { is_rising: true, .. })))
        )
    }
}
