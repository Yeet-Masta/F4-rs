//! The Vault Boy in the middle, who shows a perk, a critical hit, or that somebody was persuaded.

use std::{collections::VecDeque, sync::Arc};

use f4_core::settings::settings;
use f4_forms::FormId;

use super::{Host, Moment};
use crate::{
    hud::{
        Place, Scene, Widget,
        meter::add_function,
        modes::Part,
        panel::Panel,
        values::{Fact, Watch},
    },
    movie::Value,
    objects::Clip,
};

settings! {
    /// When the Vault Boy comes again.
    pub struct Pausing {
        /// So many milliseconds after he was there.
        pause: u32 = Game("uPerkVaultBoyCooldownTimeMS:Interface", 1000),
    }
}

/// What the Vault Boy does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Animation {
    /// He shows a perk, or something else from a file.
    Movie {
        /// The file.
        file: Arc<str>,
        /// What one hears.
        sound: Option<FormId>,
    },
    /// The player makes a critical hit in V.A.T.S. The menu of V.A.T.S. shows it.
    CriticalHit,
    /// The player can make a critical hit in V.A.T.S. That menu shows it, too.
    CriticalReady,
    /// The player has persuaded somebody. The menu for dialogue shows it.
    Persuasion,
}

/// What the Vault Boy does next. He does one thing at a time.
#[derive(Debug, Default)]
pub struct Perks {
    waiting: VecDeque<Animation>,
    shown: Fact<Animation>,
    /// When he can come again, in milliseconds.
    pause_ends: Option<u64>,
    /// Whether the HUD shows an [`Animation::Movie`] now.
    is_movie_shown: bool,
    /// Whether the menu of V.A.T.S. shows something about critical hits now. Only that menu changes this.
    pub is_critical_shown: bool,
    /// Whether the menu for dialogue shows an [`Animation::Persuasion`] now. Only that menu changes this.
    pub is_persuasion_shown: bool,
}

impl Perks {
    /// Takes something that he has to do.
    pub fn add(&mut self, animation: Animation) {
        self.waiting.push_back(animation);
    }

    /// What he does now. Who has to show it begins in the same frame, or it is over in the next one.
    pub fn shown(&self) -> &Fact<Animation> {
        &self.shown
    }

    pub(super) fn update(&mut self, now: &Moment, pausing: &Pausing) {
        let is_over = self.shown.get().is_some_and(|animation| match animation {
            Animation::Movie { .. } => !self.is_movie_shown,
            Animation::CriticalHit | Animation::CriticalReady => !self.is_critical_shown,
            Animation::Persuasion => !self.is_persuasion_shown,
        });
        if is_over {
            self.shown.clear();
            self.pause_ends = Some(now.milliseconds + u64::from(pausing.pause));
        }
        if self.pause_ends.is_some_and(|end| now.milliseconds < end) {
            return;
        }
        self.pause_ends = None;
        if self.shown.get().is_none()
            && let Some(next) = self.waiting.pop_front()
        {
            self.shown.tell(next);
        }
    }
}

/// Shows what the Vault Boy does in a file.
#[derive(Debug)]
pub struct PerkBoy {
    panel: Panel,
    watch: Watch<Animation>,
    /// Whether the movie lets the file go when one does not see it any more.
    is_leaving: bool,
}

impl PerkBoy {
    /// What the movie calls when the file has come to its end.
    const DONE: &str = "onLastFrame";

    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        scene.reach.engine.told().perks.is_movie_shown = false;
        let panel = scene.panel(clip, Part::PerkVaultBoy);
        add_function(scene.reach.movie, panel.clip().object(), Self::DONE, |name| Place::PerkVaultBoy.function(name));
        Self { panel, watch: Watch::default(), is_leaving: false }
    }
}

impl<E: Host> Widget<E> for PerkBoy {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        let news = self.watch.news(&scene.reach.engine.told().perks.shown).flatten().cloned();
        if let Some(Animation::Movie { file, sound }) = news {
            scene.with_movie(|movie, game| movie.invoke(self.panel.clip().object(), "SWFLoad", &[file.into()], game));
            if let Some(sound) = sound {
                scene.reach.engine.play_form(sound);
            }
            self.panel.show();
            scene.reach.engine.told().perks.is_movie_shown = true;
        }
        if self.is_leaving && self.panel.has_gone(&scene.now) {
            self.is_leaving = false;
            scene.with_movie(|movie, game| movie.invoke(self.panel.clip().object(), "SWFUnload", &[], game));
            scene.reach.engine.told().perks.is_movie_shown = false;
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }

    fn call(&mut self, function: &str, arguments: &[Value], scene: &mut Scene<'_, '_, E>) {
        // The movie says which file it is. Another one can be there only if a mod shows something of its own.
        let ended = arguments.first().map(Value::text).unwrap_or_default();
        let shown = scene.reach.engine.told().perks.shown.get();
        let is_shown = match shown {
            Some(Animation::Movie { file, .. }) => file.eq_ignore_ascii_case(&ended),
            Some(Animation::CriticalHit | Animation::CriticalReady | Animation::Persuasion) => ended.is_empty(),
            None => false,
        };
        if function == Self::DONE && is_shown {
            self.is_leaving = true;
            self.panel.hide();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Animation, Moment, Pausing, Perks};

    #[test]
    fn what_nobody_shows_is_over_at_once() {
        let mut perks = Perks::default();
        perks.add(Animation::CriticalReady);
        perks.add(Animation::Persuasion);
        let mut at = |milliseconds, is_critical_shown| {
            perks.is_critical_shown = is_critical_shown;
            perks.update(&Moment { milliseconds, ..Moment::default() }, &Pausing { pause: 100 });
            perks.shown.get().cloned()
        };
        assert_eq!(at(0, false), Some(Animation::CriticalReady));
        assert_eq!(at(10, true), Some(Animation::CriticalReady));
        assert_eq!(at(20, false), None);
        assert_eq!(at(119, false), None);
        assert_eq!(at(120, false), Some(Animation::Persuasion));
        assert_eq!(at(121, false), None);
    }
}
